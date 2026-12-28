//! Changing light after edits and across region borders.

use super::*;
use crate::planet::{self, Grid};
use crate::world::{region::slot, World};
use std::collections::{HashSet, VecDeque};

/// Light still to be spread or taken away.
#[derive(Default)]
pub struct Queue {
    /// true once the world's light has been worked out; until then edits
    /// change no light (tests build worlds cell by cell, then light them)
    pub(in crate::world) live: bool,
    /// cells whose light should spread to their neighbours
    add: VecDeque<(u32, u8)>,
    /// cells whose light went down, with what they held before: light their
    /// neighbours got from them must go too
    remove: VecDeque<(u32, u8, Light)>,
    /// chunks, as (mesh group, chunk layer), holding a face whose light changed
    pub changed: HashSet<(u32, u8)>,
}

impl Queue {
    pub fn pending(&self) -> usize {
        self.add.len() + self.remove.len()
    }
}

/// The cells next to (t, k): side neighbours, below and above, with true
/// for the one below. Returns them in a fixed array and how many there are.
fn around(world: &World, t: u32, k: i32) -> ([(u32, i32, bool); 8], usize) {
    let mut out = [(0u32, 0i32, false); 8];
    let mut n = 0;
    for nb in world.grid.neighbors(t) {
        out[n] = (nb, k, false);
        n += 1;
    }
    if k > 0 {
        out[n] = (t, k - 1, true);
        n += 1;
    }
    if k + 1 < world.spec().layers {
        out[n] = (t, k + 1, false);
        n += 1;
    }
    (out, n)
}

impl World {
    /// Light of cell (t, k). Above the planet is open sky; below it, and
    /// in regions that are not loaded, is dark.
    #[inline]
    pub fn light(&self, t: u32, k: i32) -> Light {
        if k >= self.spec().layers {
            return OPEN_SKY;
        }
        if k < 0 || t == planet::NONE {
            return 0;
        }
        self.region(Grid::region_of(t)).map_or(0, |r| r.light.get(slot(t), k as usize))
    }

    /// Sky light of cell (t, k).
    pub fn sky_light(&self, t: u32, k: i32) -> u8 {
        sky(self.light(t, k))
    }

    /// Block light of cell (t, k).
    #[cfg(test)]
    pub fn block_light(&self, t: u32, k: i32) -> u8 {
        block(self.light(t, k))
    }

    /// Cells still waiting for their light to settle.
    pub fn light_pending(&self) -> usize {
        self.light.pending()
    }

    /// Bytes the light of the loaded regions takes.
    pub fn light_bytes(&self) -> usize {
        self.regions.iter().flatten().map(|r| r.light.bytes()).sum()
    }

    /// Take the chunks whose light changed since the last call.
    pub fn take_light_changes(&mut self) -> HashSet<(u32, u8)> {
        std::mem::take(&mut self.light.changed)
    }

    fn set_light(&mut self, t: u32, k: i32, v: Light) {
        let Some(r) = self.region_mut(Grid::region_of(t)) else { return };
        r.light.set(slot(t), k as usize, v);
        self.note_light_change(t, k);
    }

    /// Faces of the cells around (t, k) take their light from it.
    fn note_light_change(&mut self, t: u32, k: i32) {
        let top = self.chunks_y() as i32 - 1;
        let lo = ((k - 1) / crate::mesh::CL).clamp(0, top) as u8;
        let hi = ((k + 1) / crate::mesh::CL).clamp(0, top) as u8;
        let g = Grid::group_of(t);
        let mut groups = [g; 7];
        let mut n = 1;
        for nb in self.grid.neighbors(t) {
            let gn = Grid::group_of(nb);
            if !groups[..n].contains(&gn) {
                groups[n] = gn;
                n += 1;
            }
        }
        for &g in &groups[..n] {
            for cy in lo..=hi {
                self.light.changed.insert((g, cy));
            }
        }
    }

    /// Cell (t, k) changed from `old` to `new`: queue the light changes.
    pub(in crate::world) fn light_edit(&mut self, t: u32, k: i32, old: Voxel, new: Voxel) {
        if !self.light.live || same_light(old, new) {
            return;
        }
        let before = self.light(t, k);
        let own = source(new, k == self.spec().layers - 1);
        self.set_light(t, k, own);
        let gone = pack(if sky(before) > sky(own) { sky(before) } else { 0 }, if block(before) > block(own) { block(before) } else { 0 });
        if gone != 0 {
            self.light.remove.push_back((t, k as u8, gone));
        }
        if own != 0 {
            self.light.add.push_back((t, k as u8));
        }
        let (nbrs, n) = around(self, t, k);
        for &(nt, nk, _) in &nbrs[..n] {
            self.light.add.push_back((nt, nk as u8));
        }
    }

    /// Settle at most `budget` cells of queued light changes; returns how
    /// many were handled. Light taken away goes first, so light spread
    /// afterwards never comes from a cell about to go dark.
    pub fn update_light(&mut self, budget: usize) -> usize {
        let mut done = 0;
        let mut skips = 0;
        let max_skips = budget.saturating_mul(8).max(64);
        while done < budget {
            if let Some((t, k, gone)) = self.light.remove.pop_front() {
                if !self.is_loaded(t) {
                    skips += 1;
                    if skips >= max_skips {
                        break;
                    }
                    continue;
                }
                self.take_away(t, k as i32, gone);
            } else if let Some((t, k)) = self.light.add.pop_front() {
                if !self.is_loaded(t) {
                    skips += 1;
                    if skips >= max_skips {
                        break;
                    }
                    continue;
                }
                self.spread_from(t, k as i32);
            } else {
                break;
            }
            done += 1;
        }
        done
    }

    /// Settle every queued light change.
    pub fn settle_light(&mut self) {
        while self.update_light(usize::MAX) > 0 {}
    }

    fn spread_from(&mut self, t: u32, k: i32) {
        if !self.is_loaded(t) {
            return;
        }
        let v = self.light(t, k);
        if v == 0 {
            return;
        }
        let (nbrs, n) = around(self, t, k);
        for &(nt, nk, down) in &nbrs[..n] {
            if !self.is_loaded(nt) {
                continue;
            }
            let cur = self.light(nt, nk);
            let next = brighter(cur, spread(v, self.get(nt, nk).def(), down));
            if next != cur {
                self.set_light(nt, nk, next);
                if sky(next) > 1 || block(next) > 1 {
                    self.light.add.push_back((nt, nk as u8));
                }
            }
        }
    }

    /// Cell (t, k) lost the light in `gone`. Neighbours whose light may have
    /// come from it lose that channel too; brighter ones spread theirs again.
    fn take_away(&mut self, t: u32, k: i32, gone: Light) {
        let (nbrs, n) = around(self, t, k);
        let top = self.spec().layers - 1;
        for &(nt, nk, down) in &nbrs[..n] {
            if !self.is_loaded(nt) {
                continue;
            }
            let cur = self.light(nt, nk);
            let v = self.voxel(nt, nk);
            let d = v.block().def();
            let own = source(v, nk == top);
            let (mut keep, mut lost, mut again) = ([sky(cur), block(cur)], [0u8; 2], false);
            for (ch, was) in [sky(gone), block(gone)].into_iter().enumerate() {
                let c = keep[ch];
                if was == 0 || c == 0 {
                    continue;
                }
                let from_it = c < was || (ch == 0 && down && was == 15 && c == 15 && d.dim == 0);
                if from_it {
                    lost[ch] = c;
                    keep[ch] = [sky(own), block(own)][ch];
                    again |= keep[ch] > 1;
                } else if c > 1 {
                    again = true;
                }
            }
            if lost != [0, 0] {
                self.set_light(nt, nk, pack(keep[0], keep[1]));
                self.light.remove.push_back((nt, nk as u8, pack(lost[0], lost[1])));
            }
            if again {
                self.light.add.push_back((nt, nk as u8));
            }
        }
    }

    /// Region `r` was just installed: queue the light that crosses between
    /// it and the loaded regions around it.
    pub(in crate::world) fn light_join(&mut self, r: usize, tiles: &[u32]) {
        let layers = self.spec().layers as usize;
        let secs = layers.div_ceil(store::SECTION);
        for &t in tiles {
            let st = slot(t);
            for nb in self.grid.neighbors(t) {
                let nr = Grid::region_of(nb);
                if nr == r || self.region(nr).is_none() {
                    continue;
                }
                let sn = slot(nb);
                for sec in 0..secs {
                    let ua = self.region(r).unwrap().light.section_uniform(st, sec);
                    let ub = self.region(nr).unwrap().light.section_uniform(sn, sec);
                    if ua.is_some() && ua == ub {
                        continue;
                    }
                    let k0 = sec * store::SECTION;
                    let k1 = (k0 + store::SECTION).min(layers);
                    for k in k0..k1 {
                        let ki = k as i32;
                        let (a, b) = (self.light(t, ki), self.light(nb, ki));
                        if a == b {
                            continue;
                        }
                        if (sky(a) > 1 || block(a) > 1) && raises(a, self.get(nb, ki).def(), false, b) {
                            self.light.add.push_back((t, k as u8));
                        }
                        if (sky(b) > 1 || block(b) > 1) && raises(b, self.get(t, ki).def(), false, a) {
                            self.light.add.push_back((nb, k as u8));
                        }
                    }
                }
            }
        }
    }

    /// Region `r` is about to unload: the light its cells gave the loaded
    /// regions around it must go.
    pub(in crate::world) fn light_unjoin(&mut self, r: usize, tiles: &[u32]) {
        let layers = self.spec().layers as usize;
        let secs = layers.div_ceil(store::SECTION);
        for &t in tiles {
            let st = slot(t);
            for nb in self.grid.neighbors(t) {
                let nr = Grid::region_of(nb);
                if nr == r || self.region(nr).is_none() {
                    continue;
                }
                let sn = slot(nb);
                for sec in 0..secs {
                    let ua = self.region(r).unwrap().light.section_uniform(st, sec);
                    let ub = self.region(nr).unwrap().light.section_uniform(sn, sec);
                    if ua.is_some() && ua == ub {
                        continue;
                    }
                    let k0 = sec * store::SECTION;
                    let k1 = (k0 + store::SECTION).min(layers);
                    for k in k0..k1 {
                        let ki = k as i32;
                        let (a, b) = (self.light(t, ki), self.light(nb, ki));
                        let lost = |ch: fn(Light) -> u8| if ch(b) > 0 && ch(b) < ch(a) { ch(b) } else { 0 };
                        let gone = pack(lost(sky), lost(block));
                        if gone == 0 {
                            continue;
                        }
                        let own = source(self.voxel(nb, ki), k + 1 == layers);
                        let keep = pack(if sky(gone) > 0 { sky(own) } else { sky(b) }, if block(gone) > 0 { block(own) } else { block(b) });
                        self.set_light(nb, ki, keep);
                        self.light.remove.push_back((nb, k as u8, gone));
                        if sky(keep) > 1 || block(keep) > 1 {
                            self.light.add.push_back((nb, k as u8));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
impl World {
    /// Light every loaded region from scratch, for worlds built cell by cell.
    pub fn relight(&mut self) {
        let layers = self.spec().layers as usize;
        let loaded: Vec<usize> = self.loaded_regions().collect();
        for &r in &loaded {
            let Some(geo) = self.grid.region_geo(r).cloned() else { continue };
            if let Some(reg) = self.regions[r].as_deref_mut() {
                super::light_region(reg, &geo, layers);
            }
        }
        self.light = Queue { live: true, ..Queue::default() };
        for &r in &loaded {
            if let Some(geo) = self.grid.region_geo(r).cloned() {
                self.light_join(r, &geo.tiles);
            }
        }
        self.settle_light();
    }
}
