//! Where and when creatures appear. Each player gets their own share:
//! the caps count only creatures within `DESPAWN_DIST` of the player whose
//! turn it is, so players far apart each have a full set and players
//! together share one. Hostile creatures never appear in daylight on the
//! surface, where the light at their feet is above `light::HOSTILE_DARK`,
//! near a player's spawn point or while `Spawning::hostile` is off (the
//! first day of a new world).
use super::*;
use crate::world::light;

/// Creatures a player can have around them.
pub const MAX_MOBS: usize = 14;
/// Hostile creatures a player can have around them, counted in `MAX_MOBS`.
pub const MAX_HOSTILE: usize = 6;
/// Aquatic creatures a player can have around them in ocean water.
pub const MAX_WATER_MOBS: usize = 10;
/// Creatures farther than this from every player are removed.
pub const DESPAWN_DIST: f32 = 72.0;
/// No hostile creature appears within this many blocks of a spawn point.
pub const HOME_CLEAR: f32 = 24.0;
/// The share of Cinderdeep's spawns that are hostile.
const DEEP_HOSTILE: f32 = 0.3;
/// Horizontal reach of a creature nest (in blocks) for waking when a player is near.
pub const NEST_RANGE: f32 = 18.0;
/// Seconds between creature nest spawn checks.
pub(super) const NEST_INTERVAL: f32 = 4.5;
/// Most creatures a single nest keeps near itself.
const NEST_LOCAL_CAP: usize = 4;

/// Which hostile creature kind a nest at `(tile, layer)` produces (constant for that nest).
pub fn nest_kind(seed: u64, tile: u32, layer: i32) -> Kind {
    const KINDS: [Kind; 3] = [Kind::Gloomstalker, Kind::Mirehulk, Kind::Shardbloom];
    let h = crate::noise::splitmix(seed ^ ((tile as u64) << 16) ^ (layer as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    KINDS[(h % KINDS.len() as u64) as usize]
}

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

impl Mobs {
    fn count_near(&self, spec: &PlanetSpec, dir: Vec3, hostile: bool) -> usize {
        self.list
            .iter()
            .filter(|m| m.state.kind.hostile() == hostile && spec.blocks_between(m.body.dir, dir) <= DESPAWN_DIST)
            .count()
    }

    fn count_water_near(&self, spec: &PlanetSpec, dir: Vec3) -> usize {
        self.list
            .iter()
            .filter(|m| m.state.kind.def().habitat == Habitat::Water && spec.blocks_between(m.body.dir, dir) <= DESPAWN_DIST)
            .count()
    }

    fn try_spawn_water(&mut self, world: &World, player: &Body, t: u32, dir: Vec3, rules: &Spawning, safe: bool) {
        let have = self.count_water_near(world.spec(), player.dir);
        if have >= MAX_WATER_MOBS {
            return;
        }
        let sea = world.spec().sea_level;
        let biome = world.biome(t);
        if !biome.def().sea {
            return;
        }
        let seabed = world.height(t) as i32;
        if sea - seabed < 2 {
            return;
        }
        let allow_hostile = rules.hostile
            && !safe
            && !rules.homes.iter().any(|&h| world.spec().blocks_between(h, dir) < HOME_CLEAR);
        let mut candidates = Kind::ALL.iter().copied().filter(|k| {
            let d = k.def();
            d.habitat == Habitat::Water && (!k.hostile() || allow_hostile) && d.biomes.contains(&biome)
        });
        let count = candidates.clone().count();
        if count == 0 {
            return;
        }
        let Some(kind) = candidates.nth((self.rand() * count as f32) as usize) else { return };
        let (least, most) = kind.def().group;
        let n = (least + (self.rand() * (most - least + 1) as f32) as usize).min(MAX_WATER_MOBS - have);
        let min_y = (seabed + 1) as f32 + 0.2;
        let max_y = (sea as f32 - 0.6).max(min_y);
        let y = min_y + self.rand() * (max_y - min_y);
        let spots = std::iter::once(t).chain(world.grid.neighbors(t));
        for spot in spots.filter(|&s| world::is_water_like(world.get(s, y.floor() as i32))).take(n).collect::<Vec<_>>() {
            self.spawn(world, kind, world.grid.center(spot), y);
        }
    }

    /// Try to place creatures somewhere 18-40 blocks from `player` (closer in
    /// abandoned mines). `safe` is true while the player has respawn safety left.
    pub(super) fn try_spawn(&mut self, world: &World, player: &Body, sun: Vec3, rules: &Spawning, safe: bool, in_mine: bool) {
        let ang = self.rand() * std::f32::consts::TAU;
        let dist = if in_mine { 6.0 + self.rand() * 14.0 } else { 18.0 + self.rand() * 22.0 };
        let (e1, e2) = tangent_frame(player.dir);
        let axis = player.dir.cross(e1 * ang.cos() + e2 * ang.sin()).normalize();
        let dir = Quat::from_axis_angle(axis, dist / world.spec().r_sea) * player.dir;
        let t = world.grid.locate(dir);
        // Cinderdeep has no day or night: a third of its creatures hunt
        let deep = world.realm != world::RealmId::SURFACE;
        let underground = !deep && (in_mine || player.y < world.surface_height(world.grid.locate(player.dir)) as f32 - 6.0);
        if !deep && !underground && world::is_water_like(world.get(t, world.spec().sea_level)) {
            self.try_spawn_water(world, player, t, dir, rules, safe);
            return;
        }
        let local = underground.then(|| cave_floor(world, t, player.y as i32))
            .flatten().and_then(|y| world::caverns::resident(world.get(t, y as i32 - 1)))
            .filter(|_| self.rand() < 0.62);
        let local=local.or_else(|| if deep || safe || rules.homes.iter().any(|&h| world.spec().blocks_between(h,dir)<HOME_CLEAR) { None } else {
            wildlife::choose(world.biome(t),underground,dir.dot(sun)< -0.05,self.sleepless.iter().any(|v| *v),crate::noise::hash01(t as i64,0,0,world.seed))
        });
        let hostile = if let Some(kind) = local { kind.hostile() } else if deep { self.rand() < DEEP_HOSTILE } else { dir.dot(sun) < -0.05 || underground };
        let (cap, room) = if hostile {
            let max_h = if in_mine { MAX_HOSTILE + 2 } else { MAX_HOSTILE };
            (max_h, rules.hostile && !safe && !rules.homes.iter().any(|&h| world.spec().blocks_between(h, dir) < HOME_CLEAR))
        } else {
            (MAX_MOBS - MAX_HOSTILE, true)
        };
        let have = self.count_near(world.spec(), player.dir, hostile);
        if !room || have >= cap {
            return;
        }
        let habitat = match (deep, hostile) {
            (true, _) => Habitat::Deep,
            (false, true) => Habitat::NightOrCave,
            (false, false) => Habitat::DayGrass,
        };
        let biome = world.biome(t);
        let mut candidates = Kind::ALL.iter().copied().filter(|k| {
            if let Some(kind) = local { return *k == kind; }
            let d = k.def();
            d.habitat == habitat && k.hostile() == hostile && (underground || d.biomes.is_empty() || d.biomes.contains(&biome))
        });
        let count = candidates.clone().count();
        if count == 0 {
            return;
        }
        let index = (self.rand() * count as f32) as usize;
        let Some(kind) = candidates.nth(index) else { return };
        let floor = |s: u32| if underground { cave_floor(world, s, player.y as i32) } else { open_ground(world, s) };
        let Some(y) = floor(t) else { return };
        if hostile && !deep && light::seen(world.light(t, y as i32), dir.dot(sun)) > light::HOSTILE_DARK {
            return;
        }
        // a group stands on the chosen tile and the level ones around it
        let (least, most) = kind.def().group;
        let n = (least + (self.rand() * (most - least + 1) as f32) as usize).min(cap - have);
        let spots = std::iter::once(t).chain(world.grid.neighbors(t));
        let level = spots.filter_map(|s| floor(s).filter(|f| (f - y).abs() < 1.5).map(|f| (s, f)));
        for (spot, at) in level.take(n).collect::<Vec<_>>() {
            let y=if kind==Kind::Cragclasp {
                let Some(roof)=(at as i32+2..at as i32+10).find(|&k| world.get(spot,k).is_solid()) else {continue};
                roof as f32-kind.def().height-0.01
            } else {at};
            self.spawn(world, kind, world.grid.center(spot), y);
        }
    }

    /// Spawn one creature from each intact, dark creature nest with a nearby player.
    pub(super) fn try_spawn_nests(&mut self, world: &World, players: &[&Body], safe: &[f32], sun: Vec3) {
        let nests = world.loaded_nests();
        if nests.is_empty() {
            return;
        }
        let spec = world.spec();
        for (nt, nk) in nests {
            let ndir = world.grid.center(nt);
            let near_player = players.iter().enumerate().find(|&(j, p)| {
                safe.get(j).copied().unwrap_or(0.0) <= 0.0
                    && (p.y - nk as f32).abs() <= 10.0
                    && spec.blocks_between(p.dir, ndir) <= NEST_RANGE
            });
            let Some((_, player)) = near_player else { continue };
            if self.count_near(spec, player.dir, true) >= MAX_HOSTILE {
                continue;
            }
            let local = self.list.iter().filter(|m| m.state.kind.hostile() && spec.blocks_between(m.body.dir, ndir) <= 12.0).count();
            if local >= NEST_LOCAL_CAP {
                continue;
            }
            let sun_dot = ndir.dot(sun);
            // If any open cell immediately beside or above the nest is lit, the nest stays quiet.
            let lit = std::iter::once((nt, nk + 1))
                .chain(world.grid.neighbors(nt).into_iter().flat_map(|nb| [(nb, nk), (nb, nk + 1)]))
                .any(|(t, k)| !world.get(t, k).is_opaque() && light::seen(world.light(t, k), sun_dot) > light::HOSTILE_DARK);
            if lit {
                continue;
            }
            let ring = world.grid.ring(nt, 2);
            let mut spots: Vec<(u32, f32)> = Vec::new();
            for s in ring {
                if s == nt {
                    continue;
                }
                for dk in -1..=1 {
                    let k = nk + dk;
                    if world.get(s, k - 1).is_solid()
                        && world.get(s, k) == world::AIR
                        && world.get(s, k + 1) == world::AIR
                        && light::seen(world.light(s, k), sun_dot) <= light::HOSTILE_DARK
                    {
                        spots.push((s, k as f32 + 0.01));
                        break;
                    }
                }
            }
            if spots.is_empty() {
                continue;
            }
            let (spot, y) = spots[(self.rand() * spots.len() as f32) as usize % spots.len()];
            self.spawn(world, nest_kind(world.seed, nt, nk), world.grid.center(spot), y);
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
        // a lamp on every fifth tile lights all the ground, while the same
        // lamps under the ground light none of it
        let lamps: Vec<u32> = (0..world.spec().tile_count() as u32).filter(|t| t % 5 == 0).collect();
        world.relight();
        for (k, spawns) in [(51, false), (45, true)] {
            for &t in &lamps {
                world.set_raw(t, k, world::LAMP);
            }
            world.settle_light();
            let open = world.grid.ring(player.tile, 30).into_iter().filter(|&t| world.get(t, 51) == world::AIR);
            assert_eq!(open.map(|t| world.light(t, 51)).all(|v| light::seen(v, -1.) > light::HOSTILE_DARK), !spawns);
            assert_eq!(hostiles(&night_spawns(&world, &player, &Spawning::ALL, 30)) > 0, spawns, "lamps at {k}");
            for &t in &lamps {
                world.set_raw(t, k, if k == 51 { world::AIR } else { world::STONE });
            }
        }
    }

    #[test]
    fn the_sun_harms_only_under_open_sky() {
        let mut world = meadow();
        world.relight();
        let noon = Vec3::new(-0.4, 0.2, 0.9).normalize();
        let player = Body::new(&world, noon, 51.0001, 0.3, 1.8);
        let at = world.grid.locate(noon);
        let roof = world.grid.ring(at, 8);
        let mut lost = Vec::new();
        for cover in [world::AIR, world::STONE] {
            for &t in &roof {
                world.set_raw(t, 54, cover);
            }
            world.settle_light();
            let mut mobs = Mobs::new(5);
            mobs.spawn(&world, Kind::Gloomstalker, noon, 51.01);
            for _ in 0..60 {
                mobs.update_safe(&world, &[&player], &[], noon, &Spawning::OFF, 1.0 / 60.0);
            }
            lost.push(Kind::Gloomstalker.def().health - mobs.list[0].state.health);
        }
        assert!((lost[0] - Kind::Gloomstalker.def().sun_damage).abs() < 0.05, "{lost:?}");
        assert_eq!(lost[1], 0.0, "shaded by the roof");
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
    fn cinderdeep_spawns_its_own_creatures_by_day_and_night() {
        use crate::defs::biomes::{ASH_DUNES, SHARD_GROVE};
        let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
        for (biome, ground, wanted) in [(ASH_DUNES, world::ASH, [Kind::Ashwader, Kind::Cindermite]), (SHARD_GROVE, world::CINDER_ROCK, [Kind::Shardshell, Kind::Shardshell])] {
            let mut core = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
            core.realm = world::RealmId::CORE;
            for t in core.tiles().collect::<Vec<_>>() {
                core.set_biome(t, biome);
                core.set_raw(t, 50, ground);
            }
            let player = Body::new(&core, pd, 51.0001, 0.3, 1.8);
            let seen = night_spawns(&core, &player, &Spawning::ALL, 40);
            for k in wanted {
                assert!(seen.iter().any(|s| s.0 == k), "expected {k:?} in {}", biome.def().name);
            }
            assert!(seen.iter().all(|s| s.0.def().habitat == Habitat::Deep && s.0.def().biomes.contains(&biome)));
        }
    }

    #[test]
    fn hollowheart_spawns_veilbacks_on_the_lawns_and_hushhounds_on_the_glass() {
        use crate::defs::biomes::{GLASS_FLATS, GLOW_LAWNS};
        use crate::defs::blocks::{LUMEN_MOSS, VEILGLASS};
        let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
        for (biome, ground, wanted, never) in [(GLOW_LAWNS, LUMEN_MOSS, [Kind::Veilback, Kind::Hushhound], None), (GLASS_FLATS, VEILGLASS, [Kind::Hushhound, Kind::Bellcrab], Some(Kind::Veilback))] {
            let mut hollow = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
            hollow.realm = world::RealmId::HOLLOW;
            for t in hollow.tiles().collect::<Vec<_>>() {
                hollow.set_biome(t, biome);
                hollow.set_raw(t, 50, ground);
            }
            let player = Body::new(&hollow, pd, 51.0001, 0.3, 1.8);
            let seen = night_spawns(&hollow, &player, &Spawning::ALL, 40);
            for k in wanted {
                assert!(seen.iter().any(|s| s.0 == k), "expected {k:?} in {}", biome.def().name);
            }
            assert!(never.is_none_or(|n| seen.iter().all(|s| s.0 != n)), "no veilbacks graze on bare glass");
            assert!(seen.iter().all(|s| s.0.def().biomes.contains(&biome)), "only Hollowheart creatures live here");
        }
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
        assert!(night.iter().all(|(k, _)| matches!(k, Kind::Gloomstalker | Kind::Cinderstilt | Kind::Sandfin)));
    }

    #[test]
    fn murkbrewers_come_out_only_at_night_in_hex_meadow_and_boreal_pines() {
        use crate::defs::biomes::{BOREAL, MEADOW, OCHRE_SCRUB};
        let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
        for (biome, home) in [(MEADOW, true), (BOREAL, true), (OCHRE_SCRUB, false)] {
            let mut world = meadow();
            for t in world.tiles().collect::<Vec<_>>() {
                world.set_biome(t, biome);
            }
            let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
            let night = night_spawns(&world, &player, &Spawning::ALL, 60);
            assert_eq!(night.iter().any(|(k, _)| *k == Kind::Murkbrewer), home, "night in biome {}", biome.0);
            let mut mobs = Mobs::new(29);
            for _ in 0..60 * 30 {
                mobs.update_safe(&world, &[&player], &[], pd, &Spawning::ALL, 1.0 / 60.0);
            }
            assert!(mobs.list.iter().all(|m| m.state.kind != Kind::Murkbrewer), "never by day");
        }
    }

    #[test]
    fn creature_nest_spawns_only_when_dark_and_near_and_stops_when_lit_or_broken() {
        let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50);
        let centre = world.grid.locate(Vec3::Y);
        let room = world.grid.ring(centre, 2);
        // Carve a sealed dark underground stone room around (centre, 30).
        for &t in &room {
            for k in 30..=33 {
                world.set_raw(t, k, world::AIR);
            }
        }
        world.set_raw(centre, 30, world::NEST);
        world.relight();
        let want_kind = nest_kind(world.seed, centre, 30);
        assert!(want_kind.hostile());

        // 1. Far player: nest stays completely quiet.
        let far_player = Body::new(&world, -Vec3::Y, 30.01, 0.3, 1.8);
        let mut mobs = Mobs::new(31);
        mobs.try_spawn_nests(&world, &[&far_player], &[0.0], Vec3::Y);
        assert!(mobs.list.is_empty(), "far player must not wake nest");

        // 2. Near player in the dark: nest spawns its one hostile kind repeatedly.
        let near_tile = world.grid.neighbors(centre)[0];
        let near_player = Body::new(&world, world.grid.center(near_tile), 30.01, 0.3, 1.8);
        mobs.try_spawn_nests(&world, &[&near_player], &[0.0], Vec3::Y);
        mobs.try_spawn_nests(&world, &[&near_player], &[0.0], Vec3::Y);
        assert_eq!(mobs.list.len(), 2, "dark nest with nearby player must spawn");
        assert!(mobs.list.iter().all(|m| m.state.kind == want_kind), "nest spawns one fixed kind");

        // 3. Place a lamp beside the nest: lighting the nest stops spawning.
        world.set_raw(near_tile, 30, world::LAMP);
        world.settle_light();
        mobs.list.clear();
        mobs.try_spawn_nests(&world, &[&near_player], &[0.0], Vec3::Y);
        assert!(mobs.list.is_empty(), "lit nest must stop spawning");

        // 4. Remove the lamp, then break the nest: broken nest stops spawning.
        world.set_raw(near_tile, 30, world::AIR);
        world.set_raw(centre, 30, world::AIR);
        world.settle_light();
        mobs.try_spawn_nests(&world, &[&near_player], &[0.0], Vec3::Y);
        assert!(mobs.list.is_empty(), "broken nest must stop spawning");
    }
}
