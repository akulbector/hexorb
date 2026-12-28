//! Rail carts: mine cart (riding for a player or creature), crate cart
//! (18-slot moving storage), and push cart (fuelled engine that pushes
//! other carts along hex rails).

mod play;

use super::*;
use crate::defs::blocks::RailKind;
use crate::net::{NetEntity, R, W};
use crate::player::Body;
use crate::world::rail;
use glam::Quat;

pub(super) const CART_KIND: u16 = 250;
pub(super) const CART_ID_BIT: u32 = 1 << 29;
pub(super) const CRATE_CART_SLOTS: usize = 18;
const EMPTY_PLAYER: u16 = u16::MAX;
const EMPTY_MOB: u32 = u32::MAX;
const CART_HALF_W: f32 = 0.42;
const CART_HEIGHT: f32 = 0.72;
const CART_MAX_SPEED: f32 = 14.0;
const CART_BOOST_SPEED: f32 = 12.5;
const CART_BOOST_MIN: f32 = 7.5;
const CART_FUEL_SPEED: f32 = 6.5;
const CART_FUEL_DURATION: f32 = 45.0;
const CART_REACH: f32 = 5.5;
const CART_COLLIDE_DIST: f32 = 1.12;
const GUEST_CART_LEAVE_LOCK: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum CartKind {
    Ride = 0,
    Crate = 1,
    Fuel = 2,
}

impl CartKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Ride),
            1 => Some(Self::Crate),
            2 => Some(Self::Fuel),
            _ => None,
        }
    }

    pub fn from_item(item: craft::Item) -> Option<Self> {
        if item == craft::RIDE_CART {
            Some(Self::Ride)
        } else if item == craft::CRATE_CART {
            Some(Self::Crate)
        } else if item == craft::FUEL_CART {
            Some(Self::Fuel)
        } else {
            None
        }
    }

    pub fn item(self) -> craft::Item {
        match self {
            Self::Ride => craft::RIDE_CART,
            Self::Crate => craft::CRATE_CART,
            Self::Fuel => craft::FUEL_CART,
        }
    }
}

pub(super) fn is_cart_fuel(item: craft::Item) -> bool {
    matches!(
        item,
        craft::PITCHCOAL
            | craft::PEAT
            | craft::PLANKS
            | craft::LOG
            | craft::DRIED_KELP
            | craft::KELP_BUNDLE
    )
}

pub(super) struct Cart {
    pub id: u32,
    pub kind: CartKind,
    pub body: Body,
    pub heading: Vec3,
    pub speed: f32,
    pub rider_player: Option<u16>,
    pub rider_mob: Option<u32>,
    pub fuel: f32,
    pub paused: bool,
    pub steer: i8,
    pub wheel: f32,
    pub pitch: f32,
}

#[derive(Default)]
pub(super) struct Carts {
    pub list: Vec<Cart>,
    next: u32,
}

#[derive(Clone, Copy)]
pub(super) struct CartPose {
    pub kind: CartKind,
    pub pos: Vec3,
    pub heading: Vec3,
    pub speed: f32,
    pub fuel: f32,
    pub pitch: f32,
    pub wheel: f32,
    pub rider_player: Option<u16>,
    pub rider_mob: Option<u32>,
    pub paused: bool,
    pub tile: u32,
}

impl CartPose {
    fn lerp(&self, b: &Self, f: f32) -> Self {
        Self {
            kind: b.kind,
            pos: self.pos.lerp(b.pos, f),
            heading: self.heading.lerp(b.heading, f).normalize_or(b.heading),
            speed: self.speed + (b.speed - self.speed) * f,
            fuel: b.fuel,
            pitch: self.pitch + (b.pitch - self.pitch) * f,
            wheel: self.wheel + (b.wheel - self.wheel) * f,
            rider_player: b.rider_player,
            rider_mob: b.rider_mob,
            paused: b.paused,
            tile: b.tile,
        }
    }
}

#[derive(Default)]
pub(super) struct CartTrack {
    buf: std::collections::VecDeque<(f64, CartPose)>,
}

impl CartTrack {
    pub fn push(&mut self, t: f64, p: CartPose) {
        if self.buf.back().is_some_and(|b| t <= b.0) {
            return;
        }
        self.buf.push_back((t, p));
        while self.buf.len() > 32 {
            self.buf.pop_front();
        }
    }

    pub fn at(&self, t: f64) -> Option<CartPose> {
        let first = self.buf.front()?;
        if t <= first.0 {
            return Some(first.1);
        }
        for (a, b) in self.buf.iter().zip(self.buf.iter().skip(1)) {
            if t >= a.0 && t < b.0 {
                let f = ((t - a.0) / (b.0 - a.0)) as f32;
                return Some(a.1.lerp(&b.1, f));
            }
        }
        self.buf.back().map(|b| b.1)
    }
}

fn edge_dir(w: &World, t: u32, e: u8) -> Vec3 {
    let c = w.grid.center(t);
    let nb = w.grid.neighbors(t);
    let idx = (e as usize).min(nb.len().saturating_sub(1));
    if let Some(&nt) = nb.get(idx) {
        (w.grid.center(nt) - c)
            .reject_from_normalized(c)
            .normalize_or(planet::tangent_frame(c).0)
    } else {
        planet::tangent_frame(c).0
    }
}

/// Find the rail layer at tile `t` closest to height `y`.
fn rail_at(w: &World, t: u32, y: f32) -> Option<i32> {
    if !w.is_loaded(t) {
        return None;
    }
    let layers = w.spec().layers;
    let base = y.floor() as i32;
    for dk in [0, -1, 1] {
        let k = base + dk;
        if (0..layers).contains(&k) && rail::is_rail(w.get(t, k)) {
            return Some(k);
        }
    }
    None
}

impl Cart {
    pub fn fix_heading(&mut self) {
        let up = self.body.dir;
        let h = self.heading - up * self.heading.dot(up);
        self.heading = if h.length_squared() < 1e-8 {
            planet::tangent_frame(up).0
        } else {
            h.normalize()
        };
    }

    /// Advance one simulation step along hex rails (or coast with gravity off-rail).
    /// Returns a detector rail cell if the cart is currently activating one.
    pub fn step(&mut self, world: &World, dt: f32) -> Option<(u32, i32)> {
        if !world.is_loaded(self.body.tile) {
            self.paused = true;
            self.body.vel = Vec3::ZERO;
            return None;
        }
        let Some(k) = rail_at(world, self.body.tile, self.body.y) else {
            self.paused = false;
            self.pitch = 0.0;
            self.speed = (self.speed * (1.0 - 6.0 * dt).max(0.0)).max(0.0);
            let q = self.body.step(
                world,
                player::Move {
                    wish_vel: self.heading * self.speed,
                    accel: 5.0,
                    gravity: 22.0,
                    jump_vy: None,
                    vy_override: None,
                },
                dt,
            );
            self.heading = q * self.heading;
            self.fix_heading();
            return None;
        };
        self.step_on_rail(world, self.body.tile, k, dt)
    }

    fn step_on_rail(&mut self, world: &World, t: u32, k: i32, dt: f32) -> Option<(u32, i32)> {
        let v = world.voxel(t, k);
        let rkind = rail::rail_kind(v.block())?;
        let detector = matches!(rkind, RailKind::Detector { .. }).then_some((t, k));
        let (ea, eb, slope) = rail::active_edges(world, t, k, v.state());
        let da = edge_dir(world, t, ea);
        let db = edge_dir(world, t, eb);
        let (entry_e, exit_e, d_in, d_out) = if self.heading.dot(db) >= self.heading.dot(da) {
            (ea, eb, -da, db)
        } else {
            (eb, ea, -db, da)
        };
        let next = rail::step_across(world, t, k, exit_e, slope);
        if let Some((nt, _)) = next
            && !world.is_loaded(nt)
        {
            self.paused = true;
            self.body.vel = Vec3::ZERO;
            return detector;
        }
        self.paused = false;

        let c = world.grid.center(t);
        let nb = world.grid.neighbors(t);
        let step_len = nb
            .get(exit_e as usize)
            .map_or(1.1, |&nt| world.spec().blocks_between(c, world.grid.center(nt)))
            .max(0.5);
        let r_k = world.spec().radius(k as f32 + 0.08);
        let offset = (self.body.dir - c).reject_from_normalized(c) * r_k;
        let axis = (d_in + d_out).normalize_or(d_out);
        let u = ((offset.dot(axis) / step_len) + 0.5).clamp(0.0, 1.0);

        self.apply_rail_forces(rkind, slope, entry_e, exit_e, dt);

        if next.is_none() && u > 0.62 && self.speed > 0.0 {
            self.speed = 0.0;
            self.body.vel = Vec3::ZERO;
            return detector;
        }

        let tangent = d_in.lerp(d_out, u).normalize_or(d_out);
        let target_y = if slope == Some(exit_e) {
            self.pitch = 0.44;
            k as f32 + 0.08 + u
        } else if slope == Some(entry_e) {
            self.pitch = -0.44;
            k as f32 + 0.08 + (1.0 - u)
        } else {
            self.pitch = 0.0;
            k as f32 + 0.08
        };

        let p0 = -d_in * (0.5 * step_len);
        let p2 = d_out * (0.5 * step_len);
        let one_u = 1.0 - u;
        let centerline = p0 * (one_u * one_u) + p2 * (u * u);
        let lateral = (centerline - offset).reject_from_normalized(tangent);
        let move_vec = tangent * (self.speed * dt) + lateral * (10.0 * dt).min(0.65);
        let move_len = move_vec.length();
        if move_len > 1e-6 {
            let move_dir = move_vec / move_len;
            let rot_axis = self.body.dir.cross(move_dir).normalize_or_zero();
            if rot_axis != Vec3::ZERO {
                let q = Quat::from_axis_angle(rot_axis, world.spec().angle(move_len));
                self.body.dir = (q * self.body.dir).normalize();
            }
        }
        let new_tile = world.grid.locate_from(self.body.dir, self.body.tile);
        if world.is_loaded(new_tile) {
            self.body.tile = new_tile;
        } else {
            self.body.dir = c;
            self.paused = true;
            self.body.vel = Vec3::ZERO;
            return detector;
        }
        self.body.y = target_y;
        self.body.vel = tangent * self.speed;
        self.body.vy = 0.0;
        self.body.on_ground = true;
        self.heading = self.heading.lerp(tangent, (12.0 * dt).min(1.0)).normalize_or(tangent);
        self.fix_heading();
        self.wheel = (self.wheel + self.speed * dt * 3.0) % std::f32::consts::TAU;
        detector
    }

    fn apply_rail_forces(&mut self, rkind: RailKind, slope: Option<u8>, entry_e: u8, exit_e: u8, dt: f32) {
        if slope == Some(exit_e) {
            self.speed -= 3.6 * dt;
            if self.speed < -0.15 && self.steer <= 0 {
                self.heading = -self.heading;
                self.speed = -self.speed;
            } else if self.speed < 0.0 {
                self.speed = 0.0;
            }
        } else if slope == Some(entry_e) {
            self.speed += 6.5 * dt;
        }
        match rkind {
            RailKind::Powered { lit: true } => {
                self.speed = self.speed.max(CART_BOOST_MIN);
                self.speed = (self.speed + 26.0 * dt).min(CART_BOOST_SPEED);
            }
            RailKind::Powered { lit: false } => {
                self.speed *= (1.0 - 9.0 * dt).max(0.0);
                if self.speed < 0.12 {
                    self.speed = 0.0;
                }
            }
            _ => {}
        }
        if self.kind == CartKind::Fuel && self.fuel > 0.0 {
            self.fuel = (self.fuel - dt).max(0.0);
            if self.speed < CART_FUEL_SPEED {
                self.speed = (self.speed + 10.0 * dt).min(CART_FUEL_SPEED);
            }
        }
        if self.rider_player.is_some() && self.steer != 0 {
            if self.steer > 0 {
                let drive = if slope == Some(exit_e) { 8.5 } else { 4.2 };
                if self.speed < 5.5 {
                    self.speed = (self.speed + drive * dt).min(5.5);
                }
            } else if self.speed > 0.4 {
                self.speed = (self.speed - 5.2 * dt).max(0.0);
            } else {
                self.heading = -self.heading;
                self.speed = 1.6;
            }
        }
        self.speed = (self.speed * (1.0 - 0.14 * dt)).clamp(0.0, CART_MAX_SPEED);
    }
}

impl Carts {
    pub fn spawn(&mut self, w: &World, kind: CartKind, dir: Vec3, y: f32, heading: Vec3) -> u32 {
        self.next = self.next.wrapping_add(1).max(1) & 0x1fff_ffff;
        let id = self.next | CART_ID_BIT;
        let mut body = Body::new(w, dir, y, CART_HALF_W, CART_HEIGHT);
        body.step_up = false;
        let mut c = Cart {
            id,
            kind,
            body,
            heading,
            speed: 0.0,
            rider_player: None,
            rider_mob: None,
            fuel: 0.0,
            paused: false,
            steer: 0,
            wheel: 0.0,
            pitch: 0.0,
        };
        c.fix_heading();
        self.list.push(c);
        id
    }

    pub fn restore(&mut self, c: Cart) {
        self.next = self.next.max(c.id & 0x1fff_ffff);
        self.list.push(c);
    }

    pub fn by_id(&self, id: u32) -> Option<&Cart> {
        self.list.iter().find(|c| c.id == id)
    }

    pub fn by_id_mut(&mut self, id: u32) -> Option<&mut Cart> {
        self.list.iter_mut().find(|c| c.id == id)
    }

    pub fn is_crate(&self, id: u32) -> bool {
        self.by_id(id).is_some_and(|c| c.kind == CartKind::Crate)
    }

    pub fn rider_cart(&self, player_id: u16) -> Option<usize> {
        self.list.iter().position(|c| c.rider_player == Some(player_id))
    }

    pub fn mob_in_cart(&self, mob_id: u32) -> bool {
        self.list.iter().any(|c| c.rider_mob == Some(mob_id))
    }

    pub fn unseat_player(&mut self, player_id: u16) -> Option<(Vec3, f32)> {
        for c in &mut self.list {
            if c.rider_player == Some(player_id) {
                c.rider_player = None;
                c.steer = 0;
                return Some((c.body.dir, c.body.y));
            }
        }
        None
    }

    pub fn ray_hit(&self, spec: &PlanetSpec, origin: Vec3, dir: Vec3, max: f32) -> Option<(u32, f32)> {
        let mut best: Option<(u32, f32)> = None;
        for c in &self.list {
            let center = c.body.world_at(spec, 0.36);
            let oc = center - origin;
            let t = oc.dot(dir);
            if t < 0.0 || t > max {
                continue;
            }
            let d2 = (oc - dir * t).length_squared();
            let rad = 0.62 * (spec.radius(c.body.y + 1.0) - spec.radius(c.body.y));
            if d2 <= rad * rad && best.is_none_or(|b| t < b.1) {
                best = Some((c.id, t));
            }
        }
        best
    }

    /// Resolve gentle cart-cart bumps and fuel-cart train pushing.
    pub fn collide_pairs(&mut self, spec: &PlanetSpec) {
        let n = self.list.len();
        for i in 0..n {
            for j in (i + 1)..n {
                if (self.list[i].body.y - self.list[j].body.y).abs() > 1.2 {
                    continue;
                }
                let dist = spec.blocks_between(self.list[i].body.dir, self.list[j].body.dir);
                if !(1e-4..CART_COLLIDE_DIST).contains(&dist) {
                    continue;
                }
                let d_ij = (self.list[j].body.dir - self.list[i].body.dir)
                    .reject_from_normalized(self.list[i].body.dir)
                    .normalize_or(self.list[i].heading);
                let vi = self.list[i].heading.dot(d_ij) * self.list[i].speed;
                let vj = self.list[j].heading.dot(d_ij) * self.list[j].speed;
                if vi > vj + 0.05 {
                    let push = vi.max(if self.list[i].kind == CartKind::Fuel && self.list[i].fuel > 0.0 {
                        CART_FUEL_SPEED
                    } else {
                        vi * 0.9
                    });
                    if self.list[j].heading.dot(d_ij) < 0.0 {
                        self.list[j].heading = d_ij;
                        self.list[j].fix_heading();
                    }
                    self.list[j].speed = self.list[j].speed.max(push).min(CART_MAX_SPEED);
                    self.list[i].speed = (self.list[i].speed * 0.85).min(self.list[j].speed);
                } else if vj < vi - 0.05 {
                    let push = (-vj).max(if self.list[j].kind == CartKind::Fuel && self.list[j].fuel > 0.0 {
                        CART_FUEL_SPEED
                    } else {
                        -vj * 0.9
                    });
                    if self.list[i].heading.dot(-d_ij) < 0.0 {
                        self.list[i].heading = -d_ij;
                        self.list[i].fix_heading();
                    }
                    self.list[i].speed = self.list[i].speed.max(push).min(CART_MAX_SPEED);
                    self.list[j].speed = (self.list[j].speed * 0.85).min(self.list[i].speed);
                }
            }
        }
    }

    pub fn mesh(&self, spec: &PlanetSpec, out: &mut Vec<mesh::Vertex>) {
        use crate::defs::looks::{HOOF, IRON_WORN};
        let tub_m = IRON_WORN;
        let rim_m = world::COFFER.material();
        let wheel_m = HOOF;
        let crate_m = world::CRATE.material();
        let furn_m = world::FURNACE.material();
        let dark_m = world::BASALT.material();
        let glow_m = world::POWERED_RAIL_LIT.material();
        for c in &self.list {
            let up = c.body.dir;
            let raw_fwd = c.heading;
            let right = raw_fwd.cross(up).normalize_or(planet::tangent_frame(up).0);
            let tilt = Quat::from_axis_angle(right, -c.pitch);
            let fwd = (tilt * raw_fwd).normalize();
            let cup = (tilt * up).normalize();
            let rad = spec.radius(c.body.y);
            let s = rad * (spec.q - 1.0);
            let base = up * rad + cup * (s * 0.16);
            mesh::push_cube(out, base, [right * (0.34 * s), cup * (0.06 * s), fwd * (0.46 * s)], tub_m);
            for side in [-1.0f32, 1.0] {
                mesh::push_cube(
                    out,
                    base + right * (side * 0.31 * s) + cup * (0.20 * s),
                    [right * (0.045 * s), cup * (0.18 * s), fwd * (0.46 * s)],
                    tub_m,
                );
                mesh::push_cube(
                    out,
                    base + fwd * (side * 0.42 * s) + cup * (0.20 * s),
                    [right * (0.34 * s), cup * (0.18 * s), fwd * (0.045 * s)],
                    rim_m,
                );
            }
            for sx in [-0.27f32, 0.27] {
                for sz in [-0.26f32, 0.26] {
                    let wp = base + right * (sx * s) + fwd * (sz * s) - cup * (0.08 * s);
                    mesh::push_cube(out, wp, [right * (0.045 * s), cup * (0.085 * s), fwd * (0.085 * s)], wheel_m);
                }
            }
            match c.kind {
                CartKind::Ride => {}
                CartKind::Crate => {
                    mesh::push_cube(
                        out,
                        base + cup * (0.30 * s),
                        [right * (0.25 * s), cup * (0.24 * s), fwd * (0.30 * s)],
                        crate_m,
                    );
                }
                CartKind::Fuel => {
                    mesh::push_cube(
                        out,
                        base + cup * (0.30 * s),
                        [right * (0.25 * s), cup * (0.25 * s), fwd * (0.30 * s)],
                        furn_m,
                    );
                    let front_m = if c.fuel > 0.0 { glow_m } else { dark_m };
                    mesh::push_cube(
                        out,
                        base + cup * (0.26 * s) + fwd * (0.31 * s),
                        [right * (0.14 * s), cup * (0.11 * s), fwd * (0.03 * s)],
                        front_m,
                    );
                }
            }
        }
    }
}

pub(super) fn cart_entity(spec: &PlanetSpec, c: &Cart) -> NetEntity {
    let mut w = W::default();
    w.u8(c.kind as u8);
    w.f32(c.speed);
    w.f32(c.fuel);
    w.f32(c.pitch);
    w.f32(c.wheel);
    w.u16(c.rider_player.unwrap_or(EMPTY_PLAYER));
    w.u32(c.rider_mob.unwrap_or(EMPTY_MOB));
    w.u8(u8::from(c.paused));
    w.u32(c.body.tile);
    NetEntity {
        id: c.id,
        kind: CART_KIND,
        pos: c.body.feet_world(spec).into(),
        heading: c.heading.into(),
        body: w.0,
    }
}

pub(super) fn read_cart_pose(e: &NetEntity) -> Option<CartPose> {
    if e.kind != CART_KIND || (e.id >> 29) != 1 {
        return None;
    }
    let mut r = R::new(&e.body);
    let kind = CartKind::from_u8(r.u8().ok()?)?;
    let speed = r.f32().ok()?;
    let fuel = r.f32().ok()?;
    let pitch = r.f32().ok()?;
    let wheel = r.f32().ok()?;
    let rp = r.u16().ok()?;
    let rm = r.u32().ok()?;
    let paused = r.u8().ok()?;
    let tile = r.u32().ok()?;
    if !r.done() || paused > 1 {
        return None;
    }
    let pos = Vec3::from(e.pos);
    let heading = Vec3::from(e.heading);
    if !pos.is_finite()
        || !heading.is_finite()
        || !speed.is_finite()
        || !fuel.is_finite()
        || !pitch.is_finite()
        || !wheel.is_finite()
        || pos.length_squared() < 1.0
        || !(0.0..=CART_MAX_SPEED + 1.0).contains(&speed)
        || !(0.0..=3600.0).contains(&fuel)
    {
        return None;
    }
    Some(CartPose {
        kind,
        pos,
        heading,
        speed,
        fuel,
        pitch: pitch.clamp(-1.0, 1.0),
        wheel,
        rider_player: (rp != EMPTY_PLAYER).then_some(rp),
        rider_mob: (rm != EMPTY_MOB).then_some(rm),
        paused: paused != 0,
        tile,
    })
}

pub(super) fn cart_from_pose(world: &World, id: u32, p: CartPose) -> Option<Cart> {
    let y = world.spec().layer_of_radius(p.pos.length());
    if !(0.0..=world.spec().fly_ceiling() + 4.0).contains(&y) {
        return None;
    }
    let mut body = Body::new_at(world, p.pos.normalize(), y, CART_HALF_W, CART_HEIGHT, p.tile);
    body.step_up = false;
    body.vel = p.heading * p.speed;
    let mut c = Cart {
        id,
        kind: p.kind,
        body,
        heading: p.heading,
        speed: p.speed,
        rider_player: p.rider_player,
        rider_mob: p.rider_mob,
        fuel: p.fuel,
        paused: p.paused,
        steer: 0,
        wheel: p.wheel,
        pitch: p.pitch,
    };
    c.fix_heading();
    Some(c)
}

pub(super) fn read_cart(world: &World, e: &NetEntity) -> Option<Cart> {
    let pose = read_cart_pose(e)?;
    cart_from_pose(world, e.id, pose)
}
