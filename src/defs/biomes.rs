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

/// Crown shape built from a `TreeSpec` row by the flora generator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrownShape {
    /// Rounded leafy canopy (meadows).
    Broad,
    /// Tall tapered conifer spire (boreal forests and lower highlands).
    Spire,
    /// Wide flat-topped canopy with open shade underneath (ochre scrub).
    Umbrella,
    /// Wide drooping mossy boughs with hanging curtains (mire fen).
    Droop,
    /// Faceted luminous crystal spire (prism reach).
    Prism,
}

/// One tree kind a biome can grow.
#[derive(Clone, Copy, Debug)]
pub struct TreeSpec {
    pub shape: CrownShape,
    pub min_height: i32,
    pub max_height: i32,
    pub trunk: Block,
    pub leaves: Block,
    /// Probability per eligible surface tile.
    pub density: f32,
    /// Chance that a tree carries a wild hive (from generator 13).
    pub hives: f32,
}

/// What ground block a plant requires beneath it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlantSupport {
    /// Soil turf or dirt (`def.soil`).
    Soil,
    /// Wet shoreline adjacent to water at sea level.
    Shore,
    /// Arid sand or dry scrub turf.
    Dry,
    /// Snow, frost turf or alpine stone.
    Cold,
}

/// One ground plant a biome can grow.
#[derive(Clone, Copy, Debug)]
pub struct PlantSpec {
    pub block: Block,
    /// Probability per eligible surface tile.
    pub density: f32,
    pub support: PlantSupport,
}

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
    /// the realm whose generator places it; the surface climate picks only
    /// surface biomes
    pub realm: super::realms::RealmId,
    /// true for underwater ocean biomes chosen by depth and latitude
    pub sea: bool,
    /// what a line cast into its water catches; nothing in a realm without water
    pub fish:super::items::Item,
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
    pub trees: &'static [TreeSpec],
    pub plants: &'static [PlantSpec],
    /// Sky and horizon fog tint in daylight.
    pub sky_tint: [f32; 3],
}

const SURFACE: super::realms::RealmId = super::realms::RealmId::SURFACE;

/// A biome of the core realm: no climate box, water, fish or trees (its
/// generator grows its own pillars), and `tint` for its haze.
const fn core_biome(
    name: &'static str,
    surface: Block,
    plants: &'static [PlantSpec],
    tint: [f32; 3],
) -> BiomeDef {
    BiomeDef { realm: super::realms::RealmId::CORE, ..deep_biome(name, surface, blocks::CINDER_ROCK, plants, tint) }
}

/// A biome of Hollowheart, which world/hollow.rs picks from its own noise.
const fn hollow_biome(name: &'static str, surface: Block, plants: &'static [PlantSpec], tint: [f32; 3]) -> BiomeDef {
    BiomeDef { realm: super::realms::RealmId::HOLLOW, ..deep_biome(name, surface, blocks::CHALKSTONE, plants, tint) }
}

/// A biome of a realm below the surface, for `realm` to be set.
const fn deep_biome(
    name: &'static str,
    surface: Block,
    subsurface: Block,
    plants: &'static [PlantSpec],
    tint: [f32; 3],
) -> BiomeDef {
    BiomeDef {
        realm: SURFACE,
        sea: false,
        fish: super::items::NOTHING,
        name,
        temp: (0.0, 0.0),
        moist: (0.0, 0.0),
        elev: (0.0, 0.0),
        spark: (0.0, 0.0),
        weight: 1.0,
        surface,
        subsurface,
        shore: surface,
        base_height: 0.0,
        height_amp: 1.0,
        ridge_amp: 0.0,
        trees: &[],
        plants,
        sky_tint: tint,
    }
}

/// An underwater biome on the surface ocean floor, picked by depth and latitude.
const fn sea_biome_def(
    name: &'static str,
    fish: super::items::Item,
    surface: Block,
    subsurface: Block,
    shore: Block,
    sky_tint: [f32; 3],
) -> BiomeDef {
    BiomeDef {
        realm: SURFACE,
        sea: true,
        fish,
        name,
        surface,
        subsurface,
        shore,
        sky_tint,
        ..deep_biome(name, surface, subsurface, &[], sky_tint)
    }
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
        realm: SURFACE, sea: false,
        fish:super::items::CHAR,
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
        trees: &[],
        plants: &[
            PlantSpec { block: blocks::FROST_TUFT, density: 0.04, support: PlantSupport::Cold },
        ],
        sky_tint: [0.90, 0.95, 1.08],
    };
    1 BOREAL BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::CHAR,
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
        trees: &[
            TreeSpec { shape: CrownShape::Spire, min_height: 6, max_height: 9, trunk: blocks::PINE_LOG, leaves: blocks::PINE_NEEDLES, density: 0.018, hives: 0.0 },
        ],
        plants: &[
            PlantSpec { block: blocks::FROST_TUFT, density: 0.05, support: PlantSupport::Cold },
            PlantSpec { block: blocks::TALL_GRASS, density: 0.04, support: PlantSupport::Soil },
        ],
        sky_tint: [0.93, 0.97, 1.05],
    };
    2 MEADOW BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::DART,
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
        trees: &[
            TreeSpec { shape: CrownShape::Broad, min_height: 4, max_height: 6, trunk: blocks::LOG, leaves: blocks::LEAVES, density: 0.011, hives: 0.3 },
        ],
        plants: &[
            PlantSpec { block: blocks::REEDS, density: 0.22, support: PlantSupport::Shore },
            PlantSpec { block: blocks::TALL_GRASS, density: 0.11, support: PlantSupport::Soil },
            PlantSpec { block: blocks::SUNPETAL, density: 0.025, support: PlantSupport::Soil },
            PlantSpec { block: blocks::SKYBELL, density: 0.025, support: PlantSupport::Soil },
        ],
        sky_tint: [1.00, 1.00, 1.00],
    };
    3 MIRE_FEN BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::DART,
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
        trees: &[
            TreeSpec { shape: CrownShape::Droop, min_height: 4, max_height: 6, trunk: blocks::LOG, leaves: blocks::FEN_LEAVES, density: 0.016, hives: 0.0 },
        ],
        plants: &[
            PlantSpec { block: blocks::REEDS, density: 0.32, support: PlantSupport::Shore },
            PlantSpec { block: blocks::TALL_GRASS, density: 0.09, support: PlantSupport::Soil },
            PlantSpec { block: blocks::SKYBELL, density: 0.02, support: PlantSupport::Soil },
        ],
        sky_tint: [0.89, 0.97, 0.91],
    };
    4 SUN_DUNES BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::FIN,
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
        trees: &[],
        plants: &[
            PlantSpec { block: blocks::THORNBUSH, density: 0.045, support: PlantSupport::Dry },
        ],
        sky_tint: [1.08, 0.98, 0.88],
    };
    5 OCHRE_SCRUB BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::FIN,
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
        trees: &[
            TreeSpec { shape: CrownShape::Umbrella, min_height: 4, max_height: 6, trunk: blocks::SCRUB_LOG, leaves: blocks::SCRUB_LEAVES, density: 0.010, hives: 0.2 },
        ],
        plants: &[
            PlantSpec { block: blocks::TALL_GRASS, density: 0.08, support: PlantSupport::Soil },
            PlantSpec { block: blocks::THORNBUSH, density: 0.035, support: PlantSupport::Dry },
            PlantSpec { block: blocks::SUNPETAL, density: 0.02, support: PlantSupport::Soil },
        ],
        sky_tint: [1.05, 1.00, 0.92],
    };
    6 HIGHLANDS BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::CHAR,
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
        trees: &[
            TreeSpec { shape: CrownShape::Spire, min_height: 5, max_height: 7, trunk: blocks::PINE_LOG, leaves: blocks::PINE_NEEDLES, density: 0.008, hives: 0.0 },
        ],
        plants: &[
            PlantSpec { block: blocks::FROST_TUFT, density: 0.03, support: PlantSupport::Cold },
            PlantSpec { block: blocks::TALL_GRASS, density: 0.05, support: PlantSupport::Soil },
        ],
        sky_tint: [0.94, 0.96, 1.04],
    };
    7 PRISM_REACH BiomeDef {
        realm: SURFACE, sea: false,
        fish:super::items::FIN,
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
        trees: &[
            TreeSpec { shape: CrownShape::Prism, min_height: 5, max_height: 8, trunk: blocks::BASALT, leaves: blocks::PRISM_CRYSTAL, density: 0.012, hives: 0.0 },
        ],
        plants: &[
            PlantSpec { block: blocks::PRISM_SPROUT, density: 0.08, support: PlantSupport::Soil },
            PlantSpec { block: blocks::SKYBELL, density: 0.025, support: PlantSupport::Soil },
        ],
        sky_tint: [0.90, 0.92, 1.10],
    };
    // The core realm's biomes: world/core.rs picks them from its own noise.
    8 EMBER_FLATS core_biome("Ember Flats", blocks::CINDER_ROCK, &[PlantSpec { block: blocks::EMBER_MOSS, density: 0.09, support: PlantSupport::Dry }], [1.10, 0.62, 0.44]);
    9 SHARD_GROVE core_biome("Shard Grove", blocks::CINDER_ROCK, &[PlantSpec { block: blocks::EMBER_MOSS, density: 0.03, support: PlantSupport::Dry }], [0.86, 0.66, 1.12]);
    10 ASH_DUNES core_biome("Ash Dunes", blocks::ASH, &[PlantSpec { block: blocks::ASH_REED, density: 0.05, support: PlantSupport::Dry }], [0.92, 0.84, 0.80]);
    11 VENT_RIDGES core_biome("Vent Ridges", blocks::VENT_ROCK, &[], [1.16, 0.52, 0.36]);
    // Hollowheart's biomes: world/hollow.rs picks them from its own noise.
    12 GLOW_LAWNS hollow_biome("Glow Lawns", blocks::LUMEN_MOSS, &[PlantSpec { block: blocks::LANTERN_BULB, density: 0.035, support: PlantSupport::Dry }], [0.92, 1.06, 1.04]);
    13 CHIME_SPIRES hollow_biome("Chime Spires", blocks::LUMEN_MOSS, &[PlantSpec { block: blocks::LANTERN_BULB, density: 0.01, support: PlantSupport::Dry }], [1.04, 0.94, 1.16]);
    14 GLASS_FLATS hollow_biome("Glass Flats", blocks::VEILGLASS, &[], [0.96, 1.02, 1.18]);
    // Surface ocean biomes: picked by water depth and latitude (temperature).
    15 SEA_SHALLOWS sea_biome_def("Shallows", super::items::DART, blocks::SAND, blocks::SAND, blocks::SAND, [0.94, 1.04, 1.06]);
    16 KELP_FOREST sea_biome_def("Kelp Forest", super::items::DART, blocks::CLAY_MUD, blocks::SAND, blocks::SAND, [0.86, 0.98, 0.96]);
    17 WARM_REEF sea_biome_def("Warm Reef", super::items::FIN, blocks::SAND, blocks::SANDSTONE, blocks::SAND, [0.96, 1.08, 1.02]);
    18 COLD_DEEPS sea_biome_def("Cold Deeps", super::items::CHAR, blocks::ABYSS_STONE, blocks::ABYSS_STONE, blocks::ABYSS_STONE, [0.72, 0.82, 0.98]);
    19 ICE_FLOES sea_biome_def("Ice Floes", super::items::CHAR, blocks::STONE, blocks::STONE, blocks::FROST_ICE, [0.88, 0.94, 1.08]);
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

/// The land biomes the surface climate picks from.
pub fn surface_biomes() -> impl Iterator<Item = Biome> {
    ALL_BIOMES
        .iter()
        .copied()
        .filter(|b| b.def().realm == SURFACE && !b.def().sea)
}

/// The five underwater sea biomes.
#[cfg(test)]
pub const SEA_BIOMES: [Biome; 5] = [SEA_SHALLOWS, KELP_FOREST, WARM_REEF, COLD_DEEPS, ICE_FLOES];

/// Pick the underwater biome for an ocean column of water depth `depth >= 1`
/// (layers below sea level), climate temperature `temp` (0 polar .. 1 equatorial),
/// and moisture `moist`.
#[inline]
pub fn classify_sea(depth: i32, temp: f32, moist: f32) -> Biome {
    if temp < 0.24 {
        ICE_FLOES
    } else if depth >= 9 {
        COLD_DEEPS
    } else if temp >= 0.62 && (2..=8).contains(&depth) {
        WARM_REEF
    } else if depth >= 4 && moist >= 0.42 {
        KELP_FOREST
    } else {
        SEA_SHALLOWS
    }
}

/// Smooth affinity of a climate point for every biome row; 0 for the
/// biomes of other realms.
#[inline]
pub fn biome_weights(c: Climate) -> [f32; BIOME_COUNT] {
    let mut w = [0.0f32; BIOME_COUNT];
    for (slot, b) in w.iter_mut().zip(BIOMES.iter()) {
        let dt = range_dist(c.temp, b.temp);
        let dm = range_dist(c.moist, b.moist);
        let de = range_dist(c.elev, b.elev);
        let ds = range_dist(c.spark, b.spark);
        let d2 = dt * dt * 1.5 + dm * dm * 1.1 + de * de * 1.6 + ds * ds * 1.8;
        *slot = if b.realm == SURFACE && !b.sea {
            (-d2 * 130.0).exp() * b.weight
        } else {
            0.0
        };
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
        ensure!(b.realm != SURFACE || b.sea || b.surface.def().soil || b.surface == blocks::SNOW || b.surface == blocks::RED_SAND || b.surface == blocks::STONE, "{}: unexpected surface", b.name);
        ensure!(super::realms::RealmId::known(b.realm.0).is_some(), "{}: unknown realm", b.name);
        ensure!((b.realm == SURFACE) == (b.fish != super::items::NOTHING), "{}: surface biomes and only they have fish", b.name);
        for t in b.trees {
            ensure!(t.min_height >= 2 && t.min_height <= t.max_height && t.density > 0.0 && t.density <= 1.0 && (0.0..=1.0).contains(&t.hives), "{}: bad tree spec", b.name);
            ensure!(t.trunk.is_solid() && t.leaves.is_solid(), "{}: tree blocks must be solid", b.name);
        }
        for p in b.plants {
            ensure!(p.block.is_plant() && !p.block.is_solid() && p.density > 0.0 && p.density <= 1.0, "{}: bad plant spec", b.name);
        }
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
    fn sea_biomes_classify_by_depth_and_latitude() {
        assert_eq!(classify_sea(4, 0.12, 0.50), ICE_FLOES);
        assert_eq!(classify_sea(14, 0.50, 0.50), COLD_DEEPS);
        assert_eq!(classify_sea(6, 0.78, 0.50), WARM_REEF);
        assert_eq!(classify_sea(7, 0.48, 0.65), KELP_FOREST);
        assert_eq!(classify_sea(3, 0.48, 0.35), SEA_SHALLOWS);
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
