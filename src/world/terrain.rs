use super::*;

#[derive(Clone, Copy)]
pub(super) struct ColumnMeta {
    pub(super) surface_biome: Biome,
    pub(super) temp: f32,
}

pub struct Terrain {
    pub(super) clim: climate::ClimateGen,
    caves: caves::CaveGen,
    sea_level: i32,
}

/// Surface block for a column with surface biome `sb`, height `h` and temperature `temp`.
/// Shared by full column generation and coarse distant terrain.
#[inline]
pub fn surface_block(sb: Biome, h: i32, temp: f32, sea_level: i32) -> Block {
    let bdef = sb.def();
    if h <= sea_level + 1 {
        bdef.shore
    } else if h >= sea_level + 21 && temp < 0.58 {
        SNOW
    } else if sb == biomes::HIGHLANDS && h >= sea_level + 16 {
        if temp < 0.45 { SNOW } else { STONE }
    } else if sb == biomes::HIGHLANDS && h <= sea_level + 8 {
        if temp < 0.40 { FROST_GRASS } else { GRASS }
    } else {
        bdef.surface
    }
}

impl Terrain {
    pub fn new(seed: u64, spec: &PlanetSpec) -> Self {
        Terrain { clim: climate::ClimateGen::new(seed, spec), caves: caves::CaveGen::new(seed, spec), sea_level: spec.sea_level }
    }

    pub(super) fn fill_column(&self, d: Vec3, h: i32, cave_max_k: i32, meta: &ColumnMeta, col: &mut [Voxel]) -> u8 {
        let sb = meta.surface_biome;
        let bdef = sb.def();
        let sea_level = self.sea_level;
        let fill_top = h.max(sea_level);
        let h_sub3 = h - 3;
        let beach = h <= sea_level + 1;
        let sub_top = if beach { bdef.shore } else { bdef.subsurface };
        let surf_block = surface_block(sb, h, meta.temp, sea_level);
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
    /// Generate every region of a planet that fits in memory whole.
    pub fn generate(grid: Grid, seed: u64, threads: usize) -> World {
        World::generate_version(grid, seed, threads, GENERATOR_VERSION)
    }

    /// Generate every region using a specific generator version (so old saves keep their terrain).
    pub fn generate_version(grid: Grid, seed: u64, threads: usize, gen_version: u32) -> World {
        let mut w = World::unloaded_version(grid, seed, gen_version);
        regiongen::generate_all(&mut w, threads);
        w
    }

    /// Tiles in the order of the original whole-planet sweep.
    #[cfg(test)]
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
            for v in col {
                assert!(v.block().0 < 128 && (v.state() == 0 || v == Voxel::new(FENCE, 1)));
                ids.push(v.block().0 as u8 | (v.state() << 7));
            }
        }
        h.bytes(&ids);
        h.bytes(&order.iter().map(|&t| w.height(t)).collect::<Vec<u8>>());
        h.finish()
    }

    fn count(w: &World, b: Block) -> usize {
        w.tiles().map(|t| w.column(t).unwrap().iter().filter(|v| v.block() == b).count()).sum()
    }

    /// The default world must not change by accident: saved edits are
    /// stored against it, and LAN guests check it. Pinned for generator 9.
    #[test]
    fn default_world_is_unchanged() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        assert_eq!(world_hash(&w), 11420461945808974234);
    }

    /// Worlds created with generator 6 keep their exact old terrain unchanged.
    #[test]
    fn old_generator_six_world_loads_unchanged() {
        let w = World::generate_version(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4, 6);
        assert_eq!(world_hash(&w), 9611063918393996187);
        assert!(w.loaded_regions().all(|r| {
            let reg = w.region(r).unwrap();
            reg.loot_crates.is_empty() && reg.nests.is_empty() && reg.mine_zones.is_empty()
        }));
    }

    #[test]
    fn old_generator_eight_world_loads_unchanged() {
        let w = World::generate_version(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4, 8);
        assert_eq!(world_hash(&w), 10127720925337272021);
    }

    #[test]
    fn old_generator_seven_world_loads_unchanged() {
        let w = World::generate_version(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4, 7);
        assert_eq!(world_hash(&w), 9205248492381662713);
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
