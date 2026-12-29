//! Live pictures of the daywheel and the homeneedle in the hotbar, the
//! inventory and the hand. Each reading is a turn clockwise from the top
//! of the face, from 0 to 1.
//!
//! The daywheel's top half is the sky and its bottom half the ground. The
//! sun goes round it once a day at the place where the holder stands: at
//! the top at noon there, on the left at sunrise, on the right at sunset
//! and at the bottom at midnight. The moon goes round it the same way.
//!
//! The homeneedle's red tip points toward the holder's spawn point, which
//! is on the surface; the top of the face is straight ahead. The Wayglass
//! points at wells, courts and marker posts, never at the spawn point.
//! Where there is no sun or no spawn point, both spin.
use super::*;
use crate::defs::{icons, realms::RealmId};

const DAYWHEEL_SUN: [f32; 3] = [1.0, 0xe0 as f32 / 255.0, 0x40 as f32 / 255.0];
const DAYWHEEL_MOON: [f32; 3] = [0xe8 as f32 / 255.0, 0xe8 as f32 / 255.0, 0xf0 as f32 / 255.0];
const NEEDLE_TIP: [f32; 3] = [0xe0 as f32 / 255.0, 0x30 as f32 / 255.0, 0x30 as f32 / 255.0];
const NEEDLE_TAIL: [f32; 3] = [0x30 as f32 / 255.0, 0x34 as f32 / 255.0, 0x3c as f32 / 255.0];

/// Turns a second of a dial that has nothing to show.
const SPIN: f32 = 1.5;
/// Distance of the sun and moon from the daywheel's centre, in pixels.
const ORBIT: f32 = 3.7;
/// Half the length of the homeneedle's needle, in pixels.
const NEEDLE: f32 = 4.6;
const CENTRE: f32 = 7.5;

/// The turn of `dir` round the sky at `up`, 0 when it is highest there.
fn sky_turn(dir: Vec3, up: Vec3) -> f32 {
    ((dir.z.atan2(dir.x) - up.z.atan2(up.x)) / std::f32::consts::TAU).rem_euclid(1.0)
}

/// The turns of the sun and the moon at time `t` for someone at `up`.
pub(super) fn day_turns(t: f32, up: Vec3) -> [f32; 2] {
    [sky_turn(rest::sun_at(t), up), sky_turn(rest::moon_at(t).0, up)]
}

/// The turn toward `goal` for someone at `up` facing `heading`, 0 when
/// it is straight ahead and a quarter when it is to the right. None when
/// standing on it.
pub(super) fn needle_turn(goal: Vec3, up: Vec3, heading: Vec3) -> Option<f32> {
    let to = goal.reject_from_normalized(up);
    if to.length() < 1e-4 {
        return None;
    }
    let ahead = heading.reject_from_normalized(up).normalize_or_zero();
    let right = ahead.cross(up);
    Some((to.dot(right).atan2(to.dot(ahead)) / std::f32::consts::TAU).rem_euclid(1.0))
}

/// The pixel `r` from the centre at `turn`.
fn at(turn: f32, r: f32) -> (f32, f32) {
    let a = turn * std::f32::consts::TAU;
    (CENTRE + r * a.sin(), CENTRE - r * a.cos())
}

fn put(p: &mut icons::Pixels, x: f32, y: f32, c: [f32; 3]) {
    let (x, y) = (x.floor(), y.floor());
    if (0.0..16.0).contains(&x) && (0.0..16.0).contains(&y) {
        p[y as usize][x as usize] = Some(c);
    }
}

/// The daywheel face with the sun and moon at `turns`.
pub(super) fn daywheel_pixels(turns: [f32; 2]) -> icons::Pixels {
    let mut p = *icons::daywheel_face();
    for (turn, c) in [(turns[1], DAYWHEEL_MOON), (turns[0], DAYWHEEL_SUN)] {
        let (x, y) = at(turn, ORBIT);
        for (dx, dy) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
            put(&mut p, x + dx, y + dy, c);
        }
    }
    p
}

/// The homeneedle face with its needle at `turn`.
pub(super) fn homeneedle_pixels(turn: f32) -> icons::Pixels {
    let mut p = *icons::homeneedle_face();
    let (tip, tail) = (NEEDLE_TIP, NEEDLE_TAIL);
    let side = turn + 0.25;
    for i in 0..=36 {
        let r = NEEDLE * (i as f32 / 18.0 - 1.0);
        let c = if r > 0.0 { tip } else { tail };
        for w in [-0.45, 0.45] {
            let (x, y) = at(turn, r);
            let (sx, sy) = at(side, w);
            put(&mut p, x + sx - CENTRE, y + sy - CENTRE, c);
        }
    }
    p
}

impl Game {
    /// The two readings of the dial `item` held now: the sun and moon of
    /// the daywheel, or the homeneedle's tip and tail. None for other items.
    pub(super) fn dial_turns(&self, item: Item) -> Option<[f32; 2]> {
        let spin = (self.time * SPIN).rem_euclid(1.0);
        let up = self.player.up();
        if item == craft::DAYWHEEL {
            let sunny = self.realm.id.def().sky.has_sun();
            return Some(if sunny { day_turns(self.time, up) } else { [spin, (spin + 0.5) % 1.0] });
        }
        if item == craft::HOMENEEDLE {
            let home = (self.realm.id == RealmId::SURFACE).then(|| needle_turn(self.spawn.0, up, self.player.heading)).flatten();
            let turn = home.unwrap_or(spin);
            return Some([turn, (turn + 0.5) % 1.0]);
        }
        None
    }

    /// The picture of `item` with its reading now, for dials only.
    pub(super) fn live_pixels(&self, item: Item) -> Option<icons::Pixels> {
        let turns = self.dial_turns(item)?;
        Some(if item == craft::DAYWHEEL { daywheel_pixels(turns) } else { homeneedle_pixels(turns[0]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::new(World::flat(Grid::new(PlanetSpec::default_size()), 50), GameOpts { smoke: true })
    }

    /// How far apart two turns are, the short way round.
    fn apart(a: f32, b: f32) -> f32 {
        let d = (a - b).rem_euclid(1.0);
        d.min(1.0 - d)
    }

    #[test]
    fn the_daywheel_follows_the_time_of_day_where_the_holder_stands() {
        let mut g = game();
        let up = g.player.up();
        let noon = noon_at(up);
        for (after, want) in [(0.0, 0.0), (0.25, 0.25), (0.5, 0.5), (0.75, 0.75)] {
            g.time = noon + DAY_LENGTH * after;
            let [sun, moon] = g.dial_turns(craft::DAYWHEEL).unwrap();
            assert!(apart(sun, want) < 0.01, "{after} of a day after noon the sun is at {want}, not {sun}");
            // the moon is roughly opposite the sun
            assert!(apart(moon, sun) > 0.3);
        }
        // the sun is in the sky half when it is up and the ground half when it is down
        g.time = noon;
        assert!(!g.is_night());
        let p = daywheel_pixels(g.dial_turns(craft::DAYWHEEL).unwrap());
        let sun = Some(DAYWHEEL_SUN);
        let rows: Vec<usize> = (0..16).filter(|&y| p[y].contains(&sun)).collect();
        assert!(!rows.is_empty() && rows.iter().all(|&y| y < 8), "the sun is drawn in the sky at noon");
        g.time = noon + DAY_LENGTH * 0.5;
        assert!(g.is_night());
        let p = daywheel_pixels(g.dial_turns(craft::DAYWHEEL).unwrap());
        assert!((0..16).filter(|&y| p[y].contains(&sun)).all(|y| y >= 8), "the sun is under the ground at midnight");
        // the same moment reads differently on the far side of the planet
        let there = day_turns(noon, -up);
        assert!(apart(there[0], 0.5) < 0.01);
    }

    #[test]
    fn the_homeneedle_points_at_the_spawn_point() {
        let mut g = game();
        let up = g.player.up();
        let (ahead, right) = (g.player.heading, g.player.right());
        let near = |d: Vec3| (up + d * 0.2).normalize();
        for (goal, want) in [(near(ahead), 0.0), (near(right), 0.25), (near(-ahead), 0.5), (near(-right), 0.75)] {
            g.spawn.0 = goal;
            let [tip, tail] = g.dial_turns(craft::HOMENEEDLE).unwrap();
            assert!(apart(tip, want) < 0.01, "the needle turns to {want}, not {tip}");
            assert!(apart(tail, want + 0.5) < 0.01);
        }
        // pointing right, the red tip is drawn right of centre
        g.spawn.0 = near(right);
        let p = homeneedle_pixels(g.dial_turns(craft::HOMENEEDLE).unwrap()[0]);
        let red = Some(NEEDLE_TIP);
        let xs: Vec<usize> = (0..16).flat_map(|y| (0..16).filter(move |&x| p[y][x] == red)).collect();
        assert!(xs.iter().all(|&x| x >= 7) && xs.iter().any(|&x| x >= 11), "the red tip is on the right");
        // turning round turns the needle with you
        g.player.heading = -ahead;
        assert!(apart(g.dial_turns(craft::HOMENEEDLE).unwrap()[0], 0.75) < 0.01);
        assert!(g.dial_turns(craft::STONE).is_none() && g.live_pixels(craft::STONE).is_none());
    }
}
