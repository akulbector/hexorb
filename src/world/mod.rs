//! Block storage, terrain generation, fluid flow and saving.

use crate::noise::{hash01, Perlin};
use crate::planet::{self, Grid, LAYERS, SEA_LEVEL, TILE_COUNT};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

mod fluids;
mod save;
pub mod terrain;

pub use fluids::*;
pub use save::*;

pub type Block = u8;
pub const AIR: Block = 0;
pub const STONE: Block = 1;
pub const DIRT: Block = 2;
pub const GRASS: Block = 3;
pub const SAND: Block = 4;
pub const WATER: Block = 5;
pub const LOG: Block = 6;
pub const LEAVES: Block = 7;
pub const SNOW: Block = 8;
pub const BEDROCK: Block = 9;
pub const PLANKS: Block = 10;
pub const BRICK: Block = 11;
pub const ORE: Block = 12;
pub const LAMP: Block = 13;
pub const LAVA: Block = 14;
/// Flowing water with level 1..=7 is block 15 + level.
pub const WATER_FLOW_MIN: Block = 16;
pub const WATER_FLOW_MAX: Block = 22;
/// Flowing lava with level 1..=3 is block 23 + level.
pub const LAVA_FLOW_MIN: Block = 24;
pub const LAVA_FLOW_MAX: Block = 26;

pub const WATER_SOURCE_LEVEL: u8 = 8;
pub const LAVA_SOURCE_LEVEL: u8 = 4;

pub fn is_solid(b: Block) -> bool {
    b != AIR && !is_fluid(b)
}
/// Faces next to an opaque block are hidden.
pub fn is_opaque(b: Block) -> bool {
    is_solid(b)
}

pub fn block_name(b: Block) -> &'static str {
    match b {
        STONE => "Stone",
        DIRT => "Dirt",
        GRASS => "Grass",
        SAND => "Sand",
        WATER => "Water",
        LOG => "Log",
        LEAVES => "Leaves",
        SNOW => "Snow",
        BEDROCK => "Bedrock",
        PLANKS => "Planks",
        BRICK => "Brick",
        ORE => "Glimmer ore",
        LAMP => "Lamp",
        LAVA => "Lava",
        _ => "?",
    }
}

/// RGB colour for a block, used for HUD icons.
pub fn block_color(b: Block) -> [f32; 3] {
    match b {
        STONE => [0.50, 0.50, 0.52],
        DIRT => [0.47, 0.33, 0.22],
        GRASS => [0.33, 0.62, 0.25],
        SAND => [0.86, 0.80, 0.55],
        WATER => [0.20, 0.40, 0.80],
        LOG => [0.45, 0.32, 0.18],
        LEAVES => [0.20, 0.48, 0.18],
        SNOW => [0.95, 0.96, 0.98],
        BEDROCK => [0.15, 0.15, 0.16],
        PLANKS => [0.74, 0.58, 0.36],
        BRICK => [0.66, 0.28, 0.22],
        ORE => [0.40, 0.55, 0.60],
        LAMP => [1.00, 0.86, 0.45],
        LAVA => [1.00, 0.45, 0.10],
        _ => [1.0, 0.0, 1.0],
    }
}

#[inline]
pub fn cell_index(t: u32, k: i32) -> usize {
    t as usize * LAYERS as usize + k as usize
}

pub struct World {
    pub grid: Grid,
    pub blocks: Vec<Block>,
    pub edits: HashMap<u32, Block>,
    pub seed: u64,
    /// generated surface layer per tile
    pub heights: Vec<u8>,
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
        World {
            grid,
            blocks: vec![AIR; TILE_COUNT * LAYERS as usize],
            edits: HashMap::new(),
            seed,
            heights: vec![0; TILE_COUNT],
            min_nbr_height: vec![0; TILE_COUNT],
            group_min_surface: vec![0; gcount],
            group_edited: vec![false; gcount],
            changed: Vec::new(),
            water_active: HashSet::new(),
            lava_active: HashSet::new(),
            water_timer: 0.0,
            lava_timer: 0.0,
            fluid_updates_last: 0,
            stone_made: 0,
            net_dirty: None,
        }
    }

    /// Flat stone world with its surface (top solid layer) at `top`.
    #[cfg(test)]
    pub fn flat(grid: Grid, top: i32) -> World {
        let mut w = World::empty(grid, 1);
        for t in 0..TILE_COUNT as u32 {
            for k in 0..=top {
                w.blocks[cell_index(t, k)] = STONE;
            }
            w.heights[t as usize] = top as u8;
        }
        w
    }

    pub fn compute_surface_floors(&mut self) {
        for t in 0..TILE_COUNT {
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
        let ku = k.clamp(0, LAYERS - 1) as u8;
        let g = self.grid.group_of[t as usize] as usize;
        self.group_edited[g] = true;
        if !is_opaque(b) {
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

    #[inline]
    pub fn get(&self, t: u32, k: i32) -> Block {
        if k < 0 {
            return BEDROCK;
        }
        if k >= LAYERS || t == planet::NONE {
            return AIR;
        }
        self.blocks[cell_index(t, k)]
    }

    pub fn set_raw(&mut self, t: u32, k: i32, b: Block) -> bool {
        if !(0..LAYERS).contains(&k) || t == planet::NONE {
            return false;
        }
        self.blocks[cell_index(t, k)] = b;
        true
    }

    /// Set a block as a lasting change: recorded for saving, remeshed and
    /// fluids around it are woken up.
    pub fn set_edit(&mut self, t: u32, k: i32, b: Block) -> bool {
        if !self.set_raw(t, k, b) {
            return false;
        }
        let i = cell_index(t, k) as u32;
        self.edits.insert(i, b);
        if let Some(d) = &mut self.net_dirty {
            d.push(i);
        }
        self.note_edit_visibility(t, k, b);
        self.changed.push((t, k));
        self.wake(t, k);
        true
    }

    /// Set a block that the LAN host decided (or that this guest just
    /// changed and told the host about). Guests do not run fluid flow, so
    /// nothing is woken.
    pub fn set_synced(&mut self, i: u32, b: Block) -> bool {
        if i as usize >= self.blocks.len() {
            return false;
        }
        let t = i / LAYERS as u32;
        let k = (i % LAYERS as u32) as i32;
        if self.blocks[i as usize] == b {
            return false;
        }
        self.blocks[i as usize] = b;
        self.edits.insert(i, b);
        self.note_edit_visibility(t, k, b);
        self.changed.push((t, k));
        true
    }

    /// Hash of the block array, the tile grid's shape and nothing else.
    pub fn grid_hash(&self) -> u64 {
        let mut h = crate::net::Hasher64::new();
        h.word(TILE_COUNT as u64);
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
        let cy = id % crate::mesh::CHUNKS_Y as usize;
        let g = id / crate::mesh::CHUNKS_Y as usize;
        self.grid.groups[g].iter().flat_map(move |&t| {
            let base = t as usize * LAYERS as usize + cy * cl;
            base..base + cl
        })
    }

    pub fn chunk_hash(&self, id: usize) -> u64 {
        let cl = crate::mesh::CL as usize;
        let cy = id % crate::mesh::CHUNKS_Y as usize;
        let g = id / crate::mesh::CHUNKS_Y as usize;
        let mut h = crate::net::Hasher64::new();
        for &t in &self.grid.groups[g] {
            let base = t as usize * LAYERS as usize + cy * cl;
            h.bytes(&self.blocks[base..base + cl]);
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

    pub fn surface_height(&self, t: u32) -> i32 {
        for k in (0..LAYERS).rev() {
            let b = self.get(t, k);
            if b != AIR {
                return k;
            }
        }
        0
    }
}
