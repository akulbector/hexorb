//! Climate sampling, biome classification and border-blended terrain height.

use crate::defs::biomes::{self, Biome, Climate};
use crate::noise::{hash01, Perlin};
use crate::planet::PlanetSpec;
use glam::{Vec3, Vec4};

/// Per-column surface geometry and biome result from the climate sampler.
#[derive(Clone, Copy, Debug)]
pub struct ColumnSample {
    /// Final surface layer (`< SEA_LEVEL` means ocean).
    pub height: i32,
    /// Primary biome stored in `World::biomes`.
    pub biome: Biome,
    /// Biome chosen for this column's surface/subsurface blocks after border blending.
    pub surface_biome: Biome,
    pub climate: Climate,
}

/// Direction-only terrain sample used for coarse distant patches: matches
/// `ColumnSample::height` and gives both primary and secondary biome weights
/// so distant borders blend smoothly without per-column dither noise.
#[derive(Clone, Copy, Debug)]
pub struct CoarseSample {
    pub height: i32,
    pub primary: Biome,
    pub secondary: Biome,
    pub second_share: f32,
    pub temp: f32,
}

pub struct ClimateGen {
    pn: Perlin,
    pm: Perlin,
    pmoist: Perlin,
    ptemp: Perlin,
    pspark: Perlin,
    seed: u64,
    r_sea: f32,
    sea_level: i32,
    layers: i32,
}

impl ClimateGen {
    pub fn new(seed: u64, spec: &PlanetSpec) -> Self {
        ClimateGen {
            pn: Perlin::new(seed),
            pm: Perlin::new(seed.wrapping_add(1)),
            pmoist: Perlin::new(seed.wrapping_add(4)),
            ptemp: Perlin::new(seed.wrapping_add(5)),
            pspark: Perlin::new(seed.wrapping_add(6)),
            seed,
            r_sea: spec.r_sea,
            sea_level: spec.sea_level,
            layers: spec.layers,
        }
    }

    /// Organic patch noise for polar ice floes, warm reef coral mounds and shallow sandbars.
    #[inline]
    pub fn sea_patch(&self, d: Vec3, scale: f32) -> f32 {
        let p = d * (self.r_sea / scale);
        self.pmoist.noise(p.x, p.y, p.z)
    }

    /// Sample continuous climate, primary biome, blended surface biome and terrain height
    /// for column `t` at unit sphere direction `d`.
    pub fn sample(&self, t: u32, d: Vec3) -> ColumnSample {
        let p = d * self.r_sea;
        let cont = self.pn.fbm(p.x / 95.0, p.y / 95.0, p.z / 95.0, 4);
        let detail = self.pn.fbm(p.x / 24.0 + 50.0, p.y / 24.0, p.z / 24.0, 2);
        let ridge = (1.0 - self.pm.fbm(p.x / 42.0, p.y / 42.0, p.z / 42.0, 2).abs()).clamp(0.0, 1.0);
        let land = (cont + 0.08).max(0.0);

        // Elevation index for highlands (0 low coast .. 1 mountain ridges).
        let elev = (land * 0.9 + ridge.powi(2) * 0.65 * land.min(0.85)).clamp(0.0, 1.0);
        // Latitude drives temperature: cold at the poles (|d.y| -> 1), hot at the equator (|d.y| -> 0).
        let lat = d.y.abs();
        let temp_n = self.ptemp.noise(p.x / 65.0, p.y / 65.0, p.z / 65.0);
        let temp = (1.0 - lat + temp_n * 0.14 - (elev - 0.45).max(0.0) * 0.25).clamp(0.0, 1.0);
        let moist_n = self.pmoist.fbm(p.x / 76.0, p.y / 76.0, p.z / 76.0, 2);
        let moist = (0.50 + moist_n * 0.65).clamp(0.0, 1.0);
        let spark_n = self.pspark.fbm(p.x / 64.0, p.y / 64.0, p.z / 64.0, 2);
        let spark = (0.44 + spark_n * 0.62).clamp(0.0, 1.0);

        let climate = Climate { temp, moist, elev, spark };
        let (primary, secondary, ratio) = biomes::classify(climate);
        let (base_h, amp_h, ridge_h) = biomes::blended_height_params(climate);

        // Smooth transition from seabed below SEA_LEVEL to biome-shaped land above.
        let land_blend = ((cont + 0.08) / 0.14).clamp(0.0, 1.0);
        let sea_level = self.sea_level;
        let sea_h = sea_level as f32 + (cont + 0.08) * 18.0 + detail * 2.5;
        let land_h = sea_level as f32
            + base_h * land_blend
            + (cont + 0.08) * 13.0
            + detail * (3.2 * amp_h)
            + ridge.powi(3) * (20.0 * ridge_h) * land.min(0.65);
        let raw_h = sea_h * (1.0 - land_blend) + land_h * land_blend;
        let height = (raw_h.round() as i32).clamp(sea_level - 26, self.layers - 14);

        // Organic border blending over several columns when two biomes have close weights.
        let surface_biome = if ratio > 0.22 {
            let p_second = ((ratio - 0.22) / 0.28).clamp(0.0, 0.5);
            if hash01(t as i64, 19, 3, self.seed) < p_second {
                secondary
            } else {
                primary
            }
        } else {
            primary
        };

        ColumnSample { height, biome: primary, surface_biome, climate }
    }

    /// 4-wide SIMD variant of `sample` for fast worldgen, matching `sample` per column.
    pub fn sample4(&self, ts: [u32; 4], ds: [Vec3; 4]) -> [ColumnSample; 4] {
        let px = Vec4::new(ds[0].x, ds[1].x, ds[2].x, ds[3].x) * self.r_sea;
        let py = Vec4::new(ds[0].y, ds[1].y, ds[2].y, ds[3].y) * self.r_sea;
        let pz = Vec4::new(ds[0].z, ds[1].z, ds[2].z, ds[3].z) * self.r_sea;

        let cont = self.pn.fbm4(px / 95.0, py / 95.0, pz / 95.0, 4).to_array();
        let detail = self.pn.fbm4(px / 24.0 + 50.0, py / 24.0, pz / 24.0, 2).to_array();
        let ridge_n = self.pm.fbm4(px / 42.0, py / 42.0, pz / 42.0, 2).to_array();
        let temp_n = self.ptemp.noise4(px / 65.0, py / 65.0, pz / 65.0).to_array();
        let moist_n = self.pmoist.fbm4(px / 76.0, py / 76.0, pz / 76.0, 2).to_array();
        let spark_n = self.pspark.fbm4(px / 64.0, py / 64.0, pz / 64.0, 2).to_array();

        let sea_level = self.sea_level;
        std::array::from_fn(|k| {
            let ridge = (1.0 - ridge_n[k].abs()).clamp(0.0, 1.0);
            let land = (cont[k] + 0.08).max(0.0);
            let elev = (land * 0.9 + ridge.powi(2) * 0.65 * land.min(0.85)).clamp(0.0, 1.0);
            let lat = ds[k].y.abs();
            let temp = (1.0 - lat + temp_n[k] * 0.14 - (elev - 0.45).max(0.0) * 0.25).clamp(0.0, 1.0);
            let moist = (0.50 + moist_n[k] * 0.65).clamp(0.0, 1.0);
            let spark = (0.44 + spark_n[k] * 0.62).clamp(0.0, 1.0);

            let climate = Climate { temp, moist, elev, spark };
            let (primary, secondary, ratio) = biomes::classify(climate);
            let (base_h, amp_h, ridge_h) = biomes::blended_height_params(climate);

            let land_blend = ((cont[k] + 0.08) / 0.14).clamp(0.0, 1.0);
            let sea_h = sea_level as f32 + (cont[k] + 0.08) * 18.0 + detail[k] * 2.5;
            let land_h = sea_level as f32
                + base_h * land_blend
                + (cont[k] + 0.08) * 13.0
                + detail[k] * (3.2 * amp_h)
                + ridge.powi(3) * (20.0 * ridge_h) * land.min(0.65);
            let raw_h = sea_h * (1.0 - land_blend) + land_h * land_blend;
            let height = (raw_h.round() as i32).clamp(sea_level - 26, self.layers - 14);
            let surface_biome = if ratio > 0.22 {
                let p_second = ((ratio - 0.22) / 0.28).clamp(0.0, 0.5);
                if hash01(ts[k] as i64, 19, 3, self.seed) < p_second {
                    secondary
                } else {
                    primary
                }
            } else {
                primary
            };
            ColumnSample { height, biome: primary, surface_biome, climate }
        })
    }

    /// Evaluate 4 unit sphere directions at once for coarse distant terrain.
    /// Heights match `sample` to within 0..1 blocks (exact up to SIMD rounding).
    pub fn sample_coarse4(&self, ds: [Vec3; 4]) -> [CoarseSample; 4] {
        let px = Vec4::new(ds[0].x, ds[1].x, ds[2].x, ds[3].x) * self.r_sea;
        let py = Vec4::new(ds[0].y, ds[1].y, ds[2].y, ds[3].y) * self.r_sea;
        let pz = Vec4::new(ds[0].z, ds[1].z, ds[2].z, ds[3].z) * self.r_sea;

        let cont = self.pn.fbm4(px / 95.0, py / 95.0, pz / 95.0, 4).to_array();
        let detail = self.pn.fbm4(px / 24.0 + 50.0, py / 24.0, pz / 24.0, 2).to_array();
        let ridge_n = self.pm.fbm4(px / 42.0, py / 42.0, pz / 42.0, 2).to_array();
        let temp_n = self.ptemp.noise4(px / 65.0, py / 65.0, pz / 65.0).to_array();
        let moist_n = self.pmoist.fbm4(px / 76.0, py / 76.0, pz / 76.0, 2).to_array();
        let spark_n = self.pspark.fbm4(px / 64.0, py / 64.0, pz / 64.0, 2).to_array();

        let sea_level = self.sea_level;
        let lo = sea_level - 26;
        let hi = self.layers - 14;
        std::array::from_fn(|k| {
            let ridge = (1.0 - ridge_n[k].abs()).clamp(0.0, 1.0);
            let land = (cont[k] + 0.08).max(0.0);
            let elev = (land * 0.9 + ridge.powi(2) * 0.65 * land.min(0.85)).clamp(0.0, 1.0);
            let lat = ds[k].y.abs();
            let temp = (1.0 - lat + temp_n[k] * 0.14 - (elev - 0.45).max(0.0) * 0.25).clamp(0.0, 1.0);
            let moist = (0.50 + moist_n[k] * 0.65).clamp(0.0, 1.0);
            let spark = (0.44 + spark_n[k] * 0.62).clamp(0.0, 1.0);

            let climate = Climate { temp, moist, elev, spark };
            let (primary, secondary, ratio) = biomes::classify(climate);
            let (base_h, amp_h, ridge_h) = biomes::blended_height_params(climate);

            let land_blend = ((cont[k] + 0.08) / 0.14).clamp(0.0, 1.0);
            let sea_h = sea_level as f32 + (cont[k] + 0.08) * 18.0 + detail[k] * 2.5;
            let land_h = sea_level as f32
                + base_h * land_blend
                + (cont[k] + 0.08) * 13.0
                + detail[k] * (3.2 * amp_h)
                + ridge.powi(3) * (20.0 * ridge_h) * land.min(0.65);
            let raw_h = (sea_h * (1.0 - land_blend) + land_h * land_blend).clamp(lo as f32, hi as f32);
            let height = (raw_h.round() as i32).clamp(lo, hi);
            let second_share = if ratio > 0.22 { ((ratio - 0.22) / 0.28).clamp(0.0, 0.5) } else { 0.0 };
            CoarseSample { height, primary, secondary, second_share, temp }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::biomes::BIOME_COUNT;
    use crate::planet::{Grid, PlanetSpec};

    #[test]
    fn default_seed_covers_every_biome_within_bounds_and_poles_to_equator() {
        let grid = Grid::new(PlanetSpec::default_size());
        let clim = ClimateGen::new(20261225, &grid.spec);
        let tile_count = grid.spec.tile_count();
        let sea_level = grid.spec.sea_level;
        let mut land = 0usize;
        let mut counts = [0usize; BIOME_COUNT];
        let mut border_blends = 0usize;
        let mut pole_temp_sum = 0.0f64;
        let mut pole_n = 0usize;
        let mut eq_temp_sum = 0.0f64;
        let mut eq_n = 0usize;

        for l in 0..tile_count as u32 {
            let d = grid.center(grid.tile_of_legacy(l).unwrap());
            let s = clim.sample(l, d);
            if d.y.abs() > 0.92 {
                pole_temp_sum += s.climate.temp as f64;
                pole_n += 1;
            } else if d.y.abs() < 0.08 {
                eq_temp_sum += s.climate.temp as f64;
                eq_n += 1;
            }
            if s.height > sea_level {
                land += 1;
                counts[s.biome.0 as usize] += 1;
                if s.surface_biome != s.biome {
                    border_blends += 1;
                }
            }
        }
        assert!(land > tile_count / 4, "too little land ({land})");
        assert!(land < tile_count * 4 / 5, "too little ocean ({land})");
        assert!(border_blends > 1000, "biome borders should blend across columns ({border_blends})");
        assert!(
            pole_temp_sum / pole_n as f64 + 0.5 < eq_temp_sum / eq_n as f64,
            "equator must be much warmer than poles"
        );
        for b in crate::defs::biomes::surface_biomes() {
            let pct = counts[b.0 as usize] as f64 * 100.0 / land as f64;
            assert!(
                (2.0..=40.0).contains(&pct),
                "biome {} covers {pct:.2}% of land (expected 2%..40%); counts={counts:?}",
                b.name()
            );
        }
        // Every biome is reachable from the planet surface (BFS across tiles with <= 1-block land steps or swimming).
        let ids = grid.id_space() as u32;
        let sample = |t: u32| grid.is_tile(t).then(|| clim.sample(grid.legacy(t), grid.center(t)));
        let heights: Vec<i32> = (0..ids).map(|t| sample(t).map_or(0, |s| s.height)).collect();
        let biomes: Vec<Biome> = (0..ids).map(|t| sample(t).map_or(crate::defs::biomes::MEADOW, |s| s.biome)).collect();
        let start = (0..ids).find(|&t| heights[t as usize] > sea_level).unwrap();
        let mut seen = vec![false; ids as usize];
        let mut q = std::collections::VecDeque::new();
        seen[start as usize] = true;
        q.push_back(start);
        let mut reached = [false; BIOME_COUNT];
        while let Some(t) = q.pop_front() {
            let h = heights[t as usize];
            if h > sea_level {
                reached[biomes[t as usize].0 as usize] = true;
            }
            let eff_h = h.max(sea_level);
            for nb in grid.neighbors(t) {
                if !seen[nb as usize] && (heights[nb as usize].max(sea_level) - eff_h).abs() <= 2 {
                    seen[nb as usize] = true;
                    q.push_back(nb);
                }
            }
        }
        for b in crate::defs::biomes::surface_biomes() {
            assert!(reached[b.0 as usize], "biome {} is not reachable from spawn", b.name());
        }
    }

    #[test]
    fn coarse_sampler_matches_full_climate_height_and_biomes() {
        let grid = Grid::new(PlanetSpec::default_size());
        let clim = ClimateGen::new(20261225, &grid.spec);
        let mut dirs = Vec::new();
        for l in (0..grid.spec.tile_count() as u32).step_by(97) {
            let t = grid.tile_of_legacy(l).unwrap();
            dirs.push((l, grid.center(t)));
        }
        let mut max_diff = 0i32;
        for chunk in dirs.chunks(4) {
            let mut ds = [Vec3::Y; 4];
            for (k, &(_, d)) in chunk.iter().enumerate() {
                ds[k] = d;
            }
            let got = clim.sample_coarse4(ds);
            for (k, &(l, d)) in chunk.iter().enumerate() {
                let full = clim.sample(l, d);
                max_diff = max_diff.max((got[k].height - full.height).abs());
                assert_eq!(got[k].primary, full.biome);
            }
        }
        assert!(max_diff <= 1, "coarse height diverged by {max_diff} blocks");
        for b in crate::defs::blocks::BLOCKS.iter().enumerate() {
            let c = crate::defs::blocks::Block(b.0 as u16).coarse_color();
            assert!(c.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.25));
        }
    }
}
