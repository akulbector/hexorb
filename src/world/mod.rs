//! Block storage, terrain generation, fluid flow and saving.

use crate::planet::{self, Grid, PlanetSpec, GROUPS_PER_REGION};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap, HashSet};

pub mod caves;
pub mod caverns;
pub mod core;
pub mod climate;
pub mod flora;
mod signs;
pub use signs::valid_sign;
mod fixture;
pub mod light;
pub mod maps;
pub mod farm;
mod fluids;
mod ticks;
pub(crate) use ticks::is_flammable;
pub mod ores;
mod save;
mod folder;
pub use folder::*;
mod vitals;
pub use vitals::Vitals;
mod save_legacy;
pub mod terrain;
mod cell_store;
pub use cell_store::CellStore;
mod region;
pub use region::Region;
pub mod regiongen;
pub mod structures;
pub mod heart;
pub mod hollow;
mod residency;
pub mod stream;
pub mod weather;
pub mod rail;
mod rig;
mod canvas;
use region::slot;

pub use fixture::{candle_added, candle_lit_by};
pub use fluids::*;
pub use save::*;
pub use save_legacy::*;

pub use crate::defs::biomes::{self, Biome};
pub use crate::defs::realms::RealmId;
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
        if crate::defs::creatures::HIVES.contains(&self.block()) && self.state() > crate::defs::creatures::HONEY_FULL {return None;}
        if let Some(f) = d.fixture
            && self.state() > if self.block() == SIGN { 12 } else { 6 }
            && !(f.hangs && self.state() == HANG)
        {
            return None;
        }
        match d.decor {
            Some(Decor::Candle) if self.state() >= MAX_CANDLES => return None,
            Some(Decor::Rug | Decor::Chain) if self.state() != 0 => return None,
            _ => {}
        }
        if d.display.is_some_and(|d| !d.accepts(self.state())) {return None;}
        match d.climb {
            Some(Climb::Wall) if self.state() == 0 || self.state() > 6 => return None,
            Some(Climb::Hang) if self.state() > 6 => return None,
            Some(Climb::Pole) if self.state() != 0 => return None,
            _ => {}
        }
        if d.walkway && !(1..=WALK_REACH).contains(&self.state()) {
            return None;
        }
        if d.canvas > 0 && !canvas_accepts(d.canvas, self.state()) {
            return None;
        }
        match d.shape {
            Shape::Half if self.state() > 2 => return None,
            Shape::Step | Shape::Pane if self.state() >= 6 => return None,
            _ => {}
        }
        if d.marker && self.state() >= MARKER_COLORS.len() as u8 {
            return None;
        }
        if d.signal == Some(crate::defs::blocks::Signal::Wire) && self.state() > crate::defs::blocks::SIGNAL_RANGE {
            return None;
        }
        if matches!(d.signal, Some(crate::defs::blocks::Signal::Rail(_)))
            && !rail::valid_state(self.block(), self.state())
        {
            return None;
        }
        if d.signal == Some(crate::defs::blocks::Signal::MusicBox)
            && ((self.state() & 7) >= crate::sound::music::BOX_PIECE_COUNT || self.state() > 15)
        {
            return None;
        }
        if d.signal == Some(crate::defs::blocks::Signal::ReelBox)
            && self.state() as usize > crate::sound::music::PIECE_COUNT
        {
            return None;
        }
        if let Some(sig) = d.signal
            && !crate::defs::blocks::valid_pipe_state(sig, self.state())
        {
            return None;
        }
        match d.tick {
            Some((_,_,Tick::Grow{..})) if self.state()>3 => None,
            Some((_,_,Tick::Moisture)) if self.state()>20 => None,
            Some((_,_,Tick::Tree(_))) if self.state()!=0 => None,
            Some((_,_,Tick::Compost)) if self.state()>crate::defs::blocks::BIN_READY => None,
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
    /// bumped whenever `edits` changes so coarse terrain can refresh edited patches
    pub edit_rev: u64,
    /// light changes still to spread, see `light`
    pub(crate) light: light::Queue,
    /// what unloaded regions were doing
    parked: HashMap<usize, residency::Parked>,
    /// region file groups with edits not yet saved
    pub(super) dirty_groups: std::collections::BTreeSet<usize>,
    pub seed: u64,
    /// terrain generator version used for this world (preserved when opening older saves)
    pub gen_version: u32,
    /// which realm of its world this is, which picks its generator
    pub realm: RealmId,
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
    /// Placed dyeable marker posts in this realm: `(tile, layer) -> dye colour 0..6`.
    pub signs: BTreeMap<Cell, String>,
    pub markers: HashMap<(u32, i32), u8>,
    /// playing Tune boxes in this world: `(tile, layer) -> voxel state` (bits 0..2 piece, bit 3 playing)
    pub music_boxes: HashMap<(u32, i32), u8>,
    /// bound regional charts saved with this world
    pub maps: maps::MapBook,
    /// latest weather snapshot written to save files
    pub saved_weather: Option<weather::Weather>,
    /// cells where a signal part or a gate came or went, for
    /// `game::signal` to look at around them; guests clear it unread
    pub signal_dirty: Vec<Cell>,
    /// placed pressure plates in this realm so signal ticks skip entity scans when none exist
    pub signal_plates: HashSet<Cell>,
    /// placed funnels, readers and watchers for fast event-driven signal waking
    pub signal_funnels: HashSet<Cell>,
    pub signal_readers: HashSet<Cell>,
    pub signal_watchers: HashSet<Cell>,
    /// creature nests placed via edits (generated nests live in each loaded Region::nests)
    pub extra_nests: HashSet<(u32, i32)>,
    /// flowers bees visited lately, which help crops near them grow; not saved
    blooms: farm::Blooms,
    /// blocks removed because their supporting cell vanished: `(tile, layer, old_voxel)`
    pub detached: Vec<(u32, i32, Voxel)>,
    /// lit firerings placed in this realm, for their smoke; some may be in
    /// regions that are not loaded
    pub firerings: HashSet<(u32, i32)>,
}

pub const WATER_TICK: f32 = 0.25;
pub const LAVA_TICK: f32 = 1.25;
pub const MAX_FLUID_UPDATES: usize = 2000;

impl World {
    /// Surface realm with no regions loaded.
    #[cfg(test)]
    pub fn unloaded(grid: Grid, seed: u64) -> World {
        World::unloaded_in_version(RealmId::SURFACE, grid, seed, GENERATOR_VERSION)
    }

    /// Surface realm with no regions loaded, using a specific generator version.
    pub fn unloaded_version(grid: Grid, seed: u64, gen_version: u32) -> World {
        World::unloaded_in_version(RealmId::SURFACE, grid, seed, gen_version)
    }

    /// Realm `realm` with no regions loaded, its terrain made from `seed`.
    pub fn unloaded_in_version(realm: RealmId, grid: Grid, seed: u64, gen_version: u32) -> World {
        let regions = (0..grid.region_count()).map(|_| None).collect();
        World {
            ticks: ticks::Queue::default(),
            grid,
            regions,
            edits: BTreeMap::new(),
            edit_rev: 0,
            light: light::Queue::default(),
            parked: HashMap::new(),
            dirty_groups: std::collections::BTreeSet::new(),
            seed,
            gen_version,
            realm,
            changed: Vec::new(),
            water_active: HashSet::new(),
            lava_active: HashSet::new(),
            water_timer: 0.0,
            lava_timer: 0.0,
            fluid_updates_last: 0,
            stone_made: 0,
            kept_sections: Vec::new(),
            net_dirty: None,
            signs: BTreeMap::new(),
            markers: HashMap::new(),
            music_boxes: HashMap::new(),
            maps: maps::MapBook::default(),
            saved_weather: None,
            signal_dirty: Vec::new(),
            signal_plates: HashSet::new(),
            signal_funnels: HashSet::new(),
            signal_readers: HashSet::new(),
            signal_watchers: HashSet::new(),
            extra_nests: HashSet::new(),
            blooms: farm::Blooms::default(),
            detached: Vec::new(),
            firerings: HashSet::new(),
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
    /// Take each loaded region's cells as it was generated, as tests that
    /// build worlds by hand need for LAN region checks.
    #[cfg(test)]
    pub fn rehash_regions(&mut self) {
        for r in self.regions.iter_mut().flatten() {
            r.gen_hash = r.cells.hash();
        }
    }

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

    /// Copy the cells of tile `t`, bottom to top, into a `Vec` if its region is loaded.
    pub fn column(&self, t: u32) -> Option<Vec<Voxel>> {
        let lay = self.spec().layers as usize;
        let r = self.region(Grid::region_of(t))?;
        let mut out = vec![Voxel::default(); lay];
        r.cells.copy_column(slot(t), &mut out);
        Some(out)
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
            Some(r) => r.cells.get(slot(t), k as usize),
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
        let v = v.into();
        let Some(r) = self.region_mut(Grid::region_of(t)) else {
            return false;
        };
        let old = r.cells.set(slot(t), k as usize, v);
        let wired = |b: Block| {
            b.def().signal.is_some()
                || b.def().gate
                || b == COMPOST_BIN
                || crate::defs::creatures::HIVES.contains(&b)
                || b.def().storage > 0
                || b == FURNACE
                || b == STEEPER
        };
        // a block over a wire decides whether the wire climbs past it
        let roof = old.block().is_solid() != v.block().is_solid() && self.get(t, k - 1).def().signal.is_some();
        if old != v {
            let i = self.cell_index(t, k);
            if wired(old.block()) || wired(v.block()) || roof {
                self.signal_dirty.push(i);
            }
            if !self.signal_watchers.is_empty() {
                let layers = self.spec().layers;
                let nb = self.grid.neighbors(t);
                for (u, j) in [(t, k - 1), (t, k + 1)].into_iter().chain(nb.iter().map(|&n| (n, k))) {
                    if (0..layers).contains(&j) {
                        let wc = self.cell_index(u, j);
                        if self.signal_watchers.contains(&wc) {
                            self.signal_dirty.push(wc);
                        }
                    }
                }
            }
        }
        let cell_i = self.cell_index(t, k);
        if v.block() == PLATE {
            self.signal_plates.insert(cell_i);
        } else if old.block() == PLATE {
            self.signal_plates.remove(&cell_i);
        }
        if v.block() == FUNNEL {
            self.signal_funnels.insert(cell_i);
        } else if old.block() == FUNNEL {
            self.signal_funnels.remove(&cell_i);
        }
        if matches!(v.block(), READER | READER_HIGH) {
            self.signal_readers.insert(cell_i);
        } else if matches!(old.block(), READER | READER_HIGH) {
            self.signal_readers.remove(&cell_i);
        }
        if matches!(v.block(), WATCHER | WATCHER_LIT) {
            self.signal_watchers.insert(cell_i);
        } else if matches!(old.block(), WATCHER | WATCHER_LIT) {
            self.signal_watchers.remove(&cell_i);
        }
        if v.block() == FIRERING {
            self.firerings.insert((t, k));
        } else if old.block() == FIRERING {
            self.firerings.remove(&(t, k));
        }
        if v.block() == NEST {
            self.extra_nests.insert((t, k));
        } else if old.block() == NEST {
            self.extra_nests.remove(&(t, k));
        }
        if old.block() == SIGN && v.block() != SIGN { self.signs.remove(&self.cell_index(t,k)); }
        if v.block().def().marker {
            self.markers.insert((t, k), v.state());
        } else if old.block().def().marker {
            self.markers.remove(&(t, k));
        }
        if v.block() == TUNE_BOX && v.state() & 8 != 0 {
            self.music_boxes.insert((t, k), v.state());
        } else if v.block() == REEL_BOX && v.state() > 0 {
            self.music_boxes.insert((t, k), ((v.state() - 1) & 7) | 16);
        } else if old.block() == TUNE_BOX || old.block() == REEL_BOX {
            self.music_boxes.remove(&(t, k));
        }
        self.light_edit(t, k, old, v);
        true
    }

    /// Set a cell as a lasting change: recorded for saving, remeshed and
    /// fluids around it are woken up.
    pub fn set_edit(&mut self, t: u32, k: i32, v: impl Into<Voxel>) -> bool {
        let v = v.into();
        let old = self.voxel(t, k);
        let prev = old.block();
        if !self.set_raw(t, k, v) {
            return false;
        }
        let next = v.block();
        let coarse_visible = |b: Block| b == AIR || b.is_solid() || is_fluid(b);
        let bumps_coarse = coarse_visible(prev) || coarse_visible(next);
        self.record_change_inner(self.cell_index(t, k), v, bumps_coarse);
        if prev.is_solid() != next.is_solid() || is_fluid(prev) || is_fluid(next) {
            self.wake(t, k);
        }
        if next == SEA_SPONGE {
            self.soak_sponge(t, k);
        }
        if is_water_like(prev) && !is_water_like(next) {
            self.wake_coral_around(t, k);
        }
        // Never leave a plant floating when its supporting block is removed.
        if (next == AIR || is_water(next)) && k + 1 < self.spec().layers {
            let mut y = k + 1;
            while y < self.spec().layers && self.get(t, y).is_plant() {
                let pb = self.get(t, y);
                let fill = if pb.def().submerged && self.touches_water(t, y) { WATER } else { AIR };
                if self.set_raw(t, y, fill) {
                    self.record_change(self.cell_index(t, y), fill.into());
                }
                if pb != KELP {
                    break;
                }
                y += 1;
            }
        }
        let held_chain = prev.def().decor == Some(Decor::Chain) && next != prev;
        if (prev.is_solid() && !next.is_solid()) || held_chain {
            self.drop_held_fixtures(t, k);
        }
        self.match_canvas_half(t, k, old, v);
        true
    }

    /// Note a change already written to cell `i`: keep it for saving and
    /// for the LAN guests, and remesh around it.
    fn record_change(&mut self, i: Cell, v: Voxel) {
        self.record_change_inner(i, v, true);
    }

    fn record_change_inner(&mut self, i: Cell, v: Voxel, bumps_coarse: bool) {
        self.schedule(i, v);
        self.edits.insert(i, v);
        if bumps_coarse {
            self.edit_rev = self.edit_rev.wrapping_add(1);
        }
        self.dirty_groups.insert(self.group_of_cell(i));
        if let Some(d) = &mut self.net_dirty {
            d.push(i);
        }
        let (t, k) = self.cell_of(i);
        self.note_edit_visibility(t, k, v.block());
        self.changed.push((t, k));
        self.wake_rig(t, k);
        if is_water_like(v.block()) || v.block().def().hardens.is_some() {
            self.set_siltmix_near(t, k);
        }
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
        self.edit_rev = self.edit_rev.wrapping_add(1);
        if before.block() == v.block() && matches!(v.block().def().tick, Some((_, _, Tick::Moisture))) {
            return true;
        }
        self.note_edit_visibility(t, k, v.block());
        self.changed.push((t, k));
        true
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
        self.regions.iter().flatten().flat_map(|r| r.cells.to_flat()).collect()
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
        match self.region(Grid::region_of(t)) {
            Some(r) => r.cells.surface_height(slot(t)),
            None => self.spec().layers - 1,
        }
    }

    /// Loot table of a generated structure crate at `(t, k)`, if the crate is still intact.
    pub fn loot_table_at(&self, t: u32, k: i32) -> Option<crate::defs::loot::LootTable> {
        let reg = self.region(Grid::region_of(t))?;
        if self.get(t, k).def().storage == 0 {
            return None;
        }
        reg.loot_crates.iter().find(|&&(ct, ck, _)| ct == t && ck == k).map(|&(_, _, table)| table)
    }

    /// Intact creature nests in currently loaded regions (both generated and placed).
    pub fn loaded_nests(&self) -> Vec<(u32, i32)> {
        let mut out = Vec::new();
        for r in self.loaded_regions() {
            if let Some(reg) = self.region(r) {
                for &(t, k) in &reg.nests {
                    if self.get(t, k) == NEST {
                        out.push((t, k));
                    }
                }
            }
        }
        for &(t, k) in &self.extra_nests {
            if self.is_loaded(t) && self.get(t, k) == NEST && !out.contains(&(t, k)) {
                out.push((t, k));
            }
        }
        out
    }

    /// Whether `(dir, y)` lies inside a loaded abandoned mine zone.
    pub fn in_mine(&self, dir: Vec3, y: f32) -> bool {
        let spec = self.spec();
        for r in self.loaded_regions() {
            let Some(reg) = self.region(r) else { continue };
            for &(t, floor, radius) in &reg.mine_zones {
                if (y - floor as f32).abs() <= 8.0 && spec.blocks_between(dir, self.grid.center(t)) <= radius as f32 {
                    return true;
                }
            }
        }
        false
    }
}
