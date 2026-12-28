//! Beds. Using one makes it the player's spawn point, and at night the
//! player lies down on it. Once every surface player has been asleep
//! for a moment, the host moves time on until it is morning where each of
//! them lies; guests wake when they see the new time.
use super::*;
use crate::defs::realms::RealmId;
use crate::net::{BedResult, Msg};

/// Seconds everyone must have slept before the night is skipped.
const SLEEP_DELAY: f32 = 1.5;
/// The sun is this high (cosine) where a player lies when they wake.
const MORNING: f32 = 0.15;
/// A guest's bed must be within this many blocks of them.
const BED_REACH: f32 = 7.0;

/// The direction of the sun at time `t`.
pub(super) fn sun_at(t: f32) -> Vec3 {
    let a = t / DAY_LENGTH * std::f32::consts::TAU;
    Vec3::new(a.cos(), 0.3, a.sin()).normalize()
}

/// The direction of the moon at time `t`, and its lunar phase in `0..1`
/// (0 = new, 0.25 = first quarter, 0.5 = full, 0.75 = last quarter).
pub(super) fn moon_at(t: f32) -> (Vec3, f32) {
    let sun_a = t / DAY_LENGTH * std::f32::consts::TAU;
    // 8-day lunar cycle; offset so day 0 opens on a clearly readable gibbous phase.
    let phase = (t / (DAY_LENGTH * 8.0) + 0.38).rem_euclid(1.0);
    // Keep the moon reliably up at night with a gentle orbital wobble across the cycle.
    let wobble = (phase * std::f32::consts::TAU).sin() * 0.32;
    let a = sun_a + std::f32::consts::PI + wobble;
    let tilt = 0.26 + 0.10 * (phase * std::f32::consts::TAU).cos();
    (Vec3::new(a.cos(), tilt, a.sin()).normalize(), phase)
}

/// The first whole second after `time` when the sun is up over every
/// direction in `ups`, if that happens within a day.
fn next_morning(time: f32, ups: &[Vec3]) -> Option<f32> {
    (1..=DAY_LENGTH as u32).map(|s| time + s as f32).find(|&t| ups.iter().all(|u| u.dot(sun_at(t)) > MORNING))
}

/// The spawn point on top of bed cell `(tile, k)`: direction and layer.
fn above(world: &World, (tile, k): Cell) -> [f32; 4] {
    let d = world.grid.center(tile);
    [d.x, d.y, d.z, k as f32 + 1.01]
}

fn dark(up: Vec3, time: f32) -> bool {
    up.dot(sun_at(time)) <= 0.03
}

impl Game {
    pub(super) fn resident_bed(&self) -> Option<Cell> {
        let m = self.realm.mobs.list.get(self.target_mob?)?;
        if !m.asleep() { return None; }
        let t = m.body.tile;
        let k = m.body.y.floor() as i32;
        [k - 1, k].into_iter().find(|&y| self.realm.world.get(t, y).def().bed).map(|y| (t, y))
    }

    fn clear_bed(&mut self, (t, k): Cell, viewer: Vec3) -> bool {
        let w = &self.realm.world;
        let here = self.here();
        let mobs = &mut self.realm.mobs.list;
        let Some(i) = mobs.iter().position(|m| m.body.tile == t
            && m.state.kind.def().behaviour == crate::defs::creatures::Behaviour::Resident
            && (m.body.y - k as f32).abs() < 1.6)
            else { return true };
        // Prefer a spot to the side over the doorway in front of the player.
        let space = w.grid.neighbors(t).iter().filter_map(|&n| {
            [k, k + 1, k - 1].into_iter().find(|&y| {
                let floor = w.get(n, y - 1);
                floor.is_solid() && !floor.def().bed && !floor.def().rail
                    && w.get(n, y) == AIR && w.get(n, y + 1) == AIR
                    && !mobs.iter().any(|m| m.body.tile == n && (m.body.y - y as f32).abs() < 1.9)
                    && !(here && self.player.body.tile == n)
                    && !matches!(&self.role, Role::Host(h) if h.clients.iter().any(|c|
                        c.realm == RealmId::SURFACE && c.body.as_ref().is_some_and(|b| b.tile == n)))
            }).map(|y| (n, y))
        }).min_by(|&(a, ay), &(b, by)| {
            ay.abs_diff(k).cmp(&by.abs_diff(k)).then_with(|| {
                w.grid.center(a).dot(viewer).total_cmp(&w.grid.center(b).dot(viewer))
            })
        });
        let Some((n, y)) = space else { return false };
        let m = &mut mobs[i];
        m.body = player::Body::new(w, w.grid.center(n), y as f32, m.body.half_w, m.body.height);
        m.state.charge = 0.;
        m.state.waypoint = None;
        true
    }

    fn decide_bed(&mut self, cell: Cell, up: Vec3) -> BedResult {
        let w = &self.realm.world;
        let id = w.cell_index(cell.0, cell.1);
        let taken = self.here() && self.sleeping && self.spawn.0 == w.grid.center(cell.0)
            && self.spawn.1 == cell.1 as f32 + 1.01;
        if taken || matches!(&self.role, Role::Host(h) if h.clients.iter().any(|c| c.sleeping_at == Some(id))) {
            return BedResult::Taken;
        }
        if !dark(up, self.time) { return BedResult::Day; }
        let dir = w.grid.center(cell.0);
        if !self.creative && self.realm.mobs.list.iter().any(|m| {
            m.state.kind.hostile() && m.state.health > 0. &&
                ((m.body.dir - dir).length() * w.spec().r_sea).hypot(m.body.y - cell.1 as f32) < 8.
        }) { return BedResult::Unsafe; }
        if !self.clear_bed(cell, up) { return BedResult::Taken; }
        self.realm.courts.reserve(cell.0);
        BedResult::Sleep
    }

    pub(super) fn use_bed(&mut self, cell: Cell) {
        if self.realm.id != RealmId::SURFACE || self.sleeping { return; }
        let id = self.realm.world.cell_index(cell.0, cell.1);
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::Bed { cell: id });
            return;
        }
        let result = self.decide_bed(cell, self.player.up());
        self.bed_reply(id, result);
    }

    pub(super) fn bed_reply(&mut self, id: world::Cell, result: BedResult) {
        let w = &self.realm.world;
        let cell = w.cell_of(id);
        if self.realm.id != RealmId::SURFACE || !w.is_cell(id) || w.cell_index(cell.0, cell.1) != id { return; }
        if result == BedResult::Taken {
            self.say_failed("Bed taken");
            return;
        }
        let [x,y,z,k] = above(w, cell);
        self.spawn = (Vec3::new(x,y,z), k);
        match result {
            BedResult::Sleep => {
                self.sleeping = true;
                if !self.role.is_guest() { self.announce(format!("{} sleeps", self.name)); }
                self.slept = 0.;
                self.message.1 = 0.;
            }
            BedResult::Day => self.say_failed("Not night yet"),
            BedResult::Unsafe => self.say_failed("Not safe"),
            BedResult::Taken => unreachable!(),
        }
    }

    pub(super) fn guest_bed(&mut self, id: u16, cell: world::Cell) {
        let w = &self.realm.world;
        let at = w.cell_of(cell);
        if self.realm.id != RealmId::SURFACE || !w.is_cell(cell) || w.cell_index(at.0, at.1) != cell
            || !w.get(at.0, at.1).def().bed { return; }
        let Role::Host(h) = &self.role else { return };
        let Some(c) = h.clients.iter().find(|c| c.id == id) else { return };
        let Some(b) = &c.body else { return };
        let distance = (b.dir - w.grid.center(at.0)).length() * w.spec().r_sea;
        if c.sleeping_at.is_some() || distance.hypot(b.y - at.1 as f32) > BED_REACH { return; }
        let result = self.decide_bed(at, b.dir);
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        if result != BedResult::Taken { c.bed = Some(above(&self.realm.world, at)); }
        if result == BedResult::Sleep { c.sleeping_at = Some(cell); }
        c.conn.send(&Msg::BedReply { cell, result });
        if result == BedResult::Sleep { let name = c.name.clone(); self.announce(format!("{name} sleeps")); }
    }

    pub(super) fn guest_woke(&mut self, id: u16) {
        if let Role::Host(h) = &mut self.role && let Some(c) = h.clients.iter_mut().find(|c| c.id == id) {
            c.sleeping_at = None;
        }
    }

    pub(super) fn wake(&mut self) {
        if self.sleeping && let Role::Guest(g) = &mut self.role { g.conn.send(&Msg::Wake); }
        self.sleeping = false;
        self.slept = 0.;
    }

    pub(super) fn sleep_count(&self) -> (usize, usize) {
        let mut asleep = usize::from(self.sleeping);
        let mut total = usize::from(self.realm.id == RealmId::SURFACE);
        match &self.role {
            Role::Guest(g) => return (g.sleepers.0.max(asleep), g.sleepers.1),
            Role::Host(h) => for c in h.clients.iter().filter(|c| c.realm == RealmId::SURFACE) {
                total += 1;
                asleep += usize::from(c.sleeping_at.is_some());
            },
            Role::Single => {}
        }
        (asleep, total)
    }

    pub(super) fn update_sleep(&mut self, input: Input, dt: f32) -> Input {
        let moving = input.forward != 0. || input.strafe != 0. || input.jump;
        if self.sleeping && (moving || self.realm.id != RealmId::SURFACE || !dark(self.player.up(), self.time)) { self.wake(); }
        if !self.role.is_guest() && (self.sleeping || self.realm.id != RealmId::SURFACE) {
            let (asleep, total) = self.sleep_count();
            if asleep == total && total > 0 {
                self.slept += dt;
                if self.slept >= SLEEP_DELAY { self.skip_night(); }
            } else { self.slept = 0.; }
        }
        if self.sleeping { Input::none() } else { input }
    }

    fn skip_night(&mut self) {
        let mut ups = [Vec3::ZERO; crate::net::MAX_PLAYERS + 1];
        let mut n = 0;
        if self.sleeping { ups[0] = self.player.up(); n += 1; }
        if let Role::Host(h) = &self.role {
            for c in h.clients.iter().filter(|c| c.sleeping_at.is_some()) {
                let Some(b) = &c.body else { return };
                ups[n] = b.dir;
                n += 1;
            }
        }
        if let Some(t) = next_morning(self.time, &ups[..n]) {
            self.time = t;
            self.nights.clear();
            self.wake();
            if self.realm.weather.wet > 0.0 || self.realm.weather.storm > 0.0 || self.realm.weather.target > 0.0 {
                self.realm.weather.clear_storm();
                self.broadcast_weather();
            }
            if let Role::Host(h) = &mut self.role {
                for c in &mut h.clients { c.sleeping_at = None; }
            }
            self.smoke_note(|| format!("everyone slept: night skipped to {t:.0}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morning_comes_for_every_sleeper() {
        let ups = [Vec3::X, Vec3::new(0.7, 0.0, 0.7).normalize()];
        let night = noon_at(-Vec3::X);
        let t = next_morning(night, &ups).unwrap();
        assert!(t > night && t - night < DAY_LENGTH);
        assert!(ups.iter().all(|u| u.dot(sun_at(t)) > MORNING));
        assert!(!ups.iter().all(|u| u.dot(sun_at(t - 1.0)) > MORNING), "the first such second");
        assert_eq!(next_morning(night, &[-Vec3::Y]), None, "the sun never rises over the south pole");
    }
}

#[cfg(test)]
mod regression {
    use super::*;

    fn room() -> (Game, Cell) {
        let mut g = Game::new(World::flat(Grid::new(planet::SIZES[0].spec()), 50), GameOpts { smoke: true });
        let t = g.realm.world.grid.locate(Vec3::X);
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(t), 51.);
        let bed = (g.realm.world.grid.neighbors(t)[0], 51);
        g.realm.world.set_edit(bed.0, bed.1, world::BED);
        (g, bed)
    }

    #[test]
    fn dusk_bed() {
        let (mut g, bed) = room();
        g.time = dusk_at(g.player.up());
        let w = &g.realm.world;
        let i = g.realm.mobs.spawn(w, crate::defs::creatures::JOBS[0], w.grid.center(bed.0), 52.);
        g.use_bed(bed);
        assert!(g.sleeping);
        assert_ne!(g.realm.mobs.list[i].body.tile, bed.0);
    }

    #[test]
    fn nearby_hostiles_block_sleep_but_not_spawn() {
        let (mut g, bed) = room();
        g.time = noon_at(g.player.up()) + DAY_LENGTH * 0.5;
        let w = &g.realm.world;
        g.realm.mobs.spawn(w, Kind::Gloomstalker, g.player.up(), 51.);
        g.use_bed(bed);
        assert_eq!(g.message.0, "Not safe");
        assert_eq!(g.spawn.0, g.realm.world.grid.center(bed.0));
        assert!(!g.sleeping);
    }

    #[test]
    fn a_dyed_bed_is_slept_in_and_sets_the_spawn_point() {
        let (mut g, bed) = room();
        g.realm.world.set_edit(bed.0, bed.1, world::MINT_BED);
        g.time = dusk_at(g.player.up());
        g.target = Some((bed, None));
        g.pending_place = true;
        g.place_block();
        assert!(g.sleeping);
        assert_eq!(g.spawn, (g.realm.world.grid.center(bed.0), bed.1 as f32 + 1.01));
    }

    #[test]
    fn resident_click() {
        let (mut g, bed) = room();
        g.time = noon_at(g.player.up()) + DAY_LENGTH * 0.5;
        let w = &g.realm.world;
        let i = g.realm.mobs.spawn(w, crate::defs::creatures::JOBS[0], w.grid.center(bed.0), 52.);
        g.realm.mobs.list[i].state.charge = 1.;
        g.target_mob = Some(i);
        g.pending_place = true;
        g.place_block();
        assert!(g.sleeping);
        assert!(!g.realm.mobs.list[i].asleep());
        assert_ne!(g.realm.mobs.list[i].body.tile, bed.0);
    }
}
