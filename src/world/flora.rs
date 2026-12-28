//! Parameterized biome trees and ground plants.
//!
//! All tree shapes and ground plant rules are driven by `BIOMES` in
//! `defs/biomes.rs`. Placement uses coordinate hashes so identical seeds
//! always produce identical worlds.
//!
//! A tree grows where its column can root one and no column within two
//! steps could root a tree with a higher priority roll. That depends only
//! on the terrain within four steps, so a region can work out every tree
//! whose leaves reach it.

use super::regiongen::{RegionCells, Scratch};
use super::Voxel;
use crate::defs::biomes::{CrownShape, PlantSpec, PlantSupport, TreeSpec};
use crate::noise::hash01;
use crate::world::{Block, World, AIR, BASALT, DIRT, FROST_GRASS, SNOW, STONE, WATER};
use std::collections::HashMap;

/// Where a tree can be built: the live world (a sapling growing) or one
/// region being generated.
pub trait TreeSite {
    fn layers(&self) -> i32;
    fn get(&mut self, t: u32, k: i32) -> Block;
    fn put(&mut self, t: u32, k: i32, b: Block);
    fn ring(&mut self, t: u32, rings: usize) -> Vec<u32>;
    fn legacy(&mut self, t: u32) -> u32;
}

/// A sapling grows into the live world as lasting edits.
impl TreeSite for World {
    fn layers(&self) -> i32 {
        self.spec().layers
    }
    fn get(&mut self, t: u32, k: i32) -> Block {
        World::get(self, t, k)
    }
    fn put(&mut self, t: u32, k: i32, b: Block) {
        self.set_edit(t, k, b);
    }
    fn ring(&mut self, t: u32, rings: usize) -> Vec<u32> {
        self.grid.ring(t, rings)
    }
    fn legacy(&mut self, t: u32) -> u32 {
        self.grid.legacy(t)
    }
}

impl TreeSite for RegionCells<'_, '_, '_> {
    fn layers(&self) -> i32 {
        self.s.ctx.spec.layers
    }
    fn get(&mut self, t: u32, k: i32) -> Block {
        RegionCells::get(self, t, k)
    }
    fn put(&mut self, t: u32, k: i32, b: Block) {
        self.set(t, k, b);
    }
    fn ring(&mut self, t: u32, rings: usize) -> Vec<u32> {
        self.s.ring(t, rings)
    }
    fn legacy(&mut self, t: u32) -> u32 {
        self.s.legacy(t)
    }
}

/// True if `surface` (the block at `(t, h)`) is valid ground for a plant with `support`.
fn valid_plant_support(s: &mut Scratch<'_>, surface: Block, t: u32, h: i32, support: PlantSupport) -> bool {
    let sea_level = s.ctx.spec.sea_level;
    match support {
        PlantSupport::Soil => surface.def().soil,
        PlantSupport::Shore => {
            (surface.def().soil || surface == crate::world::SAND)
                && h <= sea_level + 1
                && s.neighbors(t).into_iter().any(|nb| s.base(nb, sea_level) == WATER)
        }
        PlantSupport::Dry => surface == crate::world::RED_SAND || surface == crate::world::SAND || surface == crate::world::DRY_GRASS,
        PlantSupport::Cold => surface == SNOW || surface == FROST_GRASS || surface == STONE,
    }
}

/// A tree column `t` could root: its shape, trunk height, surface layer and priority roll.
#[derive(Clone, Copy)]
struct Candidate {
    spec: &'static TreeSpec,
    tall: i32,
    h: i32,
    priority: (u32, u32),
}

/// The tree column `t` could root on its own, ignoring other trees.
fn candidate(s: &mut Scratch<'_>, t: u32) -> Option<Candidate> {
    let seed = s.ctx.seed;
    let bdef = s.biome(t).def();
    let l = s.legacy(t);
    let spec = pick_tree(bdef.trees, hash01(l as i64, 3, 5, seed ^ 77))?;
    let h = s.height(t);
    let span = (spec.max_height - spec.min_height + 1).max(1) as f32;
    let tall = spec.min_height + (hash01(l as i64, 9, 1, seed ^ 99) * span) as i32;
    let spec_ = &s.ctx.spec;
    if h <= spec_.sea_level + 1 || h + tall + 3 >= spec_.layers {
        return None;
    }
    if !s.base(t, h).def().soil || s.base(t, h + 1) != AIR {
        return None;
    }
    // Keep trunks off steep cliffs.
    if s.neighbors(t).into_iter().any(|nb| s.height(nb) < h - 2) {
        return None;
    }
    let roll = (hash01(l as i64, 41, 7, seed ^ 0x7EE5) * u32::MAX as f32) as u32;
    Some(Candidate { spec, tall, h, priority: (roll, l) })
}

/// Whether column `t` grows a tree: it can root one and no column within
/// two steps can root one with a higher priority.
fn trunk(s: &mut Scratch<'_>, memo: &mut HashMap<u32, Option<Candidate>>, t: u32) -> Option<Candidate> {
    let mut cand = |s: &mut Scratch<'_>, u: u32| *memo.entry(u).or_insert_with(|| candidate(s, u));
    let me = cand(s, t)?;
    for u in s.ring(t, 2).into_iter().skip(1) {
        if cand(s, u).is_some_and(|c| c.priority > me.priority) {
            return None;
        }
    }
    Some(me)
}

/// Grow every tree whose blocks reach the region, then the ground plants.
/// `rings` are the region's tiles and the rings of tiles around it.
pub fn plant_region(s: &mut Scratch<'_>, cells: &mut [Voxel], rings: &[Vec<u32>]) {
    let seed = s.ctx.seed;
    let mut memo = HashMap::new();
    let mut trees: Vec<(u32, u32, Candidate)> = Vec::new();
    for &t in rings.iter().take(3).flatten() {
        if let Some(c) = trunk(s, &mut memo, t) {
            trees.push((s.legacy(t), t, c));
        }
    }
    // in sweep order, so where crowns overlap the same tree's leaves win in every region
    trees.sort_unstable_by_key(|e| e.0);
    let mut site = RegionCells { s, cells };
    for &(_, t, c) in &trees {
        place_tree(&mut site, t, c.h, c.tall, c.spec, seed);
    }
    if site.s.ctx.gen_version >= 13 {
        for &(_, t, c) in &trees {
            hang_hive(&mut site, t, &c, seed);
        }
    }
    let RegionCells { s, cells } = site;
    plant_ground(s, cells, &trees);
    if s.ctx.gen_version >= 12 {
        plant_sea(s, cells);
    }
}

/// Underwater sea grass, kelp stalks, warm reef coral clusters and deep glowing
/// growths, kept strictly per-tile so standalone region generation matches whole-planet.
fn plant_sea(s: &mut Scratch<'_>, cells: &mut [Voxel]) {
    use crate::defs::biomes;
    use crate::world::{ABYSS_STONE, BRINE_BULB, BRINE_VENT, CORAL_AMBER, CORAL_ROSE, CORAL_TEAL, KELP, SEA_GRASS, SEA_SPONGE};
    let (seed, sea_level, layers) = (s.ctx.seed, s.ctx.spec.sea_level, s.ctx.spec.layers);
    let geo = s.geo.clone();
    for &t in &geo.tiles {
        let base_h = s.height(t);
        if base_h >= sea_level || base_h < 3 {
            continue;
        }
        let at = |k: i32| super::region::slot(t) * layers as usize + k as usize;
        // Find actual seabed layer (sandbars may raise it by 1 above climate height).
        let mut h = base_h;
        while h + 1 < sea_level && cells[at(h + 1)].block().is_solid() {
            h += 1;
        }
        if h + 1 >= sea_level || cells[at(h + 1)].block() != WATER || !cells[at(h)].block().is_solid() {
            continue;
        }
        let sb = s.biome(t);
        let leg = s.legacy(t) as i64;
        let roll = hash01(leg, 31, 47, seed ^ 0x5EA1);
        match sb {
            biomes::SEA_SHALLOWS => {
                if roll < 0.34 {
                    cells[at(h + 1)] = SEA_GRASS.into();
                }
            }
            biomes::KELP_FOREST => {
                if roll < 0.28 && h + 2 < sea_level {
                    let max_h = (sea_level - 1 - h).min(8);
                    let extra = (hash01(leg, 53, 19, seed ^ 0x5EA2) * max_h as f32) as i32;
                    let tall = (2 + extra).min(max_h);
                    for dy in 1..=tall {
                        if cells[at(h + dy)].block() == WATER {
                            cells[at(h + dy)] = KELP.into();
                        } else {
                            break;
                        }
                    }
                } else if roll < 0.46 {
                    cells[at(h + 1)] = SEA_GRASS.into();
                }
            }
            biomes::WARM_REEF => {
                let d = s.center(t);
                let patch = s.ctx.terrain.clim.sea_patch(d, 7.0);
                if patch > 0.14 && h + 2 < sea_level {
                    let hue = s.ctx.terrain.clim.sea_patch(d, 16.0);
                    let coral = if hue < -0.10 {
                        CORAL_ROSE
                    } else if hue > 0.10 {
                        CORAL_TEAL
                    } else {
                        CORAL_AMBER
                    };
                    let tall = (1 + ((patch - 0.14) * 6.0) as i32).min(3).min(sea_level - 1 - h);
                    for dy in 1..=tall {
                        if cells[at(h + dy)].block() == WATER {
                            cells[at(h + dy)] = coral.into();
                        }
                    }
                } else if roll < 0.018 {
                    cells[at(h + 1)] = SEA_SPONGE.into();
                } else if roll < 0.32 {
                    cells[at(h + 1)] = SEA_GRASS.into();
                }
            }
            biomes::COLD_DEEPS => {
                if cells[at(h)].block() == ABYSS_STONE {
                    if roll < 0.032 {
                        cells[at(h)] = BRINE_VENT.into();
                    } else if roll < 0.115 {
                        cells[at(h + 1)] = BRINE_BULB.into();
                    }
                }
            }
            _ => {}
        }
    }
}

/// Ground plants on open eligible surface tiles of the region.
fn plant_ground(s: &mut Scratch<'_>, cells: &mut [Voxel], trees: &[(u32, u32, Candidate)]) {
    let (seed, sea_level, layers) = (s.ctx.seed, s.ctx.spec.sea_level, s.ctx.spec.layers);
    let geo = s.geo.clone();
    for &t in &geo.tiles {
        if trees.iter().any(|e| e.1 == t) {
            continue;
        }
        let h = s.height(t);
        let at = |k: i32| super::region::slot(t) * layers as usize + k as usize;
        if h < sea_level || h + 1 >= layers || cells[at(h + 1)].block() != AIR {
            continue;
        }
        let bdef = s.biome(t).def();
        if bdef.plants.is_empty() {
            continue;
        }
        let roll = hash01(s.legacy(t) as i64, 17, 29, seed ^ 1337);
        let surface = cells[at(h)].block();
        if let Some(plant) = pick_plant(s, surface, t, h, bdef.plants, roll) {
            cells[at(h + 1)] = plant.into();
        }
    }
}

fn fill_air(site: &mut impl TreeSite, t: u32, k: i32, b: Block) {
    if k > 0 && k < site.layers() && site.get(t, k) == AIR {
        site.put(t, k, b);
    }
}

/// Build one tree from a `TreeSpec` row on column `t` at ground layer `h`.
pub(super) fn place_tree(site: &mut impl TreeSite, t: u32, h: i32, tall: i32, spec: &TreeSpec, seed: u64) {
    let r1 = site.ring(t, 1);
    let r2 = site.ring(t, 2);
    let lt = site.legacy(t) as i64;
    let top = h + tall;
    match spec.shape {
        CrownShape::Broad => {
            for dy in -2..=1i32 {
                let tiles = if dy <= -1 { &r2 } else { &r1 };
                for &n in tiles {
                    fill_air(site, n, top + dy, spec.leaves);
                }
            }
            fill_air(site, t, top + 2, spec.leaves);
        }
        CrownShape::Spire => {
            // Tapered conifer cone from wide lower boughs up to a needle tip.
            for dy in -3..=2i32 {
                let k = top + dy;
                if dy <= -2 {
                    for &n in &r2 {
                        fill_air(site, n, k, spec.leaves);
                    }
                } else if dy <= 0 {
                    for &n in &r1 {
                        fill_air(site, n, k, spec.leaves);
                    }
                } else {
                    fill_air(site, t, k, spec.leaves);
                }
            }
        }
        CrownShape::Umbrella => {
            // Flat wide savanna canopy perched on top of the trunk with open space below.
            for &n in &r2 {
                fill_air(site, n, top, spec.leaves);
            }
            for &n in &r1 {
                fill_air(site, n, top + 1, spec.leaves);
            }
        }
        CrownShape::Droop => {
            // Wide wetland canopy with hanging outer leaf curtains.
            for &n in &r2 {
                fill_air(site, n, top, spec.leaves);
                if !r1.contains(&n) && hash01(site.legacy(n) as i64, lt, 53, seed) < 0.65 {
                    fill_air(site, n, top - 1, spec.leaves);
                    if hash01(site.legacy(n) as i64, lt, 59, seed) < 0.45 {
                        fill_air(site, n, top - 2, spec.leaves);
                    }
                }
            }
            for &n in &r1 {
                fill_air(site, n, top + 1, spec.leaves);
            }
        }
        CrownShape::Prism => {
            // Faceted crystal spire: diamond ring around upper trunk and glowing peak.
            for &n in &r1 {
                fill_air(site, n, top - 1, spec.leaves);
                fill_air(site, n, top, spec.leaves);
            }
            for &n in &r2 {
                if !r1.contains(&n) && hash01(site.legacy(n) as i64, lt, 61, seed) < 0.45 {
                    fill_air(site, n, top - 1, spec.leaves);
                }
            }
            fill_air(site, t, top + 1, spec.leaves);
            fill_air(site, t, top + 2, spec.leaves);
        }
    }
    for d in 1..=tall {
        site.put(t, h + d, spec.trunk);
    }
    let root = if spec.trunk == BASALT { BASALT } else { DIRT };
    site.put(t, h, root);
}

/// Hang a wild hive on one side of the trunk of the tree at `t`, in the
/// highest open cell under its crown, if the tree's roll says so.
fn hang_hive(site: &mut impl TreeSite, t: u32, c: &Candidate, seed: u64) {
    let l = site.legacy(t) as i64;
    if hash01(l, 13, 17, seed ^ 0xB0B) >= c.spec.hives {
        return;
    }
    let sides: Vec<u32> = site.ring(t, 1).into_iter().filter(|&n| n != t).collect();
    let Some(&n) = sides.get((hash01(l, 19, 23, seed ^ 0xB0B) * sides.len() as f32) as usize) else { return };
    if let Some(k) = (c.h + 2..c.h + c.tall).rev().find(|&k| site.get(n, k) == AIR) {
        site.put(n, k, crate::world::WILD_HIVE);
    }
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

fn pick_plant(s: &mut Scratch<'_>, surface: Block, t: u32, h: i32, plants: &[PlantSpec], roll: f32) -> Option<Block> {
    let mut acc = 0.0f32;
    for spec in plants {
        if !valid_plant_support(s, surface, t, h, spec.support) {
            continue;
        }
        acc += spec.density;
        if roll < acc {
            return Some(spec.block);
        }
    }
    None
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
        // A wreck's fallen mast lies on the sand like a log, but no tree grew there.
        let ctx = crate::world::regiongen::GenCtx::of(&w);
        let mut wrecks = std::collections::HashSet::new();
        for r in w.loaded_regions() {
            crate::world::structures::places(&ctx, r, |ps| {
                if ps.kind == crate::world::structures::PlaceKind::Wreck {
                    wrecks.extend(ps.footprint(&ctx.lat, ctx.gen_version));
                }
            });
        }
        for t in w.tiles().filter(|t| !wrecks.contains(t)) {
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
        // Wild hives hang beside a trunk of a tree that carries them. A
        // court or another place built over a tree can take its trunk and
        // leave the crown and the hive, so those are left out.
        let mut built = std::collections::HashSet::new();
        for r in w.loaded_regions() {
            crate::world::structures::places(&ctx, r, |ps| built.extend(ps.footprint(&ctx.lat, ctx.gen_version)));
            for site in &w.region(r).unwrap().sites {
                built.extend(w.grid.ring(site.tile(&w.grid.lat, (0, 0)), 12));
            }
        }
        let mut hives = 0;
        for t in w.tiles() {
            let h = w.height(t) as i32;
            for k in (h + 1..h + 12).filter(|&k| w.get(t, k) == crate::world::WILD_HIVE) {
                hives += 1;
                let trunk = w.grid.neighbors(t).into_iter().find(|&n| matches!(w.get(n, k), LOG | SCRUB_LOG));
                let Some(trunk) = trunk else {
                    assert!(built.contains(&t), "hive at {t}/{k} hangs on no trunk");
                    continue;
                };
                assert!(w.biome(trunk).def().trees.iter().any(|tree| tree.hives > 0.0 && tree.trunk == w.get(trunk, k)), "hive in {}", w.biome(trunk).def().name);
                assert!(k >= w.height(trunk) as i32 + 2, "hives hang above the ground");
            }
        }
        assert!(hives > 0, "no wild hives");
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
