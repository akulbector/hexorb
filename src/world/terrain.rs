use super::*;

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

impl World {
    pub fn generate(grid: Grid, seed: u64, threads: usize) -> World {
        let mut w = World::empty(grid, seed);
        let terrain = Terrain::new(seed, w.spec());
        let tile_count = w.spec().tile_count();
        let per = tile_count.div_ceil(threads.max(1));
        let mut metas = vec![ColumnMeta { surface_biome: biomes::MEADOW, temp: 0.5 }; tile_count];

        // Pass 1: sample climate, biome and height for every column in parallel.
        {
            let grid_ref = &w.grid;
            let clim_ref = &terrain.clim;
            let mut iter = w
                .heights
                .chunks_mut(per)
                .zip(w.biomes.chunks_mut(per))
                .zip(metas.chunks_mut(per))
                .enumerate();
            let first = iter.next();
            std::thread::scope(|s| {
                for (ti, ((hchunk, bmchunk), mchunk)) in iter {
                    s.spawn(move || {
                        for i in 0..hchunk.len() {
                            let t = (ti * per + i) as u32;
                            let sample = clim_ref.sample(t, grid_ref.centers[t as usize]);
                            hchunk[i] = sample.height as u8;
                            bmchunk[i] = sample.biome.0;
                            mchunk[i] = ColumnMeta { surface_biome: sample.surface_biome, temp: sample.climate.temp };
                        }
                    });
                }
                if let Some((ti, ((hchunk, bmchunk), mchunk))) = first {
                    for i in 0..hchunk.len() {
                        let t = (ti * per + i) as u32;
                        let sample = clim_ref.sample(t, grid_ref.centers[t as usize]);
                        hchunk[i] = sample.height as u8;
                        bmchunk[i] = sample.biome.0;
                        mchunk[i] = ColumnMeta { surface_biome: sample.surface_biome, temp: sample.climate.temp };
                    }
                }
            });
        }

        // Compute ocean-safe cave ceilings using ring-2 minimum terrain height.
        let cave_ceil = caves::CaveGen::cave_ceilings(&w.grid, &w.heights);

        // Pass 2: fill rock/soil/water columns and carve caves in parallel.
        let lay = w.spec().layers as usize;
        let mut cave_samples = vec![0u8; tile_count];
        {
            let grid_ref = &w.grid;
            let terrain_ref = &terrain;
            let heights_ref = &w.heights;
            let ceil_ref = &cave_ceil;
            let metas_ref = &metas;
            let mut iter = w.cells.chunks_mut(per * lay).zip(cave_samples.chunks_mut(per)).enumerate();
            let first = iter.next();
            std::thread::scope(|s| {
                for (ti, (bchunk, cschunk)) in iter {
                    s.spawn(move || {
                        for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                            let t = (ti * per + i) as u32;
                            cschunk[i] = terrain_ref.fill_column(
                                grid_ref.centers[t as usize],
                                heights_ref[t as usize] as i32,
                                ceil_ref[t as usize] as i32,
                                &metas_ref[t as usize],
                                col,
                            );
                        }
                    });
                }
                if let Some((ti, (bchunk, cschunk))) = first {
                    for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                        let t = (ti * per + i) as u32;
                        cschunk[i] = terrain_ref.fill_column(
                            grid_ref.centers[t as usize],
                            heights_ref[t as usize] as i32,
                            ceil_ref[t as usize] as i32,
                            &metas_ref[t as usize],
                            col,
                        );
                    }
                }
            });
        }

        ores::place_ore_veins(&mut w, &cave_samples);
        caves::open_cave_mouth_lips(&mut w);
        flora::plant_flora(&mut w);
        w.compute_surface_floors();
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hash of the block id in every cell, one byte per cell in cell index
    /// order, and of the surface heights.
    fn world_hash(w: &World) -> u64 {
        let mut h = crate::net::Hasher64::new();
        let ids: Vec<u8> = w.cells.iter().map(|v| v.block().0 as u8).collect();
        assert!(w.cells.iter().all(|v| v.state() == 0 && v.block().0 < 256), "generated cells have no state");
        h.bytes(&ids);
        h.bytes(&w.heights);
        h.finish()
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
        assert_eq!(a.biomes, b.biomes);
    }

    #[test]
    fn world_generates_iron_and_glimmer_ore_underground() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        let iron = w.cells.iter().filter(|v| v.block() == IRON_ORE).count();
        let glimmer = w.cells.iter().filter(|v| v.block() == ORE).count();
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
        for t in 0..w.spec().tile_count() as u32 {
            let h = w.heights[t as usize] as i32;
            if h <= sea {
                continue;
            }
            land += 1;
            for &nb in w.grid.neighbors(t) {
                steps += (h - w.heights[nb as usize] as i32).abs() as f64;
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
        assert!(small.cells.iter().any(|v| v.block() == IRON_ORE) && small.cells.iter().any(|v| v.block() == WATER));
    }
}
