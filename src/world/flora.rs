//! Parameterized biome trees and ground plants.
//!
//! All tree shapes and ground plant rules are driven by `BIOMES` in
//! `defs/biomes.rs`. Placement runs in deterministic tile order using
//! coordinate hashes so identical seeds always produce identical worlds.

use crate::defs::biomes::{CrownShape, PlantSpec, PlantSupport, TreeSpec};
use crate::noise::hash01;
use crate::world::{Block, World, AIR, BASALT, DIRT, FROST_GRASS, SNOW, STONE, WATER};

/// True if `surface` is valid ground for a plant with `support`.
#[inline]
pub fn valid_plant_support(world: &World, t: u32, h: i32, support: PlantSupport) -> bool {
    let surface = world.get(t, h);
    let sea_level = world.spec().sea_level;
    match support {
        PlantSupport::Soil => surface.def().soil,
        PlantSupport::Shore => {
            (surface.def().soil || surface == crate::world::SAND)
                && h <= sea_level + 1
                && world.grid.neighbors(t).iter().any(|&nb| world.get(nb, sea_level) == WATER)
        }
        PlantSupport::Dry => surface == crate::world::RED_SAND || surface == crate::world::SAND || surface == crate::world::DRY_GRASS,
        PlantSupport::Cold => surface == SNOW || surface == FROST_GRASS || surface == STONE,
    }
}

/// True if tile `t` can safely root a tree trunk of height `tall` without floating.
fn can_root_tree(world: &World, t: u32, h: i32, tall: i32, has_trunk: &[bool]) -> bool {
    if h <= world.spec().sea_level + 1 || h + tall + 3 >= world.spec().layers {
        return false;
    }
    if !world.get(t, h).def().soil || world.get(t, h + 1) != AIR {
        return false;
    }
    // Keep trunks off steep cliffs and spaced apart from neighboring trunks.
    for nb in world.grid.neighbors(t) {
        if (world.height(nb) as i32) < h - 2 {
            return false;
        }
    }
    for nb in world.grid.ring(t, 2) {
        if has_trunk[nb as usize] {
            return false;
        }
    }
    true
}

fn fill_air<const EDIT: bool>(world: &mut World, t: u32, k: i32, b: Block) {
    if k > 0 && k < world.spec().layers && world.get(t, k) == AIR {
        if EDIT { world.set_edit(t,k,b); } else { world.set_raw(t,k,b); }
    }
}

/// Build one tree from a `TreeSpec` row on column `t` at ground layer `h`.
pub(super) fn place_tree<const EDIT: bool>(world: &mut World, t: u32, h: i32, tall: i32, spec: &TreeSpec, seed: u64) {
    let r1 = world.grid.ring(t, 1);
    let r2 = world.grid.ring(t, 2);
    let lt = world.grid.legacy(t) as i64;
    let top = h + tall;
    match spec.shape {
        CrownShape::Broad => {
            for dy in -2..=1i32 {
                let tiles = if dy <= -1 { &r2 } else { &r1 };
                for &n in tiles {
                    fill_air::<EDIT>(world, n, top + dy, spec.leaves);
                }
            }
            fill_air::<EDIT>(world, t, top + 2, spec.leaves);
        }
        CrownShape::Spire => {
            // Tapered conifer cone from wide lower boughs up to a needle tip.
            for dy in -3..=2i32 {
                let k = top + dy;
                if dy <= -2 {
                    for &n in &r2 {
                        fill_air::<EDIT>(world, n, k, spec.leaves);
                    }
                } else if dy <= 0 {
                    for &n in &r1 {
                        fill_air::<EDIT>(world, n, k, spec.leaves);
                    }
                } else {
                    fill_air::<EDIT>(world, t, k, spec.leaves);
                }
            }
        }
        CrownShape::Umbrella => {
            // Flat wide savanna canopy perched on top of the trunk with open space below.
            for &n in &r2 {
                fill_air::<EDIT>(world, n, top, spec.leaves);
            }
            for &n in &r1 {
                fill_air::<EDIT>(world, n, top + 1, spec.leaves);
            }
        }
        CrownShape::Droop => {
            // Wide wetland canopy with hanging outer leaf curtains.
            for &n in &r2 {
                fill_air::<EDIT>(world, n, top, spec.leaves);
                if !r1.contains(&n) && hash01(world.grid.legacy(n) as i64, lt, 53, seed) < 0.65 {
                    fill_air::<EDIT>(world, n, top - 1, spec.leaves);
                    if hash01(world.grid.legacy(n) as i64, lt, 59, seed) < 0.45 {
                        fill_air::<EDIT>(world, n, top - 2, spec.leaves);
                    }
                }
            }
            for &n in &r1 {
                fill_air::<EDIT>(world, n, top + 1, spec.leaves);
            }
        }
        CrownShape::Prism => {
            // Faceted crystal spire: diamond ring around upper trunk and glowing peak.
            for &n in &r1 {
                fill_air::<EDIT>(world, n, top - 1, spec.leaves);
                fill_air::<EDIT>(world, n, top, spec.leaves);
            }
            for &n in &r2 {
                if !r1.contains(&n) && hash01(world.grid.legacy(n) as i64, lt, 61, seed) < 0.45 {
                    fill_air::<EDIT>(world, n, top - 1, spec.leaves);
                }
            }
            fill_air::<EDIT>(world, t, top + 1, spec.leaves);
            fill_air::<EDIT>(world, t, top + 2, spec.leaves);
        }
    }
    for d in 1..=tall {
        if EDIT { world.set_edit(t,h+d,spec.trunk); } else { world.set_raw(t, h + d, spec.trunk); }
    }
    let root = if spec.trunk == BASALT { BASALT } else { DIRT };
    if EDIT { world.set_edit(t,h,root); } else { world.set_raw(t, h, root); }
}

fn pick_tree(trees: &[TreeSpec], roll: f32) -> Option<&TreeSpec> {
    let mut acc = 0.0f32;
    for spec in trees {
        acc += spec.density;
        if roll < acc {
            return Some(spec);
        }
    }
    None
}

fn pick_plant(world: &World, t: u32, h: i32, plants: &[PlantSpec], roll: f32) -> Option<Block> {
    let mut acc = 0.0f32;
    for spec in plants {
        if !valid_plant_support(world, t, h, spec.support) {
            continue;
        }
        acc += spec.density;
        if roll < acc {
            return Some(spec.block);
        }
    }
    None
}

/// Populate biome trees and ground plants deterministically across the world.
pub fn plant_flora(world: &mut World) {
    let seed = world.seed;
    let (sea_level, layers) = (world.spec().sea_level, world.spec().layers);
    let mut has_trunk = vec![false; world.grid.id_space()];
    let order: Vec<u32> = world.sweep_order().collect();

    // Pass 1: trees (in fixed tile order so canopies and spacing are deterministic).
    for &t in &order {
        let l = world.grid.legacy(t) as i64;
        let bdef = world.biome(t).def();
        if bdef.trees.is_empty() {
            continue;
        }
        let roll = hash01(l, 3, 5, seed ^ 77);
        let Some(spec) = pick_tree(bdef.trees, roll) else {
            continue;
        };
        let h = world.height(t) as i32;
        let span = (spec.max_height - spec.min_height + 1).max(1) as f32;
        let tall = spec.min_height + (hash01(l, 9, 1, seed ^ 99) * span) as i32;
        if !can_root_tree(world, t, h, tall, &has_trunk) {
            continue;
        }
        has_trunk[t as usize] = true;
        place_tree::<false>(world, t, h, tall, spec, seed);
    }

    // Pass 2: ground plants on open eligible surface tiles.
    for &t in &order {
        if has_trunk[t as usize] {
            continue;
        }
        let h = world.height(t) as i32;
        if h < sea_level || h + 1 >= layers || world.get(t, h + 1) != AIR {
            continue;
        }
        let bdef = world.biome(t).def();
        if bdef.plants.is_empty() {
            continue;
        }
        let roll = hash01(world.grid.legacy(t) as i64, 17, 29, seed ^ 1337);
        if let Some(plant) = pick_plant(world, t, h, bdef.plants, roll) {
            world.set_raw(t, h + 1, plant);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::biomes;
    use crate::planet::Grid;
    use crate::world::{FEN_LEAVES, FROST_TUFT, GRASS, LOG, PINE_LOG, PRISM_CRYSTAL, PRISM_SPROUT, REEDS, SCRUB_LOG, SKYBELL, SUNPETAL, TALL_GRASS, THORNBUSH};

    #[test]
    fn no_floating_trees_or_plants_on_non_soil() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        let mut tree_kinds = [false; 4]; // LOG, PINE_LOG, SCRUB_LOG, PRISM_CRYSTAL
        let mut plant_kinds = [false; 7];
        for t in w.tiles() {
            let h = w.height(t) as i32;
            let above = w.get(t, h + 1);
            if matches!(above, LOG | PINE_LOG | SCRUB_LOG) {
                let under = w.get(t, h);
                assert!(under.is_solid() && under.def().soil, "floating/unrooted tree on {under:?}");
                if above == LOG {
                    tree_kinds[0] = true;
                } else if above == PINE_LOG {
                    tree_kinds[1] = true;
                } else if above == SCRUB_LOG {
                    tree_kinds[2] = true;
                }
            }
            if above == BASALT && w.biome(t) == biomes::PRISM_REACH {
                // Prism tree trunk must stand on solid basalt
                assert_eq!(w.get(t, h), BASALT);
                if (h + 2..w.spec().layers).any(|k| w.get(t, k) == PRISM_CRYSTAL) {
                    tree_kinds[3] = true;
                }
            }
            if above.is_plant() {
                let under = w.get(t, h);
                assert!(under.is_solid(), "floating plant {above:?} on {under:?}");
                match above {
                    TALL_GRASS => {
                        assert!(under.def().soil, "tall grass on non-soil {under:?}");
                        plant_kinds[0] = true;
                    }
                    SUNPETAL => {
                        assert!(under.def().soil, "sunpetal on non-soil {under:?}");
                        plant_kinds[1] = true;
                    }
                    SKYBELL => {
                        assert!(under.def().soil, "skybell on non-soil {under:?}");
                        plant_kinds[2] = true;
                    }
                    REEDS => {
                        assert!(under.def().soil || under == crate::world::SAND);
                        plant_kinds[3] = true;
                    }
                    THORNBUSH => {
                        assert!(matches!(under, crate::world::RED_SAND | crate::world::SAND | crate::world::DRY_GRASS));
                        plant_kinds[4] = true;
                    }
                    FROST_TUFT => {
                        assert!(matches!(under, SNOW | FROST_GRASS | STONE));
                        plant_kinds[5] = true;
                    }
                    PRISM_SPROUT => {
                        assert!(under.def().soil, "prism sprout on non-soil {under:?}");
                        plant_kinds[6] = true;
                    }
                    _ => {}
                }
            }
        }
        assert!(tree_kinds.iter().all(|&seen| seen), "missing tree kinds: {tree_kinds:?}");
        assert!(plant_kinds.iter().all(|&seen| seen), "missing plant kinds: {plant_kinds:?}");
        assert!(w.all_cells().iter().any(|v| v.block() == FEN_LEAVES), "missing fen drooping trees");
        // Verify removing the block under a plant clears the plant too.
        let mut w2 = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        w2.set_raw(10, 50, GRASS);
        w2.set_raw(10, 51, TALL_GRASS);
        assert_eq!(w2.surface_height(10), 50, "surface_height must ignore plants");
        w2.set_edit(10, 50, AIR);
        assert_eq!(w2.get(10, 51), AIR, "breaking soil under plant clears plant");
    }
}
