//! Creatures. Mossbacks are slow, harmless grazers with moss on their backs
//! that wander in daylight. Gloomstalkers are tall, dark, spiny walkers with
//! glowing eyes that come out at night or in caves, chase the player and
//! hit them. Daylight wears gloomstalkers down.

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mossback,
    Gloomstalker,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Mossback, Kind::Gloomstalker];

    /// The entity kind id that LAN messages use for this creature.
    pub fn net_kind(self) -> u16 {
        self as u16
    }
    pub fn from_net_kind(k: u16) -> Option<Kind> {
        Kind::ALL.get(k as usize).copied()
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mossback => "Mossback",
            Kind::Gloomstalker => "Gloomstalker",
        }
    }
    fn max_health(self) -> f32 {
        match self {
            Kind::Mossback => 8.0,
            Kind::Gloomstalker => 12.0,
        }
    }
}

pub struct Mob {
    /// stable id, shared with LAN guests
    pub id: u32,
    pub kind: Kind,
    pub body: Body,
    pub heading: Vec3,
    pub health: f32,
    think: f32,
    idle: bool,
    flee: f32,
    attack_cd: f32,
    pub hurt_flash: f32,
    call_timer: f32,
    pub alive: bool,
}

/// Things that happened during a mob update, for the game to act on.
#[derive(Debug, PartialEq)]
pub enum MobEvent {
    /// `target` indexes the player list passed to `update`
    HitPlayer { target: usize, damage: f32, from: Vec3 },
    Call { kind: Kind, pos: Vec3 },
    Died { kind: Kind, pos: Vec3 },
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

impl Mobs {
    pub fn new(seed: u64) -> Mobs {
        Mobs { list: Vec::new(), spawn_timer: 0.0, rng: seed | 1, next_id: 1, spawn_turn: 0 }
    }

    fn rand(&mut self) -> f32 {
        self.rng = splitmix(self.rng);
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn spawn(&mut self, world: &World, kind: Kind, dir: Vec3, y: f32) -> usize {
        let (hw, h) = match kind {
            Kind::Mossback => (0.42, 1.0),
            Kind::Gloomstalker => (0.3, 1.9),
        };
        let body = Body::new(world, dir, y, hw, h);
        let heading = tangent_frame(body.dir).0;
        let think = self.rand() * 2.0;
        let id = self.next_id;
        self.next_id += 1;
        self.list.push(Mob {
            id,
            kind,
            body,
            heading,
            health: kind.max_health(),
            think,
            idle: false,
            flee: 0.0,
            attack_cd: 0.0,
            hurt_flash: 0.0,
            call_timer: 2.0 + think * 3.0,
            alive: true,
        });
        self.list.len() - 1
    }

    /// A mob as a LAN guest sees it: position and look only, no behaviour.
    #[allow(clippy::too_many_arguments)]
    pub fn from_net(world: &World, id: u32, kind: Kind, dir: Vec3, y: f32, heading: Vec3, health: f32, hurt: f32, speed: f32, hint: u32) -> Mob {
        let (hw, h) = match kind {
            Kind::Mossback => (0.42, 1.0),
            Kind::Gloomstalker => (0.3, 1.9),
        };
        let dir = dir.normalize_or(Vec3::Y);
        let mut body = Body::new_at(world, dir, y, hw, h, hint);
        body.vel = heading * speed;
        Mob { id, kind, body, heading, health, think: 0.0, idle: false, flee: 0.0, attack_cd: 0.0, hurt_flash: hurt, call_timer: 0.0, alive: true }
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.list.iter().position(|m| m.id == id)
    }

    pub fn hostile_count(&self) -> usize {
        self.list.iter().filter(|m| m.kind == Kind::Gloomstalker).count()
    }

    /// Try to place a mob somewhere 18-40 blocks from the player.
    fn try_spawn(&mut self, world: &World, player_dir: Vec3, player_y: f32, night: bool) {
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
        let want_hostile = (night || underground) && self.hostile_count() < MAX_HOSTILE;
        if underground {
            if !want_hostile {
                return;
            }
            // look for a cave floor near the player's depth
            let k0 = player_y as i32;
            for k in (k0 - 6..=k0 + 6).rev() {
                if world.get(t, k - 1).is_solid() && world.get(t, k) == world::AIR && world.get(t, k + 1) == world::AIR {
                    self.spawn(world, Kind::Gloomstalker, world.grid.centers[t as usize], k as f32 + 0.01);
                    return;
                }
            }
            return;
        }
        let top = world.get(t, h);
        if !top.def().spawn_on {
            return;
        }
        if want_hostile {
            self.spawn(world, Kind::Gloomstalker, world.grid.centers[t as usize], h as f32 + 1.01);
        } else if !night && top == world::GRASS {
            let n = self.list.iter().filter(|m| m.kind == Kind::Mossback).count();
            if n < MAX_MOBS - MAX_HOSTILE {
                self.spawn(world, Kind::Mossback, world.grid.centers[t as usize], h as f32 + 1.01);
            }
        }
    }

    /// Remove every stalker within `SAFE_CLEAR` blocks of `dir`.
    pub fn clear_stalkers_near(&mut self, dir: Vec3) {
        self.list.retain(|m| m.kind != Kind::Gloomstalker || tangent_dist(m.body.dir, dir) > SAFE_CLEAR);
    }

    /// Advance every mob. `players` holds every player's body; each mob
    /// reacts to the nearest one, and new mobs spawn near each player in turn.
    #[cfg(test)]
    pub fn update(&mut self, world: &World, players: &[&Body], night: bool, sun: Vec3, spawning: bool, dt: f32) -> Vec<MobEvent> {
        self.update_safe(world, players, &[], night, sun, spawning, dt)
    }

    /// Like `update`, with `safe[j]` the seconds of respawn safety player j
    /// has left (see `SAFE_TIME`). While more than `SAFE_TIME - SAFE_HIDDEN`
    /// remains, stalkers ignore the player and any within `SAFE_CLEAR`
    /// blocks are removed; until it runs out, no stalker spawns near them.
    #[allow(clippy::too_many_arguments)]
    pub fn update_safe(&mut self, world: &World, players: &[&Body], safe: &[f32], night: bool, sun: Vec3, spawning: bool, dt: f32) -> Vec<MobEvent> {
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
                // a player who just respawned gets no new stalkers nearby;
                // underground spawns are always stalkers, so skip those too
                if safe_at(j) <= 0.0 {
                    self.try_spawn(world, p.dir, p.y, night);
                } else if p.y >= world.surface_height(world.grid.locate(p.dir)) as f32 - 6.0 {
                    self.try_spawn(world, p.dir, p.y, false);
                }
            }
        }
        let mut rolls: Vec<f32> = (0..self.list.len() * 3).map(|_| 0.0).collect();
        for r in rolls.iter_mut() {
            *r = self.rand();
        }
        for (i, m) in self.list.iter_mut().enumerate() {
            let r = &rolls[i * 3..i * 3 + 3];
            m.attack_cd = (m.attack_cd - dt).max(0.0);
            m.hurt_flash = (m.hurt_flash - dt).max(0.0);
            m.flee = (m.flee - dt).max(0.0);
            m.think -= dt;
            m.call_timer -= dt;
            let (target, dist) = players
                .iter()
                .enumerate()
                .map(|(j, p)| (j, tangent_dist(m.body.dir, p.dir)))
                .fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
            let player = players[target];
            if dist > DESPAWN_DIST {
                m.alive = false;
                continue;
            }
            // stalkers hunt the nearest player who is not in respawn safety
            let (prey, prey_dist) = players
                .iter()
                .enumerate()
                .filter(|(j, _)| !hidden(*j))
                .map(|(j, p)| (j, tangent_dist(m.body.dir, p.dir)))
                .fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
            let mut speed = 0.0;
            match m.kind {
                Kind::Mossback => {
                    if m.flee > 0.0 {
                        m.heading = -toward(m.body.dir, player.dir);
                        speed = 4.0;
                    } else {
                        if m.think <= 0.0 {
                            m.think = 2.0 + r[0] * 4.0;
                            m.idle = r[1] < 0.4;
                            let q = Quat::from_axis_angle(m.body.dir, (r[2] - 0.5) * 3.0);
                            m.heading = q * m.heading;
                        }
                        if !m.idle {
                            speed = 1.4;
                        }
                    }
                    if m.call_timer <= 0.0 {
                        m.call_timer = 5.0 + r[0] * 8.0;
                        events.push(MobEvent::Call { kind: m.kind, pos: m.body.world_at(0.6) });
                    }
                }
                Kind::Gloomstalker => {
                    if prey_dist < 22.0 {
                        let player = players[prey];
                        let dy = (player.y - m.body.y).abs();
                        m.heading = toward(m.body.dir, player.dir);
                        speed = if prey_dist > 1.0 { 3.3 } else { 0.0 };
                        if prey_dist < 1.25 && dy < 1.6 && m.attack_cd <= 0.0 {
                            m.attack_cd = 1.0;
                            events.push(MobEvent::HitPlayer { target: prey, damage: 3.0, from: m.body.dir });
                        }
                    } else {
                        if m.think <= 0.0 {
                            m.think = 2.0 + r[0] * 3.0;
                            let q = Quat::from_axis_angle(m.body.dir, (r[2] - 0.5) * 3.0);
                            m.heading = q * m.heading;
                        }
                        speed = 1.6;
                    }
                    if m.call_timer <= 0.0 {
                        m.call_timer = 3.0 + r[1] * 5.0;
                        events.push(MobEvent::Call { kind: m.kind, pos: m.body.world_at(1.5) });
                    }
                    // daylight on an open sky wears them down
                    let lit = m.body.dir.dot(sun) > 0.1;
                    let open = m.body.y + 1.0 > world.surface_height(m.body.tile) as f32;
                    if !night && lit && open {
                        m.health -= dt * 1.5;
                    }
                }
            }
            m.heading = (m.heading - m.body.dir * m.heading.dot(m.body.dir)).normalize_or(tangent_frame(m.body.dir).0);
            let wish = m.heading * speed;
            let jump = if m.body.blocked && m.body.on_ground && speed > 0.0 { Some(8.0) } else { None };
            let (gravity, over) = if m.body.swimming() {
                (0.0, Some((m.body.vy + 12.0 * dt).min(2.0)))
            } else {
                (28.0, None)
            };
            let accel = if m.body.on_ground { 10.0 } else { 3.0 };
            let q = m.body.step(world, wish, accel, gravity, jump, over, dt);
            m.heading = q * m.heading;
            if m.body.in_lava {
                m.health -= dt * 4.0;
            }
            if m.health <= 0.0 {
                m.alive = false;
                events.push(MobEvent::Died { kind: m.kind, pos: m.body.world_at(0.5) });
            }
        }
        self.list.retain(|m| m.alive);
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
    pub fn hit(&mut self, i: usize, damage: f32, from: Vec3) {
        self.hit_with_knockback(i, damage, from, 6.0);
    }

    /// Damage mob i with an explicit horizontal knockback impulse.
    pub fn hit_with_knockback(&mut self, i: usize, damage: f32, from: Vec3, knockback: f32) {
        let m = &mut self.list[i];
        m.health -= damage;
        m.hurt_flash = 0.3;
        let away = -toward(m.body.dir, from);
        m.body.vel += away * knockback;
        m.body.vy = 5.0;
        if m.kind == Kind::Mossback {
            m.flee = 3.0;
        }
    }

    /// Triangles (as quads) for all mobs, written into `out`.
    pub fn mesh_into(&self, time: f32, out: &mut Vec<Vertex>) {
        out.clear();
        for m in &self.list {
            let up = m.body.dir;
            let fwd = m.heading;
            let right = fwd.cross(up).normalize();
            let s = planet::radius(m.body.y + 1.0) - planet::radius(m.body.y);
            let base = m.body.feet_world();
            let flash = m.hurt_flash > 0.0;
            let walk = (time * 9.0).sin() * m.body.vel.length().min(3.0) * 0.04;
            let mut bx = |c: [f32; 3], h: [f32; 3], id: u8| {
                let col = if flash && id != 207 && id != 204 { 208 } else { id };
                let center = base + (right * c[0] + up * c[1] + fwd * c[2]) * s;
                let axes = [right * h[0] * s, up * h[1] * s, fwd * h[2] * s];
                push_box(out, center, axes, col);
            };
            match m.kind {
                Kind::Mossback => {
                    bx([0.0, 0.5, 0.0], [0.38, 0.22, 0.5], 200);
                    bx([0.0, 0.76, -0.05], [0.4, 0.06, 0.45], 201);
                    bx([0.0, 0.62, 0.62], [0.2, 0.18, 0.16], 202);
                    bx([0.1, 0.66, 0.785], [0.05, 0.05, 0.01], 204);
                    bx([-0.1, 0.66, 0.785], [0.05, 0.05, 0.01], 204);
                    for (lx, lz) in [(-0.25, -0.33), (0.25, -0.33), (-0.25, 0.33), (0.25, 0.33)] {
                        let sw = if (lx > 0.0) == (lz > 0.0) { walk } else { -walk };
                        bx([lx, 0.14, lz + sw], [0.08, 0.14, 0.08], 203);
                    }
                }
                Kind::Gloomstalker => {
                    bx([0.0, 1.25, 0.0], [0.22, 0.38, 0.14], 205);
                    bx([0.0, 1.78, 0.02], [0.17, 0.15, 0.15], 205);
                    bx([0.07, 1.8, 0.175], [0.04, 0.025, 0.01], 207);
                    bx([-0.07, 1.8, 0.175], [0.04, 0.025, 0.01], 207);
                    bx([0.1, 0.44, walk * 2.0], [0.07, 0.44, 0.07], 205);
                    bx([-0.1, 0.44, -walk * 2.0], [0.07, 0.44, 0.07], 205);
                    bx([0.3, 1.15, 0.1 - walk], [0.05, 0.4, 0.05], 205);
                    bx([-0.3, 1.15, 0.1 + walk], [0.05, 0.4, 0.05], 205);
                    for (i, y) in [1.5f32, 1.3, 1.1].iter().enumerate() {
                        let w = 0.06 - i as f32 * 0.01;
                        bx([0.0, *y, -0.2], [w, w, 0.09], 206);
                    }
                }
            }
        }
    }
}

/// A LAN player as others see them: a stocky figure with a blue tunic,
/// brown trousers, a tan head with a dark visor band and a coloured cap.
/// `feet` is the feet position, `walk` the swing phase input, `pitch` tilts
/// the head. `cap` picks one of four cap colours so players differ.
pub fn mesh_player_into(out: &mut Vec<Vertex>, feet: Vec3, up: Vec3, heading: Vec3, pitch: f32, walk: f32, cap: u8, hurt: bool) {
    let fwd = (heading - up * heading.dot(up)).normalize_or(tangent_frame(up).0);
    let right = fwd.cross(up).normalize();
    let y = planet::layer_of_radius(feet.length());
    let s = planet::radius(y + 1.0) - planet::radius(y);
    let swing = walk.sin() * 0.35;
    let cap_id = 213 + (cap % 4);
    let mut bx = |c: [f32; 3], h: [f32; 3], id: u8, rot: Option<(f32, f32)>| {
        let id = if hurt { 208 } else { id };
        // optional rotation about the right axis around pivot height
        let (mut u, mut f) = (up, fwd);
        let mut center = feet + (right * c[0] + up * c[1] + fwd * c[2]) * s;
        if let Some((ang, pivot)) = rot {
            let q = Quat::from_axis_angle(right, ang);
            u = q * up;
            f = q * fwd;
            let p0 = feet + up * pivot * s + right * c[0] * s;
            let off = (up * (c[1] - pivot) + fwd * c[2]) * s;
            center = p0 + q * off;
        }
        push_box(out, center, [right * h[0] * s, u * h[1] * s, f * h[2] * s], id);
    };
    // legs swing about the hips, arms about the shoulders
    bx([0.11, 0.4, 0.0], [0.1, 0.4, 0.11], 210, Some((swing, 0.8)));
    bx([-0.11, 0.4, 0.0], [0.1, 0.4, 0.11], 210, Some((-swing, 0.8)));
    bx([0.0, 1.12, 0.0], [0.24, 0.32, 0.14], 209, None);
    bx([0.33, 1.1, 0.0], [0.08, 0.32, 0.09], 209, Some((-swing, 1.38)));
    bx([-0.33, 1.1, 0.0], [0.08, 0.32, 0.09], 209, Some((swing, 1.38)));
    let tilt = Some((-pitch.clamp(-0.8, 0.8) * 0.6, 1.44));
    bx([0.0, 1.62, 0.0], [0.18, 0.18, 0.18], 211, tilt);
    bx([0.0, 1.66, 0.13], [0.15, 0.04, 0.06], 212, tilt);
    bx([0.0, 1.83, -0.01], [0.2, 0.04, 0.2], cap_id, tilt);
}

/// Ray test against a standing figure at `feet` (for player-versus-player hits).
pub fn ray_hits_figure(origin: Vec3, dir: Vec3, max: f32, feet: Vec3, up: Vec3) -> Option<f32> {
    let y = planet::layer_of_radius(feet.length());
    let s = planet::radius(y + 1.0) - planet::radius(y);
    let c = feet + up * 0.9 * s;
    let t = (c - origin).dot(dir);
    if t < 0.0 || t > max {
        return None;
    }
    let d = origin + dir * t - c;
    let along = d.dot(up);
    let side = (d - up * along).length();
    if side < 0.45 * s && along.abs() < 0.95 * s { Some(t) } else { None }
}

/// An oriented box from a centre and three half-axis vectors.
fn push_box(out: &mut Vec<Vertex>, c: Vec3, a: [Vec3; 3], id: u8) {
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let n = a[axis] * sign;
            let u = a[(axis + 1) % 3];
            let v = a[(axis + 2) % 3];
            let fc = c + n;
            let kind = if axis == 1 { if sign > 0.0 { 0 } else { 1 } } else { 2 };
            let q = [
                vert(fc - u - v, [0.0, 0.0], id, kind, 3),
                vert(fc + u - v, [1.0, 0.0], id, kind, 3),
                vert(fc + u + v, [1.0, 1.0], id, kind, 3),
                vert(fc - u + v, [0.0, 1.0], id, kind, 3),
            ];
            emit_quad(out, q, n);
        }
    }
}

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
            for e in mobs.update(&world, &[&player], true, Vec3::Y, false, 1.0 / 60.0) {
                if matches!(e, MobEvent::HitPlayer { .. }) {
                    hits += 1;
                }
            }
        }
        assert_eq!(mobs.list.len(), 2);
        for m in &mobs.list {
            assert!(m.body.on_ground, "{:?} landed", m.kind);
            assert!((m.body.y - 51.0).abs() < 0.05, "{:?} stands on the floor at {}", m.kind, m.body.y);
        }
        assert!(hits >= 3, "stalker hit the player {hits} times");
        // hitting a mob enough kills it
        for _ in 0..6 {
            mobs.hit(0, 3.0, pd);
        }
        let ev = mobs.update(&world, &[&player], true, Vec3::Y, false, 1.0 / 60.0);
        assert!(ev.iter().any(|e| matches!(e, MobEvent::Died { .. })));
        assert_eq!(mobs.list.len(), 1);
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
            for e in mobs.update(&world, &[&far, &near], true, Vec3::Y, false, 1.0 / 60.0) {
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
        mobs.update_safe(&world, &[&player], &[safe], true, -pd, true, dt);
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
            let ev = mobs.update_safe(&world, &[&player], &[safe], true, -pd, true, dt);
            if mobs.list.len() > n {
                spawned_near += mobs.list[n..].iter().filter(|m| m.kind == Kind::Gloomstalker).count();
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
            mobs.update(&world, &[&player], false, sun_up, true, 1.0 / 60.0);
            assert!(mobs.list.len() <= MAX_MOBS);
        }
        assert!(mobs.list.iter().any(|m| m.kind == Kind::Mossback), "no mossbacks by day");
        assert_eq!(mobs.hostile_count(), 0, "no stalkers by day");
        for _ in 0..(60 * 40) {
            mobs.update(&world, &[&player], true, -sun_up, true, 1.0 / 60.0);
            assert!(mobs.list.len() <= MAX_MOBS);
            assert!(mobs.hostile_count() <= MAX_HOSTILE);
        }
        assert!(mobs.hostile_count() > 0, "no stalkers at night");
    }
}
