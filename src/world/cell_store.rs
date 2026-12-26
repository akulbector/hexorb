//! Compressed storage for one region's voxels.
//!
//! Each tile column is split into sections of `CELL_SECTION` layers. A section
//! where every cell holds the same voxel (open air above ground, solid rock
//! below it) is stored inline in the section table; only mixed sections occupy
//! a slot in `dense`. A typical region shrinks from 430 KB to about 160 KB.

use super::Voxel;
use crate::planet::SLOTS;

/// Layers per voxel section.
pub const CELL_SECTION: usize = 8;

/// Section entry: either a uniform voxel (`UNIFORM` bit set, voxel value in
/// the low 15 bits) or an index into `CellStore::dense`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CellSec(u16);

const UNIFORM: u16 = 0x8000;

impl CellSec {
    #[inline]
    const fn uniform(v: Voxel) -> Option<CellSec> {
        if v.0 < UNIFORM {
            Some(CellSec(UNIFORM | v.0))
        } else {
            None
        }
    }
}

/// Voxels of every cell of one region, stored in uniform or dense 8-layer sections.
#[derive(Clone)]
pub struct CellStore {
    layers: usize,
    per_column: usize,
    secs: Vec<CellSec>,
    dense: Vec<[Voxel; CELL_SECTION]>,
}

impl PartialEq for CellStore {
    fn eq(&self, other: &Self) -> bool {
        if self.layers != other.layers || self.per_column != other.per_column {
            return false;
        }
        for s in 0..SLOTS {
            for k in 0..self.layers {
                if self.get(s, k) != other.get(s, k) {
                    return false;
                }
            }
        }
        true
    }
}

impl Eq for CellStore {}

impl CellStore {
    /// Every cell holding `v`.
    pub fn filled(layers: usize, v: Voxel) -> CellStore {
        let per_column = layers.div_ceil(CELL_SECTION);
        assert!(SLOTS * per_column <= UNIFORM as usize, "too many sections for u16 index");
        if let Some(u) = CellSec::uniform(v) {
            CellStore { layers, per_column, secs: vec![u; SLOTS * per_column], dense: Vec::new() }
        } else {
            let count = SLOTS * per_column;
            let secs = (0..count).map(|i| CellSec(i as u16)).collect();
            CellStore { layers, per_column, secs, dense: vec![[v; CELL_SECTION]; count] }
        }
    }

    /// Pack a flat `SLOTS * layers` slice (column by column) into sections.
    pub fn from_cells(cells: &[Voxel], layers: usize) -> CellStore {
        let per_column = layers.div_ceil(CELL_SECTION);
        assert!(SLOTS * per_column <= UNIFORM as usize, "too many sections for u16 index");
        let mut secs = vec![CellSec(UNIFORM); SLOTS * per_column];
        let mut dense: Vec<[Voxel; CELL_SECTION]> = Vec::new();
        for s in 0..SLOTS {
            let col_base = s * layers;
            for q in 0..per_column {
                let lo = col_base + q * CELL_SECTION;
                let hi = (lo + CELL_SECTION).min(col_base + layers);
                let part = &cells[lo..hi];
                let first = part[0];
                let sec = if part.iter().all(|&v| v == first)
                    && let Some(u) = CellSec::uniform(first)
                {
                    u
                } else {
                    let mut d = [Voxel::default(); CELL_SECTION];
                    d[..part.len()].copy_from_slice(part);
                    dense.push(d);
                    CellSec((dense.len() - 1) as u16)
                };
                secs[s * per_column + q] = sec;
            }
        }
        dense.shrink_to_fit();
        CellStore { layers, per_column, secs, dense }
    }

    #[inline(always)]
    pub fn get(&self, slot: usize, k: usize) -> Voxel {
        let sec = self.secs[slot * self.per_column + (k / CELL_SECTION)];
        if sec.0 & UNIFORM != 0 {
            Voxel(sec.0 & !UNIFORM)
        } else {
            self.dense[sec.0 as usize][k % CELL_SECTION]
        }
    }

    /// Set `(slot, k)` to `v` and return its previous voxel.
    #[inline]
    pub fn set(&mut self, slot: usize, k: usize, v: Voxel) -> Voxel {
        let at = slot * self.per_column + (k / CELL_SECTION);
        let sec = self.secs[at];
        if sec.0 & UNIFORM != 0 {
            let old = Voxel(sec.0 & !UNIFORM);
            if old == v {
                return old;
            }
            let idx = self.dense.len() as u16;
            let mut block = [old; CELL_SECTION];
            block[k % CELL_SECTION] = v;
            self.dense.push(block);
            self.secs[at] = CellSec(idx);
            return old;
        }
        let cell = &mut self.dense[sec.0 as usize][k % CELL_SECTION];
        std::mem::replace(cell, v)
    }

    /// True if any voxel in `k0..k1` of column `slot` is non-air.
    #[inline]
    pub fn has_non_air(&self, slot: usize, k0: usize, k1: usize) -> bool {
        let mut k = k0;
        let base = slot * self.per_column;
        while k < k1 {
            let q = k / CELL_SECTION;
            let end = ((q + 1) * CELL_SECTION).min(k1);
            let sec = self.secs[base + q];
            if sec.0 & UNIFORM != 0 {
                if Voxel(sec.0 & !UNIFORM).block() != super::AIR {
                    return true;
                }
            } else {
                let d = &self.dense[sec.0 as usize];
                if d[(k % CELL_SECTION)..(end - q * CELL_SECTION)].iter().any(|v| v.block() != super::AIR) {
                    return true;
                }
            }
            k = end;
        }
        false
    }

    /// Highest layer in column `slot` holding a non-air, non-plant block, or 0.
    #[inline]
    pub fn surface_height(&self, slot: usize) -> i32 {
        let base = slot * self.per_column;
        for q in (0..self.per_column).rev() {
            let sec = self.secs[base + q];
            let k_lo = q * CELL_SECTION;
            let k_hi = (k_lo + CELL_SECTION).min(self.layers);
            if sec.0 & UNIFORM != 0 {
                let b = Voxel(sec.0 & !UNIFORM).block();
                if b != super::AIR && !b.is_plant() {
                    return (k_hi - 1) as i32;
                }
            } else {
                let d = &self.dense[sec.0 as usize];
                for k in (k_lo..k_hi).rev() {
                    let b = d[k - k_lo].block();
                    if b != super::AIR && !b.is_plant() {
                        return k as i32;
                    }
                }
            }
        }
        0
    }

    /// Unpack one column into `out` (length `self.layers`).
    pub fn copy_column(&self, slot: usize, out: &mut [Voxel]) {
        let base = slot * self.per_column;
        for q in 0..self.per_column {
            let k_lo = q * CELL_SECTION;
            let k_hi = (k_lo + CELL_SECTION).min(self.layers);
            let sec = self.secs[base + q];
            if sec.0 & UNIFORM != 0 {
                out[k_lo..k_hi].fill(Voxel(sec.0 & !UNIFORM));
            } else {
                out[k_lo..k_hi].copy_from_slice(&self.dense[sec.0 as usize][..(k_hi - k_lo)]);
            }
        }
    }

    /// Unpack the entire region into a flat `SLOTS * layers` vector.
    pub fn to_flat(&self) -> Vec<Voxel> {
        let mut out = vec![Voxel::default(); SLOTS * self.layers];
        for s in 0..SLOTS {
            self.copy_column(s, &mut out[s * self.layers..(s + 1) * self.layers]);
        }
        out
    }

    /// Exact same hash as `Region::hash_cells` over the flat voxel array.
    #[cfg(test)]
    pub fn hash(&self) -> u64 {
        let mut h = crate::net::Hasher64::new();
        for s in 0..SLOTS {
            let base = s * self.per_column;
            for q in 0..self.per_column {
                let len = (self.layers - q * CELL_SECTION).min(CELL_SECTION);
                let sec = self.secs[base + q];
                if sec.0 & UNIFORM != 0 {
                    let buf = [Voxel(sec.0 & !UNIFORM); CELL_SECTION];
                    h.voxels(&buf[..len]);
                } else {
                    h.voxels(&self.dense[sec.0 as usize][..len]);
                }
            }
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{AIR, BRICK, STONE, WATER};

    #[test]
    fn cell_store_packs_splits_and_matches_flat_hash() {
        let lay = 128;
        let mut flat = vec![Voxel::from(AIR); SLOTS * lay];
        for s in 0..SLOTS {
            for k in 0..64 {
                flat[s * lay + k] = STONE.into();
            }
            flat[s * lay + 64] = WATER.into();
        }
        flat[7 * lay + 100] = Voxel::new(BRICK, 3);
        let mut store = CellStore::from_cells(&flat, lay);
        assert_eq!(store.hash(), super::super::Region::hash_cells(&flat));
        assert_eq!(store.to_flat(), flat);
        assert_eq!(store.get(7, 100), Voxel::new(BRICK, 3));
        assert!(!store.has_non_air(0, 112, 128));
        assert!(store.has_non_air(7, 96, 112));
        assert_eq!(store.surface_height(0), 64);
        assert_eq!(store.surface_height(7), 100);
        // Writing into a uniform section splits only that section.
        let before = store.dense.len();
        let old = store.set(0, 120, STONE.into());
        assert_eq!(old, AIR.into());
        assert_eq!(store.get(0, 120), STONE.into());
        assert_eq!(store.get(0, 121), AIR.into());
        assert_eq!(store.dense.len(), before + 1);
    }
}
