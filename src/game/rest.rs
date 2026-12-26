//! Beds. Using one makes it the player's spawn point, and at night the
//! player lies down on it. Once every player in the game has been asleep
//! for a moment, the host moves time on until it is morning where each of
//! them lies; guests wake when they see the new time.
use super::*;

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

/// The first whole second after `time` when the sun is up over every
/// direction in `ups`, if that happens within a day.
fn next_morning(time: f32, ups: &[Vec3]) -> Option<f32> {
    (1..=DAY_LENGTH as u32).map(|s| time + s as f32).find(|&t| ups.iter().all(|u| u.dot(sun_at(t)) > MORNING))
}

/// The spawn point on top of bed cell `(tile, k)`: direction and layer.
fn above(world: &World, (tile, k): Cell) -> [f32; 4] {
    let d = world.grid.centers[tile as usize];
    [d.x, d.y, d.z, k as f32 + 1.01]
}

impl Game {
    pub(super) fn use_bed(&mut self, cell: Cell) {
        let s = above(&self.world, cell);
        let spawn = (Vec3::new(s[0], s[1], s[2]), s[3]);
        if self.spawn != spawn {
            self.spawn = spawn;
            self.say("Spawn set");
        }
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&crate::net::Msg::Bed { cell: world::cell_index(cell.0, cell.1) as u32 });
        }
        if self.is_night() {
            self.sleeping = true;
            self.slept = 0.0;
        }
    }

    /// The host checks a guest's bed is a bed and near them.
    pub(super) fn guest_bed(&mut self, id: u16, cell: u32) {
        let (tile, k) = world::cell_of(cell);
        if (tile as usize) >= self.world.grid.centers.len() || self.world.get(tile, k) != world::BED {
            return;
        }
        let s = above(&self.world, (tile, k));
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        let near = c.body.as_ref().is_some_and(|b| mobs::tangent_dist(b.dir, Vec3::new(s[0], s[1], s[2])) < BED_REACH);
        if near {
            c.bed = Some(s);
        }
    }

    /// Wake on moving, at daylight or when hurt (see `hurt`), and on the
    /// host skip the night once everyone sleeps. Returns the input to use:
    /// none while asleep.
    pub(super) fn update_sleep(&mut self, input: Input, dt: f32) -> Input {
        if !self.sleeping {
            return input;
        }
        let moving = input.forward != 0.0 || input.strafe != 0.0 || input.jump;
        if moving || !self.is_night() {
            self.sleeping = false;
            return input;
        }
        self.slept += dt;
        let mut ups = vec![self.player.up()];
        let mut all = self.slept >= SLEEP_DELAY;
        match &self.role {
            Role::Guest(_) => all = false,
            Role::Host(h) => {
                for c in &h.clients {
                    let asleep = c.last.as_ref().is_some_and(|p| p.flags >> lan::SLEEP_BIT & 1 != 0);
                    all &= asleep;
                    ups.extend(c.body.as_ref().map(|b| b.dir));
                }
            }
            Role::Single => {}
        }
        if all {
            if let Some(t) = next_morning(self.time, &ups) {
                self.time = t;
                self.sleeping = false;
                if self.smoke {
                    self.smoke_log.push(format!("everyone slept: night skipped to {t:.0}"));
                }
            }
        }
        Input::none()
    }

    /// Spawn points of every player, where hostile creatures do not appear.
    pub(super) fn homes(&self) -> Vec<Vec3> {
        let mut v = vec![self.spawn.0];
        if let Role::Host(h) = &self.role {
            v.extend(h.clients.iter().filter_map(|c| c.bed).map(|s| Vec3::new(s[0], s[1], s[2])));
        }
        v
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
        assert!(ups.iter().all(|u| u.dot(sun_at(t - 1.0)) > MORNING) == false, "the first such second");
        assert_eq!(next_morning(night, &[-Vec3::Y]), None, "the sun never rises over the south pole");
    }
}
