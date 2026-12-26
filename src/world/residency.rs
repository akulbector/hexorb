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
    pub fn install_region(&mut self, r: usize, region: Region, geo: Arc<RegionGeo>) {
        let tiles = geo.tiles.clone();
        self.grid.set_geometry(r, geo);
        self.regions[r] = Some(Box::new(region));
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
    }

    /// Let edits and fluid in loaded regions next to region `r` see it, and
    /// let its fluid flow into them.
    fn join_borders(&mut self, r: usize, tiles: &[u32]) {
        let lay = self.spec().layers;
        for &t in tiles {
            for nb in self.grid.neighbors(t) {
                if Grid::region_of(nb) == r || !self.is_loaded(nb) {
                    continue;
                }
                let col = self.cell_index(nb, 0)..self.cell_index(nb, lay);
                let edits: Vec<(Cell, Voxel)> = self.edits.range(col).map(|(&i, &v)| (i, v)).collect();
                for (i, v) in edits {
                    let (et, ek) = self.cell_of(i);
                    self.note_edit_visibility(et, ek, v.block());
                }
                // Fluid may flow across the border now, either way. Generated
                // fluid next to generated air stays still, as it does inside a region.
                for k in 0..lay {
                    let (here, there) = (self.get(t, k), self.get(nb, k));
                    let edited = self.edits.contains_key(&self.cell_index(t, k)) || self.edits.contains_key(&self.cell_index(nb, k));
                    if !edited {
                        continue;
                    }
                    if is_fluid(there) && here == AIR {
                        self.wake(nb, k);
                    } else if is_fluid(here) && there == AIR {
                        self.wake(t, k);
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
        self.regions[r] = None;
        self.grid.forget_geometry(r);
    }

    pub fn loaded_count(&self) -> usize {
        self.regions.iter().filter(|r| r.is_some()).count()
    }
}
