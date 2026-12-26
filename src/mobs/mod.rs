//! Creature simulation. Physical entities share position and stable identity,
//! while their typed payloads keep unrelated simulation loops independent.
pub use crate::defs::creatures::Kind;
use crate::combat::{Blow, Guard, RULES};
use crate::defs::creatures::{Behaviour, Habitat};
use crate::defs::looks::*;
use crate::mesh::{emit_quad, vert, Vertex};
use crate::noise::splitmix;
use crate::planet::{self, tangent_frame, R_SEA};
use crate::player::Body;
use crate::world::{self, World};
use glam::{Quat, Vec3};

pub const MAX_MOBS: usize = 14;
pub const MAX_HOSTILE: usize = 6;
pub const DESPAWN_DIST: f32 = 72.0;
/// Seconds of respawn safety: no stalker spawns near the player.
pub const SAFE_TIME: f32 = 15.0;
/// For the first part of it, stalkers ignore the player and cannot hurt them.
pub const SAFE_HIDDEN: f32 = 5.0;
/// Stalkers this close to a player who just respawned are removed.
pub const SAFE_CLEAR: f32 = 32.0;

pub struct Entity<T> {
    pub id: u32,
    pub body: Body,
    pub state: T,
}

pub type Mob = Entity<Creature>;
pub struct Creature {
    pub kind: Kind,
    pub heading: Vec3,
    pub health: f32,
    think: f32,
    idle: bool,
    flee: f32,
    attack_cd: f32,
    pub hurt_flash: f32,
    call_timer: f32,
    pub alive: bool,
    guard: Guard,
    /// progress of the current wind-up, 0 when not winding up, up to 1
    pub charge: f32,
}

/// Which of a creature's sounds an event plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cry {
    Call = 0,
    Warn = 1,
}

impl Cry {
    pub fn from_u8(v: u8) -> Option<Cry> {
        [Cry::Call, Cry::Warn].into_iter().find(|c| *c as u8 == v)
    }
    /// The sound `kind` makes for this cry, `gain` 0 to 1.
    pub fn sound(self, kind: Kind, gain: f32) -> Option<crate::sound::Sfx> {
        let d = kind.def();
        match self {
            Cry::Call => d.call,
            Cry::Warn => d.warn,
        }
        .map(|f| f(gain))
    }
}

/// Things that happened during a mob update, for the game to act on.
#[derive(Debug, PartialEq)]
pub enum MobEvent {
    /// `target` indexes the player list passed to `update`
    HitPlayer {
        target: usize,
        blow: Blow,
    },
    Call {
        kind: Kind,
        pos: Vec3,
        cry: Cry,
    },
    Died {
        kind: Kind,
        pos: Vec3,
    },
}

pub struct Mobs {
    pub list: Vec<Mob>,
    spawn_timer: f32,
    rng: u64,
    next_id: u32,
    spawn_turn: usize,
}

/// Sideways distance between two directions, in blocks.
pub fn tangent_dist(a: Vec3, b: Vec3) -> f32 {
    a.angle_between(b) * R_SEA
}

/// Unit tangent at `from` pointing toward `to`.
pub fn toward(from: Vec3, to: Vec3) -> Vec3 {
    let d = to - from * to.dot(from);
    d.normalize_or(tangent_frame(from).0)
}

impl Mob {
    fn cry(&self, cry: Cry) -> MobEvent {
        MobEvent::Call { kind: self.state.kind, pos: self.body.world_at(self.body.height * 0.7), cry }
    }

    pub fn write_motion(&self, w: &mut crate::net::W) {
        let a = &self.state;
        w.v3(self.body.vel.into());
        for f in [self.body.vy, a.think, a.flee, a.attack_cd, a.call_timer] {
            w.f32(f);
        }
        w.u8(a.idle as u8);
    }
    pub fn read_motion(&mut self, r: &mut crate::net::R) -> Result<(), String> {
        let a = &mut self.state;
        self.body.vel = r.v3()?.into();
        if !self.body.vel.is_finite() {
            return Err("invalid velocity".into());
        }
        for f in [&mut self.body.vy, &mut a.think, &mut a.flee, &mut a.attack_cd, &mut a.call_timer] {
            *f = r.f32()?;
            if !f.is_finite() {
                return Err("invalid creature state".into());
            }
        }
        a.idle = r.u8()? != 0;
        Ok(())
    }
}

impl Mobs {
    pub fn restore(&mut self, m: Mob) {
        self.next_id = self.next_id.max(m.id + 1);
        self.list.push(m);
    }

    pub fn new(seed: u64) -> Mobs {
        Mobs {
            list: Vec::new(),
            spawn_timer: 0.0,
            rng: seed | 1,
            next_id: 1,
            spawn_turn: 0,
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng = splitmix(self.rng);
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn loot(&mut self, kind: Kind) -> impl Iterator<Item = crate::craft::Stack> + '_ {
        kind.def()
            .drops
            .iter()
            .filter_map(|&(item, n, chance)| if self.rand() < chance { crate::craft::Stack::new(item, n) } else { None })
    }

    pub fn spawn(&mut self, world: &World, kind: Kind, dir: Vec3, y: f32) -> usize {
        let (hw, h) = (kind.def().half_width, kind.def().height);
        let body = Body::new(world, dir, y, hw, h);
        let heading = tangent_frame(body.dir).0;
        let think = self.rand() * 2.0;
        let id = self.next_id;
        self.next_id += 1;
        self.list.push(Mob {
            id,
            body,
            state: Creature {
                kind,
                heading,
                health: kind.def().health,
                think,
                idle: false,
                flee: 0.0,
                attack_cd: 0.0,
                hurt_flash: 0.0,
                call_timer: 2.0 + think * 3.0,
                alive: true,
                guard: Guard::default(),
                charge: 0.0,
            },
        });
        self.list.len() - 1
    }

    /// A mob as a LAN guest sees it: position and look only, no behaviour.
    #[allow(clippy::too_many_arguments)]
    pub fn from_net(world: &World, id: u32, kind: Kind, dir: Vec3, y: f32, heading: Vec3, health: f32, hurt: f32, speed: f32, hint: u32) -> Mob {
        let (hw, h) = (kind.def().half_width, kind.def().height);
        let dir = dir.normalize_or(Vec3::Y);
        let mut body = Body::new_at(world, dir, y, hw, h, hint);
        body.vel = heading * speed;
        Mob {
            id,
            body,
            state: Creature {
                kind,
                heading,
                health,
                think: 0.0,
                idle: false,
                flee: 0.0,
                attack_cd: 0.0,
                hurt_flash: hurt,
                call_timer: 0.0,
                alive: true,
                guard: Guard::default(),
                charge: 0.0,
            },
        }
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.list.iter().position(|m| m.id == id)
    }

    pub fn hostile_count(&self) -> usize {
        self.list.iter().filter(|m| m.state.kind.hostile()).count()
    }

    /// Try to place a mob somewhere 18-40 blocks from the player.
    fn try_spawn(&mut self, world: &World, player_dir: Vec3, player_y: f32, sun: Vec3, safe: bool) {
        if self.list.len() >= MAX_MOBS {
            return;
        }
        let ang = self.rand() * std::f32::consts::TAU;
        let dist = 18.0 + self.rand() * 22.0;
        let (e1, e2) = tangent_frame(player_dir);
        let axis = player_dir.cross(e1 * ang.cos() + e2 * ang.sin()).normalize();
        let dir = Quat::from_axis_angle(axis, dist / R_SEA) * player_dir;
        let t = world.grid.locate(dir);
        let h = world.surface_height(t);
        let underground = player_y < world.surface_height(world.grid.locate(player_dir)) as f32 - 6.0;
        let habitat = if dir.dot(sun) < -0.05 || underground {
            if safe || self.hostile_count() >= MAX_HOSTILE {
                return;
            }
            Habitat::NightOrCave
        } else {
            if self.list.len() - self.hostile_count() >= MAX_MOBS - MAX_HOSTILE {
                return;
            }
            Habitat::DayGrass
        };
        let mut candidates = Kind::ALL.iter().copied().filter(|k| k.def().habitat == habitat);
        let index = (self.rand() * candidates.clone().count() as f32) as usize;
        let Some(kind) = candidates.nth(index) else { return };
        if underground {
            // look for a cave floor near the player's depth
            let k0 = player_y as i32;
            for k in (k0 - 6..=k0 + 6).rev() {
                if world.get(t, k - 1).is_solid() && world.get(t, k) == world::AIR && world.get(t, k + 1) == world::AIR {
                    self.spawn(world, kind, world.grid.centers[t as usize], k as f32 + 0.01);
                    return;
                }
            }
            return;
        }
        let top = world.get(t, h);
        if !top.def().spawn_on || world.get(t, h + 1) != world::AIR || world.get(t, h + 2) != world::AIR {
            return;
        }
        if habitat != Habitat::DayGrass || top == world::GRASS {
            self.spawn(world, kind, world.grid.centers[t as usize], h as f32 + 1.01);
        }
    }

    /// Remove every stalker within `SAFE_CLEAR` blocks of `dir`.
    pub fn clear_stalkers_near(&mut self, dir: Vec3) {
        self.list.retain(|m| !m.state.kind.hostile() || tangent_dist(m.body.dir, dir) > SAFE_CLEAR);
    }

    /// Advance each creature relative to its nearest player. Spawn attempts
    /// rotate between players and use the sun at the proposed location.
    /// `safe[j]` is the seconds of respawn safety player j
    /// has left (see `SAFE_TIME`). While more than `SAFE_TIME - SAFE_HIDDEN`
    /// remains, stalkers ignore the player and any within `SAFE_CLEAR`
    /// blocks are removed; until it runs out, no stalker spawns near them.
    pub fn update_safe(&mut self, world: &World, players: &[&Body], safe: &[f32], sun: Vec3, spawning: bool, dt: f32) -> Vec<MobEvent> {
        let mut events = Vec::new();
        if players.is_empty() {
            return events;
        }
        let safe_at = |j: usize| safe.get(j).copied().unwrap_or(0.0);
        let hidden = |j: usize| safe_at(j) > SAFE_TIME - SAFE_HIDDEN;
        for (j, p) in players.iter().enumerate() {
            if hidden(j) {
                self.clear_stalkers_near(p.dir);
            }
        }
        self.spawn_timer -= dt;
        if spawning && self.spawn_timer <= 0.0 {
            self.spawn_timer = 1.0;
            let j = self.spawn_turn % players.len();
            let p = players[j];
            self.spawn_turn = self.spawn_turn.wrapping_add(1);
            // one player alone keeps the single-player spawn rate
            if self.spawn_turn % players.len() == 0 || players.len() == 1 || self.list.len() + 2 < MAX_MOBS {
                self.try_spawn(world, p.dir, p.y, sun, safe_at(j) > 0.);
            }
        }
        for i in 0..self.list.len() {
            let r = [self.rand(), self.rand(), self.rand()];
            let m = &mut self.list[i];
            m.state.attack_cd = (m.state.attack_cd - dt).max(0.0);
            m.state.guard.tick(dt);
            m.state.hurt_flash = (m.state.hurt_flash - dt).max(0.0);
            m.state.flee = (m.state.flee - dt).max(0.0);
            m.state.think -= dt;
            m.state.call_timer -= dt;
            let (target, dist) = players
                .iter()
                .enumerate()
                .map(|(j, p)| (j, tangent_dist(m.body.dir, p.dir)))
                .fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
            let player = players[target];
            if dist > DESPAWN_DIST {
                m.state.alive = false;
                continue;
            }
            let speed = match m.state.kind.def().behaviour {
                Behaviour::Wander => ai::wander(m, world, player, r),
                Behaviour::Chase => {
                    let prey = players
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| !hidden(*j))
                        .map(|(j, p)| (j, tangent_dist(m.body.dir, p.dir)))
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    if m.body.dir.dot(sun) > 0.1 && m.body.y + 1. > world.surface_height(m.body.tile) as f32 {
                        m.state.health -= dt * 1.5;
                    }
                    ai::chase(m, players, prey, r, dt, &mut events)
                }
            };
            if m.state.call_timer <= 0. {
                m.state.call_timer = if m.state.kind.hostile() { 3. + r[1] * 5. } else { 5. + r[0] * 8. };
                if m.state.kind.def().call.is_some() {
                    events.push(m.cry(Cry::Call));
                }
            }
            ai::advance(m, world, speed, dt);
            if m.body.in_lava {
                m.state.health -= dt * 4.0;
            }
            if m.state.health <= 0.0 {
                m.state.alive = false;
                events.push(MobEvent::Died {
                    kind: m.state.kind,
                    pos: m.body.world_at(0.5),
                });
            }
        }
        self.list.retain(|m| m.state.alive);
        events
    }

    /// Index of the first mob hit by a ray, with its distance.
    pub fn ray_hit(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (i, m) in self.list.iter().enumerate() {
            let scale = planet::radius(m.body.y + 1.0) - planet::radius(m.body.y);
            let c = m.body.world_at(m.body.height * 0.5);
            let rad = (m.body.half_w + 0.25).max(m.body.height * 0.45) * scale;
            let t = (c - origin).dot(dir);
            if t < 0.0 || t > max {
                continue;
            }
            let d = (origin + dir * t - c).length();
            if d < rad && best.is_none_or(|(_, bt)| t < bt) {
                best = Some((i, t));
            }
        }
        best
    }

    /// Damage mob i and knock it away from `from` (a direction).
    #[cfg(test)]
    pub fn hit(&mut self, i: usize, damage: f32, from: Vec3) -> bool {
        self.strike(i, &Blow { damage, knockback: 6.0, from })
    }

    /// Hit mob i unless it is still invulnerable from the last hit.
    /// Returns whether the blow landed.
    pub fn strike(&mut self, i: usize, blow: &Blow) -> bool {
        let m = &mut self.list[i];
        if !m.state.guard.admit(RULES.creature_invulnerable) {
            return false;
        }
        m.state.health -= blow.damage;
        m.state.hurt_flash = 0.3;
        crate::combat::knock(&mut m.body, blow.from, blow.knockback);
        if !m.state.kind.hostile() {
            m.state.flee = 3.0;
        }
        true
    }
}
mod ai;
mod figure;
pub use figure::{mesh_player_into, ray_hits_figure, stance};
#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    #[test]
    fn mobs_walk_with_gravity_and_stalker_hits_player() {
        let world = World::flat(Grid::new(), 50);
        let mut mobs = Mobs::new(3);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        let (e1, _) = tangent_frame(pd);
        let near = Quat::from_axis_angle(pd.cross(e1).normalize(), 6.0 / R_SEA) * pd;
        mobs.spawn(&world, Kind::Gloomstalker, near, 55.0);
        mobs.spawn(&world, Kind::Mossback, near, 53.0);
        let mut hits = 0;
        for _ in 0..600 {
            for e in mobs.update_safe(&world, &[&player], &[], -pd, false, 1.0 / 60.0) {
                if matches!(e, MobEvent::HitPlayer { .. }) {
                    hits += 1;
                }
            }
        }
        assert_eq!(mobs.list.len(), 2);
        for m in &mobs.list {
            assert!(m.body.on_ground, "{:?} landed", m.state.kind);
            assert!((m.body.y - 51.0).abs() < 0.05, "{:?} stands on the floor at {}", m.state.kind, m.body.y);
        }
        assert!(hits >= 3, "stalker hit the player {hits} times");
        // hitting a mob enough kills it
        assert!(mobs.hit(0, 18.0, pd));
        let ev = mobs.update_safe(&world, &[&player], &[], -pd, false, 1.0 / 60.0);
        assert!(ev.iter().any(|e| matches!(e, MobEvent::Died { .. })));
        assert_eq!(mobs.list.len(), 1);
    }

    #[test]
    fn a_wind_up_comes_before_every_strike_and_stepping_back_dodges_it() {
        let world = World::flat(Grid::new(), 50);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let (e1, _) = tangent_frame(pd);
        let at = |d: f32| Quat::from_axis_angle(pd.cross(e1).normalize(), d / R_SEA) * pd;
        let attack = Kind::Gloomstalker.def().attack;
        for dodge in [false, true] {
            let mut mobs = Mobs::new(4);
            mobs.spawn(&world, Kind::Gloomstalker, at(1.0), 51.01);
            let mut player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
            let (mut wound_up, mut hits, mut steps) = (false, 0, 0);
            while hits == 0 && steps < 120 {
                steps += 1;
                let ev = mobs.update_safe(&world, &[&player], &[], -pd, false, 1.0 / 60.0);
                hits += ev.iter().filter(|e| matches!(e, MobEvent::HitPlayer { .. })).count();
                let charge = mobs.list[0].state.charge;
                if charge > 0. && !wound_up {
                    wound_up = true;
                    assert_eq!(hits, 0, "no strike before the wind-up");
                    if dodge {
                        player = Body::new(&world, at(-2.0), 51.0001, 0.3, 1.8);
                    }
                }
                assert!(charge < 1.0);
                if wound_up && charge == 0. {
                    break;
                }
            }
            assert!(wound_up, "the stalker wound up");
            if dodge {
                assert_eq!(hits, 0, "stepping back during the wind-up dodges the strike");
            } else {
                assert_eq!(hits, 1);
                assert!(steps as f32 / 60. >= attack.windup, "the strike came after the wind-up");
            }
        }
    }

    #[test]
    fn stalker_chases_the_nearest_of_two_players() {
        let world = World::flat(Grid::new(), 50);
        let mut mobs = Mobs::new(5);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let (e1, e2) = tangent_frame(pd);
        let rot = |axis: Vec3, d: f32| Quat::from_axis_angle(pd.cross(axis).normalize(), d / R_SEA) * pd;
        let far = Body::new(&world, rot(e2, 15.0), 51.0001, 0.3, 1.8);
        let near = Body::new(&world, rot(e1, 4.0), 51.0001, 0.3, 1.8);
        mobs.spawn(&world, Kind::Gloomstalker, pd, 51.01);
        let mut targets = Vec::new();
        for _ in 0..400 {
            for e in mobs.update_safe(&world, &[&far, &near], &[], -pd, false, 1.0 / 60.0) {
                if let MobEvent::HitPlayer { target, .. } = e {
                    targets.push(target);
                }
            }
        }
        assert!(!targets.is_empty() && targets.iter().all(|&t| t == 1), "hits went to {targets:?}");
        assert!(mobs.list[0].id >= 1);
    }

    #[test]
    fn respawn_safety_clears_and_calms_stalkers() {
        let world = World::flat(Grid::new(), 50);
        let mut mobs = Mobs::new(7);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let (e1, e2) = tangent_frame(pd);
        let rot = |axis: Vec3, d: f32| Quat::from_axis_angle(pd.cross(axis).normalize(), d / R_SEA) * pd;
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        mobs.spawn(&world, Kind::Gloomstalker, rot(e1, 3.0), 51.01);
        mobs.spawn(&world, Kind::Gloomstalker, rot(e2, 20.0), 51.01);
        mobs.spawn(&world, Kind::Gloomstalker, rot(e1, 45.0), 51.01);
        mobs.spawn(&world, Kind::Mossback, rot(e2, 4.0), 51.01);
        // just respawned: the two near stalkers go, the far one and the mossback stay
        let mut safe = SAFE_TIME;
        let dt = 1.0 / 60.0;
        mobs.update_safe(&world, &[&player], &[safe], -pd, true, dt);
        assert_eq!(mobs.hostile_count(), 1, "near stalkers removed");
        assert_eq!(mobs.list.len(), 2);
        // a stalker that walks up during the hidden part does not attack
        mobs.spawn(&world, Kind::Gloomstalker, rot(e2, 2.0), 51.01);
        let mut hits = 0;
        let mut spawned_near = 0;
        while safe > 0.0 {
            safe -= dt;
            if safe < SAFE_TIME - SAFE_HIDDEN {
                // the hidden part is over; put a stalker right next to the player
                if mobs.hostile_count() < 2 {
                    mobs.spawn(&world, Kind::Gloomstalker, rot(e2, 2.0), 51.01);
                }
            }
            let n = mobs.list.len();
            let ev = mobs.update_safe(&world, &[&player], &[safe], -pd, true, dt);
            if mobs.list.len() > n {
                spawned_near += mobs.list[n..].iter().filter(|m| m.state.kind.hostile()).count();
            }
            for e in ev {
                if matches!(e, MobEvent::HitPlayer { .. }) {
                    if safe > SAFE_TIME - SAFE_HIDDEN {
                        panic!("hit during the hidden part, {safe:.2} s of safety left");
                    }
                    hits += 1;
                }
            }
        }
        assert_eq!(spawned_near, 0, "no stalkers spawned during safety");
        assert!(hits > 0, "after the hidden part stalkers fight again");
    }

    #[test]
    fn spawning_respects_day_night_and_caps() {
        let mut world = World::flat(Grid::new(), 50);
        for t in 0..planet::TILE_COUNT as u32 {
            world.set_raw(t, 50, world::GRASS);
        }
        let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        let sun_up = pd;
        let mut mobs = Mobs::new(11);
        for _ in 0..(60 * 40) {
            mobs.update_safe(&world, &[&player], &[], sun_up, true, 1.0 / 60.0);
            assert!(mobs.list.len() <= MAX_MOBS);
        }
        assert_eq!(mobs.list.len(), MAX_MOBS - MAX_HOSTILE);
        let mut seen = std::collections::BTreeSet::new();
        for seed in 1..=64 {
            let mut sample = Mobs::new(seed);
            sample.try_spawn(&world, pd, 51., sun_up, false);
            for m in sample.list {
                seen.insert(m.state.kind.net_kind());
            }
        }
        for &kind in Kind::ALL.iter().filter(|k| k.def().habitat == Habitat::DayGrass) {
            assert!(seen.contains(&kind.net_kind()), "no {kind:?} on grass");
        }
        assert_eq!(mobs.hostile_count(), 0, "no stalkers by day");
        for _ in 0..(60 * 40) {
            mobs.update_safe(&world, &[&player], &[], -sun_up, true, 1.0 / 60.0);
            assert!(mobs.list.len() <= MAX_MOBS);
            assert!(mobs.hostile_count() <= MAX_HOSTILE);
        }
        assert!(mobs.hostile_count() > 0, "no stalkers at night");
    }
}
