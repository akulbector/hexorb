//! LAN play on top of `net`: what the host and the guests do with messages.
//!
//! The host owns the world and every player's inventory: blocks, fluid flow,
//! mobs, time of day, slot contents, tool durability and combat damage.
//! Guests predict block edits and inventory changes locally and send the
//! action with their selected hotbar slot to the host, which validates it,
//! applies it and sends back authoritative cell updates and `Msg::Inventory`.
//!
//! The game simulates at a fixed 60 steps per second. Every third step
//! (20 Hz) the host sends a snapshot of players, mobs and time, plus every
//! block that changed, and each guest sends its own player state.

use crate::combat::{self, Blow, Guard};
use crate::craft;
use super::entities::{mob_pose, read_drop};
#[cfg(test)]
use super::entities::mob_entity;
#[cfg(test)]
use crate::net::NetEntity;
use crate::mobs::{self, Kind, Mob};
use crate::net::{self, Conn, Msg, NetPlayer, Welcome};
use crate::planet;
use crate::player::{Body, PLAYER_HALF_W, PLAYER_HEIGHT};
use crate::world::{self, SaveState, World};
use crate::game::{Game, MAX_HEALTH};
use glam::Vec3;
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

mod guest;
mod host;
mod host_sync;
mod movement;
mod smoke;
mod wells_net;
#[cfg(test)]
mod bee_tests;
#[cfg(test)]
mod big_tests;
#[cfg(test)]
mod compost_tests;
#[cfg(test)]
mod decor_tests;
#[cfg(test)]
mod build_tests;
#[cfg(test)]
mod display_tests;
#[cfg(test)]
mod boss_tests;
#[cfg(test)]
mod fishing_tests;
#[cfg(test)]
mod life_tests;
#[cfg(test)]
mod realm_tests;
#[cfg(test)]
mod ride_tests;
#[cfg(test)]
mod tests;

pub use guest::{Joining, JoinPoll};
pub use smoke::SmokeNet;

/// Remote entities are drawn this far in the past so there are always two
/// snapshots to blend between.
const RENDER_DELAY: f64 = 0.1;
/// Steps between network sends (60 / 3 = 20 Hz).
pub const SEND_EVERY: u64 = 3;

// ------------------------------------------------------------ smoothing

/// Maps a remote clock to ours. Keeps the smallest observed offset (the
/// least delayed packet), creeping up slowly so it follows clock drift.
#[derive(Default)]
pub struct Clock {
    offset: Option<f64>,
}

impl Clock {
    pub fn observe(&mut self, remote_t: f64, now: f64) {
        let off = now - remote_t;
        self.offset = Some(match self.offset {
            None => off,
            Some(o) if off < o => off,
            Some(o) => o + (off - o).min(0.002),
        });
    }
    pub fn remote_now(&self, now: f64) -> Option<f64> {
        self.offset.map(|o| now - o)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub effects: crate::effects::Effects,
    pub herd:mobs::Herd,
    pub bond: mobs::Bond,
    pub pos: Vec3,
    pub heading: Vec3,
    pub pitch: f32,
    pub health: f32,
    pub hurt: f32,
    pub speed: f32,
    pub flags: u8,
    /// creature wind-up progress, 0 to 1
    pub charge: f32,
    /// the player riding a creature
    pub rider: Option<u16>,
    /// armour a player wears, in `ArmourSlot` order
    pub armour: [craft::Item; craft::ARMOUR_SLOTS],
    /// item held in the selected hotbar slot
    pub held: craft::Item,
    pub off_hand: craft::Item,
    pub draw: f32,
}

impl Pose {
    fn lerp(&self, b: &Pose, f: f32) -> Pose {
        Pose {
            effects: b.effects,
            herd:b.herd,
            bond: b.bond,
            pos: self.pos.lerp(b.pos, f),
            heading: self.heading.lerp(b.heading, f).normalize_or(b.heading),
            pitch: self.pitch + (b.pitch - self.pitch) * f,
            health: b.health,
            hurt: self.hurt + (b.hurt - self.hurt) * f,
            speed: self.speed + (b.speed - self.speed) * f,
            flags: b.flags,
            charge: self.charge + (b.charge - self.charge) * f,
            rider: b.rider,
            armour: b.armour,
            held: b.held,
            off_hand: b.off_hand,
            draw: self.draw + (b.draw - self.draw) * f,
        }
    }
    fn of_player(p: &NetPlayer) -> Pose {
        Pose {
            effects: p.vitals.effects,
            herd:Default::default(),
            bond: Default::default(),
            pos: Vec3::from(p.pos),
            heading: Vec3::from(p.heading),
            pitch: p.pitch,
            health: p.health,
            hurt: if flag_set(p.flags, HURT_BIT) { 0.3 } else { 0.0 },
            speed: 0.0,
            flags: p.flags,
            charge: 0.0,
            rider: None,
            armour: p.armour.map(|id| craft::Item::known(id).unwrap_or(craft::NOTHING)),
            off_hand: craft::Item::known(p.off_hand).unwrap_or(craft::NOTHING),
            draw: f32::from(p.draw) / 255.,
            held: craft::Item::known(p.held).unwrap_or(craft::NOTHING),
        }
    }
}

/// Recent timed poses of one remote entity.
#[derive(Default)]
pub struct Track {
    buf: VecDeque<(f64, Pose)>,
}

impl Track {
    pub fn push(&mut self, t: f64, p: Pose) {
        if self.buf.back().is_some_and(|b| t <= b.0) {
            return;
        }
        self.buf.push_back((t, p));
        while self.buf.len() > 40 {
            self.buf.pop_front();
        }
    }
    pub fn at(&self, t: f64) -> Option<Pose> {
        let first = self.buf.front()?;
        if t <= first.0 {
            return Some(first.1);
        }
        for w in self.buf.iter().zip(self.buf.iter().skip(1)) {
            let (a, b) = w;
            if t >= a.0 && t < b.0 {
                let f = ((t - a.0) / (b.0 - a.0)) as f32;
                return Some(a.1.lerp(&b.1, f));
            }
        }
        self.buf.back().map(|b| b.1)
    }
}

/// Another player, as drawn this frame.
#[derive(Clone, Debug)]
pub struct RemoteView {
    pub id: u16,
    pub name: String,
    pub feet: Vec3,
    pub up: Vec3,
    pub y: f32,
    pub heading: Vec3,
    pub pitch: f32,
    pub walk: f32,
    pub hurt: bool,
    pub tile: u32,
    pub health: f32,
    pub armour: [craft::Item; craft::ARMOUR_SLOTS],
    pub held: craft::Item,
    pub off_hand: craft::Item,
    pub draw: f32,
    pub guarding: bool,
    pub sleeping: bool,
    /// 0 upright to 1 swimming, eased so a pause in the stroke does not
    /// snap the figure upright
    pub swim: f32,
}

impl RemoteView {
    fn update(&mut self, world: &World, p: &Pose) {
        let moved = (p.pos - self.feet).reject_from_normalized(self.up).length();
        if moved < 0.0001 {
            self.walk = 0.0;
        } else if moved < 3.0 {
            self.walk += moved * 2.2;
        }
        self.feet = p.pos;
        self.up = p.pos.normalize_or(Vec3::Y);
        self.y = world.spec().layer_of_radius(p.pos.length());
        self.heading = p.heading;
        self.pitch = p.pitch;
        self.hurt = p.hurt > 0.05;
        self.health = p.health;
        self.armour = p.armour;
        self.held = p.held;
        self.off_hand = p.off_hand;
        self.draw = p.draw;
        self.guarding = flag_set(p.flags, GUARD_BIT);
        self.sleeping = flag_set(p.flags, SLEEP_BIT);
        let swimming = flag_set(p.flags, WATER_BIT) && !flag_set(p.flags, FLY_BIT) && moved > 0.0001;
        self.swim += (f32::from(u8::from(swimming)) - self.swim) * 0.12;
        self.tile = world.grid.locate_from(self.up, if self.tile == planet::NONE { world.grid.locate(self.up) } else { self.tile });
    }
    fn new(id: u16, name: &str) -> RemoteView {
        RemoteView { id, name: name.to_string(), feet: Vec3::ZERO, up: Vec3::Y, y: 0.0, heading: Vec3::X, pitch: 0.0, walk: 0.0, hurt: false, tile: planet::NONE, health: MAX_HEALTH, armour: [craft::NOTHING; craft::ARMOUR_SLOTS], held: craft::NOTHING, off_hand: craft::NOTHING, draw: 0., guarding: false, sleeping: false, swim: 0.0 }
    }
    pub fn body(&self, world: &World) -> Body {
        Body::new_at(world, self.up, self.y, PLAYER_HALF_W, PLAYER_HEIGHT, self.tile)
    }
}

// ------------------------------------------------------------ roles

pub enum Role {
    Single,
    Host(Box<HostNet>),
    Guest(Box<GuestNet>),
}

/// `NetPlayer::flags` bit positions (wire layout for protocol 4).
const FLY_BIT: u8 = 0;
const WATER_BIT: u8 = 1;
const HURT_BIT: u8 = 2;
const SAFE_HIDDEN_BIT: u8 = 3;
const SAFE_BIT: u8 = 4;
pub(super) const SLEEP_BIT: u8 = 5;
const GUARD_BIT: u8 = 6;
const FALLING_BIT: u8 = 7;

#[inline]
fn flag_set(flags: u8, bit: u8) -> bool {
    (flags >> bit) & 1 != 0
}

/// Respawn safety a guest reports in its player flags, in the units of
/// `Game::safe`.
pub(super) fn guest_safe(flags: u8) -> f32 {
    if flag_set(flags, SAFE_HIDDEN_BIT) {
        mobs::SAFE_TIME
    } else if flag_set(flags, SAFE_BIT) {
        mobs::SAFE_TIME - mobs::SAFE_HIDDEN
    } else {
        0.0
    }
}

pub struct Client {
    movement: movement::Movement,
    pub(super) needs:super::survival::Needs,
    pub id: u16,
    pub name: String,
    pub conn: Conn,
    clock: Clock,
    track: Track,
    pub view: Option<RemoteView>,
    pub body: Option<Body>,
    pub last: Option<NetPlayer>,
    /// Authoritative slot inventory held by the host for this guest.
    pub inv: craft::Inventory,
    /// Remaining weapon swing cooldown on the host for this guest.
    pub attack_cd: f32,
    /// seconds of gliding not yet worn into the guest's sailwing
    pub glide_secs: f32,
    /// raid mark level (0..=3) from defeating a raider captain
    pub raid_omen: u8,
    /// earned progression goals bitmask for this guest
    pub goals: u64,
    /// invulnerable time left after the last hit on this guest
    pub guard: Guard,
    /// the spawn point their bed set (direction xyz and layer)
    pub bed: Option<[f32; 4]>,
    pub sleeping_at: Option<world::Cell>,
    pub last_chat: Option<Instant>,
    pub joined: Instant,
    /// time from the Hello to the client's first player state
    pub join_ms: Option<f64>,
    /// where they start, which keeps the regions there loaded until their
    /// first player state arrives
    pub start_dir: Vec3,
    /// the realm they are in
    pub realm: crate::defs::realms::RealmId,
    /// regions of that realm they hold and were sent; only these regions'
    /// changes go to them
    pub regions: HashSet<u32>,
    /// regions they asked about that are not loaded here yet, with the
    /// hash of their generated cells
    waiting: Vec<(u32, u64)>,
    /// their journey through a well, until it arrives
    journey: Option<wells_net::Journey>,
    /// storage container cell currently open on this client
    pub open_store: Option<crate::net::StoreKey>,
}

pub struct HostNet {
    listener: TcpListener,
    pub port: u16,
    pub address: String,
    announcer: Option<net::Announcer>,
    pending: Vec<(Conn, Instant)>,
    pub clients: Vec<Client>,
    next_id: u16,
    pub pvp: bool,
    start: Instant,
    /// where new guests appear; None means the host's spawn point
    pub spawn_override: Option<[f32; 4]>,
    pub sent_closed: u64,
    pub recv_closed: u64,
}

pub struct RemotePlayer {
    pub name: String,
    track: Track,
    pub view: RemoteView,
}

pub struct MobTrack {
    kind: Kind,
    track: Track,
    tile: u32,
}

pub struct GuestNet {
    pub conn: Conn,
    pub id: u16,
    pub host_name: String,
    pub sleepers: (usize, usize),
    clock: Clock,
    pub players: HashMap<u16, RemotePlayer>,
    mobs: HashMap<u32, MobTrack>,
    /// ids in the newest snapshot; mobs not in it are gone
    mob_ids: Vec<u32>,
    mob_seen: std::collections::HashSet<u32>,
    carts: HashMap<u32, super::cart::CartTrack>,
    cart_ids: Vec<u32>,
    cart_seen: std::collections::HashSet<u32>,
    pub world_check: String,
    /// regions asked about that the host has not finished answering
    pub checks_wanted: usize,
    /// regions asked about when joining
    pub checks_at_join: usize,
    pub join_started: Instant,
    pub join_ms: Option<f64>,
    pub in_world_at: Option<Instant>,
    pub lost: Option<String>,
    start: Instant,
    /// regions the host had generated differently and sent whole
    pub regions_differed: usize,
}

impl Role {
    pub fn is_guest(&self) -> bool {
        matches!(self, Role::Guest(_))
    }
}

/// Where a joining player starts: where they stood last time, or else the spawn point.
pub fn welcome_dir(wl: &Welcome) -> Vec3 {
    let at = |p: [f32; 3]| Some(Vec3::from(p)).filter(|v| v.is_finite() && v.length() > 1e-3).map(Vec3::normalize);
    let saved = wl.saved.as_ref().and_then(|s| at([s.player[0], s.player[1], s.player[2]]));
    saved.or_else(|| at([wl.spawn[0], wl.spawn[1], wl.spawn[2]])).unwrap_or(Vec3::Y)
}

pub fn clean_name(s: &str) -> String {
    let n: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.').take(16).collect();
    if n.is_empty() { "Player".into() } else { n }
}

pub fn default_name() -> String {
    clean_name(&std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "Player".into()))
}

impl Client {
    /// The blow of a swing this guest made with hotbar `slot`, or None
    /// while their weapon is still recovering. The host's cooldown is a
    /// little shorter than the guest's so network jitter does not eat swings.
    fn guest_swing(&mut self, slot: usize, from: Vec3) -> Option<Blow> {
        if self.attack_cd > 0.0 {
            return None;
        }
        if slot >= craft::HOTBAR_SLOTS { return None; }
        self.attack_cd = self.inv.cooldown(slot) * 0.85;
        let falling = self.last.as_ref().is_some_and(|p| flag_set(p.flags, FALLING_BIT));
        let mut blow = combat::armed(&self.inv, slot, falling, from);
        blow.damage *= self.needs.vitals.effects.attack();
        Some(blow)
    }

    pub(crate) fn notify_broken(&mut self, item: craft::Item) {
        self.conn.send(&Msg::Notice { text: format!("{} broke", item.name()) });
    }

    pub(crate) fn wear_tool(&mut self, slot: usize, amount: u16) {
        if slot < craft::HOTBAR_SLOTS
            && let Some(broken) = self.inv.damage_slot(slot, amount)
        {
            self.notify_broken(broken);
        }
    }

    pub(crate) fn sync_inventory(&mut self) {
        self.conn.send(&Msg::Inventory { slots: Box::new(*self.inv.slots()) });
    }
}

fn save_of(p: &NetPlayer, c: &Client) -> SaveState {
    let player = [p.pos[0], p.pos[1], p.pos[2], p.heading[0], p.heading[1], p.heading[2], 0.0, p.health];
    SaveState { vitals:c.needs.vitals,player, slots: *c.inv.slots(), spawn: c.bed, pitch: p.pitch, hotbar: 0 }
}

impl Game {
    pub fn net_player(&self, id: u16) -> NetPlayer {
        let p = if self.sleeping && !self.role.is_guest() {
            self.spawn.0 * self.realm.world.spec().radius(self.spawn.1)
        } else {
            self.player.feet_world(self.realm.world.spec())
        };
        let flags = (self.player.flying as u8) << FLY_BIT
            | (self.player.body.in_water as u8) << WATER_BIT
            | ((self.player.hurt_timer > 0.15) as u8) << HURT_BIT
            | (self.safe_hidden() as u8) << SAFE_HIDDEN_BIT
            | ((self.safe > 0.0) as u8) << SAFE_BIT
            | (self.sleeping as u8) << SLEEP_BIT
            | (self.guarding() as u8) << GUARD_BIT
            | (combat::falling(self.player.body.on_ground, self.player.body.vy) as u8) << FALLING_BIT;
        let armour = self.inv.worn().map(|i| i.0);
        let held = self.held().0;
        NetPlayer { vitals:self.needs.vitals,activity:self.activity(),slot:self.hotbar as u8,id, pos: p.into(), heading: self.player.heading.into(), pitch: self.player.pitch, health: self.player.health, flags, armour, held, off_hand: self.inv.off_hand().0, draw: (self.draw_fraction() * 255.) as u8 }
    }

    pub fn players_online(&self) -> Vec<String> {
        let mut v = vec![self.name.clone()];
        match &self.role {
            Role::Host(h) => v.extend(h.clients.iter().map(|c| c.name.clone())),
            Role::Guest(g) => {
                let mut o: Vec<(u16, String)> = g.players.iter().map(|(id, p)| (*id, p.name.clone())).collect();
                o.sort();
                v.extend(o.into_iter().map(|x| x.1));
            }
            Role::Single => {}
        }
        v
    }

    /// Change a block because this player dug or placed it.
    pub fn change_block(&mut self, t: u32, k: i32, b: impl Into<world::Voxel>) {
        let b = b.into();
        if let Role::Guest(g) = &mut self.role {
            if !(0..self.realm.world.spec().layers).contains(&k) {
                return;
            }
            let i = self.realm.world.cell_index(t, k);
            let old = self.realm.world.voxel(t, k);
            self.realm.world.set_synced(i, b);
            g.conn.send(&Msg::SetCell { cell: i, expect: old, to: b, slot: self.hotbar as u8 });
        } else {
            let old = self.realm.world.get(t, k);
            self.realm.world.set_edit(t, k, b);
            self.flush_detached();
            self.on_beacon_block_changed((t, k), old, b.block());
        }
    }

    /// Ask the host to perform an inventory or crafting action (guest only).
    pub fn send_inv_action(&mut self, action: net::InvAction) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::InvAction { action });
        }
    }

    /// Add `count` of `item` to guest `id`'s authoritative inventory on the host
    /// and sync the updated slots to that guest.
    pub fn give_guest_item(&mut self, id: u16, item: craft::Item, count: u32) -> u32 {
        let Role::Host(h) = &mut self.role else { return count };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return count };
        let left = c.inv.add(item, count);
        c.sync_inventory();
        left
    }

    /// Hit a creature this player aimed at. A guest only shows the hit and
    /// tells the host, which works out the blow from the guest's own slot.
    pub fn strike_mob(&mut self, i: usize, blow: Blow) {
        if let Role::Guest(g) = &mut self.role {
            let m = &mut self.realm.mobs.list[i];
            m.state.hurt_flash = 0.3;
            g.conn.send(&Msg::HitEntity { id: m.id, slot: self.hotbar as u8, from: blow.from.into() });
        } else if self.realm.mobs.strike(self.realm.world.spec(), i, &blow) {
            self.note_hit(i,0);
        }
    }

    /// Hit another player (only when the host allows it).
    pub fn hit_player(&mut self, id: u16, blow: Blow) {
        if !self.pvp {
            return;
        }
        match &mut self.role {
            Role::Guest(g) => g.conn.send(&Msg::HitPlayer { id, slot: self.hotbar as u8, from: blow.from.into() }),
            Role::Host(_) => self.hurt_guest(id, blow),
            Role::Single => {}
        }
    }

    /// Bodies of the guests, for mobs to chase, their client ids, and the
    /// respawn safety each one reports (seconds, as `Game::safe`).
    pub fn guest_bodies(&self) -> (Vec<Body>, Vec<u16>, Vec<f32>) {
        let mut b = Vec::new();
        let mut ids = Vec::new();
        let mut safe = Vec::new();
        if let Role::Host(h) = &self.role {
            for c in h.clients.iter().filter(|c| c.realm == self.realm.id) {
                if let Some(body) = &c.body {
                    let mut nb = Body::new_at(&self.realm.world, body.dir, body.y, body.half_w, body.height, body.tile);
                    nb.on_ground = true;
                    b.push(nb);
                    ids.push(c.id);
                    safe.push(guest_safe(c.last.as_ref().map_or(0, |p| p.flags)));
                }
            }
        }
        (b, ids, safe)
    }

    /// The host decides a hit on a guest: none while they are newly
    /// respawned or still invulnerable from the last hit.
    pub fn hurt_guest(&mut self, id: u16, blow: Blow) {
        self.guest_hit(id, blow, false);
    }

    pub(in crate::game) fn guest_hit(&mut self, id: u16, blow: Blow, arrow: bool) -> bool {
        if self.creative { return false; }
        if let Role::Host(h) = &mut self.role
            && let Some(c) = h.clients.iter_mut().find(|c| c.id == id)
        {
            if c.last.as_ref().is_some_and(|p| flag_set(p.flags, SAFE_HIDDEN_BIT)) || !c.guard.admit(combat::RULES.player_invulnerable) {
                return false;
            }
            let (blow, blocked) = match (&c.last, &c.body) {
                (Some(p), Some(b)) => combat::defend(&mut c.inv, blow, flag_set(p.flags, GUARD_BIT), b.dir, Vec3::from(p.heading), arrow),
                _ => (blow, false),
            };
            if blocked {
                c.sync_inventory();
                if c.inv.off_hand() == craft::NOTHING { c.notify_broken(craft::SHIELD); }
            }
            if blow.damage == 0. { return false; }
            let (damage, broken) = combat::absorb(&mut c.inv, blow.damage * c.needs.vitals.effects.damage());
            c.movement.knock(blow.knockback);
            c.conn.send(&Msg::Hurt { damage, from: Some(blow.from.into()), knockback: blow.knockback });
            // worn armour lost durability
            if damage < blow.damage || !broken.is_empty() {
                c.sync_inventory();
            }
            for b in broken {
                c.notify_broken(b);
            }
            return true;
        }
        false
    }

    /// Whether player `id` (0 for this one) holds a shield up towards a
    /// blow coming from direction `from`.
    pub(in crate::game) fn shield_facing(&self, id: u16, from: Vec3) -> bool {
        let blocks = |raised: bool, dir: Vec3, heading: Vec3| {
            let blow = Blow { damage: 1.0, knockback: 0.0, from };
            raised && combat::guard(blow, true, dir, heading).damage < 1.0
        };
        if id == 0 {
            return self.inv.off_hand().def().shield && blocks(self.guarding(), self.player.up(), self.player.heading);
        }
        let Role::Host(h) = &self.role else { return false };
        h.clients.iter().find(|c| c.id == id).is_some_and(|c| match (&c.last, &c.body) {
            (Some(p), Some(b)) => c.inv.off_hand().def().shield && blocks(flag_set(p.flags, GUARD_BIT), b.dir, Vec3::from(p.heading)),
            _ => false,
        })
    }

    pub fn broadcast_mob_sound(&mut self, kind: Kind, pos: Vec3, cry: mobs::Cry) {
        if let Role::Host(h) = &mut self.role {
            let m = Msg::EntitySound { kind: kind.net_kind(), pos: pos.into(), cry: cry as u8 };
            for c in h.clients.iter_mut().filter(|c| c.realm == self.realm.id) {
                c.conn.send(&m);
            }
        }
    }

    pub fn broadcast_weather(&mut self) {
        if let Role::Host(h) = &mut self.role {
            let m = self.realm.weather.message();
            for c in h.clients.iter_mut().filter(|c| c.realm == self.realm.id) {
                c.conn.send(&m);
            }
        }
    }

    /// State of every guest (online now or seen before), for saving.
    pub fn all_player_saves(&self) -> Vec<(String, SaveState)> {
        let mut m = self.saved_players.clone();
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                if let Some(p) = &c.last {
                    m.insert(c.name.to_lowercase(), (c.name.clone(), save_of(p, c)));
                }
            }
        }
        let mut v: Vec<(String, SaveState)> = m.into_values().collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Network work done once per frame, before the simulation steps.
    pub fn net_frame_begin(&mut self) {
        match &mut self.role {
            Role::Single => {}
            Role::Host(_) => self.host_poll(),
            Role::Guest(_) => self.guest_poll(),
        }
    }

    /// Network work done once per simulation step.
    pub fn net_step(&mut self) {
        self.sim_steps += 1;
        if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                c.attack_cd = (c.attack_cd - crate::game::STEP).max(0.0);
                c.movement.advance(c.last.as_ref(), c.body.as_ref(), c.needs.vitals.food, self.creative);
                c.guard.tick(crate::game::STEP);
            }
        }
        if !self.sim_steps.is_multiple_of(SEND_EVERY) {
            return;
        }
        let me = self.net_player(0);
        let t = self.net_clock();
        match &mut self.role {
            Role::Single => {}
            Role::Host(_) => self.host_send(),
            Role::Guest(g) => {
                // no poses while sinking: the host moves the guest to the far
                // realm. The guest asks again each second instead, so the host
                // keeps hearing from it and can accept a request it turned down
                let sinking = self.travel.as_ref().filter(|t| t.out.is_none()).map(|t| t.from);
                if g.lost.is_none() && g.in_world_at.is_some() {
                    match sinking {
                        Some((_, tile, k)) if self.sim_steps.is_multiple_of(60) => {
                            g.conn.send(&Msg::EnterWell { cell: self.realm.world.cell_index(tile, k) });
                        }
                        Some(_) => {}
                        None => g.conn.send(&Msg::PlayerState { t: t as f32, p: NetPlayer { id: g.id, ..me } }),
                    }
                }
            }
        }
    }

    pub fn net_clock(&self) -> f64 {
        match &self.role {
            Role::Host(h) => h.start.elapsed().as_secs_f64(),
            Role::Guest(g) => g.start.elapsed().as_secs_f64(),
            Role::Single => 0.0,
        }
    }

    /// Network work done once per frame, after the steps: update what is
    /// drawn for other players and (on guests) the mobs, then send.
    pub fn net_frame_end(&mut self) {
        let now = self.net_clock();
        match &mut self.role {
            Role::Single => {}
            Role::Host(h) => {
                let mut views = Vec::new();
                for c in h.clients.iter_mut().filter(|c| c.realm == self.realm.id) {
                    let Some(rt) = c.clock.remote_now(now) else { continue };
                    if let Some(p) = c.track.at(rt - RENDER_DELAY) {
                        let v = c.view.get_or_insert_with(|| RemoteView::new(c.id, &c.name));
                        v.update(&self.realm.world, &p);
                        views.push(v.clone());
                    }
                }
                self.remotes = views;
                for c in &mut h.clients {
                    c.conn.flush();
                }
                for (c, _) in &mut h.pending {
                    c.flush();
                }
            }
            Role::Guest(g) => {
                let rt = g.clock.remote_now(now);
                let mut views = Vec::new();
                for p in g.players.values_mut() {
                    if let Some(rt) = rt
                        && let Some(pose) = p.track.at(rt - RENDER_DELAY)
                    {
                        p.view.update(&self.realm.world, &pose);
                        views.push(p.view.clone());
                    }
                }
                views.sort_by_key(|v| v.id);
                self.remotes = views;
                if let Some(rt) = rt {
                    let mut list: Vec<Mob> = Vec::with_capacity(g.mob_ids.len());
                    for id in &g.mob_ids {
                        let Some(mt) = g.mobs.get_mut(id) else { continue };
                        let Some(p) = mt.track.at(rt - RENDER_DELAY) else { continue };
                        let dir = p.pos.normalize_or(Vec3::Y);
                        let y = self.realm.world.spec().layer_of_radius(p.pos.length());
                        let mut m = mobs::Mobs::from_net(
                            &self.realm.world,
                            mobs::NetMob { id: *id, kind: mt.kind, dir, y, heading: p.heading, health: p.health, hurt: p.hurt, speed: p.speed, hint: mt.tile },
                        );
                        m.state.charge = p.charge;
                        m.set_herd(p.herd);
                        m.state.bond = p.bond;
                        m.state.ride.rider = p.rider;
                        mt.tile = m.body.tile;
                        list.push(m);
                    }
                    // keep a hit flash shown locally until the host confirms it
                    for m in &mut list {
                        if let Some(old) = self.realm.mobs.list.iter().find(|o| o.id == m.id) {
                            m.state.hurt_flash = m.state.hurt_flash.max(old.state.hurt_flash - 1.0 / 60.0);
                        }
                    }
                    self.realm.mobs.list = list;
                    let mut carts = Vec::with_capacity(g.cart_ids.len());
                    for id in &g.cart_ids {
                        let Some(ct) = g.carts.get(id) else { continue };
                        let Some(p) = ct.at(rt - RENDER_DELAY) else { continue };
                        if let Some(c) = super::cart::cart_from_pose(&self.realm.world, *id, p) {
                            carts.push(c);
                        }
                    }
                    self.realm.carts.list = carts;
                }
                g.conn.flush();
            }
        }
    }

    /// Bytes sent and received so far over all connections.
    pub fn net_bytes(&self) -> (u64, u64) {
        match &self.role {
            Role::Host(h) => {
                let s = h.clients.iter().map(|c| c.conn.bytes_sent).sum::<u64>() + h.sent_closed;
                let r = h.clients.iter().map(|c| c.conn.bytes_recv).sum::<u64>() + h.recv_closed;
                (s, r)
            }
            Role::Guest(g) => (g.conn.bytes_sent, g.conn.bytes_recv),
            Role::Single => (0, 0),
        }
    }

    pub fn net_log(&mut self, s: String) {
        if self.smoke {
            let who = if self.role.is_guest() { "guest" } else { "host" };
            println!("[{who}] {s}");
        }
    }
}


/// Hash of the blocks near a point (rings of 12 tiles, layers 70..128), to
/// check that two machines see the same world there.
pub fn region_hash(world: &World, t: u32) -> u64 {
    let mut tiles = world.grid.ring(t, 12);
    tiles.sort_unstable();
    let mut h = net::Hasher64::new();
    for t in tiles {
        if let Some(col) = world.column(t) {
            h.voxels(&col[70..]);
        }
    }
    h.finish()
}
