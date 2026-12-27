//! Craftable water raft entity.
//!
//! A raft is a lashed hexagonal timber platform that floats on water, carries
//! up to two players (driver in seat 0, passenger in seat 1), moves faster
//! than swimming, syncs to LAN guests as a `NetEntity` (`RAFT_KIND = 253`),
//! saves with the realm's entities, and breaks back into a `craft::RAFT` item.

use super::*;
use crate::net::{Msg, NetEntity, RaftAction, R, W};
use crate::player::Body;
use glam::Quat;

pub(super) const RAFT_KIND: u16 = 253;
pub(super) const RAFT_ID_BIT: u32 = 1 << 30;
const EMPTY_SEAT: u16 = u16::MAX;
const RAFT_HALF_W: f32 = 0.65;
const RAFT_HEIGHT: f32 = 0.45;
pub(super) const RAFT_WATER_SPEED: f32 = 8.2;
const RAFT_REVERSE_SPEED: f32 = 3.5;
const RAFT_LAND_SPEED: f32 = 1.8;
const RAFT_TURN_RATE: f32 = 2.0;
const RAFT_REACH: f32 = 5.0;

pub(super) struct Raft {
    pub id: u32,
    pub body: Body,
    pub heading: Vec3,
    /// Player ids seated on this raft (0 = local/host, 1.. = LAN guests).
    pub riders: [Option<u16>; 2],
    pub paddle: f32,
    /// Latest steering command from seat 0 driver (forward -1..=1, turn -1..=1).
    pub steer: (i8, i8),
}

#[derive(Default)]
pub(super) struct Rafts {
    pub list: Vec<Raft>,
    next: u32,
}

impl Raft {
    /// World-space seat position for seat 0 (front driver) or seat 1
    /// (passenger). The passenger sits behind and to the left, away from
    /// the oar, so the driver's shoulders do not block their view ahead.
    pub fn seat_dir(&self, spec: &PlanetSpec, seat: usize) -> Vec3 {
        let (ahead, right) = if seat == 0 { (0.12, 0.) } else { (-0.3, -0.5) };
        let m = self.heading * ahead + self.heading.cross(self.body.dir) * right;
        let len = m.length();
        if len < 1e-5 {
            return self.body.dir;
        }
        let axis = self.body.dir.cross(m / len).normalize_or_zero();
        if axis == Vec3::ZERO {
            return self.body.dir;
        }
        (Quat::from_axis_angle(axis, spec.angle(len)) * self.body.dir).normalize()
    }

    pub fn fix_heading(&mut self) {
        let up = self.body.dir;
        let h = self.heading - up * self.heading.dot(up);
        self.heading = if h.length_squared() < 1e-8 { planet::tangent_frame(up).0 } else { h.normalize() };
    }

    pub fn step(&mut self, world: &World, wind: Vec3, dt: f32) {
        let (fwd, turn) = if self.riders[0].is_some() { self.steer } else { (0, 0) };
        if turn != 0 {
            let q = Quat::from_axis_angle(self.body.dir, -(turn as f32) * RAFT_TURN_RATE * dt);
            self.heading = q * self.heading;
            self.fix_heading();
        }
        let water_here = water_surface_at(world, self.body.tile, self.body.y);
        let on_water = water_here.is_some();
        let speed = if on_water {
            if fwd >= 0 { RAFT_WATER_SPEED } else { RAFT_REVERSE_SPEED }
        } else {
            RAFT_LAND_SPEED
        };
        let mut wish = self.heading * (fwd as f32 * speed);
        if on_water && wind.length_squared() > 1e-6 {
            // Project wind onto local tangent plane and gently push floating rafts.
            let tang = wind - self.body.dir * wind.dot(self.body.dir);
            wish += tang * 1.45;
        }
        let (gravity, vy_override) = if let Some(surf) = water_here {
            let target_y = surf - 0.14;
            let vy = ((target_y - self.body.y) * 9.0).clamp(-4.0, 5.0);
            (0.0, Some(vy))
        } else {
            (22.0, None)
        };
        let accel = if on_water { 5.5 } else { 8.0 };
        let q = self.body.step(world, player::Move { wish_vel: wish, accel, gravity, jump_vy: None, vy_override }, dt);
        self.heading = q * self.heading;
        self.fix_heading();
        let spd = self.body.vel.length();
        if spd > 0.25 || turn != 0 {
            self.paddle = (self.paddle + dt * (2.5 + spd * 0.7)) % std::f32::consts::TAU;
        }
    }
}

/// Water surface layer at or just below `y` in column `tile`, if the raft floats on water.
fn water_surface_at(w: &World, tile: u32, y: f32) -> Option<f32> {
    for dy in [0.25, -0.25, -0.75] {
        if let Some((lava, surf)) = world::fluid_at(w, tile, y + dy)
            && !lava
        {
            return Some(surf);
        }
    }
    None
}

impl Rafts {
    pub fn spawn(&mut self, w: &World, dir: Vec3, y: f32, heading: Vec3) -> u32 {
        self.next = self.next.wrapping_add(1).max(1) & 0x3fff_ffff;
        let id = self.next | RAFT_ID_BIT;
        let mut body = Body::new(w, dir, y, RAFT_HALF_W, RAFT_HEIGHT);
        body.step_up = false;
        let mut r = Raft { id, body, heading, riders: [None, None], paddle: 0.0, steer: (0, 0) };
        r.fix_heading();
        self.list.push(r);
        id
    }

    pub fn restore(&mut self, r: Raft) {
        self.next = self.next.max(r.id & 0x3fff_ffff);
        self.list.push(r);
    }

    pub fn by_id_mut(&mut self, id: u32) -> Option<&mut Raft> {
        self.list.iter_mut().find(|r| r.id == id)
    }

    pub fn rider_seat(&self, player_id: u16) -> Option<(usize, usize)> {
        for (i, r) in self.list.iter().enumerate() {
            for (s, &who) in r.riders.iter().enumerate() {
                if who == Some(player_id) {
                    return Some((i, s));
                }
            }
        }
        None
    }

    pub fn unseat(&mut self, player_id: u16) -> Option<Vec3> {
        for r in &mut self.list {
            for s in &mut r.riders {
                if *s == Some(player_id) {
                    *s = None;
                    if r.riders[0].is_none() {
                        r.steer = (0, 0);
                    }
                    return Some(r.body.dir);
                }
            }
        }
        None
    }

    pub fn ray_hit(&self, spec: &PlanetSpec, origin: Vec3, dir: Vec3, max: f32) -> Option<(u32, f32)> {
        let mut best: Option<(u32, f32)> = None;
        for r in &self.list {
            let center = r.body.world_at(spec, 0.22);
            let oc = center - origin;
            let t = oc.dot(dir);
            if t < 0.0 || t > max {
                continue;
            }
            let d2 = (oc - dir * t).length_squared();
            let rad = 0.85 * (spec.radius(r.body.y + 1.0) - spec.radius(r.body.y));
            if d2 <= rad * rad && best.is_none_or(|b| t < b.1) {
                best = Some((r.id, t));
            }
        }
        best
    }

    pub fn mesh(&self, spec: &PlanetSpec, out: &mut Vec<mesh::Vertex>) {
        use crate::defs::looks::HOOF;
        for r in &self.list {
            let up = r.body.dir;
            let fwd = r.heading;
            let right = fwd.cross(up).normalize_or(planet::tangent_frame(up).0);
            let rad = spec.radius(r.body.y);
            let s = rad * (spec.q - 1.0);
            let base = up * rad + up * (s * 0.14);
            let log_m = world::LOG.material();
            let deck_m = world::PLANKS.material();
            // Hexagonal timber raft deck: three crossing log sets at 60-degree offsets.
            for (dx, len, m) in [(-0.44, 0.56, log_m), (-0.22, 0.72, deck_m), (0.0, 0.82, log_m), (0.22, 0.72, deck_m), (0.44, 0.56, log_m)] {
                let p = base + right * (dx * s);
                mesh::push_cube(out, p, [right * (0.105 * s), up * (0.10 * s), fwd * (len * s)], m);
            }
            // Cross lashings tying the hexagonal logs together.
            for df in [-0.34, 0.34] {
                let p = base + fwd * (df * s) + up * (0.06 * s);
                mesh::push_cube(out, p, [right * (0.52 * s), up * (0.045 * s), fwd * (0.055 * s)], HOOF);
            }
            // Raised prow block and stern bench.
            mesh::push_cube(out, base + fwd * (0.68 * s) + up * (0.10 * s), [right * (0.24 * s), up * (0.09 * s), fwd * (0.12 * s)], deck_m);
            mesh::push_cube(out, base - fwd * (0.42 * s) + up * (0.13 * s), [right * (0.36 * s), up * (0.06 * s), fwd * (0.12 * s)], deck_m);
            // Side steering oar sweeping with `paddle`.
            let swing = r.paddle.sin() * 0.25;
            let oar_dir = (fwd * swing + right * 0.55 - up * 0.35).normalize();
            let oar_side = oar_dir.cross(up).normalize_or(fwd);
            let oar_up = oar_side.cross(oar_dir).normalize_or(up);
            let oar_pos = base + right * (0.62 * s) + up * (0.08 * s) + fwd * (swing * 0.25 * s);
            mesh::push_cube(out, oar_pos, [oar_dir * (0.52 * s), oar_up * (0.03 * s), oar_side * (0.04 * s)], HOOF);
        }
    }
}

pub(super) fn raft_entity(spec: &PlanetSpec, r: &Raft) -> NetEntity {
    let mut w = W::default();
    w.f32(r.paddle);
    w.u16(r.riders[0].unwrap_or(EMPTY_SEAT));
    w.u16(r.riders[1].unwrap_or(EMPTY_SEAT));
    w.u32(r.body.tile);
    NetEntity {
        id: r.id,
        kind: RAFT_KIND,
        pos: r.body.feet_world(spec).into(),
        heading: r.heading.into(),
        body: w.0,
    }
}

pub(super) fn read_raft(world: &World, e: &NetEntity) -> Option<Raft> {
    if e.kind != RAFT_KIND || (e.id >> 30) != 1 {
        return None;
    }
    let mut r = R::new(&e.body);
    let paddle = r.f32().ok()?;
    let s0 = r.u16().ok()?;
    let s1 = r.u16().ok()?;
    let hint = r.u32().ok()?;
    let pos = Vec3::from(e.pos);
    let heading = Vec3::from(e.heading);
    if !pos.is_finite() || !heading.is_finite() || !paddle.is_finite() || pos.length_squared() < 1.0 {
        return None;
    }
    let y = world.spec().layer_of_radius(pos.length());
    if !(0.0..=world.spec().fly_ceiling() + 4.0).contains(&y) {
        return None;
    }
    let mut body = Body::new_at(world, pos.normalize(), y, RAFT_HALF_W, RAFT_HEIGHT, hint);
    body.step_up = false;
    let seat = |v: u16| (v != EMPTY_SEAT).then_some(v);
    let mut raft = Raft {
        id: e.id,
        body,
        heading,
        riders: [seat(s0), seat(s1)],
        paddle,
        steer: (0, 0),
    };
    raft.fix_heading();
    Some(raft)
}

impl Game {
    pub(super) fn local_player_id(&self) -> u16 {
        match &self.role {
            Role::Guest(g) => g.id,
            _ => 0,
        }
    }

    pub(super) fn riding_raft(&self) -> bool {
        let pid = self.local_player_id();
        self.realm.rafts.rider_seat(pid).is_some()
    }

    pub(super) fn leave_raft(&mut self) {
        let pid = self.local_player_id();
        if let Role::Guest(g) = &mut self.role {
            if self.realm.rafts.unseat(pid).is_some() {
                g.conn.send(&Msg::RaftAction { action: RaftAction::Leave });
                self.player.body.y += 0.55;
            }
            return;
        }
        if self.realm.rafts.unseat(pid).is_some() {
            self.player.body.y += 0.55;
        }
    }

    pub(super) fn use_raft(&mut self) -> bool {
        let held = self.held();
        // Right-clicking water while holding a raft item places a new raft.
        if held == craft::RAFT {
            let b = &self.player.body;
            let reach = 6.0 * (self.realm.world.spec().radius(b.y + 1.0) - self.realm.world.spec().radius(b.y));
            let hit = actions::trace(
                &self.realm.world,
                self.player.eye_world(self.realm.world.spec()),
                self.player.look_dir(),
                reach,
                b.tile,
                true,
            )
            .map(|v| v.0);
            let Some((t, k)) = hit else {
                self.say_failed("Place on water");
                return true;
            };
            if !is_water(self.realm.world.get(t, k)) || self.realm.world.get(t, k + 1).is_solid() {
                self.say_failed("Place on water");
                return true;
            }
            if let Role::Guest(g) = &mut self.role {
                let cell = self.realm.world.cell_index(t, k);
                g.conn.send(&Msg::RaftAction { action: RaftAction::Place { cell, slot: self.hotbar as u8 } });
                return true;
            }
            if self.creative || self.inv.take_from_slot(self.hotbar, 1).is_some() {
                let dir = self.realm.world.grid.center(t);
                self.realm.rafts.spawn(&self.realm.world, dir, k as f32 + 0.85, self.player.heading);
                self.audio.play(Sfx::Place);
                self.hand_swing = 0.01;
            }
            return true;
        }
        // Right-clicking a targeted raft boards it.
        if let Some(id) = self.target_raft {
            if self.riding_raft() {
                return true;
            }
            if let Role::Guest(g) = &mut self.role {
                g.conn.send(&Msg::RaftAction { action: RaftAction::Board { id } });
                return true;
            }
            let pid = self.local_player_id();
            if let Some(r) = self.realm.rafts.by_id_mut(id) {
                for seat in &mut r.riders {
                    if seat.is_none() {
                        *seat = Some(pid);
                        self.player.flying = false;
                        self.audio.play(Sfx::Place);
                        break;
                    }
                }
            }
            return true;
        }
        false
    }

    pub(super) fn break_raft(&mut self, id: u32) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RaftAction { action: RaftAction::Break { id } });
            return;
        }
        let Some(pos) = self.realm.rafts.list.iter().position(|r| r.id == id) else { return };
        let r = self.realm.rafts.list.remove(pos);
        if !self.creative {
            let at = r.body.world_at(self.realm.world.spec(), 0.5);
            let d = self.realm.drops.spawn(&self.realm.world, at, craft::Stack::new(craft::RAFT, 1).unwrap());
            d.body.vy = 4.0;
        }
        self.audio.play(Sfx::Break(world::Sound::Wood.brightness()));
    }

    pub(super) fn step_riding_player(&mut self, input: &Input, dt: f32) -> bool {
        let pid = self.local_player_id();
        let Some((ri, seat)) = self.realm.rafts.rider_seat(pid) else { return false };
        if input.down || input.jump {
            let hop = input.jump;
            self.leave_raft();
            if hop {
                self.player.body.vy = player::JUMP_VY * 0.75;
            }
            return true;
        }
        let fwd = if input.forward > 0.1 { 1i8 } else if input.forward < -0.1 { -1 } else { 0 };
        let turn = if input.strafe > 0.1 { 1i8 } else if input.strafe < -0.1 { -1 } else { 0 };
        if seat == 0 {
            self.realm.rafts.list[ri].steer = (fwd, turn);
            if let Role::Guest(g) = &mut self.role
                && self.sim_steps.is_multiple_of(lan::SEND_EVERY)
            {
                let id = self.realm.rafts.list[ri].id;
                g.conn.send(&Msg::RaftAction { action: RaftAction::Steer { id, forward: fwd, turn } });
            }
            if turn != 0 {
                let q = Quat::from_axis_angle(self.player.up(), -(turn as f32) * RAFT_TURN_RATE * dt);
                self.player.heading = q * self.player.heading;
                self.player.fix_heading();
            }
        }
        // Seat the player smoothly onto the raft deck.
        let r = &self.realm.rafts.list[ri];
        let seat_dir = r.seat_dir(self.realm.world.spec(), seat);
        self.player.body.dir = seat_dir;
        self.player.body.tile = self.realm.world.grid.locate_from(seat_dir, self.player.body.tile);
        self.player.body.y = r.body.y + 0.28;
        self.player.body.vel = r.body.vel;
        self.player.body.vy = 0.0;
        self.player.body.on_ground = true;
        self.player.body.in_water = false;
        self.player.body.fluid_depth = 0.0;
        self.player.fix_heading();
        self.player.hurt_timer = (self.player.hurt_timer - dt).max(0.0);
        self.player.guard.tick(dt);
        true
    }

    pub(super) fn update_rafts(&mut self, dt: f32) {
        let has_weather = self.realm.id.def().weather;
        let wind_at = |world: &World, weather: &world::weather::Weather, r: &Raft| -> Vec3 {
            if !has_weather {
                return Vec3::ZERO;
            }
            let lw = weather.sample(r.body.dir, world.biome(r.body.tile), r.body.y.floor() as i32, world.spec().sea_level);
            // Only noticeable wind gusts push the raft.
            let gust = ((lw.wind_strength - 0.35) / 0.65).clamp(0.0, 1.0);
            lw.wind_dir * gust
        };
        if self.role.is_guest() {
            // Predict only the raft this guest is driving for smooth motion.
            let pid = self.local_player_id();
            if let Some((ri, 0)) = self.realm.rafts.rider_seat(pid) {
                let wind = wind_at(&self.realm.world, &self.realm.weather, &self.realm.rafts.list[ri]);
                self.realm.rafts.list[ri].step(&self.realm.world, wind, dt);
            }
            return;
        }
        for r in &mut self.realm.rafts.list {
            let wind = wind_at(&self.realm.world, &self.realm.weather, r);
            r.step(&self.realm.world, wind, dt);
        }
    }

    pub(super) fn host_raft_action(&mut self, id: u16, action: RaftAction) {
        if self.host_cart_action(id, action) || self.host_mount_action(id, action) {
            return;
        }
        let world = &self.realm.world;
        match action {
            RaftAction::Place { cell, slot } => {
                if !world.is_cell(cell) || slot as usize >= craft::HOTBAR_SLOTS {
                    return;
                }
                let (t, k) = world.cell_of(cell);
                if !is_water(world.get(t, k)) || world.get(t, k + 1).is_solid() {
                    return;
                }
                let Role::Host(h) = &mut self.role else { return };
                let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
                let near = c.body.as_ref().is_some_and(|b| world.spec().blocks_between(b.dir, world.grid.center(t)) < 8.0);
                let heading = c.last.as_ref().map_or(Vec3::X, |p| Vec3::from(p.heading));
                if near
                    && c.inv.hotbar_item(slot as usize) == craft::RAFT
                    && (self.creative || c.inv.take_from_slot(slot as usize, 1).is_some())
                {
                    let dir = world.grid.center(t);
                    self.realm.rafts.spawn(world, dir, k as f32 + 0.85, heading);
                    c.sync_inventory();
                }
            }
            RaftAction::Board { id: rid } => {
                let Role::Host(h) = &self.role else { return };
                let Some(body) = h.clients.iter().find(|c| c.id == id).and_then(|c| c.body.as_ref()) else { return };
                let Some(r) = self.realm.rafts.by_id_mut(rid) else { return };
                if world.spec().blocks_between(body.dir, r.body.dir) > RAFT_REACH + 2.0 {
                    return;
                }
                if self.realm.rafts.rider_seat(id).is_some() {
                    return;
                }
                let Some(r) = self.realm.rafts.by_id_mut(rid) else { return };
                for seat in &mut r.riders {
                    if seat.is_none() {
                        *seat = Some(id);
                        break;
                    }
                }
            }
            RaftAction::Leave => {
                self.realm.rafts.unseat(id);
            }
            RaftAction::Steer { id: rid, forward, turn } => {
                if let Some(r) = self.realm.rafts.by_id_mut(rid)
                    && r.riders[0] == Some(id)
                {
                    r.steer = (forward.clamp(-1, 1), turn.clamp(-1, 1));
                }
            }
            RaftAction::Leap { .. } => {}
            RaftAction::Break { id: rid } => {
                let Role::Host(h) = &self.role else { return };
                let Some(body) = h.clients.iter().find(|c| c.id == id).and_then(|c| c.body.as_ref()) else { return };
                let Some(pos) = self.realm.rafts.list.iter().position(|r| r.id == rid) else { return };
                if world.spec().blocks_between(body.dir, self.realm.rafts.list[pos].body.dir) > RAFT_REACH + 2.0 {
                    return;
                }
                self.break_raft(rid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water_game() -> (Game, u32) {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::new(40)), 50);
        let t = w.grid.locate(Vec3::new(0.2, 0.8, 0.5).normalize());
        for tile in w.grid.ring(t, 12) {
            w.set_edit(tile, 49, world::WATER);
            w.set_edit(tile, 50, world::WATER);
        }
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(t), 51.01);
        (g, t)
    }

    #[test]
    fn raft_floats_steers_faster_than_swimming_saves_and_breaks_to_item() {
        let (mut g, t) = water_game();
        let dir = g.realm.world.grid.center(t);
        let id = g.realm.rafts.spawn(&g.realm.world, dir, 50.85, g.player.heading);
        // Board seat 0 and steer forward on water.
        g.realm.rafts.by_id_mut(id).unwrap().riders[0] = Some(0);
        let start = g.realm.rafts.list[0].body.dir;
        for _ in 0..90 {
            let inp = Input { forward: 1.0, ..Input::none() };
            assert!(g.step_riding_player(&inp, STEP));
            g.update_rafts(STEP);
        }
        let r = &g.realm.rafts.list[0];
        let dist = g.realm.world.spec().blocks_between(start, r.body.dir);
        // 1.5 s at ~8.2 blocks/s covers well over normal swim speed (2.7 * 1.5 = 4.05).
        assert!(dist > 8.0, "raft should travel faster than swimming, moved {dist} blocks");
        assert!(!g.player.body.in_water, "raft keeps rider dry");
        // Second seat accepts another rider.
        let r_mut = g.realm.rafts.by_id_mut(id).unwrap();
        r_mut.riders[1] = Some(2);
        let ent = raft_entity(g.realm.world.spec(), r_mut);
        let back = read_raft(&g.realm.world, &ent).unwrap();
        assert_eq!(back.riders, [Some(0), Some(2)]);
        // Dismount with Shift, then break back into item.
        let dis = Input { down: true, ..Input::none() };
        assert!(g.step_riding_player(&dis, STEP));
        assert!(!g.riding_raft());
        g.break_raft(id);
        assert!(g.realm.rafts.list.is_empty());
        assert_eq!(g.realm.drops.list[0].state.stack, craft::Stack::new(craft::RAFT, 1).unwrap());
    }

    #[test]
    fn the_passenger_sits_beside_the_drivers_line_of_sight() {
        let (g, t) = water_game();
        let spec = g.realm.world.spec();
        let dir = g.realm.world.grid.center(t);
        let mut rafts = Rafts::default();
        let id = rafts.spawn(&g.realm.world, dir, 50.85, g.player.heading);
        let r = rafts.by_id_mut(id).unwrap();
        let (driver, passenger) = (r.seat_dir(spec, 0), r.seat_dir(spec, 1));
        let gap = (passenger - driver) * spec.r_sea;
        let side = gap.reject_from(r.heading).reject_from(r.body.dir).length();
        assert!(side >= 0.49, "passenger only {side} blocks to the side");
        assert!(gap.dot(r.heading) < 0., "passenger sits behind the driver");
        assert!(spec.blocks_between(passenger, r.body.dir) < RAFT_HALF_W, "passenger stays on the deck");
    }

    #[test]
    fn malformed_raft_entities_are_rejected() {
        let (g, _) = water_game();
        for bad in [
            NetEntity { id: RAFT_ID_BIT | 1, kind: RAFT_KIND, pos: [f32::NAN; 3], heading: [1.0, 0.0, 0.0], body: vec![0; 12] },
            NetEntity { id: 1, kind: RAFT_KIND, pos: [0.0, 140.0, 0.0], heading: [1.0, 0.0, 0.0], body: vec![0; 12] },
            NetEntity { id: RAFT_ID_BIT | 1, kind: RAFT_KIND, pos: [0.0, 140.0, 0.0], heading: [1.0, 0.0, 0.0], body: vec![0; 4] },
        ] {
            assert!(read_raft(&g.realm.world, &bad).is_none());
        }
    }
}
