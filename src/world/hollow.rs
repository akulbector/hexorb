//! Terrain of Hollowheart, the hollow at the heart of the core. It is
//! stored like any sphere, ground below and open space above, and drawn
//! inside out (render/hollow.rs), so its ground rises all round the player
//! towards the Heartlight in the middle.
//!
//! Three biomes come from the hollow's own noise: rolling Glow Lawns of
//! lumen moss and lantern bulbs, Chime Spires where tall chimestone needles
//! stand in clusters, and the smooth Glass Flats of veilglass, where
//! skyquill ore shows through. Chalkstone lies under everything. The
//! Heartkeeper's keep stands on a brick floor walled round (heart.rs).

use super::regiongen::GenCtx;
use super::*;
use crate::defs::{biomes, blocks};
use crate::noise::{Perlin, hash01};
use crate::planet::{RegionGeo, tile_geometry};
use glam::Vec3;

pub mod places;

/// Ground of the flats; the lawns roll above it.
const BASE: f32 = 100.0;
/// Highest a spire may reach, under the top of the world.
const SPIRE_TOP: i32 = 122;
/// Layers of open space kept over the keep's floor for the fight.
const KEEP_ROOM: i32 = 20;

struct Fields {
    biome: Perlin,
    detail: Perlin,
    ore: Perlin,
    seed: u64,
    r: f32,
}

#[derive(Clone, Copy)]
struct Column {
    biome: Biome,
    height: i32,
}

impl Fields {
    fn of(s: u64, r: f32) -> Fields {
        Fields { biome: Perlin::new(s ^ 0x40B1), detail: Perlin::new(s ^ 0xDE7B), ore: Perlin::new(s ^ 0x0B7E), seed: s, r }
    }

    fn column(&self, dir: Vec3) -> Column {
        let b = dir * 1.3;
        let spires = self.biome.fbm(b.x, b.y, b.z, 3);
        let glass = self.biome.fbm(b.x - 23.0, b.y + 11.0, b.z, 3);
        let p = dir * (self.r / 16.0);
        let roll = self.detail.fbm(p.x, p.y, p.z, 2);
        let biome = if spires > 0.1 {
            biomes::CHIME_SPIRES
        } else if glass > 0.05 {
            biomes::GLASS_FLATS
        } else {
            biomes::GLOW_LAWNS
        };
        let height = match biome {
            biomes::GLASS_FLATS => BASE,
            biomes::CHIME_SPIRES => BASE + 2.0 + roll * 2.0,
            _ => BASE + 1.5 + roll * 4.0,
        };
        Column { biome, height: height.round() as i32 }
    }

    fn roll(&self, t: u32, k: i32, what: i64) -> f32 {
        hash01(t as i64, k as i64, what, self.seed)
    }

    fn fill(&self, t: u32, dir: Vec3, c: Column, layers: i32, cells: &mut [Voxel]) {
        let h = c.height;
        let top = match c.biome {
            biomes::GLASS_FLATS => (blocks::VEILGLASS, 2),
            _ => (blocks::LUMEN_MOSS, 1),
        };
        cells[0] = BEDROCK.into();
        for k in 1..=h.min(layers - 1) {
            let p = dir * (self.r + (k - 96) as f32) / 4.0;
            let ore = (60..h - 1).contains(&k) && self.ore.noise(p.x, p.y, p.z) > 0.62 && self.roll(t, k, 1) < 0.5;
            cells[k as usize] = if ore {
                blocks::SKYQUILL_ORE
            } else if k > h - top.1 {
                top.0
            } else {
                blocks::CHALKSTONE
            }
            .into();
        }
        let q = dir * (self.r / 6.0);
        let cluster = self.detail.fbm(q.x + 50.0, q.y, q.z, 2);
        self.decorate(t, h, c.biome, cluster, cells);
    }

    /// Plants, needles and outcrops on the ground of column `t`; `cluster`
    /// is high where chime needles crowd together.
    fn decorate(&self, t: u32, h: i32, biome: Biome, cluster: f32, cells: &mut [Voxel]) {
        let roll = self.roll(t, 0, 3);
        let mut set = |from: i32, to: i32, b: Block| {
            for k in from..=to.min(SPIRE_TOP) {
                cells[k as usize] = b.into();
            }
        };
        match biome {
            // needles come in clusters where the cluster noise is high
            biomes::CHIME_SPIRES if roll < 0.03 + 0.4 * cluster.max(0.0) => {
                let tall = 3 + ((cluster.max(0.0) * 1.5 + self.roll(t, 0, 4)) * 9.0) as i32;
                set(h + 1, h + tall, blocks::CHIMESTONE);
                if self.roll(t, 0, 6) < 0.4 {
                    set(h + tall + 1, h + tall + 1, blocks::QUILL_LAMP);
                }
            }
            biomes::GLASS_FLATS if roll < 0.012 => set(h, h, blocks::SKYQUILL_ORE),
            biomes::GLASS_FLATS if roll < 0.03 => set(h + 1, h + 1, blocks::CHALKSTONE),
            _ => {
                for p in biome.def().plants {
                    if self.roll(t, 0, 5) < p.density {
                        set(h + 1, h + 1, p.block);
                    }
                }
            }
        }
    }
}

/// A direction in Hollowheart with `biome` all round it, for the smoke run.
pub fn find_biome(spec: &crate::planet::PlanetSpec, seed: u64, biome: Biome) -> Option<Vec3> {
    let f = Fields::of(seed, spec.r_sea);
    let n = 2000;
    let step = 8.0 / spec.r_sea;
    (0..n).map(|i| super::core::fibonacci_dir(i, n)).find(|&d| {
        let (e1, e2) = crate::planet::tangent_frame(d);
        [Vec3::ZERO, e1, -e1, e2, -e2].iter().all(|&o| f.column((d + o * step).normalize()).biome == biome)
    })
}

/// Build the part of the keep on tile `t`, whose ground is at `h`, and
/// return its new top. The keep's floor is at layer `floor`.
fn keep_column(plan: &heart::KeepPlan, floor: i32, t: u32, h: i32, cells: &mut [Voxel], marks: &mut Vec<(u32, i32)>) -> i32 {
    let mut set = |from: i32, to: i32, b: Block| {
        for k in from..=to {
            cells[k as usize] = b.into();
        }
    };
    if plan.floor.contains(&t) {
        set(h.min(floor - 3), floor, blocks::CHALK_BRICK);
        set(floor + 1, floor + KEEP_ROOM, AIR);
        if plan.tethers.contains(&t) {
            set(floor + 1, floor + 1, blocks::TETHER_STONE);
            return floor + 1;
        }
        if t == plan.centre {
            set(floor + 1, floor + 1, blocks::HEART_ALTAR);
            marks.push((t, floor + 1));
            return floor + 1;
        }
        return floor;
    }
    let Some(i) = plan.wall.iter().position(|&w| w == t) else { return h };
    // every fourth wall tile is a post with a lamp; the wall between is low
    // enough to step over in two jumps but keeps creatures out
    let (top, cap) = if i % 4 == 0 { (floor + 3, blocks::QUILL_LAMP) } else { (floor + 1, blocks::CHALK_BRICK) };
    set(h.min(floor) - 2, top, blocks::CHALK_BRICK);
    set(top + 1, top + 1, cap);
    set(top + 2, floor + KEEP_ROOM, AIR);
    top + 1
}

/// Region `geo` of Hollowheart.
pub fn generate(ctx: &GenCtx, geo: &RegionGeo) -> Region {
    let f = Fields::of(ctx.seed, ctx.spec.r_sea);
    let lay = ctx.spec.layers;
    let mut region = Region::blank(lay as usize);
    let mut flat: Vec<Voxel> = bytemuck::zeroed_vec(crate::planet::SLOTS * lay as usize);
    let mut heights = std::collections::HashMap::with_capacity(geo.tiles.len() * 2);
    let plan = heart::keep_plan(&ctx.lat, ctx.seed);
    let floor = f.column(tile_geometry(&ctx.lat, plan.centre).center).height;
    for &t in &geo.tiles {
        let Some(tg) = geo.tile(t) else { continue };
        let c = f.column(tg.center);
        let s = slot(t);
        let cells = &mut flat[s * lay as usize..(s + 1) * lay as usize];
        f.fill(t, tg.center, c, lay, cells);
        let top = keep_column(&plan, floor, t, c.height, cells, &mut region.heart);
        let top = if ctx.gen_version >= 11 {
            places::build(ctx, t, cells, &mut region).unwrap_or(top)
        } else { top };
        heights.insert(t, top);
        region.heights[s] = top as u8;
        region.biomes[s] = c.biome.0;
    }
    super::core::finish(ctx, geo, &flat, &heights, &mut region, |t| f.column(tile_geometry(&ctx.lat, t).center).height);
    region
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::realms::RealmId;
    use crate::world::regiongen::generate_region;

    fn ctx(seed: u64) -> GenCtx {
        let grid = Grid::new(RealmId::HOLLOW.spec(640));
        GenCtx::in_realm(RealmId::HOLLOW, &grid, RealmId::HOLLOW.seed(seed))
    }

    #[test]
    fn the_hollow_has_its_biomes_blocks_and_one_keep() {
        let c = ctx(77);
        let regions = Grid::new(RealmId::HOLLOW.spec(640)).region_count();
        let mut seen_biomes = std::collections::HashSet::new();
        let mut seen = std::collections::HashSet::new();
        let mut keeps = 0;
        for r in 0..regions {
            let (region, _) = generate_region(&c, r);
            seen_biomes.extend(region.biomes.iter().copied());
            seen.extend(region.cells.to_flat().into_iter().map(|v| v.block()));
            keeps += region.heart.len();
        }
        assert_eq!(keeps, 1, "one keep in the hollow");
        for b in [biomes::GLOW_LAWNS, biomes::CHIME_SPIRES, biomes::GLASS_FLATS] {
            assert!(seen_biomes.contains(&b.0), "{} is missing", b.name());
        }
        for b in [blocks::CHALKSTONE, blocks::LUMEN_MOSS, blocks::LANTERN_BULB, blocks::CHIMESTONE, blocks::VEILGLASS, blocks::SKYQUILL_ORE, blocks::HEART_ALTAR, blocks::TETHER_STONE] {
            assert!(seen.contains(&b), "{} is missing", b.name());
        }
        for b in [GRASS, WATER, LAVA, blocks::CINDER_ROCK, blocks::GATE_STONE] {
            assert!(!seen.contains(&b), "{} belongs to another realm", b.name());
        }
    }

    #[test]
    fn the_hollow_generates_the_same_region_alone_or_with_others() {
        let c = ctx(5);
        let (a, _) = generate_region(&c, 3);
        let _ = generate_region(&c, 4);
        assert_eq!(generate_region(&c, 3).0.gen_hash, a.gen_hash);
        assert_ne!(generate_region(&ctx(6), 3).0.gen_hash, a.gen_hash);
    }

    #[test]
    fn each_hollow_biome_covers_a_fair_share() {
        let n = 3000;
        for seed in [77, 5, 901] {
            let f = Fields::of(RealmId::HOLLOW.seed(seed), RealmId::HOLLOW.spec(160).r_sea);
            let all = [biomes::GLOW_LAWNS, biomes::CHIME_SPIRES, biomes::GLASS_FLATS];
            let mut count = [0usize; 3];
            for i in 0..n {
                let b = f.column(super::super::core::fibonacci_dir(i, n)).biome;
                if let Some(j) = all.iter().position(|&x| x == b) {
                    count[j] += 1;
                }
            }
            for (j, b) in all.iter().enumerate() {
                let share = count[j] as f32 / n as f32;
                assert!((0.15..0.6).contains(&share), "{} covers {share} with seed {seed}", b.name());
            }
        }
    }

    #[test]
    fn the_keep_is_open_above_its_floor() {
        let c = ctx(77);
        let plan = heart::keep_plan(&c.lat, c.seed);
        let (region, _) = generate_region(&c, Grid::region_of(plan.centre));
        let &(t, k) = region.heart.first().expect("the keep's centre is in its own region");
        assert_eq!(t, plan.centre);
        let column = |t: u32| {
            let flat = region.cells.to_flat();
            let n = c.spec.layers as usize;
            flat[slot(t) * n..(slot(t) + 1) * n].iter().map(|v| v.block()).collect::<Vec<_>>()
        };
        let centre = column(t);
        assert_eq!(centre[k as usize], blocks::HEART_ALTAR);
        assert_eq!(centre[k as usize - 1], blocks::CHALK_BRICK);
        assert!(centre[k as usize + 1..=(k + KEEP_ROOM - 1) as usize].iter().all(|&b| b == AIR));
    }
}
