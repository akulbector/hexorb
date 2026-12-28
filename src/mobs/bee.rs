//! Bees. The game lets a bee out of its hive by day in fair weather
//! (`game::bees`). It flies to a flower near the hive, takes pollen there
//! and flies back in. A bee that is hit, or whose hive is robbed, gets
//! angry: it chases the nearest player and stings until it calms down.
use super::*;
use crate::defs::creatures::{FLOWERS, HIVES};

/// How far from its hive a bee looks for flowers, in tile steps.
const FLOWER_RANGE: usize = 5;
/// Seconds a bee stays at a flower to take its pollen.
const SIP: f32 = 2.0;
/// A bee heads home after this many seconds out, and goes in wherever it
/// is after twice as long.
const TRIP: f32 = 50.0;
/// Seconds a bee whose hive is gone keeps flying before it goes.
const LOST: f32 = 30.0;
/// An angry bee flies this many times its usual speed.
const RAGE_SPEED: f32 = 1.5;
/// An angry bee chases players up to this many blocks away.
const CHASE: f32 = 16.0;
/// Bees this many blocks from a robbed hive get angry too.
const ANGER_RANGE: f32 = 8.0;
/// How near a bee must come to a place to be there, across and up.
const NEAR: f32 = 0.45;
const NEAR_UP: f32 = 0.5;
/// Height of a bee's feet above the bottom of the cell it flies to.
const LIFT: f32 = 0.3;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Trip {
    /// the hive it lives in
    pub home: Option<(u32, i32)>,
    /// the air cell beside the hive that it left by and goes back in by
    pub door: (u32, i32),
    pub flower: Option<(u32, i32)>,
    pub pollen: bool,
    /// it looked for a flower and found none
    pub searched: bool,
    /// seconds since it left the hive
    pub out: f32,
    /// seconds at the flower so far
    pub sip: f32,
}

impl Trip {
    pub fn write(&self, w: &mut crate::net::W) {
        let flags = (self.home.is_some() as u8)
            | ((self.flower.is_some() as u8) << 1)
            | ((self.pollen as u8) << 2)
            | ((self.searched as u8) << 3);
        w.u8(flags);
        if let Some((t, k)) = self.home {
            w.u32(t);
            w.u16(k.clamp(0, u16::MAX as i32) as u16);
        }
        w.u32(self.door.0);
        w.u16(self.door.1.clamp(0, u16::MAX as i32) as u16);
        if let Some((t, k)) = self.flower {
            w.u32(t);
            w.u16(k.clamp(0, u16::MAX as i32) as u16);
        }
        w.f32(self.out);
        w.f32(self.sip);
    }

    pub fn read(r: &mut crate::net::R) -> Result<Self, String> {
        let flags = r.u8()?;
        if flags & !0x0f != 0 {
            return Err("invalid bee trip flags".into());
        }
        let home = if flags & 1 != 0 { Some((r.u32()?, i32::from(r.u16()?))) } else { None };
        let door = (r.u32()?, i32::from(r.u16()?));
        let flower = if flags & 2 != 0 { Some((r.u32()?, i32::from(r.u16()?))) } else { None };
        let out = r.f32()?;
        let sip = r.f32()?;
        if !out.is_finite() || !sip.is_finite() || out < 0.0 || sip < 0.0 {
            return Err("invalid bee trip timers".into());
        }
        Ok(Self {
            home,
            door,
            flower,
            pollen: flags & 4 != 0,
            searched: flags & 8 != 0,
            out,
            sip,
        })
    }
}

/// One step of a bee: its speed across and its speed up.
pub(super) fn step(m: &mut Mob, ctx: &StepCtx, prey: Option<(usize, f32)>, r: [f32; 3], events: &mut Vec<MobEvent>) -> (f32, f32) {
    let w = ctx.world;
    m.state.bee.out += ctx.dt;
    m.state.anger = (m.state.anger - ctx.dt).max(0.0);
    if m.state.anger > 0.0
        && let Some((j, d)) = prey.filter(|p| p.1 < CHASE)
    {
        return sting(m, ctx, j, d, events);
    }
    m.state.charge = 0.0;
    let Some(hive) = m.state.bee.home.filter(|&(t, k)| HIVES.contains(&w.get(t, k))) else {
        if m.state.bee.out > LOST {
            m.state.alive = false;
        }
        if m.state.think <= 0.0 {
            ai::turn(m, r);
        }
        return (m.state.kind.def().speed * 0.5, (r[1] - 0.5) * 0.6);
    };
    let trip = m.state.bee;
    let day = m.body.dir.dot(ctx.sun) > 0.05;
    let home = trip.pollen || trip.searched || ctx.foul || !day || trip.out > TRIP;
    if !home && trip.flower.is_none_or(|(t, k)| !FLOWERS.contains(&w.get(t, k))) {
        m.state.bee.flower = find_flower(w, hive, r[0]);
        m.state.bee.searched = m.state.bee.flower.is_none();
        m.state.bee.sip = 0.0;
        return (0.0, 0.0);
    }
    match trip.flower.filter(|_| !home) {
        Some(flower) if at(w, m, flower) => {
            m.state.bee.sip += ctx.dt;
            if m.state.bee.sip >= SIP {
                m.state.bee.pollen = true;
                events.push(MobEvent::Pollinate { tile: flower.0, layer: flower.1 });
            }
            (0.0, 0.0)
        }
        Some(flower) => fly_to(m, w, flower),
        None => {
            if trip.out > 2.0 * TRIP || at(w, m, trip.door) {
                m.state.alive = false;
                events.push(MobEvent::Home { hive, pollen: trip.pollen });
                return (0.0, 0.0);
            }
            fly_to(m, w, trip.door)
        }
    }
}

/// True if the bee is at cell `(t, k)`.
fn at(w: &World, m: &Mob, (t, k): (u32, i32)) -> bool {
    w.spec().blocks_between(m.body.dir, w.grid.center(t)) < NEAR && (m.body.y - (k as f32 + LIFT)).abs() < NEAR_UP
}

/// Head for cell `(t, k)`, climbing to arrive at its height, and over
/// anything in the way.
fn fly_to(m: &mut Mob, w: &World, (t, k): (u32, i32)) -> (f32, f32) {
    let to = w.grid.center(t);
    let across = w.spec().blocks_between(m.body.dir, to);
    let speed = m.state.kind.def().speed;
    m.state.heading = toward(m.body.dir, to);
    let time = (across / speed).max(0.25);
    let up = if m.body.blocked { 2.5 } else { ((k as f32 + LIFT - m.body.y) / time).clamp(-2.5, 2.5) };
    (speed * (across * 2.0).min(1.0), up)
}

/// Chase player `j`, `d` blocks away, at chest height and sting them.
fn sting(m: &mut Mob, ctx: &StepCtx, j: usize, d: f32, events: &mut Vec<MobEvent>) -> (f32, f32) {
    let p = ctx.players[j];
    m.state.heading = toward(m.body.dir, p.dir);
    let up = ((p.y + 1.1 - m.body.y) * 2.0).clamp(-3.0, 3.0);
    if ai::melee(ctx.world.spec(), m, p, j, d, ctx.dt, events) {
        return (0.0, up);
    }
    (if d > 0.6 { m.state.kind.def().speed * RAGE_SPEED } else { 0.0 }, up)
}

/// A flower within `FLOWER_RANGE` steps of `hive`, picked by `roll`.
fn find_flower(w: &World, (t0, k0): (u32, i32), roll: f32) -> Option<(u32, i32)> {
    let layers = (k0 - 8).max(1)..=(k0 + 2).min(w.spec().layers - 1);
    let mut found = Vec::new();
    for t in w.grid.ring(t0, FLOWER_RANGE).into_iter().filter(|&t| w.is_loaded(t)) {
        found.extend(layers.clone().filter(|&k| FLOWERS.contains(&w.get(t, k))).map(|k| (t, k)));
    }
    let n = found.len();
    (n > 0).then(|| found[((roll * n as f32) as usize).min(n - 1)])
}

impl Mobs {
    /// How many bees of the hive at `hive` are out of it.
    pub fn bees_out(&self, hive: (u32, i32)) -> usize {
        self.list.iter().filter(|m| m.state.bee.home == Some(hive)).count()
    }

    /// Let a bee of the hive at `hive` out through the air cell `door`.
    pub fn release_bee(&mut self, w: &World, hive: (u32, i32), door: (u32, i32)) -> usize {
        let i = self.spawn(w, Kind::Bee, w.grid.center(door.0), door.1 as f32 + LIFT);
        self.list[i].state.bee = Trip { home: Some(hive), door, ..Default::default() };
        i
    }

    /// Make the bees of the hive at `hive`, and every bee near it, angry.
    pub fn anger_bees(&mut self, w: &World, hive: (u32, i32)) {
        let at = w.grid.center(hive.0);
        for m in self.list.iter_mut().filter(|m| m.state.kind == Kind::Bee) {
            if m.state.bee.home == Some(hive) || w.spec().blocks_between(m.body.dir, at) <= ANGER_RANGE {
                m.state.anger = deep::ANGER;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    /// A flat world with a hive held up in the air at layer 54 above tile
    /// 900, its door below it, and a sunpetal four steps away.
    type Cell = (u32, i32);

    fn meadow() -> (World, Cell, Cell, Cell) {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let hive = (900, 54);
        w.set_edit(hive.0, hive.1, world::WILD_HIVE);
        let flower = (w.grid.ring(900, 4)[45], 51);
        w.set_edit(flower.0, flower.1, world::SUNPETAL);
        (w, hive, (900, 53), flower)
    }

    fn run(mobs: &mut Mobs, w: &World, p: &Body, sun: Vec3, secs: f32) -> Vec<MobEvent> {
        let mut out = Vec::new();
        for _ in 0..(secs * 60.0) as usize {
            out.extend(mobs.update_safe(w, &[p], &[], sun, &Spawning::OFF, 1.0 / 60.0));
        }
        out
    }

    #[test]
    fn a_bee_takes_pollen_from_a_flower_and_brings_it_home() {
        let (w, hive, door, flower) = meadow();
        let up = w.grid.center(900);
        let far = Body::new(&w, w.grid.center(w.grid.ring(900, 12)[300]), 51.0, 0.3, 1.8);
        let mut mobs = Mobs::new(3);
        mobs.release_bee(&w, hive, door);
        assert_eq!(mobs.bees_out(hive), 1);
        let events = run(&mut mobs, &w, &far, up, 30.0);
        let visit = events.iter().position(|e| *e == MobEvent::Pollinate { tile: flower.0, layer: flower.1 });
        let back = events.iter().position(|e| *e == MobEvent::Home { hive, pollen: true });
        assert!(visit.is_some() && back > visit, "visit {visit:?}, home {back:?}");
        assert_eq!(mobs.bees_out(hive), 0, "the bee went in");
    }

    #[test]
    fn at_night_a_bee_goes_back_in_without_pollen() {
        let (w, hive, door, _) = meadow();
        let up = w.grid.center(900);
        let p = Body::new(&w, up, 51.0, 0.3, 1.8);
        let mut mobs = Mobs::new(3);
        mobs.release_bee(&w, hive, door);
        let events = run(&mut mobs, &w, &p, -up, 5.0);
        assert!(events.contains(&MobEvent::Home { hive, pollen: false }));
        assert!(!events.iter().any(|e| matches!(e, MobEvent::Pollinate { .. })));
    }

    #[test]
    fn angry_bees_chase_and_sting_and_hitting_one_angers_the_others() {
        let (w, hive, door, _) = meadow();
        let up = w.grid.center(900);
        let p = Body::new(&w, w.grid.center(w.grid.ring(900, 3)[20]), 51.0, 0.3, 1.8);
        let mut mobs = Mobs::new(5);
        for _ in 0..2 {
            mobs.release_bee(&w, hive, door);
        }
        assert!(!run(&mut mobs, &w, &p, up, 3.0).iter().any(|e| matches!(e, MobEvent::HitPlayer { .. })), "calm bees leave players alone");
        assert!(mobs.hit(0, 0.5, p.dir));
        assert!(mobs.list.iter().all(|m| m.state.anger > 0.0), "one hit angers both");
        let stings = run(&mut mobs, &w, &p, up, 6.0).iter().filter(|e| matches!(e, MobEvent::HitPlayer { .. })).count();
        assert!(stings > 0, "angry bees sting");
    }
}
