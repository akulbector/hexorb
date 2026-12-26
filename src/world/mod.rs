//! Block storage, terrain generation, fluid flow and saving.

use crate::planet::{self, Grid, PlanetSpec};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

pub mod caves;
pub mod climate;
pub mod flora;
pub mod farm;
mod fluids;
mod ticks;
pub mod ores;
mod save;
mod vitals;
pub use vitals::Vitals;
mod save_legacy;
pub mod terrain;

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
/// Two bytes per cell keep the whole planet (32.7 million cells) at 65 MB
/// and let meshing, collision and fluid flow read a cell with one load and
/// a mask, without looking anything up.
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


pub struct World {
    ticks: ticks::Queue,
    pub grid: Grid,
    /// every cell of the planet, by `cell_index`
    pub cells: Vec<Voxel>,
    /// every cell changed since generation, with what it holds now
    pub edits: HashMap<u32, Voxel>,
    pub seed: u64,
    /// generated surface layer per tile
    pub heights: Vec<u8>,
    /// biome id per tile
    pub biomes: Vec<u8>,
    /// lowest surface (or edited air/fluid) layer among tile and its neighbours
    pub min_nbr_height: Vec<u8>,
    /// lowest min_nbr_height across all tiles in each group
    pub group_min_surface: Vec<u8>,
    /// whether any block in or adjacent to each group has been edited
    pub group_edited: Vec<bool>,
    /// cells whose look changed and need remeshing
    pub changed: Vec<(u32, i32)>,
    water_active: HashSet<u32>,
    lava_active: HashSet<u32>,
    water_timer: f32,
    lava_timer: f32,
    pub fluid_updates_last: usize,
    /// number of lava cells that touched water and became stone
    pub stone_made: usize,
    /// save file sections this version does not read, written back on save
    pub kept_sections: Vec<(String, Vec<u8>)>,
    /// When set (on a LAN host), every cell index whose block changed is
    /// pushed here so it can be sent to the guests.
    pub net_dirty: Option<Vec<u32>>,
}

pub const WATER_TICK: f32 = 0.25;
pub const LAVA_TICK: f32 = 1.25;
pub const MAX_FLUID_UPDATES: usize = 2000;

impl World {
    /// Empty world with the given grid (all air). Used by tests.
    pub fn empty(grid: Grid, seed: u64) -> World {
        let gcount = grid.groups.len();
        let tiles = grid.spec.tile_count();
        let cells = grid.spec.cell_count();
        World {
            ticks: ticks::Queue::default(),
            grid,
            cells: vec![Voxel::from(AIR); cells],
            edits: HashMap::new(),
            seed,
            heights: vec![0; tiles],
            biomes: vec![biomes::MEADOW.0; tiles],
            min_nbr_height: vec![0; tiles],
            group_min_surface: vec![0; gcount],
            group_edited: vec![false; gcount],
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

    /// Flat stone world with its surface (top solid layer) at `top`.
    #[cfg(test)]
    pub fn flat(grid: Grid, top: i32) -> World {
        let mut w = World::empty(grid, 1);
        for t in 0..w.spec().tile_count() as u32 {
            for k in 0..=top {
                let i = w.cell_index(t, k);
                w.cells[i] = STONE.into();
            }
            w.heights[t as usize] = top as u8;
        }
        w
    }

    pub fn spec(&self) -> &PlanetSpec {
        &self.grid.spec
    }

    /// Index of cell (t, k) in `cells`.
    #[inline]
    pub fn cell_index(&self, t: u32, k: i32) -> usize {
        t as usize * self.grid.spec.layers as usize + k as usize
    }

    /// Tile and layer of a cell index.
    #[inline]
    pub fn cell_of(&self, i: u32) -> (u32, i32) {
        let lay = self.grid.spec.layers as u32;
        (i / lay, (i % lay) as i32)
    }

    pub fn compute_surface_floors(&mut self) {
        for t in 0..self.spec().tile_count() {
            let mut m = self.heights[t];
            let n = self.grid.sides[t] as usize;
            let nbrs = &self.grid.nbr[t][..n];
            for &nb in nbrs {
                m = m.min(self.heights[nb as usize]);
            }
            self.min_nbr_height[t] = m;
        }
        for (gi, tiles) in self.grid.groups.iter().enumerate() {
            let mut m = u8::MAX;
            for &t in tiles {
                m = m.min(self.min_nbr_height[t as usize]);
            }
            self.group_min_surface[gi] = if m == u8::MAX { 0 } else { m };
        }
    }

    fn note_edit_visibility(&mut self, t: u32, k: i32, b: Block) {
        let ku = k.clamp(0, self.spec().layers - 1) as u8;
        let g = self.grid.group_of[t as usize] as usize;
        self.group_edited[g] = true;
        if !b.is_opaque() {
            if ku < self.min_nbr_height[t as usize] {
                self.min_nbr_height[t as usize] = ku;
            }
            if ku < self.group_min_surface[g] {
                self.group_min_surface[g] = ku;
            }
            let n = self.grid.sides[t as usize] as usize;
            let nbrs = self.grid.nbr[t as usize];
            for &nb in &nbrs[..n] {
                if ku < self.min_nbr_height[nb as usize] {
                    self.min_nbr_height[nb as usize] = ku;
                }
                let ng = self.grid.group_of[nb as usize] as usize;
                self.group_edited[ng] = true;
                if ku < self.group_min_surface[ng] {
                    self.group_min_surface[ng] = ku;
                }
            }
        }
    }

    /// The block in cell (t, k): bedrock below the planet, air above it.
    #[inline]
    pub fn get(&self, t: u32, k: i32) -> Block {
        self.voxel(t, k).block()
    }

    /// The block and state in cell (t, k), like `get`.
    #[inline]
    pub fn voxel(&self, t: u32, k: i32) -> Voxel {
        if k < 0 {
            return BEDROCK.into();
        }
        if k >= self.spec().layers || t == planet::NONE {
            return AIR.into();
        }
        self.cells[self.cell_index(t, k)]
    }

    pub fn set_raw(&mut self, t: u32, k: i32, v: impl Into<Voxel>) -> bool {
        if !(0..self.spec().layers).contains(&k) || t == planet::NONE {
            return false;
        }
        let i = self.cell_index(t, k);
        self.cells[i] = v.into();
        true
    }

    /// Set a cell as a lasting change: recorded for saving, remeshed and
    /// fluids around it are woken up.
    pub fn set_edit(&mut self, t: u32, k: i32, v: impl Into<Voxel>) -> bool {
        let v = v.into();
        if !self.set_raw(t, k, v) {
            return false;
        }
        self.record_change(self.cell_index(t, k) as u32, v);
        self.wake(t, k);
        // Never leave a plant floating when its supporting block is removed.
        if v.block() == AIR && k + 1 < self.spec().layers && self.get(t, k + 1).is_plant() && self.set_raw(t, k + 1, AIR) {
            self.record_change(self.cell_index(t, k + 1) as u32, AIR.into());
        }
        true
    }

    /// Note a change already written to cell `i`: keep it for saving and
    /// for the LAN guests, and remesh around it.
    fn record_change(&mut self, i: u32, v: Voxel) {
        self.schedule(i, v);
        self.edits.insert(i, v);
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
    pub fn set_synced(&mut self, i: u32, v: Voxel) -> bool {
        if i as usize >= self.cells.len() || self.cells[i as usize] == v {
            return false;
        }
        let before=self.cells[i as usize];
        self.cells[i as usize] = v;
        if before.block()==v.block() && matches!(v.block().def().tick,Some((_,_,Tick::Moisture))) {
            self.edits.insert(i,v);
            return true;
        }
        let (t, k) = self.cell_of(i);
        self.edits.insert(i, v);
        self.note_edit_visibility(t, k, v.block());
        self.changed.push((t, k));
        true
    }

    /// Hash of the block array, the tile grid's shape and nothing else.
    pub fn grid_hash(&self) -> u64 {
        let mut h = crate::net::Hasher64::new();
        h.word(self.spec().tile_count() as u64);
        for (t, n) in self.grid.nbr.iter().enumerate() {
            let s = self.grid.sides[t] as u64;
            h.word(s | (self.grid.group_of[t] as u64) << 8);
            h.word(n[0] as u64 | (n[1] as u64) << 32);
            h.word(n[2] as u64 | (n[3] as u64) << 32);
            h.word(n[4] as u64 | (n[5] as u64) << 32);
        }
        h.finish()
    }

    /// Cell indices of one chunk (group `id / 8`, layers `(id % 8) * 16 ..`),
    /// in a fixed order: tile by tile, bottom to top.
    pub fn chunk_cells(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        let cl = crate::mesh::CL as usize;
        let key = crate::mesh::ChunkKey::from_id(id);
        let (g, cy) = (key.group as usize, key.cy as usize);
        let lay = self.spec().layers as usize;
        let tiles: &[u32] = if cy < self.chunks_y() { &self.grid.groups[g] } else { &[] };
        tiles.iter().flat_map(move |&t| {
            let base = t as usize * lay + cy * cl;
            base..base + cl
        })
    }

    pub fn chunk_hash(&self, id: usize) -> u64 {
        let cl = crate::mesh::CL as usize;
        let key = crate::mesh::ChunkKey::from_id(id);
        let (g, cy) = (key.group as usize, key.cy as usize);
        let lay = self.spec().layers as usize;
        let mut h = crate::net::Hasher64::new();
        let tiles: &[u32] = if cy < self.chunks_y() { &self.grid.groups[g] } else { &[] };
        for &t in tiles {
            let base = t as usize * lay + cy * cl;
            h.voxels(&self.cells[base..base + cl]);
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

    /// Biome of tile `t`.
    #[inline]
    pub fn biome(&self, t: u32) -> Biome {
        Biome(self.biomes.get(t as usize).copied().unwrap_or(biomes::MEADOW.0))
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
