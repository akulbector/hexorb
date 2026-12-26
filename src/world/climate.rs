//! Climate sampling, biome classification and border-blended terrain height.

use crate::defs::biomes::{self, Biome, Climate};
use crate::noise::{hash01, Perlin};
use crate::planet::{self, LAYERS, SEA_LEVEL};
use glam::Vec3;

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

pub struct ClimateGen {
    pn: Perlin,
    pm: Perlin,
    pmoist: Perlin,
    ptemp: Perlin,
    pspark: Perlin,
    seed: u64,
}

impl ClimateGen {
    pub fn new(seed: u64) -> Self {
        ClimateGen {
            pn: Perlin::new(seed),
            pm: Perlin::new(seed.wrapping_add(1)),
            pmoist: Perlin::new(seed.wrapping_add(4)),
            ptemp: Perlin::new(seed.wrapping_add(5)),
            pspark: Perlin::new(seed.wrapping_add(6)),
            seed,
        }
    }

    /// Sample continuous climate, primary biome, blended surface biome and terrain height
    /// for column `t` at unit sphere direction `d`.
    pub fn sample(&self, t: u32, d: Vec3) -> ColumnSample {
        let p = d * planet::R_SEA;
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
        let sea_h = SEA_LEVEL as f32 + (cont + 0.08) * 18.0 + detail * 2.5;
        let land_h = SEA_LEVEL as f32
            + base_h * land_blend
            + (cont + 0.08) * 13.0
            + detail * (3.2 * amp_h)
            + ridge.powi(3) * (20.0 * ridge_h) * land.min(0.65);
        let raw_h = sea_h * (1.0 - land_blend) + land_h * land_blend;
        let height = (raw_h.round() as i32).clamp(SEA_LEVEL - 26, LAYERS - 14);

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::biomes::{ALL_BIOMES, BIOME_COUNT};
    use crate::planet::{Grid, TILE_COUNT};

    #[test]
    fn default_seed_covers_every_biome_within_bounds_and_poles_to_equator() {
        let grid = Grid::new();
        let clim = ClimateGen::new(20261225);
        let mut land = 0usize;
        let mut counts = [0usize; BIOME_COUNT];
        let mut border_blends = 0usize;
        let mut pole_temp_sum = 0.0f64;
        let mut pole_n = 0usize;
        let mut eq_temp_sum = 0.0f64;
        let mut eq_n = 0usize;

        for t in 0..TILE_COUNT as u32 {
            let d = grid.centers[t as usize];
            let s = clim.sample(t, d);
            if d.y.abs() > 0.92 {
                pole_temp_sum += s.climate.temp as f64;
                pole_n += 1;
            } else if d.y.abs() < 0.08 {
                eq_temp_sum += s.climate.temp as f64;
                eq_n += 1;
            }
            if s.height > SEA_LEVEL {
                land += 1;
                counts[s.biome.0 as usize] += 1;
                if s.surface_biome != s.biome {
                    border_blends += 1;
                }
            }
        }
        assert!(land > TILE_COUNT / 4, "too little land ({land})");
        assert!(land < TILE_COUNT * 4 / 5, "too little ocean ({land})");
        assert!(border_blends > 1000, "biome borders should blend across columns ({border_blends})");
        assert!(
            pole_temp_sum / pole_n as f64 + 0.5 < eq_temp_sum / eq_n as f64,
            "equator must be much warmer than poles"
        );
        for &b in ALL_BIOMES {
            let pct = counts[b.0 as usize] as f64 * 100.0 / land as f64;
            assert!(
                (2.0..=40.0).contains(&pct),
                "biome {} covers {pct:.2}% of land (expected 2%..40%); counts={counts:?}",
                b.name()
            );
        }
        // Every biome is reachable from the planet surface (BFS across tiles with <= 1-block land steps or swimming).
        let heights: Vec<i32> = (0..TILE_COUNT as u32).map(|t| clim.sample(t, grid.centers[t as usize]).height).collect();
        let biomes: Vec<Biome> = (0..TILE_COUNT as u32).map(|t| clim.sample(t, grid.centers[t as usize]).biome).collect();
        let start = (0..TILE_COUNT as u32).find(|&t| heights[t as usize] > SEA_LEVEL).unwrap();
        let mut seen = vec![false; TILE_COUNT];
        let mut q = std::collections::VecDeque::new();
        seen[start as usize] = true;
        q.push_back(start);
        let mut reached = [false; BIOME_COUNT];
        while let Some(t) = q.pop_front() {
            let h = heights[t as usize];
            if h > SEA_LEVEL {
                reached[biomes[t as usize].0 as usize] = true;
            }
            let eff_h = h.max(SEA_LEVEL);
            for &nb in grid.neighbors(t) {
                if !seen[nb as usize] && (heights[nb as usize].max(SEA_LEVEL) - eff_h).abs() <= 2 {
                    seen[nb as usize] = true;
                    q.push_back(nb);
                }
            }
        }
        for &b in ALL_BIOMES {
            assert!(reached[b.0 as usize], "biome {} is not reachable from spawn", b.name());
        }
    }
}
