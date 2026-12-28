//! The wayfarer: a Hexfolk trader who visits every three to five days with
//! one or two haulhorns. It walks in from about 40 blocks away to the
//! nearest court where a player has good standing, or to the host's bed
//! when there is none, and sells goods from far biomes for glimmer. After
//! one day it walks away and is gone. Killing it puts the next visit off by
//! three more days. Only the host runs visits; guests get the stall in
//! `Msg::Pedlar` and trade through the barter actions.
//!
//! The `pedlar` section of the save is u8 version (1), f32 next visit time
//! (below 0 when not planned yet), u32 visitor id (0 for none), u32 count
//! and u32 ids of its haulhorns, f32 time it leaves, u32 tile it walks to,
//! u32 tile it leaves by, then the stall. The stall, which guests also
//! get, is u32 visitor id, u32 count and per ware u16 item, u8 price in
//! glimmer, u8 count per trade and u8 left.
use super::*;
use crate::defs::biomes::*;
use crate::defs::realms::RealmId;
use crate::net::{R, W};
use crate::noise::splitmix;
use barter::{Deal, Quote};
use std::f32::consts::{PI, TAU};

pub(super) const SECTION: &str = "pedlar";
/// Blocks from its goal at which a wayfarer appears.
pub(super) const WALK_IN: f32 = 40.0;
/// Days between visits, fewest and most.
pub(super) const GAP_DAYS: (f32, f32) = (3.0, 5.0);
/// Days added to the wait after a wayfarer is killed.
pub(super) const KILL_DELAY_DAYS: f32 = 3.0;
/// A walker this many blocks from where it is going has arrived.
const NEAR: f32 = 3.0;
/// Steps between checks of a visit.
const CHECK_EVERY: u64 = 30;
/// Seconds a leaving wayfarer may walk before it is gone anyway.
const LEAVE_LIMIT: f32 = 90.0;
/// Most haulhorns with one wayfarer, and most wares on its stall.
const MAX_PACKS: usize = 2;
const STALL: usize = 4;

/// Goods a wayfarer may bring: the biome they come from, the item, its
/// price in glimmer and how many one trade gives.
const FAR_GOODS: [(Biome, Item, u8, u8); 10] = [
    (MEADOW, craft::BROAD_SAPLING, 3, 2),
    (BOREAL, craft::PINE_SAPLING, 3, 2),
    (OCHRE_SCRUB, craft::SCRUB_SAPLING, 3, 2),
    (MIRE_FEN, craft::FEN_SAPLING, 3, 2),
    (PRISM_REACH, craft::PRISM_SAPLING, 5, 1),
    (SUN_DUNES, craft::RED_SAND, 3, 8),
    (POLAR_CAP, craft::CHAR, 3, 3),
    (SUN_DUNES, craft::FIN, 3, 3),
    (MEADOW, craft::SUNPETAL, 3, 2),
    (WARM_REEF, craft::CORAL_ROSE, 4, 2),
];
/// One of these fills the last place on every stall.
const RARE_GOODS: [(Biome, Item, u8); 3] = [
    (EMBER_FLATS, craft::CINDER_PEARL, 7),
    (SHARD_GROVE, craft::SEAM_CRYSTAL, 6),
    (GLASS_FLATS, craft::SKYQUILL, 9),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ware {
    pub item: Item,
    /// glimmer asked for one trade
    pub price: u8,
    /// how many of `item` one trade gives
    pub count: u8,
    pub left: u8,
}

/// The visit schedule and the visit going on now, if there is one.
#[derive(Default, PartialEq, Debug)]
pub struct Visit {
    /// game time of the next visit, once planned
    pub next: Option<f32>,
    /// the wayfarer visiting now, or 0
    pub visitor: u32,
    pub packs: Vec<u32>,
    /// game time the wayfarer sets off again
    pub leave_at: f32,
    /// the tile it walks to, and the tile it leaves by
    pub goal: u32,
    pub exit: u32,
    pub wares: Vec<Ware>,
}

fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn day_of(time: f32) -> u64 {
    (time / DAY_LENGTH).max(0.) as u64
}

/// The game time of the first visit after `after`: three to five days
/// later, picked from the world seed and the day `after` falls on.
pub(super) fn visit_after(seed: u64, after: f32) -> f32 {
    let h = splitmix(seed ^ day_of(after).wrapping_mul(0xA24B_AED4_963E_E407));
    after + DAY_LENGTH * (GAP_DAYS.0 + (GAP_DAYS.1 - GAP_DAYS.0) * unit(h))
}

/// The stall of a wayfarer arriving on `day` at a place in biome `here`:
/// three goods from other biomes, then one rare good.
pub(super) fn wares(seed: u64, day: u64, here: Biome) -> Vec<Ware> {
    let local = |b: Biome, item: Item| b == here || item == here.def().fish;
    let mut pool: Vec<_> = FAR_GOODS.iter().filter(|g| !local(g.0, g.1)).collect();
    let mut h = splitmix(seed ^ day.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5EED);
    let mut out = Vec::new();
    while out.len() < STALL - 1 && !pool.is_empty() {
        h = splitmix(h);
        let g = pool.swap_remove((h % pool.len() as u64) as usize);
        out.push(Ware { item: g.1, price: g.2, count: g.3, left: 2 });
    }
    let r = RARE_GOODS[(splitmix(h) % RARE_GOODS.len() as u64) as usize];
    out.push(Ware { item: r.1, price: r.2, count: 1, left: 1 });
    out
}

impl Visit {
    /// The price of deal `d` with the wayfarer visiting now.
    pub(super) fn quote(&self, d: Deal) -> Option<Quote> {
        if d.id == 0 || d.id != self.visitor {
            return None;
        }
        let w = self.wares.get(d.row as usize)?;
        Some(Quote { want: craft::GLIMMER, need: w.price, offer: w.item, left: w.left, count: w.count })
    }

    pub(super) fn exchange(&mut self, inv: &mut Inventory, d: Deal) -> bool {
        let Some(q) = self.quote(d) else { return false };
        let mut next = inv.clone();
        if !q.fair(d.give) || !next.remove(q.want, d.give.into()) || next.add(q.offer, q.count.into()) != 0 {
            return false;
        }
        self.wares[d.row as usize].left -= 1;
        *inv = next;
        true
    }

    /// A stall for wayfarer `id` called up in creative, which sells the
    /// goods of a visit to biome `here` on day `id`.
    pub(super) fn practice(seed: u64, id: u32, here: Biome) -> Visit {
        Visit { visitor: id, wares: wares(seed, id.into(), here), ..Default::default() }
    }

    /// The wayfarer `id` was killed at `now`: its haulhorns walk off, and
    /// the next visit waits three more days.
    pub(super) fn killed(&mut self, id: u32, seed: u64, now: f32) {
        if id == 0 || id != self.visitor {
            return;
        }
        self.visitor = 0;
        self.wares.clear();
        self.leave_at = now;
        self.next = Some(visit_after(seed, now) + KILL_DELAY_DAYS * DAY_LENGTH);
    }

    pub(super) fn write_stall(&self, w: &mut W) {
        w.u32(self.visitor);
        w.u32(self.wares.len() as u32);
        for x in &self.wares {
            w.u16(x.item.0);
            w.u8(x.price);
            w.u8(x.count);
            w.u8(x.left);
        }
    }

    pub(super) fn read_stall(&mut self, r: &mut R) -> Result<(), String> {
        let visitor = r.u32()?;
        let n = r.count(5)?;
        if n > STALL {
            return Err("Too many wares".into());
        }
        let mut wares = Vec::with_capacity(n);
        for _ in 0..n {
            let item = Item::known(r.u16()?).ok_or("Unknown ware")?;
            let (price, count, left) = (r.u8()?, r.u8()?, r.u8()?);
            if !(1..=32).contains(&price) || count == 0 || u32::from(count) > item.def().max_stack.into() || left > 4 {
                return Err("Bad ware".into());
            }
            wares.push(Ware { item, price, count, left });
        }
        self.visitor = visitor;
        self.wares = wares;
        Ok(())
    }

    /// The stall as the host sends it to guests.
    pub(super) fn message(&self) -> crate::net::Msg {
        let mut w = W::default();
        self.write_stall(&mut w);
        crate::net::Msg::Pedlar(w.0)
    }

    pub(super) fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u8(1);
        w.f32(self.next.unwrap_or(-1.));
        w.u32(self.visitor);
        w.u32(self.packs.len() as u32);
        for &p in &self.packs {
            w.u32(p);
        }
        w.f32(self.leave_at);
        w.u32(self.goal);
        w.u32(self.exit);
        self.write_stall(&mut w);
        w.0
    }

    pub(super) fn decode(grid: &Grid, data: &[u8]) -> Result<Visit, String> {
        let mut r = R::new(data);
        if r.u8()? != 1 {
            return Err("Unknown pedlar format".into());
        }
        let next = r.f32()?;
        if !next.is_finite() {
            return Err("Bad visit time".into());
        }
        let visitor = r.u32()?;
        let n = r.count(4)?;
        if n > MAX_PACKS {
            return Err("Too many haulhorns".into());
        }
        let packs = (0..n).map(|_| r.u32()).collect::<Result<Vec<_>, _>>()?;
        let leave_at = r.f32()?;
        let (goal, exit) = (r.u32()?, r.u32()?);
        if !leave_at.is_finite() || !grid.is_tile(goal) || !grid.is_tile(exit) {
            return Err("Bad visit".into());
        }
        let mut v = Visit { next: (next >= 0.).then_some(next), packs, leave_at, goal, exit, ..Default::default() };
        v.read_stall(&mut r)?;
        if v.visitor != visitor || !r.done() {
            return Err("Bad pedlar section".into());
        }
        Ok(v)
    }
}

/// Point `m` along a walk to `goal`. True once it is within `NEAR` blocks.
fn walk(courts: &mut court::Courts, w: &World, m: &mut mobs::Mob, goal: u32) -> bool {
    if w.spec().blocks_between(m.body.dir, w.grid.center(goal)) < NEAR {
        m.state.waypoint = None;
        return true;
    }
    let step = courts.route_step(w, m.body.tile, m.body.y.round() as i32, goal);
    // No route found: head straight for it and jump at walls.
    m.state.waypoint = Some(step.unwrap_or(goal)).filter(|&s| s != m.body.tile);
    false
}

/// The layer above the ground of tile `t`, if it and its neighbours are
/// loaded and the ground is dry.
fn ground(w: &World, t: u32) -> Option<i32> {
    if !w.is_loaded(t) || !w.grid.neighbors(t).iter().all(|&n| w.is_loaded(n)) {
        return None;
    }
    let k = w.surface_height(t);
    (k > 0 && !is_fluid(w.get(t, k))).then_some(k + 1)
}

impl Game {
    /// Where a wayfarer goes: the centre of the court nearest the host
    /// where a player has good standing, or else the host's bed.
    pub(super) fn pedlar_goal(&self) -> u32 {
        let w = &self.realm.world;
        let far = |t: u32| w.spec().blocks_between(w.grid.center(t), self.player.body.dir);
        let courts = self.realm.courts.records.iter().filter(|(_, c)| c.standing.values().any(|&s| s > 0)).map(|(&t, _)| t);
        courts.min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or_else(|| w.grid.locate(self.spawn.0))
    }

    /// Each step on the host: start a visit when it is due, walk the
    /// wayfarer and its haulhorns in and out, and end the visit.
    pub(super) fn step_pedlar(&mut self) {
        if self.realm.id != RealmId::SURFACE || self.role.is_guest() || !self.sim_steps.is_multiple_of(CHECK_EVERY) {
            return;
        }
        let (seed, now) = (self.realm.world.seed, self.time);
        let v = &mut self.realm.pedlar;
        let next = *v.next.get_or_insert_with(|| visit_after(seed, now));
        if v.visitor != 0 || !v.packs.is_empty() {
            self.walk_visit();
        } else if now >= next && !self.start_visit() && now > next + DAY_LENGTH {
            // the place stayed out of reach all day: try again another day
            self.realm.pedlar.next = Some(visit_after(seed, now));
        }
    }

    /// Bring a wayfarer and its haulhorns in, 40 blocks from where they
    /// are going. False if no dry, loaded ground lies that far out.
    pub(super) fn start_visit(&mut self) -> bool {
        let goal = self.pedlar_goal();
        let w = &self.realm.world;
        let day = day_of(self.time);
        let h = splitmix(w.seed ^ day.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let centre = w.grid.center(goal);
        let turn = unit(h) * TAU;
        let found = (0..6).map(|i| turn + i as f32 * TAU / 6.).find_map(|a| {
            let t = w.grid.locate(w.spec().along(centre, a, WALK_IN));
            ground(w, t).map(|k| (t, k, a))
        });
        let Some((start, k, a)) = found else { return false };
        let back = w.grid.locate(w.spec().along(centre, a + PI, WALK_IN));
        let exit = if ground(w, back).is_some() { back } else { start };
        let wares = wares(w.seed, day, w.biome(goal));
        let spots: Vec<(u32, i32)> = w.grid.neighbors(start).into_iter().filter_map(|n| ground(w, n).map(|k| (n, k))).take(1 + (h & 1) as usize).collect();
        let mobs = &mut self.realm.mobs;
        let mut come = |kind: Kind, t: u32, k: i32| {
            let i = mobs.spawn(w, kind, w.grid.center(t), k as f32 + 0.01);
            mobs.list[i].state.herd.kept = true;
            mobs.list[i].id
        };
        let visitor = come(Kind::Wayfarer, start, k);
        let packs = spots.into_iter().map(|(t, k)| come(Kind::Haulhorn, t, k)).collect();
        let next = self.realm.pedlar.next;
        self.realm.pedlar = Visit { next, visitor, packs, leave_at: self.time + DAY_LENGTH, goal, exit, wares };
        true
    }

    fn walk_visit(&mut self) {
        let now = self.time;
        let r = &mut self.realm;
        let v = &mut r.pedlar;
        let leaving = now >= v.leave_at;
        let parked = |id: u32| r.parked_entities.values().flatten().any(|e| e.id == id);
        let mut over = leaving && now > v.leave_at + LEAVE_LIMIT;
        let mut lead = None;
        if v.visitor != 0 {
            match r.mobs.index_of(v.visitor) {
                Some(i) => {
                    let m = &mut r.mobs.list[i];
                    let there = walk(&mut r.courts, &r.world, m, if leaving { v.exit } else { v.goal });
                    over |= leaving && there;
                    lead = Some(m.body.tile);
                }
                // A wayfarer waiting in a region nobody is near leaves from there.
                None if parked(v.visitor) => over |= leaving,
                None => over = true,
            }
        }
        for &p in &v.packs {
            let Some(i) = r.mobs.index_of(p) else { continue };
            let m = &mut r.mobs.list[i];
            match lead {
                Some(t) if r.world.spec().blocks_between(m.body.dir, r.world.grid.center(t)) < NEAR - 0.5 => m.state.waypoint = None,
                Some(t) => m.state.waypoint = Some(t),
                None => {
                    walk(&mut r.courts, &r.world, m, v.exit);
                }
            }
        }
        if over {
            let gone: Vec<u32> = std::iter::once(v.visitor).chain(v.packs.iter().copied()).collect();
            r.mobs.list.retain(|m| !gone.contains(&m.id));
            for es in r.parked_entities.values_mut() {
                es.retain(|e| !gone.contains(&e.id));
            }
            let seed = r.world.seed;
            let next = v.next.filter(|&t| t > now).unwrap_or_else(|| visit_after(seed, now));
            *v = Visit { next: Some(next), ..Default::default() };
        }
    }

    /// The pedlar section for the save, and reading it back.
    pub(super) fn save_pedlar(&mut self) {
        let bytes = self.realm.pedlar.encode();
        let kept = &mut self.realm.world.kept_sections;
        kept.retain(|(n, _)| n != SECTION);
        kept.push((SECTION.to_string(), bytes));
    }

    pub(super) fn load_pedlar(&mut self) {
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| Visit::decode(&self.realm.world.grid, b));
        self.realm.pedlar = match saved {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                eprintln!("Skipped damaged pedlar visit: {e}");
                Visit::default()
            }
            None => Visit::default(),
        };
    }
}

#[cfg(test)]
#[path = "pedlar_tests.rs"]
mod tests;
