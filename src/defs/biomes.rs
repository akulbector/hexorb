//! Biome table and climate-to-biome mapping.
//!
//! To add a biome: append a row to `biomes!` below with the next sequential id,
//! its climate box `(temp, moist, elev, spark)` in `0.0..=1.0`, surface/subsurface
//! blocks, height shaping parameters, tree and plant specs, and sky/fog tint.
//! Terrain generation, flora placement, sky tinting and creature spawning all
//! read this table.

use super::blocks::{self, Block};

/// A biome id, stored per column in `World::biomes`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Biome(pub u8);

/// Continuous climate sampled on the planet sphere, all fields in `0.0..=1.0`.
#[derive(Clone, Copy, Debug)]
pub struct Climate {
    /// 0.0 at frozen poles, 1.0 at hot equator (cooled at high altitude).
    pub temp: f32,
    /// 0.0 arid, 1.0 saturated wetland.
    pub moist: f32,
    /// 0.0 low plains, 1.0 high mountain ridges.
    pub elev: f32,
    /// 0.0 ordinary crust, 1.0 high crystal resonance.
    pub spark: f32,
}

pub struct BiomeDef {
    pub name: &'static str,
    pub temp: (f32, f32),
    pub moist: (f32, f32),
    pub elev: (f32, f32),
    pub spark: (f32, f32),
    /// Preference multiplier inside this biome's climate box (specialist biomes > 1.0).
    pub weight: f32,
    pub surface: Block,
    pub subsurface: Block,
    pub shore: Block,
    /// Base height offset above `SEA_LEVEL` on dry land.
    pub base_height: f32,
    /// Multiplier for rolling hill detail.
    pub height_amp: f32,
    /// Multiplier for mountain ridge height.
    pub ridge_amp: f32,
    /// Sky and horizon fog tint in daylight.
    pub sky_tint: [f32; 3],
}

macro_rules! biomes {
    ($($id:literal $name:ident $def:expr;)*) => {
        $(pub const $name: Biome = Biome($id);)*
        pub static BIOMES: &[BiomeDef] = &[$($def),*];
        pub const BIOME_COUNT: usize = BIOMES.len();
        pub const ALL_BIOMES: &[Biome] = &[$($name),*];
        const _: () = {
            let ids = [$($id),*];
            let mut i = 0;
            while i < ids.len() {
                assert!(ids[i] as usize == i, "biome ids must be 0, 1, 2, ... in table order");
                i += 1;
            }
        };
    };
}

biomes! {
    0 POLAR_CAP BiomeDef {
        name: "Polar Cap",
        temp: (0.00, 0.21),
        moist: (0.00, 1.00),
        elev: (0.00, 1.00),
        spark: (0.00, 1.00),
        weight: 1.25,
        surface: blocks::SNOW,
        subsurface: blocks::FROST_ICE,
        shore: blocks::FROST_ICE,
        base_height: 3.0,
        height_amp: 0.65,
        ridge_amp: 0.45,
        sky_tint: [0.90, 0.95, 1.08],
    };
    1 BOREAL BiomeDef {
        name: "Boreal Pines",
        temp: (0.20, 0.43),
        moist: (0.00, 1.00),
        elev: (0.00, 0.64),
        spark: (0.00, 0.72),
        weight: 1.02,
        surface: blocks::FROST_GRASS,
        subsurface: blocks::DIRT,
        shore: blocks::SAND,
        base_height: 4.0,
        height_amp: 0.95,
        ridge_amp: 0.55,
        sky_tint: [0.93, 0.97, 1.05],
    };
    2 MEADOW BiomeDef {
        name: "Hex Meadow",
        temp: (0.41, 0.68),
        moist: (0.24, 0.64),
        elev: (0.00, 0.62),
        spark: (0.00, 0.70),
        weight: 1.02,
        surface: blocks::GRASS,
        subsurface: blocks::DIRT,
        shore: blocks::SAND,
        base_height: 2.5,
        height_amp: 0.80,
        ridge_amp: 0.35,
        sky_tint: [1.00, 1.00, 1.00],
    };
    3 MIRE_FEN BiomeDef {
        name: "Mire Fen",
        temp: (0.36, 0.80),
        moist: (0.63, 1.00),
        elev: (0.00, 0.54),
        spark: (0.00, 0.72),
        weight: 1.08,
        surface: blocks::PEAT_TURF,
        subsurface: blocks::CLAY_MUD,
        shore: blocks::CLAY_MUD,
        base_height: 0.5,
        height_amp: 0.42,
        ridge_amp: 0.15,
        sky_tint: [0.89, 0.97, 0.91],
    };
    4 SUN_DUNES BiomeDef {
        name: "Sun Dunes",
        temp: (0.67, 1.00),
        moist: (0.00, 0.48),
        elev: (0.00, 0.68),
        spark: (0.00, 0.72),
        weight: 1.08,
        surface: blocks::RED_SAND,
        subsurface: blocks::SANDSTONE,
        shore: blocks::SAND,
        base_height: 3.5,
        height_amp: 0.95,
        ridge_amp: 0.45,
        sky_tint: [1.08, 0.98, 0.88],
    };
    5 OCHRE_SCRUB BiomeDef {
        name: "Ochre Scrub",
        temp: (0.62, 1.00),
        moist: (0.44, 0.76),
        elev: (0.00, 0.64),
        spark: (0.00, 0.70),
        weight: 1.02,
        surface: blocks::DRY_GRASS,
        subsurface: blocks::DIRT,
        shore: blocks::SAND,
        base_height: 2.8,
        height_amp: 0.72,
        ridge_amp: 0.35,
        sky_tint: [1.05, 1.00, 0.92],
    };
    6 HIGHLANDS BiomeDef {
        name: "Crag Highlands",
        temp: (0.18, 0.85),
        moist: (0.00, 1.00),
        elev: (0.60, 1.00),
        spark: (0.00, 0.74),
        weight: 1.18,
        surface: blocks::STONE,
        subsurface: blocks::STONE,
        shore: blocks::STONE,
        base_height: 9.5,
        height_amp: 1.35,
        ridge_amp: 1.35,
        sky_tint: [0.94, 0.96, 1.04],
    };
    7 PRISM_REACH BiomeDef {
        name: "Prism Reach",
        temp: (0.24, 0.92),
        moist: (0.00, 1.00),
        elev: (0.00, 1.00),
        spark: (0.66, 1.00),
        weight: 1.24,
        surface: blocks::PRISM_TURF,
        subsurface: blocks::BASALT,
        shore: blocks::BASALT,
        base_height: 4.5,
        height_amp: 1.05,
        ridge_amp: 0.82,
        sky_tint: [0.90, 0.92, 1.10],
    };
}

impl Biome {
    #[inline]
    pub fn def(self) -> &'static BiomeDef {
        &BIOMES[(self.0 as usize).min(BIOME_COUNT - 1)]
    }
    pub fn name(self) -> &'static str {
        self.def().name
    }
}

#[inline]
fn range_dist(v: f32, (lo, hi): (f32, f32)) -> f32 {
    if v < lo {
        lo - v
    } else if v > hi {
        v - hi
    } else {
        0.0
    }
}

/// Smooth affinity of a climate point for every biome row.
#[inline]
pub fn biome_weights(c: Climate) -> [f32; BIOME_COUNT] {
    let mut w = [0.0f32; BIOME_COUNT];
    for (slot, b) in w.iter_mut().zip(BIOMES.iter()) {
        let dt = range_dist(c.temp, b.temp);
        let dm = range_dist(c.moist, b.moist);
        let de = range_dist(c.elev, b.elev);
        let ds = range_dist(c.spark, b.spark);
        let d2 = dt * dt * 1.5 + dm * dm * 1.1 + de * de * 1.6 + ds * ds * 1.8;
        *slot = (-d2 * 130.0).exp() * b.weight;
    }
    w
}

/// Primary and secondary biome with normalized blend share of the secondary biome (0..=0.5).
#[inline]
pub fn classify(c: Climate) -> (Biome, Biome, f32) {
    let w = biome_weights(c);
    let mut best = 0usize;
    let mut second = 1usize;
    if w[1] > w[0] {
        best = 1;
        second = 0;
    }
    for (i, &val) in w.iter().enumerate().skip(2) {
        if val > w[best] {
            second = best;
            best = i;
        } else if val > w[second] {
            second = i;
        }
    }
    let sum = (w[best] + w[second]).max(1e-6);
    let ratio = w[second] / sum;
    (Biome(best as u8), Biome(second as u8), ratio)
}

/// Primary biome for climate `c`.
#[cfg(test)]
#[inline]
pub fn biome_of(c: Climate) -> Biome {
    classify(c).0
}

/// Smoothly blended height parameters `(base_height, height_amp, ridge_amp)` across biome borders.
#[inline]
pub fn blended_height_params(c: Climate) -> (f32, f32, f32) {
    let w = biome_weights(c);
    let (mut sum, mut base, mut amp, mut ridge) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (wi, b) in w.iter().zip(BIOMES.iter()) {
        let wt = wi * wi;
        sum += wt;
        base += wt * b.base_height;
        amp += wt * b.height_amp;
        ridge += wt * b.ridge_amp;
    }
    let inv = 1.0 / sum.max(1e-6);
    (base * inv, amp * inv, ridge * inv)
}

pub fn check() -> Result<(), String> {
    ensure!(BIOME_COUNT >= 7 && ALL_BIOMES.len() == BIOME_COUNT, "need at least 7 biomes");
    for (i, &id) in ALL_BIOMES.iter().enumerate() {
        let b = id.def();
        ensure!(id.0 as usize == i && !b.name.is_empty(), "biome {i} has bad id or no name");
        ensure!(BIOMES.iter().filter(|o| o.name == b.name).count() == 1, "{}: duplicate biome name", b.name);
        ensure!(b.temp.0 <= b.temp.1 && b.moist.0 <= b.moist.1 && b.elev.0 <= b.elev.1 && b.spark.0 <= b.spark.1, "{}: inverted range", b.name);
        ensure!(b.surface.is_solid() && b.subsurface.is_solid() && b.shore.is_solid(), "{}: terrain blocks must be solid", b.name);
        ensure!(b.height_amp > 0.0 && b.ridge_amp >= 0.0 && b.weight > 0.0, "{}: bad height parameters", b.name);
        ensure!(b.surface.def().soil || b.surface == blocks::SNOW || b.surface == blocks::RED_SAND || b.surface == blocks::STONE, "{}: unexpected surface", b.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climate_maps_distinctly_to_every_biome() {
        let samples = [
            (Climate { temp: 0.08, moist: 0.50, elev: 0.25, spark: 0.20 }, POLAR_CAP),
            (Climate { temp: 0.30, moist: 0.50, elev: 0.25, spark: 0.20 }, BOREAL),
            (Climate { temp: 0.55, moist: 0.45, elev: 0.25, spark: 0.20 }, MEADOW),
            (Climate { temp: 0.55, moist: 0.82, elev: 0.20, spark: 0.20 }, MIRE_FEN),
            (Climate { temp: 0.85, moist: 0.20, elev: 0.25, spark: 0.20 }, SUN_DUNES),
            (Climate { temp: 0.78, moist: 0.58, elev: 0.25, spark: 0.20 }, OCHRE_SCRUB),
            (Climate { temp: 0.48, moist: 0.45, elev: 0.82, spark: 0.20 }, HIGHLANDS),
            (Climate { temp: 0.55, moist: 0.45, elev: 0.35, spark: 0.86 }, PRISM_REACH),
        ];
        for (c, want) in samples {
            assert_eq!(biome_of(c), want, "climate {c:?} mapped to {} instead of {}", biome_of(c).name(), want.name());
        }
    }

    #[test]
    fn height_parameters_blend_smoothly_across_borders() {
        let mut prev = blended_height_params(Climate { temp: 0.15, moist: 0.45, elev: 0.25, spark: 0.20 }).0;
        for step in 1..=20 {
            let temp = 0.15 + step as f32 * 0.04;
            let cur = blended_height_params(Climate { temp, moist: 0.45, elev: 0.25, spark: 0.20 }).0;
            assert!((cur - prev).abs() < 1.0, "height jump between steps: {prev} -> {cur}");
            prev = cur;
        }
    }
}
