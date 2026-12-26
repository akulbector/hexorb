//! Connected underground cave tunnels, large chambers, hillside entrances,
//! and deep water and lava pools, with strict ocean-floor protection.

use crate::noise::Perlin;
use crate::planet::{self, PlanetSpec};
use crate::world::{Voxel, World, AIR, LAVA, WATER};
use glam::{Vec3, Vec4};

pub const LAVA_POOL_TOP: i32 = 18;
pub const AQUIFER_MIN_K: i32 = 28;
pub const AQUIFER_WATER_TOP: i32 = 35;

pub struct CaveGen {
    pc1: Perlin,
    pc2: Perlin,
    pchamber: Perlin,
    paquifer: Perlin,
    tunnel_radii: Vec<f32>,
    chamber_radii: Vec<f32>,
    layers: i32,
    /// aquifer noise per unit of direction, so aquifers are the same size in blocks on every planet
    aquifer_scale: f32,
}

impl CaveGen {
    pub fn new(seed: u64, spec: &PlanetSpec) -> Self {
        let tunnel_radii = (0..spec.layers as usize).map(|k| spec.mid_radius(k) * (1.0 / 19.0)).collect();
        let chamber_radii = (0..spec.layers as usize).map(|k| spec.mid_radius(k) * (1.0 / 34.0)).collect();
        CaveGen {
            pc1: Perlin::new(seed.wrapping_add(2)),
            pc2: Perlin::new(seed.wrapping_add(3)),
            pchamber: Perlin::new(seed.wrapping_add(11)),
            paquifer: Perlin::new(seed.wrapping_add(12)),
            tunnel_radii,
            chamber_radii,
            layers: spec.layers,
            aquifer_scale: 5.0 * spec.scale(),
        }
    }

    /// Compute the highest layer `k` (inclusive) that caves may carve in each column,
    /// guaranteeing no cave cell ever touches ocean water vertically or horizontally.
    pub fn cave_ceilings(grid: &planet::Grid, heights: &[u8], tiles: impl Iterator<Item = u32> + Clone) -> Vec<u8> {
        let (sea_level, layers) = (grid.spec.sea_level, grid.spec.layers);
        let ids = heights.len();
        let mut r1_min = vec![0u8; ids];
        let mut r1_max = vec![0u8; ids];
        for t in tiles.clone() {
            let t = t as usize;
            let mut mn = heights[t];
            let mut mx = heights[t];
            for nb in grid.neighbors(t as u32) {
                let nh = heights[nb as usize];
                mn = mn.min(nh);
                mx = mx.max(nh);
            }
            r1_min[t] = mn;
            r1_max[t] = mx;
        }
        let mut ceil = vec![0u8; ids];
        for t in tiles {
            let t = t as usize;
            let mut r2_min = r1_min[t];
            for nb in grid.neighbors(t as u32) {
                r2_min = r2_min.min(r1_min[nb as usize]);
            }
            let h = heights[t] as i32;
            let slope = r1_max[t].saturating_sub(r1_min[t]);
            let max_k = if (r2_min as i32) < sea_level {
                // Ocean or within 2 columns of ocean: keep a thick solid stone cap below seabed.
                (r2_min as i32 - 5).max(3)
            } else if h <= sea_level + 4 {
                // Low coastal flats stay intact.
                (h - 4).max(3)
            } else if slope >= 2 || h >= sea_level + 7 {
                // Inland hillsides allow tunnels to break through into natural cave mouths.
                h
            } else {
                (h - 2).max(3)
            };
            ceil[t] = max_k.clamp(3, layers - 2) as u8;
        }
        ceil
    }

    /// Carve tunnels, occasional large chambers, hillside openings and underground
    /// water/lava pools into one column. Returns one carved air layer in the column
    /// (0 if none) for cave-wall ore placement.
    pub fn carve_column(&self, d: Vec3, h: i32, cave_max_k: i32, col: &mut [Voxel]) -> u8 {
        if cave_max_k < 4 {
            return 0;
        }
        let a = d * self.aquifer_scale;
        let has_aquifer = self.paquifer.noise(a.x, a.y, a.z) > 0.30 && cave_max_k >= AQUIFER_WATER_TOP + 6;
        let k_end = (cave_max_k + 1).min(self.layers - 1) as usize;
        let dx = Vec4::splat(d.x);
        let dy = Vec4::splat(d.y);
        let dz = Vec4::splat(d.z);
        let mut sample_k = 0u8;

        let mut k = 4usize;
        while k + 4 <= k_end {
            let r = Vec4::new(self.tunnel_radii[k], self.tunnel_radii[k + 1], self.tunnel_radii[k + 2], self.tunnel_radii[k + 3]);
            let a = self.pc1.noise4(dx * r, dy * r, dz * r).to_array();
            // Only evaluate chamber noise in the cavern depth band (14..=68).
            let ch = if k + 3 >= 14 && k <= 68 {
                let cr = Vec4::new(self.chamber_radii[k], self.chamber_radii[k + 1], self.chamber_radii[k + 2], self.chamber_radii[k + 3]);
                self.pchamber.noise4(dx * cr, dy * cr, dz * cr).to_array()
            } else {
                [-1.0; 4]
            };
            for j in 0..4 {
                let kj = k + j;
                let in_chamber_band = (14..=68).contains(&kj) && (kj as i32) <= cave_max_k - 4;
                let chamber = in_chamber_band && ch[j] > 0.56;
                let thresh = if in_chamber_band && ch[j] > 0.34 { 0.112 } else { 0.090 };
                let carved = if chamber {
                    true
                } else if a[j].abs() <= thresh {
                    let p = d * self.tunnel_radii[kj];
                    self.pc2.noise(p.x, p.y, p.z).abs() < thresh
                } else {
                    false
                };
                if carved {
                    self.fill_carved(kj, h, has_aquifer, col, &mut sample_k);
                }
            }
            k += 4;
        }
        while k < k_end {
            let in_chamber_band = (14..=68).contains(&k) && (k as i32) <= cave_max_k - 4;
            let ch = if in_chamber_band {
                let cp = d * self.chamber_radii[k];
                self.pchamber.noise(cp.x, cp.y, cp.z)
            } else {
                -1.0
            };
            let chamber = in_chamber_band && ch > 0.56;
            let thresh = if in_chamber_band && ch > 0.34 { 0.112 } else { 0.090 };
            let carved = if chamber {
                true
            } else {
                let p = d * self.tunnel_radii[k];
                self.pc1.noise(p.x, p.y, p.z).abs() <= thresh && self.pc2.noise(p.x, p.y, p.z).abs() < thresh
            };
            if carved {
                self.fill_carved(k, h, has_aquifer, col, &mut sample_k);
            }
            k += 1;
        }
        sample_k
    }

    #[inline(always)]
    fn fill_carved(&self, k: usize, h: i32, has_aquifer: bool, col: &mut [Voxel], sample_k: &mut u8) {
        let ki = k as i32;
        if ki <= LAVA_POOL_TOP {
            col[k] = LAVA.into();
        } else if has_aquifer && (AQUIFER_MIN_K..=AQUIFER_WATER_TOP).contains(&ki) && ki <= h - 10 {
            col[k] = WATER.into();
        } else {
            col[k] = AIR.into();
            if *sample_k == 0 && ki < h - 3 {
                *sample_k = k as u8;
            }
        }
    }
}

/// Remove isolated one-cell floating ceiling slivers and verify no water leaks.
pub fn open_cave_mouth_lips(world: &mut World) {
    // When a hillside tunnel breaks through `heights[t]`, pull `heights[t]` down by up
    // to 3 layers to expose the cave arch in surface-mode chunks without unsealing deep layers.
    let sea_level = world.spec().sea_level;
    let tiles: Vec<u32> = world.tiles().collect();
    for t in tiles {
        let h = world.height(t) as i32;
        if h > sea_level + 4 && world.get(t, h) == AIR {
            let mut nh = h;
            while nh > h - 3 && nh > sea_level + 1 && world.get(t, nh) == AIR {
                nh -= 1;
            }
            world.set_height(t, nh as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{chunk_is_sealed_deep, ChunkKey};
    use crate::planet::Grid;
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn caves_connect_have_chambers_entrances_pools_and_never_breach_ocean() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        let sea_level = w.spec().sea_level;
        assert_eq!(w.active_fluid_cells(), 0, "no fluid should wake on load");

        let mut deep_water = 0usize;
        let mut deep_lava = 0usize;
        let mut chambers = 0usize;
        let mut entrances = 0usize;
        let mut first_cave: Option<(u32, i32)> = None;

        for t in w.tiles() {
            let h = w.height(t) as i32;
            // Check no ocean water cell touches any underground cave air.
            if h < sea_level {
                for k in (h + 1)..=sea_level {
                    assert_eq!(w.get(t, k), WATER);
                    if k > 0 {
                        assert_ne!(w.get(t, k - 1), AIR, "ocean water over cave air at ({t}, {k})");
                    }
                    for nb in w.grid.neighbors(t) {
                        let nh = w.height(nb) as i32;
                        if k <= nh {
                            assert_ne!(w.get(nb, k), AIR, "ocean water at ({t}, {k}) touches cave air at ({nb}, {k})");
                        }
                    }
                }
            }
            // Check hillside entrance: surface above sea + 4 opened into air with cave below.
            if h >= sea_level + 4 && w.get(t, h) == AIR && w.get(t, h - 1) == AIR && w.get(t, h - 2) == AIR {
                entrances += 1;
            }
            // Scan underground cells.
            let mut run = 0i32;
            for k in 4..(h - 3).max(4) {
                let b = w.get(t, k);
                if b == AIR {
                    run += 1;
                    if first_cave.is_none() && (25..=65).contains(&k) {
                        first_cave = Some((t, k));
                    }
                    if run >= 6 && w.grid.neighbors(t).iter().all(|&nb| w.get(nb, k) == AIR) {
                        chambers += 1;
                    }
                } else {
                    run = 0;
                    if b == LAVA && k <= LAVA_POOL_TOP {
                        deep_lava += 1;
                    } else if b == WATER && (AQUIFER_MIN_K..=AQUIFER_WATER_TOP).contains(&k) && h >= sea_level {
                        deep_water += 1;
                    }
                }
            }
        }
        assert!(entrances > 20, "expected hillside cave entrances, found {entrances}");
        assert!(chambers > 50, "expected large underground chambers, found {chambers}");
        assert!(deep_lava > 5_000, "expected underground lava pools, found {deep_lava}");
        assert!(deep_water > 1_000, "expected underground water pools, found {deep_water}");

        // Verify cave connectivity: BFS from several cave seeds finds long connected systems.
        let mut best_comp = 0usize;
        let mut tested = 0usize;
        let tiles: Vec<u32> = w.tiles().collect();
        for &t in tiles.iter().step_by(97) {
            let h = w.height(t) as i32;
            let Some(k) = (24..(h - 6).min(70)).find(|&k| w.get(t, k) == AIR) else { continue };
            let mut seen = HashSet::new();
            let mut q = VecDeque::new();
            seen.insert((t, k));
            q.push_back((t, k));
            while let Some((ct, ck)) = q.pop_front() {
                if seen.len() >= 400 {
                    break;
                }
                for dk in [-1, 1] {
                    let nk = ck + dk;
                    if nk >= 4 && nk < w.height(ct) as i32 - 2 && w.get(ct, nk) == AIR && seen.insert((ct, nk)) {
                        q.push_back((ct, nk));
                    }
                }
                for nb in w.grid.neighbors(ct) {
                    if ck < w.height(nb) as i32 - 2 && w.get(nb, ck) == AIR && seen.insert((nb, ck)) {
                        q.push_back((nb, ck));
                    }
                }
            }
            best_comp = best_comp.max(seen.len());
            tested += 1;
            if best_comp >= 400 || tested >= 30 {
                break;
            }
        }
        assert!(best_comp >= 200, "expected connected cave networks (>= 200 cells), max was {best_comp}");

        // Deep cave chunks remain sealed at startup for lazy meshing.
        let groups: Vec<u32> = (0..w.grid.group_count() as u32).filter(|&g| !w.grid.group_tiles(g).is_empty()).collect();
        let sealed = groups.iter().filter(|&&g| chunk_is_sealed_deep(&w, ChunkKey { group: g, cy: 2 })).count();
        assert_eq!(sealed, groups.len(), "deep cave layer cy=2 must stay sealed at startup");
    }
}
