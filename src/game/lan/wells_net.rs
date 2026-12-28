//! Delving wells in a LAN game. The host decides every journey. A guest
//! who steps into well light tells the host and sinks into the dark
//! (travel.rs). The host checks that the guest stands in the light, loads
//! the land round the arrival in the far realm, builds the partner well
//! and sends `Moved`. The guest then stands in the partner well and asks
//! about the regions it holds there, as it does after joining. A guest's
//! bell and broken ring stones also go through the host.

use super::*;
use crate::defs::blocks::{WELLSTONE, WELL_LIGHT};
use crate::defs::realms::RealmId;
use crate::game::wells::{self, Spot};

/// How far sideways from a well, in blocks, a guest may ring a bell at it.
const BELL_REACH: f32 = 10.0;

/// A guest's journey the host accepted and has not finished.
#[derive(Clone, Copy)]
pub struct Journey {
    from: Spot,
    to: RealmId,
    dir: Vec3,
    partner: Option<Spot>,
}

impl HostNet {
    /// The arrival directions of guests' journeys to realm `id`; the land
    /// there loads before they arrive.
    pub(in crate::game) fn guest_journeys_to(&self, id: RealmId) -> impl Iterator<Item = Vec3> + '_ {
        self.clients.iter().filter_map(|c| c.journey).filter(move |j| j.to == id).map(|j| j.dir)
    }

    /// Where the guests in realm `id` stand, leaving out those on a
    /// journey; a guest that just arrived stands where it was put.
    pub(in crate::game) fn guests_standing_in(&self, id: RealmId) -> impl Iterator<Item = Vec3> + '_ {
        let there = self.clients.iter().filter(move |c| c.realm == id && c.journey.is_none());
        there.map(|c| c.body.as_ref().map_or(c.start_dir, |b| b.dir))
    }
}

impl Game {
    /// Host, in guest `id`'s realm: the guest says it stepped into the
    /// well light at `cell`.
    pub(super) fn guest_enter_well(&mut self, id: u16, cell: world::Cell) {
        let w = &self.realm.world;
        if !w.is_cell(cell) {
            return;
        }
        let (t, k) = w.cell_of(cell);
        let Role::Host(h) = &self.role else { return };
        let Some(c) = h.clients.iter().find(|c| c.id == id) else { return };
        // a guest that has sent no pose yet stands where the host put it
        let at = c.body.as_ref().map_or(c.start_dir, |b| b.dir);
        let standing = w.spec().blocks_between(at, w.grid.center(t)) < 2.0;
        if !crate::game::gates::leads_away(w.get(t, k)) || c.journey.is_some() || !standing {
            return;
        }
        let from = (self.realm.id, t, k);
        self.realm.rafts.unseat(id);
        let (to, dir, partner) = self.journey_from(from);
        if let Role::Host(h) = &mut self.role
            && let Some(c) = h.clients.iter_mut().find(|c| c.id == id)
        {
            c.journey = Some(Journey { from, to, dir, partner });
        }
    }

    /// Host, each step: finish the guests' journeys whose arrival land is
    /// loaded, and tell those guests where they stand.
    pub(in crate::game) fn step_guest_journeys(&mut self) {
        let Role::Host(h) = &self.role else { return };
        let pending: Vec<(u16, Journey)> = h.clients.iter().filter_map(|c| c.journey.map(|j| (c.id, j))).collect();
        for (id, j) in pending {
            let Some((at, y)) = self.land(j.from, j.to, j.dir, j.partner) else { continue };
            let Role::Host(h) = &self.role else { return };
            let Some(key) = h.clients.iter().find(|x| x.id == id).map(|c| mobs::owner_key(&c.name)) else { continue };
            self.bring_followers(j.from, key, j.to, at, y);
            let Role::Host(h) = &mut self.role else { return };
            let Some(cl) = h.clients.iter_mut().find(|x| x.id == id) else { continue };
            cl.journey = None;
            cl.open_store = None;
            cl.sleeping_at = None;
            cl.realm = j.to;
            cl.regions.clear();
            cl.waiting.clear();
            cl.body = None;
            cl.track = Track::default();
            // the land round the arrival stays loaded until their first pose there
            cl.start_dir = at;
            cl.conn.send(&Msg::Moved { realm: j.to.0, dir: at.into(), y });
            let name = cl.name.clone();
            if let Some(bytes) = self.in_realm(j.to, |g| g.realm.beacons.encode())
                && let Role::Host(h) = &mut self.role
                && let Some(cl) = h.clients.iter_mut().find(|x| x.id == id)
            {
                cl.conn.send(&Msg::Beacons(bytes));
            }
            self.net_log(format!("{name} went to {}", j.to.def().name));
        }
    }

    /// Host, in guest `id`'s realm: the guest rang the bell in hotbar
    /// `slot` at the ring round `cell`.
    pub(super) fn guest_ring_bell(&mut self, id: u16, cell: world::Cell, slot: usize) {
        if !self.realm.world.is_cell(cell) || slot >= craft::HOTBAR_SLOTS {
            return;
        }
        let hit = self.realm.world.cell_of(cell);
        let Some(((t, k), 0)) = wells::centre_at(&self.realm.world, hit) else { return };
        if self.realm.world.get(t, k) == WELL_LIGHT {
            return;
        }
        let spec = self.realm.world.spec();
        let centre = self.realm.world.grid.center(t);
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        let near = c.body.as_ref().is_some_and(|b| spec.blocks_between(b.dir, centre) < BELL_REACH);
        if !near || c.inv.hotbar_item(slot) != craft::DELVING_BELL || (!self.creative && c.inv.take_from_slot(slot, 1).is_none()) {
            return;
        }
        c.sync_inventory();
        self.light_well(t, k);
    }

    /// Host: a guest broke the voxel `was` at `c` in the realm in place.
    pub(super) fn guest_broke(&mut self, c: (u32, i32), was: world::Voxel) {
        let b = was.block();
        if b == WELLSTONE {
            self.well_stone_broken(c);
        }
        let dir = self.realm.world.grid.center(c.0);
        if b.def().storage > 0 || matches!(b, world::FURNACE | world::STEEPER) {
            self.drop_storage(c, b, dir);
        }
        self.realm.drop_block_contents(c, was, dir);
    }

    /// Host: guest `id` died and went back to its spawn point, which is
    /// always on the surface. A guest can only send itself home this way,
    /// as dying would.
    pub(super) fn guest_respawned(&mut self, id: u16) {
        if let Role::Host(h) = &self.role && let Some(c) = h.clients.iter().find(|c| c.id == id) {
            self.stats.add(&c.name,5,1);
            self.announce(format!("{} died", c.name));
        }
        self.realm.rafts.unseat(id);
        let Role::Host(h) = &self.role else { return };
        let Some(bed) = h.clients.iter().find(|c| c.id == id).map(|c| c.bed) else { return };
        let spawn = self.guest_spawn(bed);
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        if let Some(body) = &c.body {
            self.realm.motes.death(&self.realm.world,body,&mut c.needs.vitals);
            if !self.rules.on(0) { self.realm.drops.spill(&self.realm.world,body,&mut c.inv); c.sync_inventory(); }
        }
        c.sleeping_at = None;
        c.journey = None;
        c.open_store = None;
        if c.realm == RealmId::SURFACE {
            c.body = None;
            c.start_dir = Vec3::new(spawn[0], spawn[1], spawn[2]);
            return;
        }
        c.realm = RealmId::SURFACE;
        c.regions.clear();
        c.waiting.clear();
        c.body = None;
        c.track = Track::default();
        c.start_dir = Vec3::new(spawn[0], spawn[1], spawn[2]).normalize_or(Vec3::Y);
    }

    /// Guest: the host moved this player to realm `realm`.
    pub(super) fn guest_moved(&mut self, realm: u8, dir: [f32; 3], y: f32) {
        let Some(to) = RealmId::known(realm) else { return };
        let dir = Vec3::from(dir).normalize();
        self.ensure_realm(to);
        self.arrived(to, dir, y);
        self.guest_check_held_regions();
    }

    /// Guest: ask the host about every region held in the realm in place.
    pub(in crate::game) fn guest_check_held_regions(&mut self) {
        let Role::Guest(g) = &mut self.role else { return };
        let w = &self.realm.world;
        for r in w.loaded_regions() {
            if let Some(region) = w.region(r) {
                g.conn.send(&Msg::RegionCheck { region: r as u32, hash: region.gen_hash });
                g.checks_wanted += 1;
            }
        }
    }
}
