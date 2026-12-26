//! Block storage, terrain generation, fluid flow and saving.

use crate::planet::{self, Grid, PlanetSpec, GROUPS_PER_REGION};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap, HashSet};

pub mod caves;
pub mod climate;
pub mod flora;
pub mod farm;
mod fluids;
mod ticks;
pub mod ores;
mod save;
mod folder;
pub use folder::*;
mod vitals;
pub use vitals::Vitals;
mod save_legacy;
pub mod terrain;
mod region;
pub use region::Region;
pub mod regiongen;
mod residency;
pub mod stream;
use region::slot;

pub use fluids::*;
pub use save::*;
pub use save_legacy::*;

pub use crate::defs::biomes::{self, Biome};
pub use crate::defs::blocks::*;

/// What one cell holds: a block id in the low `ID_BITS` bits and state
/// bits above it. The state means different things for different blocks;
/// a block that uses it says how in its row. Fluids keep their flow level
/// there (0 for a source). The 6 bits leave room for a facing (tile edge
/// 0 to 5) and an open flag, or a growth stage.
///
/// Two bytes per cell keep a loaded region at 430 KB and let meshing,
/// collision and fluid flow read a cell with one load and a mask.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(transparent)]
pub struct Voxel(pub u16);

/// Bits of the block id; the other 6 of the 16 hold the state.
pub const ID_BITS: u32 = 10;
const ID_MASK: u16 = (1 << ID_BITS) - 1;

impl Voxel {
    pub const fn new(b: Block, state: u8) -> Voxel {
        Voxel((b.0 & ID_MASK) | ((state as u16) << ID_BITS))
    }
    #[inline]
    pub const fn block(self) -> Block {
        Block(self.0 & ID_MASK)
    }
    #[inline]
    pub const fn state(self) -> u8 {
        (self.0 >> ID_BITS) as u8
    }
    /// This value, if its block is one this version has (a file or a host
    /// from a later version may hold others).
    pub fn closed_rail(self)->bool { self.block().def().rail && !(self.block().def().gate && self.state()==1) }
    pub fn known(self) -> Option<Voxel> {
        let d = BLOCKS.get(self.block().0 as usize)?;
        if d.gate && self.state()>1 {return None;}
        match d.tick {
            Some((_,_,Tick::Grow{..})) if self.state()>3 => None,
            Some((_,_,Tick::Moisture)) if self.state()>20 => None,
            Some((_,_,Tick::Tree(_))) if self.state()!=0 => None,
            _ => Some(self),
        }
    }
}

impl From<Block> for Voxel {
    fn from(b: Block) -> Voxel {
        Voxel::new(b, 0)
    }
}

pub const WATER_SOURCE_LEVEL: u8 = 8;
pub const LAVA_SOURCE_LEVEL: u8 = 4;


/// A cell's number: tile id times layers, plus layer.
pub type Cell = u64;

/// What cells of regions that are not loaded read as: solid, so nothing
/// falls, flows or is drawn into them.
pub const UNLOADED: Block = BEDROCK;

pub struct World {
    ticks: ticks::Queue,
    pub grid: Grid,
    /// loaded regions, by region number
    regions: Vec<Option<Box<Region>>>,
    /// every cell changed since generation, with what it holds now, in
    /// loaded and unloaded regions; ordered so one region's are a range
    pub edits: BTreeMap<Cell, Voxel>,
    /// what unloaded regions were doing
    parked: HashMap<usize, residency::Parked>,
    /// region file groups with edits not yet saved
    pub(super) dirty_groups: std::collections::BTreeSet<usize>,
    pub seed: u64,
    /// cells whose look changed and need remeshing
    pub changed: Vec<(u32, i32)>,
    water_active: HashSet<Cell>,
    lava_active: HashSet<Cell>,
    water_timer: f32,
    lava_timer: f32,
    pub fluid_updates_last: usize,
    /// number of lava cells that touched water and became stone
    pub stone_made: usize,
    /// save file sections this version does not read, written back on save
    pub kept_sections: Vec<(String, Vec<u8>)>,
    /// When set (on a LAN host), every cell whose block changed is pushed
    /// here so it can be sent to the guests.
    pub net_dirty: Option<Vec<Cell>>,
}

pub const WATER_TICK: f32 = 0.25;
pub const LAVA_TICK: f32 = 1.25;
pub const MAX_FLUID_UPDATES: usize = 2000;

impl World {
    /// World with no regions loaded.
    pub fn unloaded(grid: Grid, seed: u64) -> World {
        let regions = (0..grid.region_count()).map(|_| None).collect();
        World {
            ticks: ticks::Queue::default(),
            grid,
            regions,
            edits: BTreeMap::new(),
            parked: HashMap::new(),
            dirty_groups: std::collections::BTreeSet::new(),
            seed,
            changed: Vec::new(),
            water_active: HashSet::new(),
            lava_active: HashSet::new(),
            water_timer: 0.0,
            lava_timer: 0.0,
            fluid_updates_last: 0,
            stone_made: 0,
            kept_sections: Vec::new(),
            net_dirty: None,
        }
    }

    /// World with every region loaded and all air. Used by tests.
    #[cfg(test)]
    pub fn empty(grid: Grid, seed: u64) -> World {
        let mut w = World::unloaded(grid, seed);
        w.grid.build_all_geometry(4);
        let lay = w.spec().layers as usize;
        for r in &mut w.regions {
            *r = Some(Box::new(Region::blank(lay)));
        }
        w
    }

    /// Flat stone world with its surface (top solid layer) at `top`.
    #[cfg(test)]
    pub fn flat(grid: Grid, top: i32) -> World {
        let mut w = World::empty(grid, 1);
        let tiles: Vec<u32> = w.tiles().collect();
        for t in tiles {
            for k in 0..=top {
                w.set_raw(t, k, STONE);
            }
            w.set_height(t, top as u8);
        }
        w
    }

    pub fn spec(&self) -> &PlanetSpec {
        &self.grid.spec
    }

    pub fn region(&self, r: usize) -> Option<&Region> {
        self.regions.get(r)?.as_deref()
    }

    pub fn region_mut(&mut self, r: usize) -> Option<&mut Region> {
        self.regions.get_mut(r)?.as_deref_mut()
    }

    pub fn is_loaded(&self, t: u32) -> bool {
        self.region(Grid::region_of(t)).is_some()
    }

    /// Numbers of the loaded regions, in order.
    pub fn loaded_regions(&self) -> impl Iterator<Item = usize> + Clone + '_ {
        self.regions.iter().enumerate().filter(|(_, r)| r.is_some()).map(|(i, _)| i)
    }

    /// Every tile of every loaded region.
    #[cfg(test)]
    pub fn tiles(&self) -> impl Iterator<Item = u32> + Clone + '_ {
        self.loaded_regions().flat_map(|r| self.grid.region_geo(r).map(|g| g.tiles.as_slice()).unwrap_or(&[]).iter().copied())
    }

    /// Number of cell (t, k).
    #[inline]
    pub fn cell_index(&self, t: u32, k: i32) -> Cell {
        t as Cell * self.grid.spec.layers as Cell + k as Cell
    }

    /// Tile and layer of a cell.
    #[inline]
    pub fn cell_of(&self, i: Cell) -> (u32, i32) {
        let lay = self.grid.spec.layers as Cell;
        ((i / lay) as u32, (i % lay) as i32)
    }

    /// Whether a number names a cell of this planet.
    pub fn is_cell(&self, i: Cell) -> bool {
        let (t, _) = self.cell_of(i);
        (t as usize) < self.grid.id_space() && self.grid.is_tile(t)
    }

    /// The cells of tile `t`, bottom to top, if its region is loaded.
    #[inline]
    pub fn column(&self, t: u32) -> Option<&[Voxel]> {
        let lay = self.spec().layers as usize;
        let r = self.region(Grid::region_of(t))?;
        let base = slot(t) * lay;
        Some(&r.cells[base..base + lay])
    }

    /// Generated surface layer of tile `t` (0 if not loaded).
    #[inline]
    pub fn height(&self, t: u32) -> u8 {
        self.region(Grid::region_of(t)).map_or(0, |r| r.heights[slot(t)])
    }

    #[cfg(test)]
    pub fn set_height(&mut self, t: u32, h: u8) {
        if let Some(r) = self.region_mut(Grid::region_of(t)) {
            r.heights[slot(t)] = h;
        }
    }

    /// Lowest surface layer among tile `t` and its neighbours.
    #[inline]
    pub fn min_nbr_height(&self, t: u32) -> u8 {
        self.region(Grid::region_of(t)).map_or(0, |r| r.min_nbr_height[slot(t)])
    }

    pub fn group_min_surface(&self, g: u32) -> u8 {
        let (r, q) = (g as usize / GROUPS_PER_REGION, g as usize % GROUPS_PER_REGION);
        self.region(r).map_or(0, |r| r.group_min_surface[q])
    }

    pub fn group_edited(&self, g: u32) -> bool {
        let (r, q) = (g as usize / GROUPS_PER_REGION, g as usize % GROUPS_PER_REGION);
        self.region(r).is_some_and(|r| r.group_edited[q])
    }

    fn mark_group(&mut self, t: u32, ku: Option<u8>) {
        let q = Grid::group_of(t) as usize % GROUPS_PER_REGION;
        if let Some(r) = self.region_mut(Grid::region_of(t)) {
            r.group_edited[q] = true;
            if let Some(ku) = ku {
                r.group_min_surface[q] = r.group_min_surface[q].min(ku);
                r.min_nbr_height[slot(t)] = r.min_nbr_height[slot(t)].min(ku);
            }
        }
    }

    /// Work out the lowest-surface tables of region `r` from its heights.
    #[cfg(test)]
    pub fn compute_surface_floors(&mut self, r: usize) {
        let Some(geo) = self.grid.region_geo(r).cloned() else {
            return;
        };
        let mins: Vec<(usize, u8)> = geo
            .tiles
            .iter()
            .map(|&t| (slot(t), self.grid.neighbors(t).iter().fold(self.height(t), |m, &nb| m.min(self.height_or(nb, u8::MAX)))))
            .collect();
        let Some(reg) = self.region_mut(r) else {
            return;
        };
        for (s, m) in mins {
            reg.min_nbr_height[s] = m;
        }
        let mut floor = [u8::MAX; GROUPS_PER_REGION];
        for &t in &geo.tiles {
            let q = Grid::group_of(t) as usize % GROUPS_PER_REGION;
            floor[q] = floor[q].min(reg.min_nbr_height[slot(t)]);
        }
        reg.group_min_surface = floor.map(|m| if m == u8::MAX { 0 } else { m });
    }

    /// Height of a tile, or `none` when its region is not loaded.
    #[cfg(test)]
    fn height_or(&self, t: u32, none: u8) -> u8 {
        self.region(Grid::region_of(t)).map_or(none, |r| r.heights[slot(t)])
    }

    fn note_edit_visibility(&mut self, t: u32, k: i32, b: Block) {
        let ku = k.clamp(0, self.spec().layers - 1) as u8;
        let open = (!b.is_opaque()).then_some(ku);
        self.mark_group(t, open);
        if open.is_some() {
            for nb in self.grid.neighbors(t) {
                self.mark_group(nb, open);
            }
        }
    }

    /// The block in cell (t, k): bedrock below the planet, air above it.
    #[inline]
    pub fn get(&self, t: u32, k: i32) -> Block {
        self.voxel(t, k).block()
    }

    /// The block and state in cell (t, k), like `get`. Cells of regions
    /// that are not loaded read as `UNLOADED`.
    #[inline]
    pub fn voxel(&self, t: u32, k: i32) -> Voxel {
        if k < 0 {
            return BEDROCK.into();
        }
        if k >= self.spec().layers || t == planet::NONE {
            return AIR.into();
        }
        match self.region(Grid::region_of(t)) {
            Some(r) => r.cells[slot(t) * self.spec().layers as usize + k as usize],
            None => UNLOADED.into(),
        }
    }

    /// The voxel in a cell by number (`UNLOADED` if not loaded).
    pub fn voxel_at(&self, i: Cell) -> Voxel {
        let (t, k) = self.cell_of(i);
        self.voxel(t, k)
    }

    pub fn set_raw(&mut self, t: u32, k: i32, v: impl Into<Voxel>) -> bool {
        if !(0..self.spec().layers).contains(&k) || t == planet::NONE {
            return false;
        }
        let lay = self.spec().layers as usize;
        match self.region_mut(Grid::region_of(t)) {
            Some(r) => {
                r.cells[slot(t) * lay + k as usize] = v.into();
                true
            }
            None => false,
        }
    }

    /// Set a cell as a lasting change: recorded for saving, remeshed and
    /// fluids around it are woken up.
    pub fn set_edit(&mut self, t: u32, k: i32, v: impl Into<Voxel>) -> bool {
        let v = v.into();
        if !self.set_raw(t, k, v) {
            return false;
        }
        self.record_change(self.cell_index(t, k), v);
        self.wake(t, k);
        // Never leave a plant floating when its supporting block is removed.
        if v.block() == AIR && k + 1 < self.spec().layers && self.get(t, k + 1).is_plant() && self.set_raw(t, k + 1, AIR) {
            self.record_change(self.cell_index(t, k + 1), AIR.into());
        }
        true
    }

    /// Note a change already written to cell `i`: keep it for saving and
    /// for the LAN guests, and remesh around it.
    fn record_change(&mut self, i: Cell, v: Voxel) {
        self.schedule(i, v);
        self.edits.insert(i, v);
        self.dirty_groups.insert(self.group_of_cell(i));
        if let Some(d) = &mut self.net_dirty {
            d.push(i);
        }
        let (t, k) = self.cell_of(i);
        self.note_edit_visibility(t, k, v.block());
        self.changed.push((t, k));
    }

    /// Set a cell that the LAN host decided (or that this guest just
    /// changed and told the host about). Guests do not run fluid flow, so
    /// nothing is woken.
    pub fn set_synced(&mut self, i: Cell, v: Voxel) -> bool {
        let (t, k) = self.cell_of(i);
        if !self.is_loaded(t) || !(0..self.spec().layers).contains(&k) {
            return false;
        }
        let before = self.voxel(t, k);
        if before == v {
            return false;
        }
        self.set_raw(t, k, v);
        self.edits.insert(i, v);
        if before.block() == v.block() && matches!(v.block().def().tick, Some((_, _, Tick::Moisture))) {
            return true;
        }
        self.note_edit_visibility(t, k, v.block());
        self.changed.push((t, k));
        true
    }

    /// Hash of the tile grid's shape and nothing else.
    pub fn grid_hash(&self) -> u64 {
        let mut h = crate::net::Hasher64::new();
        h.word(self.spec().tile_count() as u64);
        h.word(self.spec().freq as u64 | (self.spec().layers as u64) << 32);
        h.finish()
    }

    /// Cells of one chunk (group `id / 16`, layers `(id % 16) * 16 ..`),
    /// in a fixed order: tile by tile, bottom to top.
    pub fn chunk_cells(&self, id: usize) -> impl Iterator<Item = Cell> + '_ {
        let cl = crate::mesh::CL as Cell;
        let key = crate::mesh::ChunkKey::from_id(id);
        let cy = key.cy as Cell;
        let lay = self.spec().layers as Cell;
        let tiles: &[u32] = if (cy as usize) < self.chunks_y() { self.grid.group_tiles(key.group) } else { &[] };
        tiles.iter().flat_map(move |&t| {
            let base = t as Cell * lay + cy * cl;
            base..base + cl
        })
    }

    pub fn chunk_hash(&self, id: usize) -> u64 {
        let cl = crate::mesh::CL as usize;
        let key = crate::mesh::ChunkKey::from_id(id);
        let cy = key.cy as usize;
        let mut h = crate::net::Hasher64::new();
        let tiles: &[u32] = if cy < self.chunks_y() { self.grid.group_tiles(key.group) } else { &[] };
        for &t in tiles {
            if let Some(col) = self.column(t) {
                h.voxels(&col[cy * cl..cy * cl + cl]);
            }
        }
        h.finish()
    }

    /// Hash of every chunk, by chunk id, on up to `threads` threads.
    pub fn chunk_hashes(&self, threads: usize) -> Vec<u64> {
        let n = crate::mesh::chunk_count(self);
        let mut out = vec![0u64; n];
        let per = n.div_ceil(threads.max(1));
        std::thread::scope(|s| {
            for (ci, part) in out.chunks_mut(per).enumerate() {
                s.spawn(move || {
                    for (j, h) in part.iter_mut().enumerate() {
                        *h = self.chunk_hash(ci * per + j);
                    }
                });
            }
        });
        out
    }

    #[cfg(test)]
    pub fn set_biome(&mut self, t: u32, b: Biome) {
        if let Some(r) = self.region_mut(Grid::region_of(t)) {
            r.biomes[slot(t)] = b.0;
        }
    }

    /// Every cell of the loaded regions, region by region.
    #[cfg(test)]
    pub fn all_cells(&self) -> Vec<Voxel> {
        self.regions.iter().flatten().flat_map(|r| r.cells.iter().copied()).collect()
    }

    /// Recompute the lowest-surface tables of every loaded region.
    #[cfg(test)]
    pub fn compute_all_surface_floors(&mut self) {
        let loaded: Vec<usize> = self.loaded_regions().collect();
        for r in loaded {
            self.compute_surface_floors(r);
        }
    }

    /// Biome of tile `t`.
    #[inline]
    pub fn biome(&self, t: u32) -> Biome {
        Biome(self.region(Grid::region_of(t)).map_or(biomes::MEADOW.0, |r| r.biomes[slot(t)]))
    }

    /// Chunks stacked in one column of tiles.
    pub fn chunks_y(&self) -> usize {
        (self.spec().layers / crate::mesh::CL) as usize
    }

    pub fn surface_height(&self, t: u32) -> i32 {
        for k in (0..self.spec().layers).rev() {
            let b = self.get(t, k);
            if b != AIR && !b.is_plant() {
                return k;
            }
        }
        0
    }
}
