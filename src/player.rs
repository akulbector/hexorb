//! Movement and collision on the hexagon planet, shared by the player and mobs.
//!
//! A body has a unit direction from the planet centre and a layer coordinate
//! for its feet. Sideways distances are measured in blocks: one tile spacing
//! is 1 / R_SEA radians at every depth, and a layer is as thick as a block is
//! wide, so the same physics works at every depth. Sideways motion rotates
//! the body along a great circle, so walking straight ahead goes all the way
//! around the planet.

use crate::planet::{self, tangent_frame, R_SEA};
use crate::world::{fluid_at, is_lava, is_solid, World};
use glam::{Quat, Vec2, Vec3};

pub const MAX_FLY_LAYER: f32 = 430.0;

pub struct Body {
    pub dir: Vec3,
    pub y: f32,
    pub tile: u32,
    /// sideways velocity, a world-space tangent vector in blocks per second
    pub vel: Vec3,
    /// vertical velocity in layers per second
    pub vy: f32,
    pub half_w: f32,
    pub height: f32,
    pub on_ground: bool,
    pub in_water: bool,
    pub in_lava: bool,
    /// how far the feet are below the surface of the water or lava they
    /// stand in (0 when out of fluid)
    pub fluid_depth: f32,
    /// climb one-block ledges without jumping (creatures; not the player)
    pub step_up: bool,
    /// set when the last move was blocked sideways
    pub blocked: bool,
}

/// Distance from the origin to a convex polygon, and the closest point.
/// Returns None when the origin is inside.
fn polygon_closest(poly: &[Vec2]) -> Option<(f32, Vec2)> {
    let n = poly.len();
    let mut inside = true;
    let mut best = (f32::MAX, Vec2::ZERO);
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let e = b - a;
        if e.perp_dot(-a) < 0.0 {
            inside = false;
        }
        let t = ((-a).dot(e) / e.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let c = a + e * t;
        let d = c.length();
        if d < best.0 {
            best = (d, c);
        }
    }
    if inside { None } else { Some(best) }
}

impl Body {
    pub fn new(world: &World, dir: Vec3, y: f32, half_w: f32, height: f32) -> Body {
        let dir = dir.normalize();
        Body {
            dir,
            y,
            tile: world.grid.locate(dir),
            vel: Vec3::ZERO,
            vy: 0.0,
            half_w,
            height,
            on_ground: false,
            in_water: false,
            in_lava: false,
            fluid_depth: 0.0,
            step_up: true,
            blocked: false,
        }
    }

    /// Like `new`, but finds the tile by walking from `hint` (cheap when the
    /// body moved only a little since the hint was found).
    pub fn new_at(world: &World, dir: Vec3, y: f32, half_w: f32, height: f32, hint: u32) -> Body {
        let mut b = Body::new_untiled(dir, y, half_w, height);
        b.tile = if hint == planet::NONE || hint as usize >= world.grid.centers.len() { world.grid.locate(b.dir) } else { world.grid.locate_from(b.dir, hint) };
        b
    }

    fn new_untiled(dir: Vec3, y: f32, half_w: f32, height: f32) -> Body {
        Body {
            dir: dir.normalize(),
            y,
            tile: 0,
            vel: Vec3::ZERO,
            vy: 0.0,
            half_w,
            height,
            on_ground: false,
            in_water: false,
            in_lava: false,
            fluid_depth: 0.0,
            step_up: true,
            blocked: false,
        }
    }

    pub fn feet_world(&self) -> Vec3 {
        self.dir * planet::radius(self.y)
    }

    pub fn world_at(&self, dy: f32) -> Vec3 {
        self.dir * planet::radius(self.y + dy)
    }

    fn layer_range(&self, y: f32) -> (i32, i32) {
        (y.floor() as i32, (y + self.height - 1e-3).floor() as i32)
    }

    fn column_solid(world: &World, t: u32, k0: i32, k1: i32) -> bool {
        (k0..=k1).any(|k| is_solid(world.get(t, k)))
    }

    /// Tiles near direction `dir` (its own tile and the ring around it) with
    /// their outlines projected onto the tangent plane, in block units.
    fn nearby(world: &World, dir: Vec3, tile: u32, mut f: impl FnMut(u32, &[Vec2]) -> bool) -> bool {
        let (e1, e2) = tangent_frame(dir);
        let g = &world.grid;
        let mut poly = [Vec2::ZERO; 6];
        let mut visit = |t: u32| -> bool {
            let n = g.sides(t);
            for (k, p) in poly.iter_mut().enumerate().take(n) {
                *p = planet::project(dir, e1, e2, g.corners[t as usize][k]);
            }
            f(t, &poly[..n])
        };
        if visit(tile) {
            return true;
        }
        for &nb in g.neighbors(tile) {
            if visit(nb) {
                return true;
            }
        }
        false
    }

    /// Would the body overlap a solid block at (dir, tile, y)?
    pub fn overlaps(&self, world: &World, dir: Vec3, tile: u32, y: f32) -> bool {
        let (k0, k1) = self.layer_range(y);
        let r = self.half_w;
        Self::nearby(world, dir, tile, |t, poly| {
            if !Self::column_solid(world, t, k0, k1) {
                return false;
            }
            match polygon_closest(poly) {
                None => true,
                Some((d, _)) => d < r,
            }
        })
    }

    /// Does the cell (t, k) intersect this body?
    pub fn intersects_cell(&self, world: &World, t: u32, k: i32) -> bool {
        let (k0, k1) = self.layer_range(self.y);
        if k < k0 || k > k1 {
            return false;
        }
        let r = self.half_w;
        let mut hit = false;
        Self::nearby(world, self.dir, self.tile, |tt, poly| {
            if tt == t {
                hit = match polygon_closest(poly) {
                    None => true,
                    Some((d, _)) => d < r,
                };
                return true;
            }
            false
        });
        hit
    }

    /// Move sideways by tangent vector m (blocks) without collision.
    /// Returns the rotation applied, so callers can carry headings along.
    pub fn translate(&mut self, world: &World, m: Vec3) -> Quat {
        let len = m.length();
        if len < 1e-7 {
            return Quat::IDENTITY;
        }
        let axis = self.dir.cross(m / len);
        if axis.length_squared() < 1e-12 {
            return Quat::IDENTITY;
        }
        let q = Quat::from_axis_angle(axis.normalize(), len / R_SEA);
        self.dir = (q * self.dir).normalize();
        self.vel = q * self.vel;
        self.vel -= self.dir * self.vel.dot(self.dir);
        self.tile = world.grid.locate_from(self.dir, self.tile);
        q
    }

    /// Push the body out of nearby solid columns. Returns false if it is
    /// stuck inside one.
    fn push_out(&mut self, world: &World) -> bool {
        let (k0, k1) = self.layer_range(self.y);
        for _ in 0..4 {
            let r = self.half_w;
            let mut push = Vec2::ZERO;
            let mut stuck = false;
            Self::nearby(world, self.dir, self.tile, |t, poly| {
                if !Self::column_solid(world, t, k0, k1) {
                    return false;
                }
                match polygon_closest(poly) {
                    None => {
                        stuck = true;
                        true
                    }
                    Some((d, c)) => {
                        if d < r {
                            let n = if d > 1e-6 { -c / d } else { Vec2::X };
                            push += n * (r - d + 1e-3);
                        }
                        false
                    }
                }
            });
            if stuck {
                return false;
            }
            if push.length_squared() < 1e-12 {
                return true;
            }
            let (e1, e2) = tangent_frame(self.dir);
            let pw = e1 * push.x + e2 * push.y;
            let n = pw.normalize();
            let into = self.vel.dot(n);
            if into < 0.0 {
                self.vel -= n * into;
            }
            self.blocked = true;
            self.translate(world, pw);
        }
        !self.overlaps(world, self.dir, self.tile, self.y)
    }

    /// Advance by dt with gravity off (flying) or on. `wish_vel` is the
    /// desired sideways velocity. Returns the total rotation applied.
    pub fn step(&mut self, world: &World, wish_vel: Vec3, accel: f32, gravity: f32, jump_vy: Option<f32>, vy_override: Option<f32>, dt: f32) -> Quat {
        let dt = dt.min(0.05);
        let t = (accel * dt).min(1.0);
        self.vel = self.vel.lerp(wish_vel, t);
        self.vel -= self.dir * self.vel.dot(self.dir);
        if let Some(v) = vy_override {
            self.vy = v;
        } else {
            self.vy -= gravity * dt;
            if let Some(j) = jump_vy {
                self.vy = j;
            }
        }
        let mut total = Quat::IDENTITY;
        let h = self.vel * dt;
        let dy = self.vy * dt;
        let steps = ((h.length().max(dy.abs()) / 0.2).ceil() as i32).clamp(1, 200);
        let hs = h / steps as f32;
        let dys = dy / steps as f32;
        let was_on_ground = self.on_ground;
        self.on_ground = false;
        self.blocked = false;
        for _ in 0..steps {
            // vertical
            let ny = self.y + dys;
            if self.overlaps(world, self.dir, self.tile, ny) {
                if dys < 0.0 {
                    self.on_ground = true;
                    let snapped = ny.floor() + 1.0 + 1e-4;
                    if !self.overlaps(world, self.dir, self.tile, snapped) && snapped <= self.y + 1e-3 {
                        self.y = snapped;
                    }
                } else {
                    let snapped = (ny + self.height).floor() - self.height - 1e-4;
                    if !self.overlaps(world, self.dir, self.tile, snapped) && snapped >= self.y - 1e-3 {
                        self.y = snapped;
                    }
                }
                self.vy = 0.0;
            } else {
                self.y = ny;
            }
            // sideways
            let hs_now = if steps > 1 { self.vel * (dt / steps as f32) } else { hs };
            if hs_now.length_squared() > 1e-12 {
                let saved = (self.dir, self.tile, self.vel);
                let q = self.translate(world, hs_now);
                if self.overlaps(world, self.dir, self.tile, self.y) {
                    let ys = self.y.floor() + 1.0 + 1e-4;
                    let can_step = self.step_up
                        && (was_on_ground || self.on_ground)
                        && ys - self.y < 1.05
                        && !self.overlaps(world, self.dir, self.tile, ys)
                        && !self.overlaps(world, saved.0, saved.1, ys);
                    if can_step {
                        self.y = ys;
                        total = q * total;
                    } else {
                        let before = self.dir;
                        if self.push_out(world) {
                            total = Quat::from_rotation_arc(saved.0, self.dir) * total;
                        } else {
                            self.dir = saved.0;
                            self.tile = saved.1;
                            self.vel = Vec3::ZERO;
                            self.blocked = true;
                            let _ = before;
                        }
                    }
                } else {
                    total = q * total;
                }
            }
        }
        if self.y < -2.0 {
            self.y = planet::LAYERS as f32;
        }
        self.y = self.y.min(MAX_FLY_LAYER);
        self.update_fluid(world);
        total
    }

    /// Set `fluid_depth`, `in_water` and `in_lava` from the fluid around the feet.
    pub fn update_fluid(&mut self, world: &World) {
        let f = fluid_at(world, self.tile, self.y).or_else(|| fluid_at(world, self.tile, self.y + 0.4));
        self.fluid_depth = f.map_or(0.0, |(_, s)| (s - self.y).max(0.0));
        let deep = self.swimming();
        self.in_water = deep && f.is_some_and(|(lava, _)| !lava);
        // any contact with lava burns
        self.in_lava = f.is_some_and(|(lava, _)| lava) || is_lava(world.get(self.tile, (self.y + 1.2).floor() as i32));
    }

    /// Deep enough in water or lava to swim rather than walk.
    pub fn swimming(&self) -> bool {
        self.fluid_depth > 0.4
    }
}

pub struct Input {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub down: bool,
    pub sprint: bool,
}

impl Input {
    pub fn none() -> Input {
        Input { forward: 0.0, strafe: 0.0, jump: false, down: false, sprint: false }
    }
}

pub const PLAYER_HALF_W: f32 = 0.3;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.62;

pub struct Player {
    pub body: Body,
    /// heading: unit world-space tangent vector
    pub heading: Vec3,
    pub pitch: f32,
    pub flying: bool,
    pub health: f32,
    pub hurt_timer: f32,
    /// distance walked since the last footstep sound
    pub stride: f32,
    /// rising from a jump that started in water (normal gravity applies)
    pub launched: bool,
}

impl Player {
    pub fn new(world: &World, dir: Vec3, y: f32) -> Self {
        let body = Body::new(world, dir, y, PLAYER_HALF_W, PLAYER_HEIGHT);
        let (e1, _) = tangent_frame(body.dir);
        Player { body, heading: e1, pitch: 0.0, flying: false, health: 20.0, hurt_timer: 0.0, stride: 0.0, launched: false }
    }

    pub fn up(&self) -> Vec3 {
        self.body.dir
    }

    pub fn feet_world(&self) -> Vec3 {
        self.body.feet_world()
    }

    pub fn eye_world(&self) -> Vec3 {
        self.body.world_at(EYE)
    }

    pub fn fix_heading(&mut self) {
        let up = self.up();
        let h = self.heading - up * self.heading.dot(up);
        if h.length_squared() < 1e-8 {
            self.heading = tangent_frame(up).0;
        } else {
            self.heading = h.normalize();
        }
    }

    pub fn right(&self) -> Vec3 {
        self.heading.cross(self.up()).normalize()
    }

    pub fn look_dir(&self) -> Vec3 {
        (self.heading * self.pitch.cos() + self.up() * self.pitch.sin()).normalize()
    }

    pub fn turn(&mut self, dyaw: f32, dpitch: f32) {
        let q = Quat::from_axis_angle(self.up(), -dyaw);
        self.heading = q * self.heading;
        self.pitch = (self.pitch - dpitch).clamp(-1.55, 1.55);
        self.fix_heading();
    }

    pub fn update(&mut self, world: &World, input: &Input, dt: f32) {
        let b = &self.body;
        let up = b.dir;
        let mut wish = self.heading * input.forward + self.right() * input.strafe;
        if wish.length_squared() > 1.0 {
            wish = wish.normalize();
        }
        wish -= up * wish.dot(up);
        let altitude_boost = if self.flying {
            let ground = planet::SEA_LEVEL as f32 + 10.0;
            (1.0 + ((b.y - ground).max(0.0) / 8.0)).min(40.0)
        } else {
            1.0
        };
        // a jump out of water ends at its highest point or on landing
        self.launched = self.launched && !self.flying && b.vy > 0.0 && !b.on_ground;
        let swim = !self.flying && !self.launched && b.swimming();
        let (gravity, jump, over) = if self.flying {
            let v = (input.jump as i32 - input.down as i32) as f32;
            (0.0, None, Some(v * 10.0 * altitude_boost))
        } else if swim {
            let launch = if !input.jump {
                None
            } else if b.on_ground && b.fluid_depth < SHALLOW_JUMP_DEPTH {
                // standing in shallow water: an ordinary jump
                Some(JUMP_VY)
            } else {
                self.exit_jump(world, wish)
            };
            if let Some(v) = launch {
                self.launched = true;
                (GRAVITY, Some(v), None)
            } else {
                // Space swims up and then floats with the head out of the
                // surface; without it the body sinks slowly
                let target = if input.jump { ((b.fluid_depth - FLOAT_DEPTH) * 5.0).clamp(-1.5, SWIM_UP) } else { -3.0 };
                let rate = if input.jump { 16.0 } else { 9.0 } * dt;
                let vy = b.vy + (target - b.vy).clamp(-rate, rate);
                (0.0, None, Some(vy.max(-3.0)))
            }
        } else {
            let j = if input.jump && b.on_ground { Some(JUMP_VY) } else { None };
            (GRAVITY, j, None)
        };
        let b = &self.body;
        let speed = if self.flying {
            11.0 * altitude_boost * if input.sprint { 2.5 } else { 1.0 }
        } else if swim {
            2.5
        } else if input.sprint {
            6.0
        } else {
            4.3
        };
        let accel = if b.on_ground || self.flying || swim || self.launched { 14.0 } else { 4.0 };
        let before = self.body.dir;
        // no automatic step-up for the player: a one-block ledge needs a jump
        self.body.step_up = false;
        let q = self.body.step(world, wish * speed, accel, gravity, jump, over, dt);
        if !self.flying && self.body.vy < -55.0 {
            self.body.vy = -55.0;
        }
        self.heading = q * self.heading;
        self.fix_heading();
        if self.body.on_ground && !self.flying {
            self.stride += before.angle_between(self.body.dir) * R_SEA;
        }
        self.hurt_timer = (self.hurt_timer - dt).max(0.0);
    }

    /// Swimming against a bank or ledge with Space held: the upward speed that
    /// lifts the body out of the water onto it, if it is low enough to climb.
    fn exit_jump(&self, world: &World, wish: Vec3) -> Option<f32> {
        let b = &self.body;
        if wish.length_squared() < 0.01 {
            return None;
        }
        let m = wish.normalize() * (b.half_w + 0.15);
        let axis = b.dir.cross(m).normalize_or_zero();
        if axis == Vec3::ZERO {
            return None;
        }
        let ahead = (Quat::from_axis_angle(axis, m.length() / R_SEA) * b.dir).normalize();
        let tile = world.grid.locate_from(ahead, b.tile);
        if !b.overlaps(world, ahead, tile, b.y) {
            // nothing in the way: keep swimming
            return None;
        }
        let surface = b.y + b.fluid_depth;
        for k in 1..=3 {
            let ledge = b.y.floor() + k as f32 + 1e-4;
            if ledge - b.y > MAX_EXIT_RISE || ledge > surface + MAX_EXIT_ABOVE_SURFACE {
                return None;
            }
            if b.overlaps(world, ahead, tile, ledge) {
                continue;
            }
            // room to rise straight up to the ledge
            if b.overlaps(world, b.dir, b.tile, ledge) || b.overlaps(world, b.dir, b.tile, (b.y + ledge) * 0.5) {
                return None;
            }
            return Some((2.0 * GRAVITY * (ledge - b.y + 0.3)).sqrt());
        }
        None
    }
}

pub const GRAVITY: f32 = 28.0;
/// Jump speed on land: the feet rise about 1.3 blocks.
pub const JUMP_VY: f32 = 8.6;
/// Depth at which a body holding Space floats: the eye is about half a
/// block above the surface.
pub const FLOAT_DEPTH: f32 = 1.1;
pub const SWIM_UP: f32 = 3.5;
/// Standing in water shallower than this, Space is an ordinary jump.
pub const SHALLOW_JUMP_DEPTH: f32 = 1.3;
/// Highest ledge a swimmer can climb out onto, above the feet and above the
/// water surface.
pub const MAX_EXIT_RISE: f32 = 2.7;
pub const MAX_EXIT_ABOVE_SURFACE: f32 = 1.35;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    /// Walk (not fly) in a straight line on a flat planet starting on a
    /// pentagon and check that we come back to the start.
    #[test]
    fn walk_around_planet_returns_to_start() {
        let world = World::flat(Grid::new(), 50);
        let pent = (0..planet::TILE_COUNT as u32).find(|&t| world.grid.is_pentagon(t)).unwrap();
        let start = world.grid.centers[pent as usize];
        let mut p = Player::new(&world, start, 51.0001);
        // head toward another pentagon so the path crosses several of them
        let other = (0..planet::TILE_COUNT as u32)
            .filter(|&t| t != pent && world.grid.is_pentagon(t))
            .min_by(|&a, &b| {
                let da = world.grid.centers[a as usize].angle_between(start);
                let db = world.grid.centers[b as usize].angle_between(start);
                da.partial_cmp(&db).unwrap()
            })
            .unwrap();
        let target = world.grid.centers[other as usize];
        p.heading = target - start * target.dot(start);
        p.fix_heading();
        let input = Input { forward: 1.0, strafe: 0.0, jump: false, down: false, sprint: false };
        let dt = 1.0 / 60.0;
        let mut travelled = 0.0f32;
        let mut prev = p.up();
        let mut closest = f32::MAX;
        let mut pentagons = std::collections::BTreeSet::new();
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for i in 0..40_000 {
            p.update(&world, &input, dt);
            let up = p.up();
            travelled += prev.angle_between(up);
            prev = up;
            if world.grid.is_pentagon(p.body.tile) {
                pentagons.insert(p.body.tile);
            }
            if i > 60 {
                min_y = min_y.min(p.body.y);
                max_y = max_y.max(p.body.y);
            }
            if travelled > std::f32::consts::PI * 1.5 {
                closest = closest.min(up.angle_between(start) * R_SEA);
                if travelled > std::f32::consts::TAU + 0.05 {
                    break;
                }
            }
        }
        assert!(travelled > std::f32::consts::TAU, "only travelled {travelled} rad");
        assert!(closest < 0.5, "closest return {closest} blocks");
        assert!(pentagons.len() >= 2, "crossed pentagons {pentagons:?}");
        assert!(min_y > 50.9 && max_y < 51.1, "stayed on the ground: {min_y}..{max_y}");
    }

    const DT: f32 = 1.0 / 60.0;

    fn run(p: &mut Player, world: &World, input: &Input, frames: usize) {
        for _ in 0..frames {
            p.update(world, input, DT);
        }
    }

    /// Run until `done` holds (then 10 frames more without input), or `frames` pass.
    fn run_until(p: &mut Player, world: &World, input: &Input, frames: usize, done: impl Fn(&Player) -> bool) {
        for _ in 0..frames {
            if done(p) {
                run(p, world, &Input::none(), 10);
                return;
            }
            p.update(world, input, DT);
        }
    }

    fn on_top(layer: f32) -> impl Fn(&Player) -> bool {
        move |p: &Player| p.body.on_ground && (p.body.y - layer).abs() < 0.01
    }

    fn walk(jump: bool, sprint: bool) -> Input {
        Input { forward: 1.0, strafe: 0.0, jump, down: false, sprint }
    }

    /// Flat stone to layer 50 with every tile further than `r` rings from
    /// the returned tile raised to `top` (inclusive).
    fn ledge_world(r: usize, top: i32) -> (World, u32) {
        let mut world = World::flat(Grid::new(), 50);
        let t0 = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        let inner = world.grid.ring(t0, r);
        for t in world.grid.ring(t0, r + 12) {
            if !inner.contains(&t) {
                for k in 51..=top {
                    world.set_raw(t, k, STONE_T);
                }
            }
        }
        (world, t0)
    }

    /// A round pool of radius `r` around the returned tile: water from
    /// layer 41 up to `water_top`, and the ground around it solid up to
    /// `bank_top`.
    fn pool_world(r: usize, water_top: i32, bank_top: i32) -> (World, u32) {
        let mut world = World::flat(Grid::new(), 40);
        let t0 = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        let inner = world.grid.ring(t0, r);
        for t in world.grid.ring(t0, r + 8) {
            let pool = inner.contains(&t);
            for k in 41..=55 {
                let b = if pool && k <= water_top {
                    crate::world::WATER
                } else if !pool && k <= bank_top {
                    STONE_T
                } else {
                    crate::world::AIR
                };
                world.set_raw(t, k, b);
            }
        }
        (world, t0)
    }

    fn dist_from(p: &Player, world: &World, t: u32) -> f32 {
        p.up().angle_between(world.grid.centers[t as usize]) * R_SEA
    }

    #[test]
    fn player_does_not_step_up_but_jumps_onto_a_ledge() {
        let (world, t0) = ledge_world(3, 51);
        let start = world.grid.centers[t0 as usize];
        // walking into a one-block ledge without jumping stops at it
        let mut p = Player::new(&world, start, 51.0001);
        run(&mut p, &world, &walk(false, false), 300);
        assert!(p.body.y < 51.01, "stepped up without a jump: layer {}", p.body.y);
        let stop = dist_from(&p, &world, t0);
        assert!(stop < 4.0);
        // holding Space at the ledge climbs it, walking and sprinting
        for sprint in [false, true] {
            let mut p = Player::new(&world, start, 51.0001);
            run(&mut p, &world, &walk(false, sprint), 120);
            run_until(&mut p, &world, &walk(true, sprint), 60, on_top(52.0001));
            assert!(p.body.y > 51.99 && p.body.on_ground, "sprint {sprint}: not on the ledge, layer {}", p.body.y);
            assert!(dist_from(&p, &world, t0) > 3.2);
        }
        // one tap of Space while running at the ledge, at any distance
        // up to about a block before it
        for sprint in [false, true] {
            for lead in 0..12 {
                let mut p = Player::new(&world, start, 51.0001);
                let mut jumped = false;
                for _ in 0..400 {
                    let d = dist_from(&p, &world, t0);
                    // the walk without jumping stopped at `stop`
                    let tap = !jumped && d > stop - 0.02 - (11 - lead) as f32 * 0.1;
                    jumped |= tap;
                    p.update(&world, &walk(tap, sprint), DT);
                    if p.body.y > 51.99 && p.body.on_ground {
                        break;
                    }
                    assert!(dist_from(&p, &world, t0) < 6.0, "sprint {sprint}, lead {lead}: ran past the ledge");
                }
                assert!(p.body.y > 51.99, "sprint {sprint}, lead {lead}: tap jump did not clear the ledge, layer {}", p.body.y);
            }
        }
    }

    #[test]
    fn two_high_wall_blocks_the_player() {
        let (world, t0) = ledge_world(3, 52);
        let mut p = Player::new(&world, world.grid.centers[t0 as usize], 51.0001);
        run(&mut p, &world, &walk(true, true), 400);
        assert!(p.body.y < 52.5, "climbed a two-block wall: layer {}", p.body.y);
        assert!(dist_from(&p, &world, t0) < 3.6);
    }

    #[test]
    fn creatures_still_step_over_a_ledge() {
        let (world, t0) = ledge_world(3, 51);
        let mut b = Body::new(&world, world.grid.centers[t0 as usize], 51.0001, 0.35, 1.0);
        let heading = tangent_frame(b.dir).0;
        let mut h = heading;
        for _ in 0..300 {
            if b.y > 51.99 && b.on_ground {
                break;
            }
            h = (h - b.dir * h.dot(b.dir)).normalize();
            let q = b.step(&world, h * 2.0, 10.0, GRAVITY, None, None, DT);
            h = q * h;
        }
        assert!(b.y > 51.99, "creature did not get onto the ledge: layer {}", b.y);
    }

    #[test]
    fn eye_height_changes_smoothly_over_uneven_ground() {
        // rings of ground alternately raised one block
        let mut world = World::flat(Grid::new(), 50);
        let t0 = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        let mut prev = vec![t0];
        for r in 1..30 {
            let disc = world.grid.ring(t0, r);
            if (r / 3) % 2 == 1 {
                for &t in disc.iter().filter(|t| !prev.contains(t)) {
                    world.set_raw(t, 51, STONE_T);
                }
            }
            prev = disc;
        }
        for sprint in [false, true] {
            let mut p = Player::new(&world, world.grid.centers[t0 as usize], 51.0001);
            let mut last = p.body.y;
            let mut max_dy = 0.0f32;
            for _ in 0..600 {
                p.update(&world, &walk(true, sprint), DT);
                max_dy = max_dy.max((p.body.y - last).abs());
                last = p.body.y;
            }
            assert!(dist_from(&p, &world, t0) > 12.0, "did not get across the ground");
            assert!(max_dy < 0.2, "eye jumped {max_dy} layers in one frame");
        }
    }

    /// Swim from the middle of a pool toward its edge holding forward and
    /// Space for `secs`; return the player.
    fn swim_out(world: &World, t0: u32, secs: f32) -> Player {
        let mut p = Player::new(world, world.grid.centers[t0 as usize], 44.0);
        run_until(&mut p, world, &walk(true, false), (secs * 60.0) as usize, |p| p.body.on_ground && !p.body.swimming() && p.body.y > 49.9);
        p
    }

    #[test]
    fn swimmer_climbs_out_onto_a_bank_at_water_level() {
        // water surface at 49.88, land top at 50
        let (world, t0) = pool_world(4, 49, 49);
        let p = swim_out(&world, t0, 8.0);
        assert!(!p.body.swimming() && p.body.on_ground && (p.body.y - 50.0).abs() < 0.01, "layer {}", p.body.y);
        assert!(dist_from(&p, &world, t0) > 4.5);
    }

    #[test]
    fn swimmer_climbs_out_onto_a_bank_one_block_above_the_water() {
        let (world, t0) = pool_world(4, 49, 50);
        let p = swim_out(&world, t0, 8.0);
        assert!(!p.body.swimming() && p.body.on_ground && (p.body.y - 51.0).abs() < 0.01, "layer {}", p.body.y);
        assert!(dist_from(&p, &world, t0) > 4.5);
    }

    #[test]
    fn swimmer_cannot_climb_a_two_block_wall() {
        let (world, t0) = pool_world(4, 49, 51);
        let p = swim_out(&world, t0, 8.0);
        assert!(p.body.y < 50.0 && p.body.in_water, "climbed the wall: layer {}", p.body.y);
    }

    #[test]
    fn swimmer_rises_and_floats_at_the_surface_without_bouncing() {
        let (world, t0) = pool_world(12, 49, 49);
        let surface = 49.88;
        let mut p = Player::new(&world, world.grid.centers[t0 as usize], 42.0);
        let up = Input { forward: 0.0, strafe: 0.0, jump: true, down: false, sprint: false };
        run(&mut p, &world, &up, 240);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for _ in 0..300 {
            p.update(&world, &up, DT);
            assert!(p.body.in_water, "left the water while floating");
            lo = lo.min(p.body.y);
            hi = hi.max(p.body.y);
        }
        assert!(hi - lo < 0.02, "bobbing {lo}..{hi}");
        let eye = p.body.y + EYE;
        assert!(eye > surface + 0.3 && eye < surface + 0.8, "eye at {eye}, surface {surface}");
        // letting go of Space sinks the head under
        run(&mut p, &world, &Input::none(), 120);
        assert!(p.body.y + EYE < surface - 0.5);
    }

    #[test]
    fn space_in_shallow_water_jumps() {
        // one block of water on the floor, land one block higher around it
        let (world, t0) = pool_world(4, 41, 41);
        let mut p = Player::new(&world, world.grid.centers[t0 as usize], 41.0001);
        run(&mut p, &world, &Input::none(), 30);
        assert!(p.body.on_ground && p.body.in_water);
        let up = Input { forward: 0.0, strafe: 0.0, jump: true, down: false, sprint: false };
        let mut top = 0.0f32;
        for _ in 0..30 {
            p.update(&world, &up, DT);
            top = top.max(p.body.y);
        }
        assert!(top > 42.1, "jump from shallow water reached only {top}");
        // and walking out onto the bank with Space held works
        let mut p = Player::new(&world, world.grid.centers[t0 as usize], 41.0001);
        run_until(&mut p, &world, &walk(true, false), 300, on_top(42.0001));
        assert!((p.body.y - 42.0).abs() < 0.01 && p.body.on_ground, "layer {}", p.body.y);
    }
    #[test]
    fn tint_only_when_the_eye_is_under_the_surface() {
        use crate::world::{eye_fluid, water_flow, LAVA, WATER};
        let (mut world, t0) = pool_world(4, 41, 41);
        let mut p = Player::new(&world, world.grid.centers[t0 as usize], 41.0001);
        let eye_of = |p: &Player| p.body.y + EYE;
        // toes to waist in water (one source block, surface at 41.88)
        run(&mut p, &world, &Input::none(), 10);
        assert!(p.body.in_water);
        assert_eq!(eye_fluid(&world, t0, eye_of(&p), None), None);
        // chest deep in flowing water that only half fills the eye's block
        world.set_raw(t0, 42, water_flow(4));
        assert!(eye_of(&p) > 42.0 && eye_of(&p) < 43.0);
        assert_eq!(eye_fluid(&world, t0, eye_of(&p), None), None);
        // full water over the head
        world.set_raw(t0, 42, WATER);
        world.set_raw(t0, 43, WATER);
        assert_eq!(eye_fluid(&world, t0, eye_of(&p), None), Some(false));
        // right at the surface the previous state holds, so no flicker
        world.set_raw(t0, 43, crate::world::AIR);
        let surface = 42.88;
        for e in [surface - 0.01, surface + 0.01] {
            assert_eq!(eye_fluid(&world, t0, e, None), None);
            assert_eq!(eye_fluid(&world, t0, e, Some(false)), Some(false));
        }
        assert_eq!(eye_fluid(&world, t0, surface + 0.05, Some(false)), None);
        assert_eq!(eye_fluid(&world, t0, surface - 0.05, None), Some(false));
        // lava over the eye
        world.set_raw(t0, 42, LAVA);
        assert_eq!(eye_fluid(&world, t0, 42.5, None), Some(true));
        assert_eq!(eye_fluid(&world, t0, 42.95, None), None);
    }

    const STONE_T: u8 = crate::world::STONE;
}
