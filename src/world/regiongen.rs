//! Generating one region from the seed alone.
//!
//! A region's blocks depend only on the seed and the region's place, never
//! on which other regions exist or which were made first. Ore veins and
//! trees that cross a region's edge start in tiles around it, so the
//! generator also works out the terrain of a margin of tiles around the
//! region (columns, climate and geometry) and keeps only the region's cells.

use super::terrain::{ColumnMeta, Terrain};
use super::*;
use crate::planet::{tile_geometry, Lattice, Nbrs, RegionGeo, TileGeo, SLOTS};
use std::sync::Arc;

/// Rings of tiles around a region whose columns are worked out: ore veins
/// start up to `ores::ORIGIN_RINGS` rings out and look one ring further.
const COLUMN_RINGS: usize = ores::ORIGIN_RINGS + 1;

/// Everything generation needs that stays the same for the whole planet.
pub struct GenCtx {
    pub lat: Arc<Lattice>,
    pub spec: PlanetSpec,
    pub seed: u64,
    pub gen_version: u32,
    pub realm: RealmId,
    pub(super) terrain: Terrain,
}

impl GenCtx {
    /// Generation of the surface realm of `grid` from `seed`.
    #[cfg(test)]
    pub fn new(grid: &Grid, seed: u64) -> GenCtx {
        GenCtx::in_realm(RealmId::SURFACE, grid, seed)
    }

    #[cfg(test)]
    pub fn in_realm(realm: RealmId, grid: &Grid, seed: u64) -> GenCtx {
        GenCtx::with_version(realm, grid, seed, GENERATOR_VERSION)
    }

    pub fn with_version(realm: RealmId, grid: &Grid, seed: u64, gen_version: u32) -> GenCtx {
        GenCtx { lat: grid.lat.clone(), spec: grid.spec.clone(), seed, gen_version, realm, terrain: Terrain::new(seed, &grid.spec) }
    }

    /// Generation of `world`'s own realm.
    pub fn of(world: &World) -> GenCtx {
        GenCtx::with_version(world.realm, &world.grid, world.seed, world.gen_version)
    }
}

#[derive(Clone, Copy)]
struct Sample {
    height: u8,
    biome: Biome,
    meta: ColumnMeta,
}

/// A column before ores, trees and plants.
pub struct Column {
    pub cells: Vec<Voxel>,
    /// one carved cave layer in the column (0 if none), for cave-wall ores
    pub cave_k: u8,
    /// surface layer after cave mouths are opened
    pub height: u8,
}

/// Terrain of a whole planet's columns before ores, trees and plants, for
/// generating every region at once without each one working out its margin.
pub struct Shared<'w> {
    grid: &'w Grid,
    /// climate of every tile, by tile id
    samples: Vec<Sample>,
    /// once the base columns are in place: the world holding them, and one
    /// carved cave layer per tile
    base: Option<(&'w World, Vec<u8>)>,
}

/// Terrain worked out for one region job, tile by tile as it is needed.
pub struct Scratch<'a> {
    pub ctx: &'a GenCtx,
    pub geo: Arc<RegionGeo>,
    shared: Option<&'a Shared<'a>>,
    margin: HashMap<u32, TileGeo>,
    samples: HashMap<u32, Sample>,
    columns: HashMap<u32, Column>,
    /// In-region base column metadata filled directly into `Region::cells` without per-tile Vec allocations.
    in_cave_k: Vec<u8>,
    in_heights: Vec<u8>,
    /// Copy of in-region base cells for standalone `generate_region` so `ores`/`flora` never recompute in-region columns.
    in_base_cells: Vec<Voxel>,
}

impl<'a> Scratch<'a> {
    fn new(ctx: &'a GenCtx, geo: Arc<RegionGeo>, shared: Option<&'a Shared<'a>>) -> Scratch<'a> {
        let cap = if shared.is_some() { 0 } else { geo.tiles.len() / 2 };
        Scratch {
            ctx,
            geo,
            shared,
            margin: HashMap::with_capacity(cap),
            samples: HashMap::with_capacity(if shared.is_some() { 0 } else { SLOTS + cap }),
            columns: HashMap::with_capacity(cap),
            in_cave_k: Vec::new(),
            in_heights: Vec::new(),
            in_base_cells: Vec::new(),
        }
    }

    pub fn in_region(&self, t: u32) -> bool {
        Grid::region_of(t) == self.geo.region
    }

    pub fn tile(&mut self, t: u32) -> TileGeo {
        if let Some(g) = self.geo.tile(t) {
            return g;
        }
        if let Some(sh) = self.shared {
            return sh.grid.tile(t);
        }
        let lat = &self.ctx.lat;
        *self.margin.entry(t).or_insert_with(|| tile_geometry(lat, t))
    }

    pub fn neighbors(&mut self, t: u32) -> Nbrs {
        Nbrs::of(&self.tile(t))
    }

    pub fn legacy(&mut self, t: u32) -> u32 {
        self.tile(t).legacy
    }

    pub fn center(&mut self, t: u32) -> Vec3 {
        self.tile(t).center
    }

    /// Tiles within `rings` steps of `t`, including `t`, in the same order as `Grid::ring`.
    pub fn ring(&mut self, t: u32, rings: usize) -> Vec<u32> {
        let mut out = vec![t];
        let mut start = 0;
        for _ in 0..rings {
            let end = out.len();
            for idx in start..end {
                for nb in self.neighbors(out[idx]) {
                    if !out.contains(&nb) {
                        out.push(nb);
                    }
                }
            }
            start = end;
        }
        out
    }

    fn sample(&mut self, t: u32) -> Sample {
        if let Some(sh) = self.shared {
            return sh.samples[t as usize];
        }
        if let Some(s) = self.samples.get(&t) {
            return *s;
        }
        let g = self.tile(t);
        let c = self.ctx.terrain.clim.sample(g.legacy, g.center);
        let biome = if self.ctx.gen_version >= 12 && c.height < self.ctx.spec.sea_level {
            biomes::classify_sea(self.ctx.spec.sea_level - c.height, c.climate.temp, c.climate.moist)
        } else {
            c.biome
        };
        let s = Sample {
            height: c.height as u8,
            biome,
            meta: ColumnMeta { surface_biome: c.surface_biome, temp: c.climate.temp, moist: c.climate.moist },
        };
        self.samples.insert(t, s);
        s
    }

    /// Surface layer from the climate alone, before cave mouths are opened.
    pub fn climate_height(&mut self, t: u32) -> i32 {
        self.sample(t).height as i32
    }

    pub fn biome(&mut self, t: u32) -> Biome {
        self.sample(t).biome
    }

    /// Lowest and highest climate height among `t` and its neighbours.
    fn ring1_heights(&mut self, t: u32) -> (u8, u8) {
        let h = self.sample(t).height;
        self.neighbors(t).into_iter().fold((h, h), |(lo, hi), nb| {
            let nh = self.sample(nb).height;
            (lo.min(nh), hi.max(nh))
        })
    }

    fn ceiling(&mut self, t: u32) -> i32 {
        let r1 = self.ring1_heights(t);
        let r2_min = self.neighbors(t).into_iter().fold(r1.0, |m, nb| m.min(self.ring1_heights(nb).0));
        caves::CaveGen::ceiling(&self.ctx.spec, self.climate_height(t), r1, r2_min) as i32
    }

    fn column(&mut self, t: u32) -> &Column {
        if !self.columns.contains_key(&t) {
            let s = self.sample(t);
            let ceil = self.ceiling(t);
            let center = self.center(t);
            let mut cells = vec![Voxel::from(AIR); self.ctx.spec.layers as usize];
            let cave_k = self.ctx.terrain.fill_column(center, s.height as i32, ceil, &s.meta, self.ctx.gen_version, &mut cells);
            let height = caves::lip_height(self.ctx.spec.sea_level, s.height as i32, &cells) as u8;
            self.columns.insert(t, Column { cells, cave_k, height });
        }
        &self.columns[&t]
    }

    /// Block of cell (t, k) before ores, trees and plants.
    pub fn base(&mut self, t: u32, k: i32) -> Block {
        if k < 0 {
            return BEDROCK;
        }
        if let Some((w, _)) = self.shared.and_then(|sh| sh.base.as_ref()) {
            return w.get(t, k);
        }
        let lay = self.ctx.spec.layers;
        if self.in_region(t) && !self.in_base_cells.is_empty() {
            return if k < lay { self.in_base_cells[slot(t) * lay as usize + k as usize].block() } else { AIR };
        }
        self.column(t).cells.get(k as usize).map_or(AIR, |v| v.block())
    }

    /// Surface layer after cave mouths are opened.
    pub fn height(&mut self, t: u32) -> i32 {
        if let Some((w, _)) = self.shared.and_then(|sh| sh.base.as_ref()) {
            return w.height(t) as i32;
        }
        if self.in_region(t) && !self.in_heights.is_empty() {
            return self.in_heights[slot(t)] as i32;
        }
        self.column(t).height as i32
    }

    /// One carved cave layer in column `t` (0 if none), for cave-wall ores.
    pub fn cave_k(&mut self, t: u32) -> i32 {
        if let Some((_, ks)) = self.shared.and_then(|sh| sh.base.as_ref()) {
            return ks[t as usize] as i32;
        }
        if self.in_region(t) && !self.in_cave_k.is_empty() {
            return self.in_cave_k[slot(t)] as i32;
        }
        self.column(t).cave_k as i32
    }

    /// The region's tiles and the tiles around them, by rings: entry `d`
    /// holds the tiles `d` steps from the region.
    pub fn rings_around(&mut self, rings: usize) -> Vec<Vec<u32>> {
        let mut seen: std::collections::HashSet<u32> = self.geo.tiles.iter().copied().collect();
        let mut out = vec![self.geo.tiles.clone()];
        for d in 0..rings {
            let mut next = Vec::new();
            let ring = std::mem::take(&mut out[d]);
            for &t in &ring {
                for nb in self.neighbors(t) {
                    if seen.insert(nb) {
                        next.push(nb);
                    }
                }
            }
            out[d] = ring;
            out.push(next);
        }
        out
    }
}

/// Generate region `r`: its cells and column tables, and its geometry.
pub fn generate_region(ctx: &GenCtx, r: usize) -> (Region, Arc<RegionGeo>) {
    let geo = Arc::new(RegionGeo::build(&ctx.lat, r));
    match ctx.realm.def().generator {
        crate::defs::realms::Generator::Core => return (super::core::generate(ctx, &geo), geo),
        crate::defs::realms::Generator::Hollow => return (super::hollow::generate(ctx, &geo), geo),
        crate::defs::realms::Generator::Surface => {}
    }
    let lay = ctx.spec.layers as usize;
    let mut s = Scratch::new(ctx, geo.clone(), None);
    let mut region = Region::blank(lay);
    let mut flat: Vec<Voxel> = bytemuck::zeroed_vec(SLOTS * lay);
    base_columns(&mut s, &mut region, &mut flat);
    finish_region(&mut s, &mut region, &mut flat);
    region.gen_hash = Region::hash_cells(&flat);
    region.cells = CellStore::from_cells(&flat, lay);
    (region, geo)
}

/// Fill the region's base columns directly into `flat` without per-tile
/// heap allocations, batching climate sampling 4-wide when generating standalone regions.
fn base_columns(s: &mut Scratch<'_>, region: &mut Region, flat: &mut [Voxel]) {
    let lay = s.ctx.spec.layers as usize;
    let geo = s.geo.clone();
    if s.shared.is_none() {
        // Pre-sample every in-region tile in 4-wide SIMD batches.
        let mut idx = 0;
        while idx < geo.tiles.len() {
            let count = (geo.tiles.len() - idx).min(4);
            let mut ts = [0u32; 4];
            let mut ds = [Vec3::Y; 4];
            for lane in 0..count {
                let tg = geo.tile(geo.tiles[idx + lane]).unwrap();
                ts[lane] = tg.legacy;
                ds[lane] = tg.center;
            }
            let cs = s.ctx.terrain.clim.sample4(ts, ds);
            for (lane, &c) in cs.iter().enumerate().take(count) {
                let t = geo.tiles[idx + lane];
                let biome = if s.ctx.gen_version >= 12 && c.height < s.ctx.spec.sea_level {
                    biomes::classify_sea(s.ctx.spec.sea_level - c.height, c.climate.temp, c.climate.moist)
                } else {
                    c.biome
                };
                s.samples.insert(
                    t,
                    Sample {
                        height: c.height as u8,
                        biome,
                        meta: ColumnMeta { surface_biome: c.surface_biome, temp: c.climate.temp, moist: c.climate.moist },
                    },
                );
            }
            idx += 4;
        }
    }
    let mut in_cave_k = vec![0u8; SLOTS];
    let mut in_heights = vec![0u8; SLOTS];
    for &t in &geo.tiles {
        let i = slot(t);
        let smp = s.sample(t);
        let ceil = s.ceiling(t);
        let center = geo.tile(t).unwrap().center;
        let col_slice = &mut flat[i * lay..(i + 1) * lay];
        let cave_k = s.ctx.terrain.fill_column(center, smp.height as i32, ceil, &smp.meta, s.ctx.gen_version, col_slice);
        let height = caves::lip_height(s.ctx.spec.sea_level, smp.height as i32, col_slice) as u8;
        region.heights[i] = height;
        region.biomes[i] = smp.biome.0;
        in_cave_k[i] = cave_k;
        in_heights[i] = height;
    }
    s.in_cave_k = in_cave_k;
    s.in_heights = in_heights;
    if s.shared.is_none() {
        s.in_base_cells = flat.to_vec();
    }
}

/// Add ores, trees, plants and the surface tables to a region holding its base columns.
fn finish_region(s: &mut Scratch<'_>, region: &mut Region, flat: &mut [Voxel]) {
    let rings = s.rings_around(COLUMN_RINGS);
    ores::place_region_veins(s, flat, &rings);
    flora::plant_region(s, flat, &rings);
    structures::stamp(s.ctx, s.geo.region, region, flat);
    surface_floors(s, region);
}

/// Generate every region of a planet that fits in memory whole, on
/// `threads` threads. Each region comes out the same as from
/// `generate_region`, but every column is worked out once.
pub fn generate_all(world: &mut World, threads: usize) {
    let ctx = GenCtx::of(world);
    world.grid.build_all_geometry(threads);
    let count = world.grid.region_count();
    let grid = &world.grid;
    let tiles = |r: usize| grid.region_geo(r).map(|g| g.tiles.clone()).unwrap_or_default();
    let blank = Sample { height: 0, biome: biomes::MEADOW, meta: ColumnMeta { surface_biome: biomes::MEADOW, temp: 0.5, moist: 0.5 } };
    let samples: Vec<Sample> = par_regions(count, threads, |r| {
        let mut out = vec![blank; SLOTS];
        let rtiles = tiles(r);
        let mut idx = 0;
        while idx < rtiles.len() {
            let n = (rtiles.len() - idx).min(4);
            let mut ts = [0u32; 4];
            let mut ds = [Vec3::Y; 4];
            for lane in 0..n {
                let t = rtiles[idx + lane];
                ts[lane] = grid.legacy(t);
                ds[lane] = grid.center(t);
            }
            let cs = ctx.terrain.clim.sample4(ts, ds);
            for (lane, &c) in cs.iter().enumerate().take(n) {
                let t = rtiles[idx + lane];
                let biome = if ctx.gen_version >= 12 && c.height < ctx.spec.sea_level {
                    biomes::classify_sea(ctx.spec.sea_level - c.height, c.climate.temp, c.climate.moist)
                } else {
                    c.biome
                };
                out[slot(t)] = Sample {
                    height: c.height as u8,
                    biome,
                    meta: ColumnMeta { surface_biome: c.surface_biome, temp: c.climate.temp, moist: c.climate.moist },
                };
            }
            idx += 4;
        }
        out
    })
    .concat();
    let mut shared = Shared { grid, samples, base: None };
    // base columns: each region's own, with the climate shared
    let lay = ctx.spec.layers as usize;
    let bases = par_regions(count, threads, |r| {
        let geo = grid.region_geo(r).cloned()?;
        let mut s = Scratch::new(&ctx, geo, Some(&shared));
        let mut region = Region::blank(lay);
        let mut flat: Vec<Voxel> = bytemuck::zeroed_vec(SLOTS * lay);
        base_columns(&mut s, &mut region, &mut flat);
        region.cells = CellStore::from_cells(&flat, lay);
        let cave_k: Vec<(u32, u8)> = tiles(r).into_iter().map(|t| (t, s.cave_k(t) as u8)).collect();
        Some((region, cave_k))
    });
    let mut cave_k = vec![0u8; grid.id_space()];
    let mut regions = Vec::with_capacity(count);
    for made in bases {
        regions.push(made.map(|(region, ks)| {
            for (t, k) in ks {
                cave_k[t as usize] = k;
            }
            region
        }));
    }
    let samples = std::mem::take(&mut shared.samples);
    for (r, region) in regions.into_iter().enumerate() {
        world.regions[r] = region.map(Box::new);
    }
    // Ores, trees and plants: each worker unpacks its own region into a flat
    // scratch slice, finishes it, lights it, and packs it back into sections.
    let shared = Shared { grid: &world.grid, samples, base: Some((world, cave_k)) };
    let finished = par_regions(count, threads, |r| {
        let (w, _) = shared.base.as_ref()?;
        let geo = w.grid.region_geo(r).cloned()?;
        let base = w.region(r)?;
        let mut region = Region::blank(lay);
        region.heights = base.heights.clone();
        region.biomes = base.biomes.clone();
        let mut flat = base.cells.to_flat();
        let mut s = Scratch::new(&ctx, geo.clone(), Some(&shared));
        finish_region(&mut s, &mut region, &mut flat);
        region.gen_hash = Region::hash_cells(&flat);
        region.cells = CellStore::from_cells(&flat, lay);
        drop(flat);
        super::light::light_region(&mut region, &geo, lay);
        Some(region)
    });
    drop(shared);
    for (r, done) in finished.into_iter().enumerate() {
        let (Some(region), Some(geo)) = (done, world.grid.region_geo(r).cloned()) else { continue };
        world.install_region(r, region, geo);
    }
    world.settle_light();
}

/// `f` of every region number below `count`, on `threads` threads, in order.
fn par_regions<T: Send>(count: usize, threads: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(Vec::with_capacity(count));
    std::thread::scope(|sc| {
        for _ in 0..threads.max(1) {
            sc.spawn(|| loop {
                let r = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if r >= count {
                    break;
                }
                let v = f(r);
                if let Ok(mut d) = done.lock() {
                    d.push((r, v));
                }
            });
        }
    });
    let mut out = done.into_inner().unwrap_or_default();
    out.sort_unstable_by_key(|e| e.0);
    out.into_iter().map(|e| e.1).collect()
}

/// The lowest surface among each tile and its neighbours, and per mesh group.
fn surface_floors(s: &mut Scratch<'_>, region: &mut Region) {
    let geo = s.geo.clone();
    let mut floor = [u8::MAX; GROUPS_PER_REGION];
    for &t in &geo.tiles {
        let h = s.height(t) as u8;
        let m = s.neighbors(t).into_iter().fold(h, |m, nb| m.min(s.height(nb) as u8));
        region.min_nbr_height[slot(t)] = m;
        let q = Grid::group_of(t) as usize % GROUPS_PER_REGION;
        floor[q] = floor[q].min(m);
    }
    region.group_min_surface = floor.map(|m| if m == u8::MAX { 0 } else { m });
}

/// Writes that stay inside one region; tiles outside it read as their
/// generated terrain and ignore writes.
pub struct RegionCells<'r, 's, 'a> {
    pub s: &'s mut Scratch<'a>,
    pub cells: &'r mut [Voxel],
}

impl RegionCells<'_, '_, '_> {
    pub fn get(&mut self, t: u32, k: i32) -> Block {
        let lay = self.s.ctx.spec.layers;
        if !self.s.in_region(t) || !(0..lay).contains(&k) {
            return self.s.base(t, k);
        }
        self.cells[slot(t) * lay as usize + k as usize].block()
    }

    pub fn set(&mut self, t: u32, k: i32, b: Block) {
        let lay = self.s.ctx.spec.layers;
        if self.s.in_region(t) && (0..lay).contains(&k) {
            self.cells[slot(t) * lay as usize + k as usize] = b.into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::ores::ORES;
    use crate::planet::PlanetSize;

    /// Every region generated on its own matches the same region of a
    /// whole planet, including ore and tree blocks in tiles at its edge.
    fn check_regions_match_whole(size: &str) {
        let grid = Grid::new(PlanetSize::by_name(size).unwrap().spec());
        let seed = 20261225;
        let whole = World::generate(grid, seed, 4);
        let ctx = GenCtx::new(&whole.grid, seed);
        let lay = whole.grid.spec.layers as usize;
        let (mut edge_ore, mut edge_wood) = (0, 0);
        for r in 0..whole.grid.region_count() {
            let Some(want) = whole.region(r) else { continue };
            let (got, geo) = generate_region(&ctx, r);
            assert_eq!(got.heights, want.heights, "heights of region {r}");
            assert_eq!(got.biomes, want.biomes, "biomes of region {r}");
            assert_eq!(got.gen_hash, want.gen_hash, "hash of region {r}");
            assert_eq!(got.gen_hash, got.cells.hash());
            let (mut a, mut b) = (vec![Voxel::default(); lay], vec![Voxel::default(); lay]);
            for &t in &geo.tiles {
                let i = slot(t);
                got.cells.copy_column(i, &mut a);
                want.cells.copy_column(i, &mut b);
                assert!(a == b, "cells of tile {t} in region {r}");
                if whole.grid.neighbors(t).into_iter().all(|n| Grid::region_of(n) == r) {
                    continue;
                }
                edge_ore += a.iter().filter(|v| ORES.iter().any(|o| o.block == v.block())).count();
                edge_wood += a.iter().filter(|v| matches!(v.block(), LOG | PINE_LOG | SCRUB_LOG)).count();
            }
        }
        assert!(edge_ore > 0 && edge_wood > 0, "edge ore {edge_ore}, edge wood {edge_wood}");
    }

    #[test]
    fn regions_match_the_whole_planet_at_small_size() {
        check_regions_match_whole("Small");
    }

    #[test]
    fn regions_match_the_whole_planet_at_standard_size() {
        check_regions_match_whole("Standard");
    }

    #[test]
    fn a_region_of_the_huge_planet_is_the_same_each_time() {
        let grid = Grid::new(PlanetSize::by_name("Huge").unwrap().spec());
        let ctx = GenCtx::new(&grid, 7);
        let r = grid.region_count() / 2;
        let (a, _) = generate_region(&ctx, r);
        let _ = generate_region(&ctx, r + 1);
        let (b, _) = generate_region(&ctx, r);
        assert!(a.cells == b.cells && a.heights == b.heights);
        assert!(a.heights.iter().any(|&h| h > 0));
    }
}
