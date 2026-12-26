//! Where and when creatures appear. Each player gets their own share:
//! the caps count only creatures within `DESPAWN_DIST` of the player whose
//! turn it is, so players far apart each have a full set and players
//! together share one. Hostile creatures never appear in daylight on the
//! surface, near a block that gives light, near a player's spawn point or
//! while `Spawning::hostile` is off (the first day of a new world).
use super::*;

/// Creatures a player can have around them.
pub const MAX_MOBS: usize = 14;
/// Hostile creatures a player can have around them, counted in `MAX_MOBS`.
pub const MAX_HOSTILE: usize = 6;
/// Creatures farther than this from every player are removed.
pub const DESPAWN_DIST: f32 = 72.0;
/// No hostile creature appears within this many blocks of a light.
pub const LIGHT_CLEAR: i32 = 8;
/// No hostile creature appears within this many blocks of a spawn point.
pub const HOME_CLEAR: f32 = 24.0;

/// What may spawn this step.
pub struct Spawning<'a> {
    pub on: bool,
    pub hostile: bool,
    /// players' spawn points, as directions from the planet centre
    pub homes: &'a [Vec3],
}

#[cfg(test)]
impl Spawning<'static> {
    pub const OFF: Spawning<'static> = Spawning { on: false, hostile: false, homes: &[] };
    pub const ALL: Spawning<'static> = Spawning { on: true, hostile: true, homes: &[] };
}

/// True if a block that gives light (a lamp, not lava) is within
/// `LIGHT_CLEAR` blocks of layer `k` above tile `t`.
pub fn near_light(world: &World, t: u32, k: i32) -> bool {
    world.grid.ring(t, LIGHT_CLEAR as usize).into_iter().any(|n| {
        (k - LIGHT_CLEAR / 2..=k + LIGHT_CLEAR / 2).any(|j| {
            let d = world.get(n, j).def();
            d.light > 0 && d.fluid.is_none()
        })
    })
}

impl Mobs {
    fn count_near(&self, spec: &PlanetSpec, dir: Vec3, hostile: bool) -> usize {
        self.list
            .iter()
            .filter(|m| m.state.kind.hostile() == hostile && spec.blocks_between(m.body.dir, dir) <= DESPAWN_DIST)
            .count()
    }

    /// Try to place creatures somewhere 18-40 blocks from `player`. `safe`
    /// is true while the player has respawn safety left.
    pub(super) fn try_spawn(&mut self, world: &World, player: &Body, sun: Vec3, rules: &Spawning, safe: bool) {
        let ang = self.rand() * std::f32::consts::TAU;
        let dist = 18.0 + self.rand() * 22.0;
        let (e1, e2) = tangent_frame(player.dir);
        let axis = player.dir.cross(e1 * ang.cos() + e2 * ang.sin()).normalize();
        let dir = Quat::from_axis_angle(axis, dist / world.spec().r_sea) * player.dir;
        let t = world.grid.locate(dir);
        let underground = player.y < world.surface_height(world.grid.locate(player.dir)) as f32 - 6.0;
        let hostile = dir.dot(sun) < -0.05 || underground;
        let (cap, room) = if hostile {
            (MAX_HOSTILE, rules.hostile && !safe && !rules.homes.iter().any(|&h| world.spec().blocks_between(h, dir) < HOME_CLEAR))
        } else {
            (MAX_MOBS - MAX_HOSTILE, true)
        };
        let have = self.count_near(world.spec(), player.dir, hostile);
        if !room || have >= cap {
            return;
        }
        let habitat = if hostile { Habitat::NightOrCave } else { Habitat::DayGrass };
        let biome = world.biome(t);
        let mut candidates = Kind::ALL
            .iter()
            .copied()
            .filter(|k| k.def().habitat == habitat && (underground || k.def().biomes.is_empty() || k.def().biomes.contains(&biome)));
        let count = candidates.clone().count();
        if count == 0 {
            return;
        }
        let index = (self.rand() * count as f32) as usize;
        let Some(kind) = candidates.nth(index) else { return };
        let floor = |s: u32| if underground { cave_floor(world, s, player.y as i32) } else { open_ground(world, s) };
        let Some(y) = floor(t) else { return };
        if hostile && near_light(world, t, y as i32) {
            return;
        }
        // a group stands on the chosen tile and the level ones around it
        let (least, most) = kind.def().group;
        let n = (least + (self.rand() * (most - least + 1) as f32) as usize).min(cap - have);
        let spots = std::iter::once(t).chain(world.grid.neighbors(t));
        let level = spots.filter_map(|s| floor(s).filter(|f| (f - y).abs() < 1.5).map(|f| (s, f)));
        for (spot, at) in level.take(n).collect::<Vec<_>>() {
            self.spawn(world, kind, world.grid.center(spot), at);
        }
    }
}

/// The layer of a cave floor near layer `k0` above tile `t`, with two cells
/// of air over it.
fn cave_floor(world: &World, t: u32, k0: i32) -> Option<f32> {
    (k0 - 6..=k0 + 6)
        .rev()
        .find(|&k| world.get(t, k - 1).is_solid() && world.get(t, k) == world::AIR && world.get(t, k + 1) == world::AIR)
        .map(|k| k as f32 + 0.01)
}

/// Feet layer on the surface of tile `t`, if a creature may stand there.
fn open_ground(world: &World, t: u32) -> Option<f32> {
    let h = world.surface_height(t);
    let top = world.get(t, h);
    let above1 = world.get(t, h + 1);
    let clear = top.def().spawn_on && !above1.is_solid() && !world::is_fluid(above1) && world.get(t, h + 2) == world::AIR;
    clear.then_some(h as f32 + 1.01)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    fn meadow() -> World {
        let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        for t in 0..world.spec().tile_count() as u32 {
            world.set_raw(t, 50, world::GRASS);
        }
        world
    }

    /// Where each creature was when it first appeared during `seconds` of night.
    fn night_spawns(world: &World, player: &Body, rules: &Spawning, seconds: usize) -> Vec<(Kind, Vec3)> {
        let mut mobs = Mobs::new(13);
        let mut seen = Vec::new();
        for _ in 0..60 * seconds {
            mobs.update_safe(world, &[player], &[], -player.dir, rules, 1.0 / 60.0);
            for m in &mobs.list[seen.len().min(mobs.list.len())..] {
                seen.push((m.state.kind, m.body.dir));
            }
        }
        seen
    }

    fn hostiles(spawns: &[(Kind, Vec3)]) -> usize {
        spawns.iter().filter(|s| s.0.hostile()).count()
    }

    #[test]
    fn hostiles_keep_away_from_lights_spawn_points_and_the_first_day() {
        let mut world = meadow();
        let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        assert!(hostiles(&night_spawns(&world, &player, &Spawning::ALL, 30)) > 0);
        let first_day = Spawning { hostile: false, ..Spawning::ALL };
        assert_eq!(hostiles(&night_spawns(&world, &player, &first_day, 30)), 0, "first day");
        let home = Spawning { homes: &[pd], ..Spawning::ALL };
        let spawns = night_spawns(&world, &player, &home, 30);
        assert!(hostiles(&spawns) > 0 && spawns.iter().all(|s| world.spec().blocks_between(s.1, pd) >= HOME_CLEAR));
        // lamps buried a few layers down everywhere: none of it is far enough
        // from a light, while the same layer of lava keeps nothing away
        for (block, spawns) in [(world::LAMP, false), (world::LAVA, true)] {
            for t in 0..world.spec().tile_count() as u32 {
                world.set_raw(t, 47, block);
            }
            assert_eq!(near_light(&world, player.tile, 51), !spawns);
            assert_eq!(hostiles(&night_spawns(&world, &player, &Spawning::ALL, 30)) > 0, spawns, "{block:?}");
        }
    }

    #[test]
    fn caps_are_per_player_and_far_creatures_are_removed() {
        let world = meadow();
        // two players 160 blocks apart, both well into the night
        let midnight = Vec3::new(-0.4, 0.2, 0.9).normalize();
        let axis = tangent_frame(midnight).0;
        let a = Quat::from_axis_angle(axis, 0.6) * midnight;
        let b = Quat::from_axis_angle(axis, -0.6) * midnight;
        let pa = Body::new(&world, a, 51.0001, 0.3, 1.8);
        let pb = Body::new(&world, b, 51.0001, 0.3, 1.8);
        let mut mobs = Mobs::new(17);
        let sun = -midnight;
        for _ in 0..60 * 60 {
            mobs.update_safe(&world, &[&pa, &pb], &[], sun, &Spawning::ALL, 1.0 / 60.0);
        }
        for p in [a, b] {
            assert!(mobs.count_near(world.spec(), p, true) <= MAX_HOSTILE);
            assert!(mobs.count_near(world.spec(), p, true) >= MAX_HOSTILE - 1, "each player gets their own hostiles");
        }
        let n = mobs.list.len();
        mobs.update_safe(&world, &[&pa], &[], -sun, &Spawning::OFF, 1.0 / 60.0);
        assert!(mobs.list.len() < n && mobs.list.iter().all(|m| world.spec().blocks_between(m.body.dir, a) <= DESPAWN_DIST), "creatures far from every player go");
    }

    #[test]
    fn spawning_respects_biome_lists() {
        use crate::defs::biomes::{POLAR_CAP, SUN_DUNES};
        let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
        // Polar Cap daylight spawns Frosthare, never Cow or Dunestrider.
        let mut polar = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        for t in polar.tiles().collect::<Vec<_>>() {
            polar.set_biome(t, POLAR_CAP);
        }
        for t in 0..polar.spec().tile_count() as u32 {
            polar.set_raw(t, 50, world::SNOW);
        }
        let player = Body::new(&polar, pd, 51.0001, 0.3, 1.8);
        let mut mobs = Mobs::new(19);
        for _ in 0..60 * 30 {
            mobs.update_safe(&polar, &[&player], &[], pd, &Spawning::ALL, 1.0 / 60.0);
        }
        assert!(mobs.list.iter().any(|m| m.state.kind == Kind::Frosthare), "expected Frosthare in Polar Cap");
        assert!(mobs.list.iter().all(|m| m.state.kind == Kind::Frosthare));

        // Sun Dunes daylight spawns Dunestrider, night spawns only desert-allowed hostiles.
        let mut dunes = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        for t in dunes.tiles().collect::<Vec<_>>() {
            dunes.set_biome(t, SUN_DUNES);
        }
        for t in 0..dunes.spec().tile_count() as u32 {
            dunes.set_raw(t, 50, world::RED_SAND);
        }
        let mut dmobs = Mobs::new(23);
        for _ in 0..60 * 30 {
            dmobs.update_safe(&dunes, &[&player], &[], pd, &Spawning::ALL, 1.0 / 60.0);
        }
        assert!(dmobs.list.iter().any(|m| m.state.kind == Kind::Dunestrider), "expected Dunestrider in Sun Dunes");
        assert!(dmobs.list.iter().all(|m| m.state.kind == Kind::Dunestrider));

        let night = night_spawns(&dunes, &player, &Spawning::ALL, 30);
        assert!(night.iter().any(|(k, _)| *k == Kind::Cinderstilt));
        assert!(night.iter().all(|(k, _)| matches!(k, Kind::Gloomstalker | Kind::Cinderstilt)));
    }
}
