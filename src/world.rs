//! Block storage, terrain generation, fluid flow and saving.

use crate::noise::{hash01, Perlin};
use crate::planet::{self, Grid, LAYERS, SEA_LEVEL, TILE_COUNT};
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};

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

pub fn is_water(b: Block) -> bool {
    b == WATER || (WATER_FLOW_MIN..=WATER_FLOW_MAX).contains(&b)
}
pub fn is_lava(b: Block) -> bool {
    b == LAVA || (LAVA_FLOW_MIN..=LAVA_FLOW_MAX).contains(&b)
}
pub fn is_fluid(b: Block) -> bool {
    is_water(b) || is_lava(b)
}
pub fn is_source(b: Block) -> bool {
    b == WATER || b == LAVA
}
pub fn fluid_level(b: Block) -> u8 {
    match b {
        WATER => WATER_SOURCE_LEVEL,
        LAVA => LAVA_SOURCE_LEVEL,
        WATER_FLOW_MIN..=WATER_FLOW_MAX => b - 15,
        LAVA_FLOW_MIN..=LAVA_FLOW_MAX => b - 23,
        _ => 0,
    }
}
pub fn water_flow(level: u8) -> Block {
    15 + level.clamp(1, 7)
}
pub fn lava_flow(level: u8) -> Block {
    23 + level.clamp(1, 3)
}
/// Height of a fluid surface within its cell, 0..1: 1 when the same fluid
/// is above, 0.88 for a source, otherwise in proportion to the flow level.
/// The water and lava meshes are drawn at this height.
pub fn fluid_surface(world: &World, t: u32, k: i32, b: Block) -> f32 {
    let above = world.get(t, k + 1);
    if (is_water(b) && is_water(above)) || (is_lava(b) && is_lava(above)) {
        return 1.0;
    }
    if is_source(b) {
        return 0.88;
    }
    let max = if is_water(b) { 8.0 } else { 4.0 };
    (fluid_level(b) as f32 / max * 0.88).max(0.12)
}

/// Fluid at layer coordinate `y` in column `t`, if `y` is below that
/// fluid's drawn surface: (is lava, layer coordinate of the surface).
pub fn fluid_at(world: &World, t: u32, y: f32) -> Option<(bool, f32)> {
    let k = y.floor() as i32;
    let b = world.get(t, k);
    if !is_fluid(b) {
        return None;
    }
    let lava = is_lava(b);
    let same = |b: Block| if lava { is_lava(b) } else { is_water(b) };
    // walk up to the top of this body of fluid
    let mut top = k;
    while top < k + 8 && same(world.get(t, top + 1)) {
        top += 1;
    }
    let surface = top as f32 + fluid_surface(world, t, top, world.get(t, top));
    if y < surface { Some((lava, surface)) } else { None }
}

/// The fluid the camera is in, if the eye at layer coordinate `eye` is below
/// its surface: Some(false) for water, Some(true) for lava. `was` is the
/// previous answer; the eye must cross the surface by a small margin to
/// change it, so a camera resting right at the surface does not flicker.
pub fn eye_fluid(world: &World, t: u32, eye: f32, was: Option<bool>) -> Option<bool> {
    const MARGIN: f32 = 0.02;
    let probe = if was.is_some() { eye - MARGIN } else { eye + MARGIN };
    fluid_at(world, t, probe).map(|(lava, _)| lava)
}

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

pub struct Terrain {
    pn: Perlin,
    pm: Perlin,
    pc1: Perlin,
    pc2: Perlin,
}

impl Terrain {
    pub fn new(seed: u64) -> Self {
        Terrain {
            pn: Perlin::new(seed),
            pm: Perlin::new(seed.wrapping_add(1)),
            pc1: Perlin::new(seed.wrapping_add(2)),
            pc2: Perlin::new(seed.wrapping_add(3)),
        }
    }

    /// Surface layer for a column direction.
    pub fn height(&self, d: Vec3) -> i32 {
        let p = d * planet::R_SEA;
        let cont = self.pn.fbm(p.x / 95.0, p.y / 95.0, p.z / 95.0, 4);
        let detail = self.pn.fbm(p.x / 23.0 + 50.0, p.y / 23.0, p.z / 23.0, 3);
        let ridge = 1.0 - self.pm.fbm(p.x / 40.0, p.y / 40.0, p.z / 40.0, 3).abs();
        let land = (cont + 0.1).max(0.0);
        let h = SEA_LEVEL as f32 + (cont + 0.08) * 16.0 + detail * 3.5 + ridge.powi(3) * 30.0 * land.min(0.6);
        (h.round() as i32).clamp(SEA_LEVEL - 28, LAYERS - 12)
    }

    #[inline(always)]
    fn cave_scaled(&self, p: Vec3) -> bool {
        let a = self.pc1.noise(p.x, p.y, p.z);
        if a.abs() > 0.075 {
            return false;
        }
        let b = self.pc2.noise(p.x, p.y, p.z);
        b.abs() < 0.075
    }

    fn fill_column(&self, t: u32, d: Vec3, col: &mut [Block], seed: u64, cave_radii: &[f32; LAYERS as usize]) -> u8 {
        let h = self.height(d);
        let fill_top = h.max(SEA_LEVEL);
        let h_sub3 = h - 3;
        let h_sub6 = h - 6;
        let beach = h <= SEA_LEVEL + 1;
        let sub_top = if beach { SAND } else { DIRT };
        let surf_block = if beach {
            SAND
        } else if h >= SEA_LEVEL + 22 {
            SNOW
        } else if h >= SEA_LEVEL + 17 {
            STONE
        } else {
            GRASS
        };
        for k in 0..=fill_top {
            let b = if k <= 1 {
                BEDROCK
            } else if k < h_sub3 {
                if k < h_sub6 && hash01(t as i64, k as i64, 7, seed) < 0.015 {
                    ORE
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
            col[k as usize] = b;
        }
        // caves, kept away from the sea floor so they do not flood;
        // the deepest cave cells hold still lava pools
        let top = if h > SEA_LEVEL + 1 { h - 1 } else { (h - 8).min(SEA_LEVEL - 30) };
        let k_end = top.max(4) as usize;
        let mut k = 4usize;
        let dx = glam::Vec4::splat(d.x);
        let dy = glam::Vec4::splat(d.y);
        let dz = glam::Vec4::splat(d.z);
        while k + 4 <= k_end {
            let r = glam::Vec4::new(cave_radii[k], cave_radii[k + 1], cave_radii[k + 2], cave_radii[k + 3]);
            let px = dx * r;
            let py = dy * r;
            let pz = dz * r;
            let a = self.pc1.noise4(px, py, pz).to_array();
            for j in 0..4 {
                if a[j].abs() <= 0.075 {
                    let kj = k + j;
                    let p = d * cave_radii[kj];
                    if self.pc2.noise(p.x, p.y, p.z).abs() < 0.075 {
                        col[kj] = if kj <= 22 { LAVA } else { AIR };
                    }
                }
            }
            k += 4;
        }
        while k < k_end {
            let p = d * cave_radii[k];
            if self.cave_scaled(p) {
                col[k] = if k <= 22 { LAVA } else { AIR };
            }
            k += 1;
        }
        h as u8
    }
}

/// What a save file holds besides the world edits.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveState {
    pub player: [f32; 8], // position xyz, heading xyz, time, health
    pub inventory: Vec<(u8, u32)>,
    pub hotbar: [u8; 9],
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

/// A save file: the world edits, the local player, and (from version 2 on)
/// every LAN guest by name.
pub struct SaveFile {
    pub seed: u64,
    pub state: SaveState,
    pub edits: Vec<(u32, Block)>,
    pub players: Vec<(String, SaveState)>,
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

    pub fn generate(grid: Grid, seed: u64, threads: usize) -> World {
        let mut w = World::empty(grid, seed);
        let terrain = Terrain::new(seed);
        let mut cave_radii = [0.0f32; LAYERS as usize];
        let half = &*planet::LAYER_RADII_HALF;
        for k in 0..LAYERS as usize {
            cave_radii[k] = half[k] * (1.0 / 18.0);
        }
        let per = TILE_COUNT.div_ceil(threads.max(1));
        let lay = LAYERS as usize;
        let mut iter = w.blocks.chunks_mut(per * lay).zip(w.heights.chunks_mut(per)).enumerate();
        let first = iter.next();
        let grid = &w.grid;
        let terrain_ref = &terrain;
        let cave_ref = &cave_radii;
        std::thread::scope(|s| {
            for (ti, (bchunk, hchunk)) in iter {
                s.spawn(move || {
                    for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                        let t = (ti * per + i) as u32;
                        hchunk[i] = terrain_ref.fill_column(t, grid.centers[t as usize], col, seed, cave_ref);
                    }
                });
            }
            if let Some((ti, (bchunk, hchunk))) = first {
                for (i, col) in bchunk.chunks_mut(lay).enumerate() {
                    let t = (ti * per + i) as u32;
                    hchunk[i] = terrain_ref.fill_column(t, grid.centers[t as usize], col, seed, cave_ref);
                }
            }
        });
        w.plant_trees();
        w.compute_surface_floors();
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

    fn plant_trees(&mut self) {
        for t in 0..TILE_COUNT as u32 {
            let h = self.heights[t as usize] as i32;
            if self.get(t, h) != GRASS || hash01(t as i64, 3, 5, self.seed ^ 77) > 0.012 {
                continue;
            }
            let tall = 4 + (hash01(t as i64, 9, 1, self.seed ^ 99) * 3.0) as i32;
            let r2 = self.grid.ring(t, 2);
            let r1 = self.grid.ring(t, 1);
            for dy in -2..=1i32 {
                let k = h + tall + dy;
                let tiles = if dy <= -1 { &r2 } else { &r1 };
                for &n in tiles {
                    if self.get(n, k) == AIR {
                        self.set_raw(n, k, LEAVES);
                    }
                }
            }
            if self.get(t, h + tall + 2) == AIR {
                self.set_raw(t, h + tall + 2, LEAVES);
            }
            for d in 1..=tall {
                self.set_raw(t, h + d, LOG);
            }
            self.set_raw(t, h, DIRT);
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

    /// Wake fluid around a cell so it can start flowing.
    pub fn wake(&mut self, t: u32, k: i32) {
        let mut cells = [(0u32, 0i32); 9];
        cells[0] = (t, k);
        cells[1] = (t, k + 1);
        cells[2] = (t, k - 1);
        let mut len = 3usize;
        for &n in self.grid.neighbors(t) {
            cells[len] = (n, k);
            len += 1;
        }
        for &(c, kk) in &cells[..len] {
            if (0..LAYERS).contains(&kk) {
                let i = cell_index(c, kk) as u32;
                self.water_active.insert(i);
                self.lava_active.insert(i);
            }
        }
    }

    pub fn active_fluid_cells(&self) -> usize {
        self.water_active.len() + self.lava_active.len()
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

    // ---------------------------------------------------------- fluids

    /// Advance fluid flow by dt seconds.
    pub fn tick_fluids(&mut self, dt: f32) {
        self.fluid_updates_last = 0;
        self.water_timer += dt;
        self.lava_timer += dt;
        if self.water_timer >= WATER_TICK {
            self.water_timer = 0.0;
            self.fluid_step(false);
        }
        if self.lava_timer >= LAVA_TICK {
            self.lava_timer = 0.0;
            self.fluid_step(true);
        }
    }

    /// One flow step for water (lava = false) or lava.
    pub fn fluid_step(&mut self, lava: bool) {
        let set = if lava { &mut self.lava_active } else { &mut self.water_active };
        let mut cells: Vec<u32> = Vec::with_capacity(set.len().min(MAX_FLUID_UPDATES));
        for &c in set.iter() {
            if cells.len() >= MAX_FLUID_UPDATES {
                break;
            }
            cells.push(c);
        }
        for c in &cells {
            set.remove(c);
        }
        self.fluid_updates_last += cells.len();
        // compute all new states first so the update order does not matter
        let mut writes: Vec<(u32, i32, Block)> = Vec::new();
        for &c in &cells {
            let t = c / LAYERS as u32;
            let k = (c % LAYERS as u32) as i32;
            let cur = self.get(t, k);
            let new = self.fluid_target(t, k, cur, lava);
            if new != cur {
                writes.push((t, k, new));
            }
        }
        for (t, k, b) in writes {
            let old = self.get(t, k);
            if b == STONE && is_lava(old) {
                self.stone_made += 1;
            }
            self.set_raw(t, k, b);
            let ci = cell_index(t, k) as u32;
            self.edits.insert(ci, b);
            if let Some(d) = &mut self.net_dirty {
                d.push(ci);
            }
            self.note_edit_visibility(t, k, b);
            self.changed.push((t, k));
            let mut around = [(0u32, 0i32); 9];
            around[0] = (t, k);
            around[1] = (t, k + 1);
            around[2] = (t, k - 1);
            let mut alen = 3usize;
            for &n in self.grid.neighbors(t) {
                around[alen] = (n, k);
                alen += 1;
            }
            for &(c, kk) in &around[..alen] {
                if !(0..LAYERS).contains(&kk) {
                    continue;
                }
                let i = cell_index(c, kk) as u32;
                let nb = self.blocks[i as usize];
                if is_water(b) || is_water(old) || is_water(nb) {
                    self.water_active.insert(i);
                }
                if is_lava(b) || is_lava(old) || is_lava(nb) {
                    self.lava_active.insert(i);
                }
            }
        }
    }

    fn touches_water(&self, t: u32, k: i32) -> bool {
        if is_water(self.get(t, k + 1)) || is_water(self.get(t, k - 1)) {
            return true;
        }
        self.grid.neighbors(t).iter().any(|&n| is_water(self.get(n, k)))
    }

    /// The block a cell should hold after one flow step.
    fn fluid_target(&self, t: u32, k: i32, cur: Block, lava: bool) -> Block {
        if lava {
            if is_lava(cur) && self.touches_water(t, k) {
                return STONE;
            }
            if cur == LAVA || !(cur == AIR || is_lava(cur) || is_water(cur)) {
                return cur;
            }
            let level = self.inflow(t, k, true);
            if level == 0 {
                return if is_lava(cur) { AIR } else { cur };
            }
            if is_water(cur) || self.touches_water(t, k) {
                return STONE;
            }
            lava_flow(level)
        } else {
            if is_lava(cur) {
                return if self.touches_water(t, k) { STONE } else { cur };
            }
            if cur == WATER || !(cur == AIR || is_water(cur)) {
                return cur;
            }
            let level = self.inflow(t, k, false);
            if level == 0 { AIR } else { water_flow(level) }
        }
    }

    /// Level that flows into a non-source cell from its neighbours.
    fn inflow(&self, t: u32, k: i32, lava: bool) -> u8 {
        let same = |b: Block| if lava { is_lava(b) } else { is_water(b) };
        let max_flow = if lava { 3 } else { 7 };
        if same(self.get(t, k + 1)) {
            return max_flow;
        }
        let mut best = 0u8;
        for &n in self.grid.neighbors(t) {
            let b = self.get(n, k);
            if !same(b) {
                continue;
            }
            // a fluid cell spreads sideways only when something holds it up
            let below = self.get(n, k - 1);
            if below == AIR || (same(below) && !is_source(below) && !is_source(b)) {
                continue;
            }
            let l = fluid_level(b);
            if l >= 2 {
                best = best.max(l - 1);
            }
        }
        best.min(max_flow)
    }

    // ---------------------------------------------------------- saving

    /// Write the save file (format 2: format 1 plus a list of LAN players).
    pub fn save(&self, path: &str, state: &SaveState, players: &[(String, SaveState)]) -> std::io::Result<()> {
        let mut out = Vec::with_capacity(128 + self.edits.len() * 5);
        out.extend_from_slice(b"HEXW0002");
        out.extend_from_slice(&self.seed.to_le_bytes());
        let mut w = crate::net::W(out);
        crate::net::put_save(&mut w, state);
        let mut out = w.0;
        out.extend_from_slice(&(self.edits.len() as u32).to_le_bytes());
        // sorted so the file does not depend on hash map order
        let mut edits: Vec<(u32, Block)> = self.edits.iter().map(|(&i, &b)| (i, b)).collect();
        edits.sort_unstable_by_key(|e| e.0);
        for (i, b) in edits {
            out.extend_from_slice(&i.to_le_bytes());
            out.push(b);
        }
        let mut w = crate::net::W(out);
        w.u32(players.len() as u32);
        for (name, st) in players {
            w.str(name);
            crate::net::put_save(&mut w, st);
        }
        let tmp = format!("{path}.tmp");
        std::fs::File::create(&tmp)?.write_all(&w.0)?;
        std::fs::rename(tmp, path)
    }

    /// Load a save file of format 1 (single player) or 2 (with LAN players).
    pub fn read_save(path: &str) -> Option<SaveFile> {
        let mut data = Vec::new();
        std::fs::File::open(path).ok()?.read_to_end(&mut data).ok()?;
        Self::parse_save(&data)
    }

    pub fn parse_save(data: &[u8]) -> Option<SaveFile> {
        if data.len() < 16 {
            return None;
        }
        let version = match &data[..8] {
            b"HEXW0001" => 1,
            b"HEXW0002" => 2,
            _ => return None,
        };
        let seed = u64::from_le_bytes(data[8..16].try_into().ok()?);
        let mut r = crate::net::R::new(&data[16..]);
        // format 1 wrote the same fields in the same order as put_save
        let state = crate::net::get_save(&mut r).ok()?;
        let ne = r.u32().ok()? as usize;
        let mut edits = Vec::with_capacity(ne.min(1 << 24));
        for _ in 0..ne {
            let i = r.u32().ok()?;
            let b = r.u8().ok()?;
            edits.push((i, b));
        }
        let mut players = Vec::new();
        if version >= 2 {
            let n = r.u32().ok()? as usize;
            for _ in 0..n.min(10_000) {
                let name = r.str().ok()?;
                let st = crate::net::get_save(&mut r).ok()?;
                players.push((name, st));
            }
        }
        Some(SaveFile { seed, state, edits, players })
    }

    pub fn apply_edits(&mut self, edits: &[(u32, Block)]) {
        for &(i, b) in edits {
            if (i as usize) < self.blocks.len() {
                self.blocks[i as usize] = b;
                self.edits.insert(i, b);
                if let Some(d) = &mut self.net_dirty {
                    d.push(i);
                }
                let t = i / LAYERS as u32;
                let k = (i % LAYERS as u32) as i32;
                self.note_edit_visibility(t, k, b);
                if is_fluid(b) && !is_source(b) {
                    self.wake(t, k);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut World, steps: usize, lava: bool) {
        for _ in 0..steps {
            w.fluid_step(lava);
        }
    }

    #[test]
    fn water_flows_sideways_and_down() {
        let mut w = World::flat(Grid::new(), 50);
        let t = w.grid.locate(Vec3::Z);
        // a source on the flat floor spreads sideways
        w.set_edit(t, 51, WATER);
        run(&mut w, 12, false);
        let ring1 = w.grid.neighbors(t).to_vec();
        for &n in &ring1 {
            assert_eq!(fluid_level(w.get(n, 51)), 7, "first ring level");
            assert!(is_water(w.get(n, 51)));
        }
        let far = w.grid.ring(t, 7);
        let wet = far.iter().filter(|&&n| is_water(w.get(n, 51))).count();
        assert!(wet > 60, "water spread to {wet} tiles");
        assert!(!is_water(w.get(t, 52)), "water must not climb");
        // dig a hole next to the pool: water falls into it
        let n = ring1[0];
        let hole: Vec<u32> = w.grid.neighbors(n).to_vec();
        let side = *hole.iter().find(|&&x| x != t && !ring1.contains(&x)).unwrap();
        w.set_edit(side, 50, AIR);
        w.set_edit(side, 49, AIR);
        run(&mut w, 6, false);
        assert!(is_water(w.get(side, 49)), "water flowed down into the hole");
        // remove the source: flowing water drains away
        w.set_edit(t, 51, STONE);
        run(&mut w, 40, false);
        let left = far.iter().filter(|&&x| is_water(w.get(x, 51))).count();
        assert_eq!(left, 0, "water drained after source removed");
    }

    #[test]
    fn lava_flows_slower_and_meets_water_as_stone() {
        let mut w = World::flat(Grid::new(), 50);
        let t = w.grid.locate(Vec3::X);
        w.set_edit(t, 51, LAVA);
        run(&mut w, 10, true);
        // lava reaches only 3 rings
        let r4: Vec<u32> = w.grid.ring(t, 4).into_iter().filter(|x| !w.grid.ring(t, 3).contains(x)).collect();
        assert!(r4.iter().all(|&x| !is_lava(w.get(x, 51))));
        assert!(w.grid.neighbors(t).iter().all(|&x| is_lava(w.get(x, 51))));
        // pour water next to the lava front
        let ring3: Vec<u32> = w.grid.ring(t, 3).into_iter().filter(|x| !w.grid.ring(t, 2).contains(x)).collect();
        let front = ring3[0];
        assert!(is_lava(w.get(front, 51)));
        let outside = *w.grid.neighbors(front).iter().find(|x| r4.contains(x)).unwrap();
        w.set_edit(outside, 51, WATER);
        run(&mut w, 3, false);
        run(&mut w, 3, true);
        assert_eq!(w.get(front, 51), STONE, "lava touching water turned to stone");
        // the lava source touching water also becomes stone
        w.set_edit(t, 52, WATER);
        run(&mut w, 2, true);
        assert_eq!(w.get(t, 51), STONE);
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut w = World::flat(Grid::new(), 40);
        w.set_edit(5, 41, BRICK);
        w.set_edit(77, 40, AIR);
        w.set_edit(1000, 45, LAMP);
        let state = SaveState {
            player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0],
            inventory: vec![(PLANKS, 12), (101, 1)],
            hotbar: [10, 101, 0, 0, 0, 0, 0, 0, 3],
        };
        let path = std::env::temp_dir().join("hexorb_save_test.bin");
        let path = path.to_str().unwrap();
        let others = vec![("Guest".to_string(), SaveState { player: [9.0; 8], inventory: vec![(3, 2)], hotbar: [3, 0, 0, 0, 0, 0, 0, 0, 0] })];
        w.save(path, &state, &others).unwrap();
        let f = World::read_save(path).unwrap();
        let _ = std::fs::remove_file(path);
        let (seed, st, edits) = (f.seed, f.state, f.edits);
        assert_eq!(seed, w.seed);
        assert_eq!(st, state);
        assert_eq!(f.players, others);
        let mut w2 = World::flat(Grid::new(), 40);
        w2.apply_edits(&edits);
        assert_eq!(w2.get(5, 41), BRICK);
        assert_eq!(w2.get(77, 40), AIR);
        assert_eq!(w2.get(1000, 45), LAMP);
        assert_eq!(w2.blocks, w.blocks);
    }

    /// A file written by the single-player game before LAN play existed.
    #[test]
    fn reads_format_1_save_files() {
        let mut data = b"HEXW0001".to_vec();
        data.extend_from_slice(&77u64.to_le_bytes());
        for v in [1.0f32, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend_from_slice(&[10, 101, 0, 0, 0, 0, 0, 0, 3]);
        data.extend_from_slice(&1u32.to_le_bytes());
        data.push(10);
        data.extend_from_slice(&12u32.to_le_bytes());
        data.extend_from_slice(&2u32.to_le_bytes());
        for (i, b) in [(5u32, BRICK), (900u32, AIR)] {
            data.extend_from_slice(&i.to_le_bytes());
            data.push(b);
        }
        let f = World::parse_save(&data).unwrap();
        assert_eq!(f.seed, 77);
        assert_eq!(f.state.player[6], 55.0);
        assert_eq!(f.state.inventory, vec![(10, 12)]);
        assert_eq!(f.state.hotbar[1], 101);
        assert_eq!(f.edits, vec![(5, BRICK), (900, AIR)]);
        assert!(f.players.is_empty());
        assert!(World::parse_save(&data[..data.len() - 1]).is_none());
    }
}
