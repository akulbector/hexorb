//! The light of one region's cells, kept small.
//!
//! Each column is cut into sections of `SECTION` layers. A section where
//! every cell has the same light (open sky above the ground, solid rock
//! below it) is stored as that one value; only sections where light varies
//! hold a byte per cell. A generated region usually needs one or two such
//! sections per column, about 70 KB in all instead of the 215 KB a byte per
//! cell would take.

use crate::planet::SLOTS;

/// Layers per section.
pub const SECTION: usize = 16;

/// A section: one value for all its cells (`UNIFORM` bit set, value in the
/// low byte) or the index of its cells in `LightStore::dense`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Sec(u16);

const UNIFORM: u16 = 0x8000;

impl Sec {
    const fn uniform(v: u8) -> Sec {
        Sec(UNIFORM | v as u16)
    }
}

/// Light of every cell of one region, one byte per cell when unpacked:
/// sky light in the low 4 bits, block light in the high 4.
#[derive(Clone)]
pub struct LightStore {
    per_column: usize,
    secs: Vec<Sec>,
    dense: Vec<[u8; SECTION]>,
}

impl LightStore {
    /// Every cell holding `v`.
    pub fn filled(layers: usize, v: u8) -> LightStore {
        let per_column = layers.div_ceil(SECTION);
        LightStore { per_column, secs: vec![Sec::uniform(v); SLOTS * per_column], dense: Vec::new() }
    }

    /// Pack `cells` (`SLOTS * layers` values, column by column).
    pub fn from_cells(cells: &[u8], layers: usize) -> LightStore {
        let mut s = LightStore::filled(layers, 0);
        for slot in 0..SLOTS {
            for q in 0..s.per_column {
                let lo = slot * layers + q * SECTION;
                let hi = (lo + SECTION).min(slot * layers + layers);
                let part = &cells[lo..hi];
                let sec = if part.iter().all(|&v| v == part[0]) {
                    Sec::uniform(part[0])
                } else {
                    let mut d = [0u8; SECTION];
                    d[..part.len()].copy_from_slice(part);
                    s.dense.push(d);
                    Sec((s.dense.len() - 1) as u16)
                };
                s.secs[slot * s.per_column + q] = sec;
            }
        }
        s.dense.shrink_to_fit();
        s
    }

    #[inline]
    pub fn section_uniform(&self, slot: usize, sec: usize) -> Option<u8> {
        let s = self.secs[slot * self.per_column + sec];
        (s.0 & UNIFORM != 0).then_some(s.0 as u8)
    }

    #[inline]
    pub fn get(&self, slot: usize, k: usize) -> u8 {
        let sec = self.secs[slot * self.per_column + k / SECTION];
        if sec.0 & UNIFORM != 0 {
            sec.0 as u8
        } else {
            self.dense[sec.0 as usize][k % SECTION]
        }
    }

    #[inline]
    pub fn set(&mut self, slot: usize, k: usize, v: u8) {
        let at = slot * self.per_column + k / SECTION;
        let sec = self.secs[at];
        if sec == Sec::uniform(v) {
            return;
        }
        let i = if sec.0 & UNIFORM != 0 {
            self.dense.push([sec.0 as u8; SECTION]);
            let i = (self.dense.len() - 1) as u16;
            self.secs[at] = Sec(i);
            i
        } else {
            sec.0
        };
        self.dense[i as usize][k % SECTION] = v;
    }

    /// Bytes this store holds on the heap.
    pub fn bytes(&self) -> usize {
        self.secs.capacity() * 2 + self.dense.capacity() * SECTION
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_sections_split_on_first_write() {
        let mut s = LightStore::filled(128, 0x0f);
        let empty = s.bytes();
        assert_eq!(s.get(7, 100), 0x0f);
        s.set(7, 100, 0x3c);
        assert_eq!((s.get(7, 100), s.get(7, 101), s.get(7, 80)), (0x3c, 0x0f, 0x0f));
        assert!(s.bytes() > empty);
        s.set(7, 101, 0x3c);
        assert_eq!(s.dense.len(), 1);
        let mut cells = vec![0u8; SLOTS * 128];
        cells[5 * 128 + 40] = 9;
        let p = LightStore::from_cells(&cells, 128);
        assert_eq!((p.get(5, 40), p.get(5, 41), p.get(6, 40)), (9, 0, 0));
        assert_eq!(p.dense.len(), 1);
    }
}
