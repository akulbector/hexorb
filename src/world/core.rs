//! Terrain of the core realm, Cinderdeep: a smaller sphere inside the
//! planet, under the crust's glowing underside.
//!
//! Four biomes come from the core's own noise: low Ember Flats of cinder
//! rock with lava pools and glowing moss, Shard Groves of glowing
//! crystal pillars, rolling Ash Dunes with reeds that hold cinder pearls,
//! and high Vent Ridges with scalding vents and heartstone ore below.
//! Seam ore is found everywhere under the ground. A column's cells depend
//! only on the seed and the tile, and its height also on its neighbours'
//! positions, so a region comes out the same whatever is loaded.

use super::regiongen::GenCtx;
use super::*;
use crate::defs::{biomes, blocks};
use crate::noise::{Perlin, hash01};
use crate::planet::{RegionGeo, tile_geometry};
use glam::Vec3;

/// Ground of the flats; the other biomes rise from it.
const BASE: f32 = 100.0;
/// Top of the lava in a pool.
const POOL_TOP: i32 = 98;
/// Caves are carved between this layer and the ground.
const CAVE_FLOOR: i32 = 62;

/// The core's noise fields, made from the realm's seed.
struct Fields {
    biome: Perlin,
    ridge: Perlin,
    detail: Perlin,
    cave: Perlin,
    ore: Perlin,
    seed: u64,
    /// sea-level radius, to measure features in blocks
    r: f32,
    gen_version: u32,
}

/// What the noise says about one column.
#[derive(Clone, Copy)]
struct Column {
    biome: Biome,
    height: i32,
    pool: bool,
}

impl Fields {
    fn new(ctx: &GenCtx) -> Fields {
        Fields { gen_version: ctx.gen_version, ..Fields::of(ctx.seed, ctx.spec.r_sea) }
    }

    fn of(s: u64, r: f32) -> Fields {
        Fields {
            biome: Perlin::new(s ^ 0xB10E),
            ridge: Perlin::new(s ^ 0x41D6E),
            detail: Perlin::new(s ^ 0xDE7A11),
            cave: Perlin::new(s ^ 0xCA7E),
            ore: Perlin::new(s ^ 0x0BE5),
            seed: s,
            r,
            gen_version: GENERATOR_VERSION,
        }
    }

    fn column(&self, dir: Vec3) -> Column {
        // biomes are measured round the sphere, so every size has all four
        let b = dir * 1.2;
        let ash = self.biome.fbm(b.x, b.y, b.z, 3);
        let grove = self.biome.fbm(b.x + 41.0, b.y, b.z - 17.0, 3);
        let r = dir * 1.1;
        let ridge = 1.0 - self.ridge.fbm(r.x, r.y, r.z, 2).abs() * 1.8;
        let p = dir * (self.r / 14.0);
        let detail = self.detail.fbm(p.x, p.y, p.z, 2);
        let d = dir * (self.r / 20.0);
        let dune = self.detail.fbm(d.x + 9.0, d.y, d.z, 2);
        let rise = smoothstep(0.35, 1.0, ridge);
        let dunes = smoothstep(0.0, 0.3, ash) * (1.0 - rise);
        let height = BASE + detail * 1.2 + dunes * (2.0 + dune * 4.0) + rise * 14.0;
        let biome = if ridge > 0.78 {
            biomes::VENT_RIDGES
        } else if ash > 0.12 {
            biomes::ASH_DUNES
        } else if grove > 0.08 {
            biomes::SHARD_GROVE
        } else {
            biomes::EMBER_FLATS
        };
        let q = dir * (self.r / 9.0);
        let pool = biome == biomes::EMBER_FLATS && self.detail.fbm(q.x - 30.0, q.y, q.z, 2) < -0.42;
        let height = if pool {
            POOL_TOP - 1
        } else {
            (height.round() as i32).max(POOL_TOP)
        };
        Column {
            biome,
            height,
            pool,
        }
    }

    fn roll(&self, t: u32, k: i32, what: i64) -> f32 {
        hash01(t as i64, k as i64, what, self.seed)
    }

    /// Fill column `t` (centre `dir`) whose ground is at `c.height`.
    fn fill(&self, t: u32, dir: Vec3, c: Column, layers: i32, cells: &mut [Voxel]) {
        let h = c.height;
        let top = match c.biome {
            biomes::ASH_DUNES => (blocks::ASH, 3),
            biomes::VENT_RIDGES => (blocks::VENT_ROCK, 4),
            _ => (blocks::CINDER_ROCK, 1),
        };
        cells[0] = BEDROCK.into();
        for k in 1..=h.min(layers - 1) {
            let p = dir * (self.r + (k - 96) as f32);
            let b = if k > h - top.1 {
                top.0
            } else {
                blocks::CINDER_ROCK
            };
            cells[k as usize] = self.underground(t, k, p, h, c.biome).unwrap_or(b).into();
        }
        if c.pool {
            for k in h + 1..=POOL_TOP {
                cells[k as usize] = LAVA.into();
            }
            return;
        }
        self.decorate(t, h, c.biome, layers, cells);
    }

    /// Caves, lava channels and ores under the ground, if any at `k`.
    fn underground(&self, t: u32, k: i32, p: Vec3, h: i32, biome: Biome) -> Option<Block> {
        if (CAVE_FLOOR..h - 3).contains(&k) {
            let c = p / 15.0;
            let n = self.cave.fbm(c.x, c.y * 1.6, c.z, 2);
            if n > 0.5 {
                return Some(if k < CAVE_FLOOR + 3 { LAVA } else { AIR });
            }
        }
        let o = p / 5.0;
        let heart = biome == biomes::VENT_RIDGES && (60..h - 2).contains(&k);
        if heart && self.ore.noise(o.x, o.y, o.z) > 0.55 && self.roll(t, k, 1) < 0.7 {
            return Some(blocks::HEARTSTONE_ORE);
        }
        if (40..h).contains(&k)
            && self.ore.noise(o.x + 70.0, o.y, o.z) > 0.6
            && self.roll(t, k, 2) < 0.6
        {
            return Some(blocks::SEAM_ORE);
        }
        if self.gen_version >= 18
            && (32..h - 4).contains(&k)
            && self.ore.noise(o.x - 90.0, o.y + 40.0, o.z) > 0.62
            && self.roll(t, k, 7) < 0.45
        {
            return Some(blocks::SLAG_ORE);
        }
        None
    }

    /// Plants, pillars and vents on the ground of column `t`.
    fn decorate(&self, t: u32, h: i32, biome: Biome, layers: i32, cells: &mut [Voxel]) {
        let roll = self.roll(t, 0, 3);
        let at = |k: i32| (k as usize).min(layers as usize - 1);
        match biome {
            biomes::SHARD_GROVE if roll < 0.06 => {
                let tall = 4 + (self.roll(t, 0, 4) * 5.0) as i32;
                for k in h + 1..=h + tall {
                    cells[at(k)] = blocks::SHARD_STALK.into();
                }
                for k in h + tall + 1..=h + tall + 2 {
                    cells[at(k)] = blocks::SHARD_BLOOM.into();
                }
            }
            biomes::VENT_RIDGES if roll < 0.035 => cells[at(h)] = blocks::SCALD_VENT.into(),
            biomes::VENT_RIDGES if roll < 0.05 => cells[at(h)] = blocks::SEAM_ORE.into(),
            biomes::EMBER_FLATS if roll < 0.008 => cells[at(h)] = blocks::SCALD_VENT.into(),
            _ => {
                for p in biome.def().plants {
                    if self.roll(t, 0, 5) < p.density {
                        cells[at(h + 1)] = p.block.into();
                    }
                }
            }
        }
    }
}

/// A direction on the core of `spec` made from `seed` whose column and
/// the columns about 10 blocks round it are of `biome`, if one turns up in a
/// sweep of the sphere.
pub fn find_biome(spec: &PlanetSpec, seed: u64, biome: Biome) -> Option<Vec3> {
    let f = Fields::of(seed, spec.r_sea);
    let n = 3000;
    let step = 10.0 / spec.r_sea;
    (0..n).map(|i| fibonacci_dir(i, n)).find(|&d| {
        let (e1, e2) = crate::planet::tangent_frame(d);
        !f.column(d).pool
            && [Vec3::ZERO, e1, -e1, e2, -e2]
                .iter()
                .all(|&o| f.column((d + o * step).normalize()).biome == biome)
    })
}

pub(super) fn fibonacci_dir(i: usize, n: usize) -> Vec3 {
    let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
    let r = (1.0 - y * y).sqrt();
    let a = i as f32 * 2.399_963;
    Vec3::new(r * a.cos(), y, r * a.sin())
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Build the part of the ember hearth on tile `t`, whose ground is at
/// layer `h`, and return the tile's new top layer. The hearth stands on a
/// brick floor at layer `floor`; each brazier stands on its own plinth,
/// above any lava. The hearth and brazier cells go in `marks`.
fn hearth_column(plan: &structures::HearthPlan, floor: i32, t: u32, h: i32, cells: &mut [Voxel], marks: &mut Vec<(u32, i32)>) -> i32 {
    let mut set = |from: i32, to: i32, b: Block| {
        for k in from..=to {
            cells[k as usize] = b.into();
        }
    };
    if plan.floor.contains(&t) {
        set(floor - 3, floor, blocks::CINDER_BRICK);
        set(floor + 1, floor + 5, AIR);
        if t != plan.centre {
            return floor;
        }
        set(floor + 1, floor + 1, blocks::HEARTH);
        marks.push((t, floor + 1));
        return floor + 1;
    }
    if !plan.braziers.contains(&t) {
        return h;
    }
    let top = h.max(POOL_TOP + 1);
    set(h - 2, top, blocks::CINDER_BRICK);
    set(top + 1, top + 1, blocks::BRAZIER);
    set(top + 2, top + 4, AIR);
    marks.push((t, top + 1));
    top + 1
}

/// Build the part of a heart gate on tile `t`, whose ground is at layer
/// `h`, and return the tile's new top layer. The gate is paved at layer
/// `floor` with a socket on each of its three pillars; the cell over its
/// centre goes in `marks`.
fn gate_column(plan: &heart::GatePlan, floor: i32, t: u32, h: i32, cells: &mut [Voxel], marks: &mut Vec<(u32, i32)>) -> i32 {
    if !plan.floor.contains(&t) {
        return h;
    }
    let mut set = |from: i32, to: i32, b: Block| {
        for k in from..=to {
            cells[k as usize] = b.into();
        }
    };
    set(floor - 3, floor, blocks::GATE_STONE);
    set(floor + 1, floor + 5, AIR);
    if plan.sockets.contains(&t) {
        set(floor + 1, floor + 2, blocks::GATE_STONE);
        set(floor + 3, floor + 3, blocks::GATE_SOCKET);
        return floor + 3;
    }
    if t == plan.centre {
        marks.push((t, floor + 1));
    }
    floor
}

/// The paving layer of a structure centred on tile `centre`: its ground,
/// kept above the lava.
fn floor_at(ctx: &GenCtx, f: &Fields, centre: u32) -> i32 {
    f.column(tile_geometry(&ctx.lat, centre).center).height.max(POOL_TOP + 1)
}

/// Region `geo` of the core realm.
pub fn generate(ctx: &GenCtx, geo: &RegionGeo) -> Region {
    let f = Fields::new(ctx);
    let lay = ctx.spec.layers;
    let mut region = Region::blank(lay as usize);
    let mut flat: Vec<Voxel> = bytemuck::zeroed_vec(crate::planet::SLOTS * lay as usize);
    let mut heights = std::collections::HashMap::with_capacity(geo.tiles.len() * 2);
    let plan = structures::hearth_plan(&ctx.lat, ctx.seed);
    let hearth_floor = floor_at(ctx, &f, plan.centre);
    let gates = heart::gate_plans(&ctx.lat, ctx.seed);
    let gate_floors = gates.each_ref().map(|g| floor_at(ctx, &f, g.centre));
    for &t in &geo.tiles {
        let Some(tg) = geo.tile(t) else { continue };
        let c = f.column(tg.center);
        let s = slot(t);
        let cells = &mut flat[s * lay as usize..(s + 1) * lay as usize];
        f.fill(t, tg.center, c, lay, cells);
        let mut top = hearth_column(&plan, hearth_floor, t, c.height, cells, &mut region.hearth);
        for (g, &floor) in gates.iter().zip(&gate_floors) {
            top = gate_column(g, floor, t, top, cells, &mut region.heart);
        }
        heights.insert(t, top);
        region.heights[s] = top as u8;
        region.biomes[s] = c.biome.0;
    }
    finish(ctx, geo, &flat, &heights, &mut region, |t| f.column(tile_geometry(&ctx.lat, t).center).height);
    region
}

/// Store the cells `flat` of a region of a realm below the surface and
/// work out its lowest neighbouring grounds. `heights` holds the tops of
/// the region's own tiles and `far` gives a tile's ground outside it.
pub(super) fn finish(ctx: &GenCtx, geo: &RegionGeo, flat: &[Voxel], heights: &std::collections::HashMap<u32, i32>, region: &mut Region, far: impl Fn(u32) -> i32) {
    region.gen_hash = Region::hash_cells(flat);
    region.cells = CellStore::from_cells(flat, ctx.spec.layers as usize);
    let mut floor = [u8::MAX; GROUPS_PER_REGION];
    for &t in &geo.tiles {
        let Some(tg) = geo.tile(t) else { continue };
        let mut m = heights[&t];
        for &n in &tg.nbr[..tg.sides as usize] {
            m = m.min(heights.get(&n).copied().unwrap_or_else(|| far(n)));
        }
        region.min_nbr_height[slot(t)] = m as u8;
        let q = Grid::group_of(t) as usize % GROUPS_PER_REGION;
        floor[q] = floor[q].min(m as u8);
    }
    region.group_min_surface = floor.map(|m| if m == u8::MAX { 0 } else { m });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::realms::RealmId;
    use crate::world::regiongen::generate_region;

    fn ctx(seed: u64) -> GenCtx {
        let grid = Grid::new(RealmId::CORE.spec(640));
        GenCtx::in_realm(RealmId::CORE, &grid, RealmId::CORE.seed(seed))
    }

    #[test]
    fn the_core_generates_the_same_region_alone_or_with_others() {
        let c = ctx(77);
        let (a, _) = generate_region(&c, 5);
        let _ = generate_region(&c, 4);
        let (b, _) = generate_region(&c, 5);
        assert_eq!(a.gen_hash, b.gen_hash);
        assert!(a.cells == b.cells);
        assert_ne!(
            generate_region(&ctx(78), 5).0.gen_hash,
            a.gen_hash,
            "another seed, other terrain"
        );
    }

    #[test]
    fn the_core_has_its_four_biomes_ores_and_hazards() {
        let c = ctx(77);
        let regions = Grid::new(RealmId::CORE.spec(640)).region_count();
        let mut seen_biomes = std::collections::HashSet::new();
        let mut seen = std::collections::HashSet::new();
        for r in 0..regions {
            let (region, _) = generate_region(&c, r);
            seen_biomes.extend(region.biomes.iter().copied());
            seen.extend(region.cells.to_flat().into_iter().map(|v| v.block()));
        }
        for b in [
            biomes::EMBER_FLATS,
            biomes::SHARD_GROVE,
            biomes::ASH_DUNES,
            biomes::VENT_RIDGES,
        ] {
            assert!(seen_biomes.contains(&b.0), "{} is missing", b.name());
        }
        let wanted = [
            blocks::HEARTSTONE_ORE,
            blocks::SEAM_ORE,
            blocks::SCALD_VENT,
            LAVA,
            blocks::SHARD_STALK,
            blocks::SHARD_BLOOM,
            blocks::EMBER_MOSS,
            blocks::ASH_REED,
        ];
        for b in wanted {
            assert!(seen.contains(&b), "{} is missing", b.name());
        }
        for b in [GRASS, WATER, blocks::ORE] {
            assert!(!seen.contains(&b), "{} is a surface block", b.name());
        }
    }

    #[test]
    fn each_core_biome_covers_a_fair_share_of_the_sphere() {
        let n = 4000;
        for seed in [77, 5, 901] {
            let f = Fields::of(RealmId::CORE.seed(seed), RealmId::CORE.spec(160).r_sea);
            let mut count = [0usize; 4];
            let all = [
                biomes::EMBER_FLATS,
                biomes::SHARD_GROVE,
                biomes::ASH_DUNES,
                biomes::VENT_RIDGES,
            ];
            for i in 0..n {
                let b = f.column(fibonacci_dir(i, n)).biome;
                if let Some(j) = all.iter().position(|&x| x == b) {
                    count[j] += 1;
                }
            }
            eprintln!("core biome shares {count:?} of {n}");
            for (j, b) in all.iter().enumerate() {
                let share = count[j] as f32 / n as f32;
                assert!(
                    (0.1..0.45).contains(&share),
                    "{} covers {share} with seed {seed}",
                    b.name()
                );
            }
        }
    }
}
