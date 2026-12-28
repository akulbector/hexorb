//! Movement and collision on the hexagon planet, shared by the player and mobs.
//!
//! A body has a unit direction from the planet centre and a layer coordinate
//! for its feet. Sideways distances are measured in blocks: one tile spacing
//! is 1 / r_sea radians at every depth, and a layer is as thick as a block is
//! wide, so the same physics works at every depth. Sideways motion rotates
//! the body along a great circle, so walking straight ahead goes all the way
//! around the planet.

pub mod look;
pub use look::PlayerLook;

use crate::planet::{self, tangent_frame, PlanetSpec};
use crate::world::{fluid_at, is_lava, World};
use glam::{Quat, Vec2, Vec3};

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

/// Forces and target velocity for one `Body::step`.
pub struct Move {
    pub wish_vel: Vec3,
    pub accel: f32,
    pub gravity: f32,
    pub jump_vy: Option<f32>,
    pub vy_override: Option<f32>,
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
        b.tile = if hint == planet::NONE || !world.grid.is_tile(hint) { world.grid.locate(b.dir) } else { world.grid.locate_from(b.dir, hint) };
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

    pub fn feet_world(&self, spec: &PlanetSpec) -> Vec3 {
        self.dir * spec.radius(self.y)
    }

    pub fn world_at(&self, spec: &PlanetSpec, dy: f32) -> Vec3 {
        self.dir * spec.radius(self.y + dy)
    }

    fn layer_range(&self, y: f32) -> (i32, i32) {
        (y.floor() as i32, (y + self.height - 1e-3).floor() as i32)
    }

    /// Back raised polygon of a stepped cell opposite front edge `front`.
    fn step_back_poly(poly: &[Vec2], front: usize) -> ([Vec2; 6], usize) {
        let n = poly.len();
        let f = front % n;
        let mut out = [Vec2::ZERO; 6];
        if n == 6 {
            out[0] = poly[(f + 2) % 6];
            out[1] = poly[(f + 3) % 6];
            out[2] = poly[(f + 4) % 6];
            out[3] = poly[(f + 5) % 6];
            (out, 4)
        } else {
            out[0] = (poly[(f + 1) % n] + poly[(f + 2) % n]) * 0.5;
            out[1] = poly[(f + 2) % n];
            out[2] = poly[(f + 3) % n];
            out[3] = poly[(f + 4) % n];
            out[4] = (poly[(f + 4) % n] + poly[f]) * 0.5;
            (out, 5)
        }
    }

    /// Blocking polygon for column `t` across `[y_lo, y_hi]`, or None if clear.
    /// Returns the full tile polygon if any full/lower solid blocks, or the
    /// raised half-polygon if only a step's upper tread blocks.
    fn column_block_poly(world: &World, t: u32, poly: &[Vec2], y_lo: f32, y_hi: f32) -> Option<([Vec2; 6], usize)> {
        use crate::defs::blocks::Shape;
        let k0 = y_lo.floor() as i32;
        let k1 = (y_hi - 1e-3).floor() as i32;
        let full = || {
            let mut out = [Vec2::ZERO; 6];
            out[..poly.len()].copy_from_slice(poly);
            (out, poly.len())
        };
        if world.voxel(t, k0 - 1).closed_rail() {
            return Some(full());
        }
        let mut step_hit: Option<([Vec2; 6], usize)> = None;
        for k in k0..=k1 {
            let v = world.voxel(t, k);
            let d = v.block().def();
            if !d.solid || (d.rail && !v.closed_rail()) {
                continue;
            }
            let kf = k as f32;
            match d.shape {
                Shape::Full | Shape::Pane => return Some(full()),
                Shape::Half => {
                    let (lo, hi) = match v.state() {
                        0 => (0.0, 0.5),
                        1 => (0.5, 1.0),
                        _ => (0.0, 1.0),
                    };
                    if y_hi > kf + lo + 1e-4 && y_lo < kf + hi - 1e-4 {
                        return Some(full());
                    }
                }
                Shape::Step => {
                    if y_hi > kf + 1e-4 && y_lo < kf + 0.5 - 1e-4 {
                        return Some(full());
                    }
                    if y_hi > kf + 0.5 + 1e-4 && y_lo < kf + 1.0 - 1e-4 {
                        step_hit = Some(Self::step_back_poly(poly, v.state() as usize));
                    }
                }
                Shape::Hatch => {
                    // a rigplank is always closed; its state is its reach
                    if (v.state() == 0 || !d.gate) && y_hi > kf + 0.78 + 1e-4 && y_lo < kf + 1.0 - 1e-4 {
                        return Some(full());
                    }
                }
            }
        }
        step_hit
    }

    /// Tiles near direction `dir` (its own tile and the ring around it) with
    /// their outlines projected onto the tangent plane, in block units.
    fn nearby(world: &World, dir: Vec3, tile: u32, mut f: impl FnMut(u32, &[Vec2]) -> bool) -> bool {
        let (e1, e2) = tangent_frame(dir);
        let g = &world.grid;
        let mut poly = [Vec2::ZERO; 6];
        let mut visit = |t: u32| -> bool {
            let geo = g.tile(t);
            let n = geo.sides as usize;
            for (k, p) in poly.iter_mut().enumerate().take(n) {
                *p = planet::project(g.spec.r_sea, dir, e1, e2, geo.corners[k]);
            }
            f(t, &poly[..n])
        };
        if visit(tile) {
            return true;
        }
        for nb in g.neighbors(tile) {
            if visit(nb) {
                return true;
            }
        }
        false
    }

    /// Would the body overlap a solid block at (dir, tile, y)?
    pub fn overlaps(&self, world: &World, dir: Vec3, tile: u32, y: f32) -> bool {
        let (y_lo, y_hi) = (y, y + self.height);
        let r = self.half_w;
        Self::nearby(world, dir, tile, |t, poly| {
            let Some((bp, bn)) = Self::column_block_poly(world, t, poly, y_lo, y_hi) else {
                return false;
            };
            match polygon_closest(&bp[..bn]) {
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
        let q = Quat::from_axis_angle(axis.normalize(), world.spec().angle(len));
        self.dir = (q * self.dir).normalize();
        self.vel = q * self.vel;
        self.vel -= self.dir * self.vel.dot(self.dir);
        self.tile = world.grid.locate_from(self.dir, self.tile);
        q
    }

    /// Push the body out of nearby solid columns. Returns false if it is
    /// stuck inside one.
    fn push_out(&mut self, world: &World) -> bool {
        let (y_lo, y_hi) = (self.y, self.y + self.height);
        for _ in 0..4 {
            let r = self.half_w;
            let mut push = Vec2::ZERO;
            let mut stuck = false;
            Self::nearby(world, self.dir, self.tile, |t, poly| {
                let Some((bp, bn)) = Self::column_block_poly(world, t, poly, y_lo, y_hi) else {
                    return false;
                };
                match polygon_closest(&bp[..bn]) {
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

    /// If the body is stuck inside solid blocks, move it to the nearest
    /// non-overlapping spot. Returns true if it was moved.
    pub fn unstuck(&mut self, world: &World) -> bool {
        if !world.is_loaded(self.tile) || !self.overlaps(world, self.dir, self.tile, self.y) {
            return false;
        }
        if self.push_out(world) {
            return true;
        }
        let origin_dir = self.dir;
        let origin_y = self.y;
        let base_k = origin_y.floor() as i32;
        let max_k = (world.spec().layers - 2).max(1);
        let search = |ring_r: usize, lo_k: i32, hi_k: i32| -> Option<(f32, Vec3, u32, f32)> {
            let mut best: Option<(f32, Vec3, u32, f32)> = None;
            for t in world.grid.ring(self.tile, ring_r) {
                if !world.is_loaded(t) {
                    continue;
                }
                let cdir = world.grid.center(t);
                let horiz = world.spec().blocks_between(origin_dir, cdir);
                for k in lo_k..=hi_k {
                    for cand_y in [k as f32 + 0.01, k as f32 + 0.51] {
                        let dy = cand_y - origin_y;
                        let dist = horiz.hypot(dy);
                        if best.is_some_and(|b| dist >= b.0) {
                            continue;
                        }
                        if !self.overlaps(world, cdir, t, cand_y) {
                            best = Some((dist, cdir, t, cand_y));
                        }
                    }
                }
            }
            best
        };
        let best = search(3, (base_k - 2).max(1), (base_k + 6).min(max_k))
            .or_else(|| search(6, 1, max_k))
            .or_else(|| {
                let top = (world.surface_height(self.tile) + 1).clamp(1, max_k) as f32 + 0.01;
                Some((0.0, world.grid.center(self.tile), self.tile, top))
            });
        if let Some((_, dir, tile, y)) = best {
            self.dir = dir;
            self.tile = tile;
            self.y = y;
            self.vel = Vec3::ZERO;
            self.vy = 0.0;
            self.update_fluid(world);
            return true;
        }
        false
    }

    fn step_vertical(&mut self, world: &World, dys: f32) {
        let ny = self.y + dys;
        if self.overlaps(world, self.dir, self.tile, ny) {
            if dys < 0.0 {
                self.on_ground = true;
                for snapped in [(ny * 2.0).floor() * 0.5 + 0.5 + 1e-4, ny.floor() + 1.0 + 1e-4] {
                    if !self.overlaps(world, self.dir, self.tile, snapped) && snapped <= self.y + 1e-3 {
                        self.y = snapped;
                        break;
                    }
                }
            } else {
                let top = ny + self.height;
                for snapped in [(top * 2.0).floor() * 0.5 - self.height - 1e-4, top.floor() - self.height - 1e-4] {
                    if !self.overlaps(world, self.dir, self.tile, snapped) && snapped >= self.y - 1e-3 {
                        self.y = snapped;
                        break;
                    }
                }
            }
            self.vy = 0.0;
        } else {
            self.y = ny;
        }
    }

    fn step_sideways(&mut self, world: &World, hs_now: Vec3, was_on_ground: bool) -> Quat {
        if hs_now.length_squared() <= 1e-12 {
            return Quat::IDENTITY;
        }
        let saved = (self.dir, self.tile, self.vel);
        let q = self.translate(world, hs_now);
        if !self.overlaps(world, self.dir, self.tile, self.y) {
            return q;
        }
        let grounded = was_on_ground || self.on_ground;
        let ys_half = (self.y * 2.0).floor() * 0.5 + 0.5 + 1e-4;
        if grounded
            && ys_half - self.y <= 0.55
            && !self.overlaps(world, self.dir, self.tile, ys_half)
            && !self.overlaps(world, saved.0, saved.1, ys_half)
        {
            self.y = ys_half;
            return q;
        }
        let ys = self.y.floor() + 1.0 + 1e-4;
        let can_step = self.step_up
            && grounded
            && ys - self.y < 1.05
            && !self.overlaps(world, self.dir, self.tile, ys)
            && !self.overlaps(world, saved.0, saved.1, ys);
        if can_step {
            self.y = ys;
            q
        } else if self.push_out(world) {
            Quat::from_rotation_arc(saved.0, self.dir)
        } else {
            self.dir = saved.0;
            self.tile = saved.1;
            self.vel = Vec3::ZERO;
            self.blocked = true;
            Quat::IDENTITY
        }
    }

    /// Advance by dt with gravity off (flying) or on. `mv.wish_vel` is the
    /// desired sideways velocity. Returns the total rotation applied.
    pub fn step(&mut self, world: &World, mv: Move, dt: f32) -> Quat {
        let dt = dt.min(0.05);
        let t = (mv.accel * dt).min(1.0);
        self.vel = self.vel.lerp(mv.wish_vel, t);
        self.vel -= self.dir * self.vel.dot(self.dir);
        if let Some(v) = mv.vy_override {
            self.vy = v;
        } else {
            self.vy -= mv.gravity * dt;
            if let Some(j) = mv.jump_vy {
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
            self.step_vertical(world, dys);
            let hs_now = if steps > 1 { self.vel * (dt / steps as f32) } else { hs };
            total = self.step_sideways(world, hs_now, was_on_ground) * total;
        }
        if self.y < -2.0 {
            self.y = world.spec().layers as f32;
        }
        self.y = self.y.min(world.spec().fly_ceiling());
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

    /// True when the body touches a climbable ladder or hanging rope,
    /// including stepping out through an open hatch directly above one.
    pub fn on_climb(&self, world: &World) -> bool {
        let k0 = self.y.floor() as i32;
        let k1 = (self.y + 0.9).floor() as i32;
        (k0..=k1).any(|k| {
            let v = world.voxel(self.tile, k);
            v.block().def().climb.is_some()
                || (v.block().def().shape == crate::defs::blocks::Shape::Hatch
                    && v.block().def().gate
                    && v.state() == 1
                    && world.get(self.tile, k - 1).def().climb.is_some())
        })
    }

    /// The closest column, this one or a neighbour, with a rope hanging at
    /// the feet or just below them, near enough to take hold of from the
    /// lip of its shaft.
    pub fn rope_within_reach(&self, world: &World) -> Option<u32> {
        let k = self.y.floor() as i32;
        let hanging = |n: u32| (k - 2..=k).any(|y| world.get(n, y).def().climb == Some(crate::defs::blocks::Climb::Hang));
        let distance = |n: u32| world.spec().blocks_between(self.dir, world.grid.center(n));
        world.grid.neighbors(self.tile).iter().copied().chain(std::iter::once(self.tile))
            .filter(|&n| hanging(n) && distance(n) < ROPE_REACH)
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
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
    /// smoothed eye offset in layers when stepping smoothly up half-steps
    pub step_smooth: f32,
    pub guard: crate::combat::Guard,
    /// a sailwing is worn and not worn out (the game sets this each step)
    pub can_glide: bool,
    /// gliding this step: in the air, falling, with Space held
    pub gliding: bool,
}

impl Player {
    pub fn new(world: &World, dir: Vec3, y: f32) -> Self {
        let body = Body::new(world, dir, y, PLAYER_HALF_W, PLAYER_HEIGHT);
        let (e1, _) = tangent_frame(body.dir);
        Player { body, heading: e1, pitch: 0.0, flying: false, health: 20.0, hurt_timer: 0.0, stride: 0.0, launched: false, step_smooth: 0.0, guard: Default::default(), can_glide: false, gliding: false }
    }

    pub fn up(&self) -> Vec3 {
        self.body.dir
    }

    pub fn feet_world(&self, spec: &PlanetSpec) -> Vec3 {
        self.body.feet_world(spec)
    }

    pub fn eye_world(&self, spec: &PlanetSpec) -> Vec3 {
        self.body.world_at(spec, EYE + self.step_smooth)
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

    pub fn unstuck(&mut self, world: &World) -> bool {
        let moved = self.body.unstuck(world);
        if moved {
            self.fix_heading();
        }
        moved
    }

    pub fn update(&mut self, world: &World, input: &Input, dt: f32) {
        self.update_with_effects(world, input, dt, &Default::default());
    }

    pub fn update_with_effects(&mut self, world: &World, input: &Input, dt: f32, effects: &crate::effects::Effects) {
        let b = &self.body;
        let up = b.dir;
        let mut wish = self.heading * input.forward + self.right() * input.strafe;
        if wish.length_squared() > 1.0 {
            wish = wish.normalize();
        }
        wish -= up * wish.dot(up);
        let altitude_boost = if self.flying {
            let ground = world.spec().sea_level as f32 + 10.0;
            (1.0 + ((b.y - ground).max(0.0) / 8.0)).min(40.0)
        } else {
            1.0
        };
        // a jump out of water ends at its highest point or on landing
        self.launched = self.launched && !self.flying && b.vy > 0.0 && !b.on_ground;
        let mut climbing = !self.flying && b.on_climb(world);
        // Shift on the lip of a shaft takes hold of a rope hanging in it:
        // the body moves over the shaft and starts down.
        if !self.flying && !climbing && input.down && let Some(rope) = b.rope_within_reach(world) {
            let to = world.grid.center(rope) - up;
            wish = (to - up * to.dot(up)).normalize_or_zero();
            climbing = true;
        }
        let swim = !self.flying && !climbing && !self.launched && b.swimming();
        self.gliding = self.can_glide && !self.flying && !climbing && !swim && !b.on_ground && input.jump && b.vy <= 0.0;
        // diving steeper glides faster and sinks faster
        let dive_angle = (-self.pitch).max(0.0);
        let swim_speed=if b.in_lava {1.45} else if input.sprint {3.6} else {2.7};
        let mut dive=-0.56;
        if swim && b.in_water && input.forward!=0. && !input.jump {
            let pitch=self.pitch;
            dive=input.forward*pitch.sin()*swim_speed;
            wish=(self.heading*(input.forward*pitch.cos())+self.right()*input.strafe).clamp_length_max(1.);
        }
        let (gravity, jump, over) = if self.flying {
            let v = (input.jump as i32 - input.down as i32) as f32;
            (0.0, None, Some(v * 10.0 * altitude_boost))
        } else if climbing {
            let vy = if input.jump || (input.forward > 0.1 && (self.pitch > 0.35 || b.blocked)) {
                CLIMB_UP
            } else if input.down || (input.forward > 0.1 && self.pitch < -0.35) {
                -CLIMB_DOWN
            } else {
                0.0
            };
            (0.0, None, Some(vy))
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
                let target = if input.jump { ((b.fluid_depth - FLOAT_DEPTH) * 5.0).clamp(-1.5, SWIM_UP) } else if b.in_lava {-2.} else { dive };
                let rate = if input.jump { 16.0 } else { 9.0 } * dt;
                let vy = b.vy + (target - b.vy).clamp(-rate, rate);
                (0.0, None, Some(vy.max(-swim_speed)))
            }
        } else if self.gliding {
            (0.0, None, Some((b.vy - GRAVITY * 0.12 * dt).max(-(GLIDE_SINK + 5.0 * dive_angle))))
        } else {
            let j = if input.jump && b.on_ground { Some(JUMP_VY) } else { None };
            (GRAVITY, j, None)
        };
        let b = &self.body;
        let speed = if self.flying {
            11.0 * altitude_boost * if input.sprint { 2.5 } else { 1.0 }
        } else if climbing {
            2.8
        } else if swim {
            swim_speed
        } else if self.gliding {
            GLIDE_SPEED + 7.0 * dive_angle
        } else if input.down {
            1.25
        } else if input.sprint {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };
        if self.gliding {
            // a glider always carries the player forward
            wish = (wish + self.heading * 0.7).clamp_length_max(1.0);
        }
        let accel = if self.gliding { 3.0 } else if climbing { 12.0 } else if swim {6.5} else if b.on_ground || self.flying || self.launched { 14.0 } else { 4.0 };
        let before = self.body.dir;
        let y_before = self.body.y;
        let was_ground = self.body.on_ground;
        // no automatic full-block step-up for the player: half-steps still climb smoothly
        self.body.step_up = false;
        let mut motion = Move { wish_vel: wish * speed, accel, gravity, jump_vy: jump, vy_override: over };
        if !self.flying && !self.gliding { effects.motion(&mut motion, self.body.vy); }
        let q = self.body.step(world, motion, dt);
        if !self.flying && was_ground && self.body.on_ground && !input.jump {
            let dy = self.body.y - y_before;
            if dy > 0.15 && dy <= 0.6 {
                self.step_smooth = (self.step_smooth - dy).clamp(-0.6, 0.0);
            }
        }
        self.step_smooth *= (-18.0 * dt).exp();
        if self.step_smooth.abs() < 1e-3 {
            self.step_smooth = 0.0;
        }
        if !self.flying && self.body.vy < -55.0 {
            self.body.vy = -55.0;
        }
        self.heading = q * self.heading;
        self.fix_heading();
        if self.body.on_ground && !self.flying {
            self.stride += before.angle_between(self.body.dir) * world.spec().r_sea;
        }
        self.hurt_timer = (self.hurt_timer - dt).max(0.0);
        self.guard.tick(dt);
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
        let ahead = (Quat::from_axis_angle(axis, world.spec().angle(m.length())) * b.dir).normalize();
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
/// Layers per second a sailwing sinks in level flight, and its speed in
/// blocks per second.
pub const GLIDE_SINK: f32 = 2.4;
pub const GLIDE_SPEED: f32 = 8.5;
pub const WALK_SPEED: f32 = 4.3;
pub const SPRINT_SPEED: f32 = WALK_SPEED * 1.3;
/// Jump speed on land: the feet rise about 1.3 blocks.
pub const JUMP_VY: f32 = 8.6;
/// Depth at which a body holding Space floats: the eye is about half a
/// block above the surface.
pub const FLOAT_DEPTH: f32 = 1.1;
pub const SWIM_UP: f32 = 3.5;
pub const CLIMB_UP: f32 = 3.8;
pub const CLIMB_DOWN: f32 = 3.6;
/// Blocks from the body to the middle of a column with a rope in it for
/// Shift to take hold of the rope.
pub const ROPE_REACH: f32 = 1.3;
/// Standing in water shallower than this, Space is an ordinary jump.
pub const SHALLOW_JUMP_DEPTH: f32 = 1.3;
/// Highest ledge a swimmer can climb out onto, above the feet and above the
/// water surface.
pub const MAX_EXIT_RISE: f32 = 2.7;
pub const MAX_EXIT_ABOVE_SURFACE: f32 = 1.35;

#[cfg(test)]
mod tests;
