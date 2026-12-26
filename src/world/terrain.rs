use super::*;

#[derive(Clone, Copy)]
struct ColumnMeta {
    surface_biome: Biome,
    temp: f32,
}

pub struct Terrain {
    clim: climate::ClimateGen,
    caves: caves::CaveGen,
    seed: u64,
}

impl Terrain {
    pub fn new(seed: u64) -> Self {
        Terrain { clim: climate::ClimateGen::new(seed), caves: caves::CaveGen::new(seed), seed }
    }

    fn fill_column(&self, t: u32, d: Vec3, h: i32, cave_max_k: i32, meta: &ColumnMeta, col: &mut [Voxel]) -> u8 {
        let seed = self.seed;
        let sb = meta.surface_biome;
        let bdef = sb.def();
        let fill_top = h.max(SEA_LEVEL);
        let h_sub3 = h - 3;
        let h_sub6 = h - 6;
        let beach = h <= SEA_LEVEL + 1;
        let sub_top = if beach { bdef.shore } else { bdef.subsurface };
        let surf_block = if beach {
            bdef.shore
        } else if h >= SEA_LEVEL + 21 && meta.temp < 0.58 {
            SNOW
        } else if sb == biomes::HIGHLANDS && h >= SEA_LEVEL + 16 {
            if meta.temp < 0.45 { SNOW } else { STONE }
        } else if sb == biomes::HIGHLANDS && h <= SEA_LEVEL + 8 {
            if meta.temp < 0.40 { FROST_GRASS } else { GRASS }
        } else {
            bdef.surface
        };
        for k in 0..=fill_top {
            let b = if k <= 1 {
                BEDROCK
            } else if k < h_sub3 {
                if k < h_sub6 && k <= 64 && hash01(t as i64, k as i64, 7, seed) < 0.015 {
                    ORE
                } else if k < h_sub6 && hash01(t as i64, k as i64, 11, seed) < 0.022 {
                    IRON_ORE
                } else if sb == biomes::PRISM_REACH && k >= h - 7 {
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
        let terrain = Terrain::new(seed);
        let per = TILE_COUNT.div_ceil(threads.max(1));
        let mut metas = vec![ColumnMeta { surface_biome: biomes::MEADOW, temp: 0.5 }; TILE_COUNT];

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
        let lay = LAYERS as usize;
        {
            let grid_ref = &w.grid;
            let terrain_ref = &terrain;
            let heights_ref = &w.heights;
            let ceil_ref = &cave_ceil;
            let metas_ref = &metas;
            let mut iter = w.cells.chunks_mut(per * lay).enumerate();
            let first = iter.next();
            std::thread::scope(|s| {
                for (ti, bchunk) in iter {
                    s.spawn(move || {
                        for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                            let t = (ti * per + i) as u32;
                            let _ = terrain_ref.fill_column(
                                t,
                                grid_ref.centers[t as usize],
                                heights_ref[t as usize] as i32,
                                ceil_ref[t as usize] as i32,
                                &metas_ref[t as usize],
                                col,
                            );
                        }
                    });
                }
                if let Some((ti, bchunk)) = first {
                    for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                        let t = (ti * per + i) as u32;
                        let _ = terrain_ref.fill_column(
                            t,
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
        let w = World::generate(Grid::new(), 20261225, 4);
        assert_eq!(world_hash(&w), 0x8875_fc01_8e3f_666a);
    }

    #[test]
    fn world_generates_iron_and_glimmer_ore_underground() {
        let w = World::generate(Grid::new(), 20261225, 4);
        let iron = w.cells.iter().filter(|v| v.block() == IRON_ORE).count();
        let glimmer = w.cells.iter().filter(|v| v.block() == ORE).count();
        assert!(iron > 100_000, "too little iron ore ({iron})");
        assert!(glimmer > 50_000, "too little glimmer ore ({glimmer})");
        assert!(iron > glimmer, "iron ({iron}) should be more common than glimmer ({glimmer})");
    }
}
