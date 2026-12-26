use super::*;
use crate::planet::SLOTS;

#[derive(Clone, Copy)]
struct ColumnMeta {
    surface_biome: Biome,
    temp: f32,
}

pub struct Terrain {
    clim: climate::ClimateGen,
    caves: caves::CaveGen,
    sea_level: i32,
}

impl Terrain {
    pub fn new(seed: u64, spec: &PlanetSpec) -> Self {
        Terrain { clim: climate::ClimateGen::new(seed, spec), caves: caves::CaveGen::new(seed, spec), sea_level: spec.sea_level }
    }

    fn fill_column(&self, d: Vec3, h: i32, cave_max_k: i32, meta: &ColumnMeta, col: &mut [Voxel]) -> u8 {
        let sb = meta.surface_biome;
        let bdef = sb.def();
        let sea_level = self.sea_level;
        let fill_top = h.max(sea_level);
        let h_sub3 = h - 3;
        let beach = h <= sea_level + 1;
        let sub_top = if beach { bdef.shore } else { bdef.subsurface };
        let surf_block = if beach {
            bdef.shore
        } else if h >= sea_level + 21 && meta.temp < 0.58 {
            SNOW
        } else if sb == biomes::HIGHLANDS && h >= sea_level + 16 {
            if meta.temp < 0.45 { SNOW } else { STONE }
        } else if sb == biomes::HIGHLANDS && h <= sea_level + 8 {
            if meta.temp < 0.40 { FROST_GRASS } else { GRASS }
        } else {
            bdef.surface
        };
        for k in 0..=fill_top {
            let b = if k <= 1 {
                BEDROCK
            } else if k < h_sub3 {
                if sb == biomes::PRISM_REACH && k >= h - 7 {
                    BASALT
                } else {
                    STONE
                }
            } else if k < h {
                sub_top
            } else if k == h {
                surf_block
            } else {
                WATER
            };
            col[k as usize] = b.into();
        }
        self.caves.carve_column(d, h, cave_max_k, col)
    }
}

/// Run `f` on every loaded region, split over `threads` threads, with the
/// region's number and its entry of `extra`.
fn each_region<E, F>(regions: &mut [Option<Box<Region>>], extra: &mut [E], threads: usize, f: F)
where
    E: Send,
    F: Fn(usize, &mut Region, &mut E) + Sync,
{
    let per = regions.len().div_ceil(threads.max(1));
    let f = &f;
    std::thread::scope(|s| {
        for (ci, (part, ex)) in regions.chunks_mut(per).zip(extra.chunks_mut(per)).enumerate() {
            s.spawn(move || {
                for (j, (r, e)) in part.iter_mut().zip(ex.iter_mut()).enumerate() {
                    if let Some(r) = r {
                        f(ci * per + j, r, e);
                    }
                }
            });
        }
    });
}

impl World {
    pub fn generate(grid: Grid, seed: u64, threads: usize) -> World {
        let mut w = World::empty(grid, seed);
        let terrain = Terrain::new(seed, w.spec());
        let ids = w.grid.id_space();
        let lay = w.spec().layers as usize;

        // Pass 1: sample climate, biome and height for every column. Per-tile
        // tables are indexed by tile id, so each region's part is one run of SLOTS.
        let mut metas = vec![ColumnMeta { surface_biome: biomes::MEADOW, temp: 0.5 }; ids];
        {
            let grid = &w.grid;
            let clim = &terrain.clim;
            let mut parts: Vec<&mut [ColumnMeta]> = metas.chunks_mut(SLOTS).collect();
            each_region(&mut w.regions, &mut parts, threads, |r, reg, m| {
                for &t in grid.region_geo(r).map(|g| g.tiles.as_slice()).unwrap_or(&[]) {
                    let sample = clim.sample(grid.legacy(t), grid.center(t));
                    reg.heights[slot(t)] = sample.height as u8;
                    reg.biomes[slot(t)] = sample.biome.0;
                    m[slot(t)] = ColumnMeta { surface_biome: sample.surface_biome, temp: sample.climate.temp };
                }
            });
        }

        // Ocean-safe cave ceilings from the ring-2 lowest terrain.
        let heights: Vec<u8> = (0..ids as u32).map(|t| w.height(t)).collect();
        let cave_ceil = caves::CaveGen::cave_ceilings(&w.grid, &heights, w.tiles());

        // Pass 2: fill rock, soil and water and carve caves.
        let mut cave_samples = vec![0u8; ids];
        {
            let grid = &w.grid;
            let (terrain, ceil, metas) = (&terrain, &cave_ceil, &metas);
            let mut parts: Vec<&mut [u8]> = cave_samples.chunks_mut(SLOTS).collect();
            each_region(&mut w.regions, &mut parts, threads, |r, reg, samples| {
                for &t in grid.region_geo(r).map(|g| g.tiles.as_slice()).unwrap_or(&[]) {
                    let s = slot(t);
                    let col = &mut reg.cells[s * lay..(s + 1) * lay];
                    samples[s] = terrain.fill_column(grid.center(t), reg.heights[s] as i32, ceil[t as usize] as i32, &metas[t as usize], col);
                }
            });
        }

        ores::place_ore_veins(&mut w, &cave_samples);
        caves::open_cave_mouth_lips(&mut w);
        flora::plant_flora(&mut w);
        let loaded: Vec<usize> = w.loaded_regions().collect();
        for r in loaded {
            w.compute_surface_floors(r);
        }
        w
    }

    /// Tiles in the order of the original whole-planet sweep, which the
    /// generation passes that depend on order follow.
    pub fn sweep_order(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.spec().tile_count() as u32).filter_map(|l| self.grid.tile_of_legacy(l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hash of the block id in every cell, one byte per cell, and of the
    /// surface heights, tile by tile in the original sweep order.
    fn world_hash(w: &World) -> u64 {
        let mut h = crate::net::Hasher64::new();
        let order: Vec<u32> = w.sweep_order().collect();
        let mut ids = Vec::with_capacity(order.len() * w.spec().layers as usize);
        for &t in &order {
            let col = w.column(t).unwrap();
            assert!(col.iter().all(|v| v.state() == 0 && v.block().0 < 256), "generated cells have no state");
            ids.extend(col.iter().map(|v| v.block().0 as u8));
        }
        h.bytes(&ids);
        h.bytes(&order.iter().map(|&t| w.height(t)).collect::<Vec<u8>>());
        h.finish()
    }

    fn count(w: &World, b: Block) -> usize {
        w.tiles().map(|t| w.column(t).unwrap().iter().filter(|v| v.block() == b).count()).sum()
    }

    /// The default world must not change when the block storage changes:
    /// saved edits are stored against it, and LAN guests check it.
    #[test]
    fn default_world_is_unchanged() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        assert_eq!(world_hash(&w), 0xb3d1_4168_99d3_3724);
    }

    #[test]
    fn world_generation_is_deterministic_across_thread_counts() {
        let a = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 1);
        let b = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        assert_eq!(world_hash(&a), world_hash(&b));
        assert!(a.tiles().all(|t| a.biome(t) == b.biome(t)));
    }

    #[test]
    fn world_generates_iron_and_glimmer_ore_underground() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        let (iron, glimmer) = (count(&w, IRON_ORE), count(&w, ORE));
        assert!(iron > 10_000, "too little iron ore ({iron})");
        assert!(glimmer > 4_000, "too little glimmer ore ({glimmer})");
        assert!(iron > glimmer, "iron ({iron}) should be more common than glimmer ({glimmer})");
    }

    /// Mean height step between neighbouring land columns and the share of
    /// land, which stay about the same on every size because noise scales
    /// are in blocks.
    fn texture(w: &World) -> (f64, f64) {
        let sea = w.spec().sea_level;
        let (mut steps, mut n, mut land) = (0.0f64, 0usize, 0usize);
        for t in w.tiles() {
            let h = w.height(t) as i32;
            if h <= sea {
                continue;
            }
            land += 1;
            for nb in w.grid.neighbors(t) {
                steps += (h - w.height(nb) as i32).abs() as f64;
                n += 1;
            }
        }
        (steps / n as f64, land as f64 / w.spec().tile_count() as f64)
    }

    #[test]
    fn a_small_planet_has_the_same_terrain_texture_in_blocks() {
        let small = World::generate(Grid::new(crate::planet::PlanetSize::by_name("Small").unwrap().spec()), 20261225, 4);
        let standard = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        let (step_s, land_s) = texture(&small);
        let (step_d, land_d) = texture(&standard);
        assert!((step_s / step_d - 1.0).abs() < 0.35, "height steps {step_s:.3} vs {step_d:.3}");
        assert!(land_s > 0.15 && land_s < 0.85, "land share {land_s:.2} (standard {land_d:.2})");
        assert!(count(&small, IRON_ORE) > 0 && count(&small, WATER) > 0);
    }
}
