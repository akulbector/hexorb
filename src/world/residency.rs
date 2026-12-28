//! Loading and unloading regions while the game runs.
//!
//! Edits are kept for every region, loaded or not, and put back when a
//! region is generated again. Scheduled block ticks and moving fluid of a
//! region are set aside when it unloads and resume when it comes back.

use super::*;
use crate::planet::{RegionGeo, SLOTS};
use std::sync::Arc;

/// What a region that is not loaded was doing when it unloaded.
#[derive(Default)]
pub(super) struct Parked {
    ticks: Vec<(Cell, u64)>,
    water: Vec<Cell>,
    lava: Vec<Cell>,
}

impl World {
    /// Cell numbers of region `r`.
    fn region_cells(&self, r: usize) -> std::ops::Range<Cell> {
        let per = SLOTS as Cell * self.spec().layers as Cell;
        r as Cell * per..(r as Cell + 1) * per
    }

    /// Put a generated region in place with its edits, scheduled ticks and moving fluid.
    pub fn install_region(&mut self, r: usize, mut region: Region, geo: Arc<RegionGeo>) {
        if !region.lit {
            self.apply_region_edits(r, &mut region);
            light::light_region(&mut region, &geo, self.spec().layers as usize);
        }
        self.light.live = true;
        let tiles = geo.tiles.clone();
        self.grid.set_geometry(r, geo);
        self.regions[r] = Some(Box::new(region));
        if let Some(reg) = &self.regions[r] {
            let plates: Vec<(u32, i32)> = reg.plates.clone();
            for (pt, pk) in plates {
                let ci = self.cell_index(pt, pk);
                if self.get(pt, pk) == PLATE {
                    self.signal_plates.insert(ci);
                }
            }
        }
        let edits: Vec<(Cell, Voxel)> = self.edits.range(self.region_cells(r)).map(|(&i, &v)| (i, v)).collect();
        let parked = self.parked.remove(&r);
        for &(i, v) in &edits {
            let (t, k) = self.cell_of(i);
            self.set_raw(t, k, v);
            self.note_edit_visibility(t, k, v.block());
        }
        match parked {
            Some(p) => {
                self.ticks.restore(p.ticks);
                self.water_active.extend(p.water);
                self.lava_active.extend(p.lava);
            }
            // first load this session: edits read from disk start ticking
            None => {
                for (i, v) in edits {
                    self.schedule(i, v);
                    let (t, k) = self.cell_of(i);
                    if is_fluid(v.block()) && !is_source(v) {
                        self.wake(t, k);
                    }
                }
            }
        }
        self.join_borders(r, &tiles);
        self.light_join(r, &tiles);
    }

    /// The edits of region `r`, by cell, as they stand now.
    pub fn region_edits(&self, r: usize) -> Vec<(Cell, Voxel)> {
        self.edits.range(self.region_cells(r)).map(|(&i, &v)| (i, v)).collect()
    }

    /// Write the edits of region `r` straight into `region`'s cells.
    fn apply_region_edits(&self, r: usize, region: &mut Region) {
        for (&i, &v) in self.edits.range(self.region_cells(r)) {
            let (t, k) = self.cell_of(i);
            region.cells.set(slot(t), k as usize, v);
        }
    }

    /// Let edits and fluid in loaded regions next to region `r` see it, and
    /// let its fluid flow into them.
    fn join_borders(&mut self, r: usize, tiles: &[u32]) {
        if self.edits.is_empty() {
            return;
        }
        let lay = self.spec().layers;
        let mut border_edits: Vec<(u32, i32, Voxel)> = Vec::new();
        for &t in tiles {
            let mut has_loaded_nbr = false;
            for nb in self.grid.neighbors(t) {
                if Grid::region_of(nb) == r || !self.is_loaded(nb) {
                    continue;
                }
                has_loaded_nbr = true;
                let col = self.cell_index(nb, 0)..self.cell_index(nb, lay);
                border_edits.clear();
                for (&i, &v) in self.edits.range(col) {
                    let (et, ek) = self.cell_of(i);
                    border_edits.push((et, ek, v));
                }
                for &(et, ek, v) in &border_edits {
                    self.note_edit_visibility(et, ek, v.block());
                    if is_fluid(v.block()) && self.get(t, ek) == AIR {
                        self.wake(et, ek);
                    }
                }
            }
            if has_loaded_nbr {
                let col = self.cell_index(t, 0)..self.cell_index(t, lay);
                border_edits.clear();
                for (&i, &v) in self.edits.range(col) {
                    let (et, ek) = self.cell_of(i);
                    border_edits.push((et, ek, v));
                }
                for &(et, ek, v) in &border_edits {
                    if is_fluid(v.block()) && self.grid.neighbors(et).iter().any(|&nb| Grid::region_of(nb) != r && self.is_loaded(nb) && self.get(nb, ek) == AIR) {
                        self.wake(et, ek);
                    }
                }
            }
        }
    }

    /// Take region `r` out of memory. Its edits stay; its scheduled ticks
    /// and moving fluid wait until it is installed again.
    pub fn unload_region(&mut self, r: usize) {
        let cells = self.region_cells(r);
        let inside = |c: &Cell| cells.contains(c);
        let water: Vec<Cell> = self.water_active.iter().copied().filter(inside).collect();
        let lava: Vec<Cell> = self.lava_active.iter().copied().filter(inside).collect();
        for c in water.iter().chain(&lava) {
            self.water_active.remove(c);
            self.lava_active.remove(c);
        }
        let ticks = self.ticks.take_range(cells.clone());
        self.parked.insert(r, Parked { ticks, water, lava });
        if let Some(geo) = self.grid.region_geo(r).cloned() {
            self.light_unjoin(r, &geo.tiles);
        }
        if let Some(reg) = &self.regions[r] {
            let plates: Vec<(u32, i32)> = reg.plates.clone();
            for (pt, pk) in plates {
                let ci = self.cell_index(pt, pk);
                if !self.edits.contains_key(&ci) {
                    self.signal_plates.remove(&ci);
                }
            }
        }
        self.regions[r] = None;
        self.grid.forget_geometry(r);
    }

    pub fn loaded_count(&self) -> usize {
        self.regions.iter().filter(|r| r.is_some()).count()
    }
}
