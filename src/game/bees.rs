//! Hives. Every few seconds the host looks for hives near each player and
//! lets a bee out of each one by day in fair weather, up to `BEES_OUT` at
//! a time (`mobs::bee` flies them). A bee that comes back with pollen adds
//! honey to its hive, which is kept in the hive block's state.
use super::*;
use crate::defs::creatures::{HIVES, HONEY_FULL};

/// Seconds between looks for hives.
const LOOK_EVERY: f32 = 2.0;
/// Hives this many tile steps from a player let bees out.
const NEAR: usize = 8;
/// Layers below and above a player's feet that are searched for hives.
const BELOW: i32 = 8;
const ABOVE: i32 = 12;
/// Most bees of one hive out at once.
pub(super) const BEES_OUT: usize = 3;
/// Bees stay in when the weather is wetter than this.
const FOUL: f32 = 0.35;

#[derive(Default)]
pub struct Hives {
    timer: f32,
}

pub(super) fn is_hive(b: world::Block) -> bool {
    HIVES.contains(&b)
}

/// The air cell that bees of the hive at `(t, k)` use as a door: the cell
/// below it, or else one beside it.
fn door(w: &World, (t, k): Cell) -> Option<Cell> {
    std::iter::once((t, k - 1))
        .chain(w.grid.neighbors(t).into_iter().map(|n| (n, k)))
        .find(|&(u, j)| j >= 1 && w.is_loaded(u) && w.get(u, j) == AIR)
}

impl realm::Realm {
    /// Let bees out of the hives near `players` that are in daylight.
    pub(super) fn step_hives(&mut self, players: &[&player::Body], sun: Vec3, dt: f32) {
        self.mobs.foul = self.weather.wet > FOUL;
        self.hives.timer -= dt;
        if self.hives.timer > 0.0 {
            return;
        }
        self.hives.timer = LOOK_EVERY;
        if self.mobs.foul {
            return;
        }
        let w = &self.world;
        let mut hives = Vec::new();
        for p in players {
            let y = p.y as i32;
            for t in w.grid.ring(p.tile, NEAR) {
                if !w.is_loaded(t) || w.grid.center(t).dot(sun) <= 0.1 {
                    continue;
                }
                for k in (y - BELOW).max(1)..(y + ABOVE).min(w.spec().layers - 1) {
                    if is_hive(w.get(t, k)) && !hives.contains(&(t, k)) {
                        hives.push((t, k));
                    }
                }
            }
        }
        for hive in hives {
            if self.mobs.bees_out(hive) < BEES_OUT
                && let Some(door) = door(&self.world, hive)
            {
                self.mobs.release_bee(&self.world, hive, door);
            }
        }
    }

    /// A bee went back into the hive at `(t, k)`; pollen adds honey.
    pub(super) fn bee_home(&mut self, (t, k): Cell, pollen: bool) {
        let v = self.world.voxel(t, k);
        if pollen && is_hive(v.block()) && v.state() < HONEY_FULL {
            self.world.set_edit(t, k, world::Voxel::new(v.block(), v.state() + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A survival game on flat ground at noon, with a wild hive held up in
    /// the air near the player and a sunpetal under it.
    pub(super) fn hive_game() -> (Game, Cell) {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        g.time = noon_at(g.player.up());
        let t = g.realm.world.grid.ring(g.player.body.tile, 3)[25];
        g.realm.world.set_edit(t, 104, world::WILD_HIVE);
        let flower = g.realm.world.grid.neighbors(t)[0];
        g.realm.world.set_edit(flower, 101, world::SUNPETAL);
        (g, (t, 104))
    }

    fn bees(g: &Game) -> usize {
        g.realm.mobs.list.iter().filter(|m| m.state.kind == Kind::Bee).count()
    }

    #[test]
    fn a_hive_lets_bees_out_by_day_and_not_at_night() {
        let (mut g, hive) = hive_game();
        g.time += DAY_LENGTH * 0.5;
        for _ in 0..300 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(bees(&g), 0, "no bees at night");
        g.time -= DAY_LENGTH * 0.5;
        for _ in 0..300 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert!(bees(&g) > 0, "bees come out by day");
        assert!(g.realm.mobs.bees_out(hive) <= BEES_OUT);
        g.realm.weather.set_forced(1.0);
        for _ in 0..600 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(bees(&g), 0, "rain sends them home");
    }

    #[test]
    fn bees_that_bring_pollen_home_fill_the_hive() {
        let (mut g, hive) = hive_game();
        for _ in 0..60 * 60 {
            g.update_mobs(1.0 / 60.0, false);
        }
        let honey = g.realm.world.voxel(hive.0, hive.1).state();
        assert!(honey >= 2, "honey {honey}");
        for _ in 0..60 * 120 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(g.realm.world.voxel(hive.0, hive.1).state(), HONEY_FULL, "a hive fills up and no further");
    }
}
