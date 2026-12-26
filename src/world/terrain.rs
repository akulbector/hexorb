use super::*;

pub struct Terrain {
    clim: climate::ClimateGen,
    pc1: Perlin,
    pc2: Perlin,
}

impl Terrain {
    pub fn new(seed: u64) -> Self {
        Terrain {
            clim: climate::ClimateGen::new(seed),
            pc1: Perlin::new(seed.wrapping_add(2)),
            pc2: Perlin::new(seed.wrapping_add(3)),
        }
    }

    #[inline(always)]
    fn cave_scaled(&self, p: Vec3) -> bool {
        let a = self.pc1.noise(p.x, p.y, p.z);
        if a.abs() > 0.075 {
            return false;
        }
        let b = self.pc2.noise(p.x, p.y, p.z);
        b.abs() < 0.075
    }

    fn fill_column(&self, t: u32, d: Vec3, col: &mut [Voxel], seed: u64, cave_radii: &[f32; LAYERS as usize]) -> (u8, u8) {
        let sample = self.clim.sample(t, d);
        let h = sample.height;
        let sb = sample.surface_biome;
        let bdef = sb.def();
        let fill_top = h.max(SEA_LEVEL);
        let h_sub3 = h - 3;
        let h_sub6 = h - 6;
        let beach = h <= SEA_LEVEL + 1;
        let sub_top = if beach { bdef.shore } else { bdef.subsurface };
        let surf_block = if beach {
            bdef.shore
        } else if h >= SEA_LEVEL + 21 && sample.climate.temp < 0.58 {
            SNOW
        } else if sb == biomes::HIGHLANDS && h >= SEA_LEVEL + 16 {
            if sample.climate.temp < 0.45 { SNOW } else { STONE }
        } else if sb == biomes::HIGHLANDS && h <= SEA_LEVEL + 8 {
            if sample.climate.temp < 0.40 { FROST_GRASS } else { GRASS }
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
        // caves, kept away from the sea floor so they do not flood;
        // the deepest cave cells hold still lava pools
        let top = if h > SEA_LEVEL + 1 { h - 1 } else { (h - 8).min(SEA_LEVEL - 30) };
        let k_end = top.max(4) as usize;
        let mut k = 4usize;
        let dx = glam::Vec4::splat(d.x);
        let dy = glam::Vec4::splat(d.y);
        let dz = glam::Vec4::splat(d.z);
        while k + 4 <= k_end {
            let r = glam::Vec4::new(cave_radii[k], cave_radii[k + 1], cave_radii[k + 2], cave_radii[k + 3]);
            let px = dx * r;
            let py = dy * r;
            let pz = dz * r;
            let a = self.pc1.noise4(px, py, pz).to_array();
            for (j, &v) in a.iter().enumerate() {
                if v.abs() <= 0.075 {
                    let kj = k + j;
                    let p = d * cave_radii[kj];
                    if self.pc2.noise(p.x, p.y, p.z).abs() < 0.075 {
                        col[kj] = if kj <= 22 { LAVA } else { AIR }.into();
                    }
                }
            }
            k += 4;
        }
        while k < k_end {
            let p = d * cave_radii[k];
            if self.cave_scaled(p) {
                col[k] = if k <= 22 { LAVA } else { AIR }.into();
            }
            k += 1;
        }
        (h as u8, sample.biome.0)
    }
}

impl World {
    pub fn generate(grid: Grid, seed: u64, threads: usize) -> World {
        let mut w = World::empty(grid, seed);
        let terrain = Terrain::new(seed);
        let mut cave_radii = [0.0f32; LAYERS as usize];
        let half = &*planet::LAYER_RADII_HALF;
        for k in 0..LAYERS as usize {
            cave_radii[k] = half[k] * (1.0 / 18.0);
        }
        let per = TILE_COUNT.div_ceil(threads.max(1));
        let lay = LAYERS as usize;
        let mut iter = w
            .cells
            .chunks_mut(per * lay)
            .zip(w.heights.chunks_mut(per))
            .zip(w.biomes.chunks_mut(per))
            .enumerate();
        let first = iter.next();
        let grid = &w.grid;
        let terrain_ref = &terrain;
        let cave_ref = &cave_radii;
        std::thread::scope(|s| {
            for (ti, ((bchunk, hchunk), bmchunk)) in iter {
                s.spawn(move || {
                    for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                        let t = (ti * per + i) as u32;
                        let (h, bm) = terrain_ref.fill_column(t, grid.centers[t as usize], col, seed, cave_ref);
                        hchunk[i] = h;
                        bmchunk[i] = bm;
                    }
                });
            }
            if let Some((ti, ((bchunk, hchunk), bmchunk))) = first {
                for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                    let t = (ti * per + i) as u32;
                    let (h, bm) = terrain_ref.fill_column(t, grid.centers[t as usize], col, seed, cave_ref);
                    hchunk[i] = h;
                    bmchunk[i] = bm;
                }
            }
        });
        w.plant_trees();
        w.compute_surface_floors();
        w
    }

    fn plant_trees(&mut self) {
        for t in 0..TILE_COUNT as u32 {
            let h = self.heights[t as usize] as i32;
            if self.get(t, h) != GRASS || hash01(t as i64, 3, 5, self.seed ^ 77) > 0.012 {
                continue;
            }
            let tall = 4 + (hash01(t as i64, 9, 1, self.seed ^ 99) * 3.0) as i32;
            let r2 = self.grid.ring(t, 2);
            let r1 = self.grid.ring(t, 1);
            for dy in -2..=1i32 {
                let k = h + tall + dy;
                let tiles = if dy <= -1 { &r2 } else { &r1 };
                for &n in tiles {
                    if self.get(n, k) == AIR {
                        self.set_raw(n, k, LEAVES);
                    }
                }
            }
            if self.get(t, h + tall + 2) == AIR {
                self.set_raw(t, h + tall + 2, LEAVES);
            }
            for d in 1..=tall {
                self.set_raw(t, h + d, LOG);
            }
            self.set_raw(t, h, DIRT);
        }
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
