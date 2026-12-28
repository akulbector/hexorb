//! Lighting one region on its own, on the thread that generated it.

use super::*;
use crate::planet::{RegionGeo, SLOTS};
use crate::world::Region;
use std::collections::VecDeque;

/// Work out the light of every cell of `region` as if no other region
/// were loaded, and store it in `region.light`.
pub fn light_region(region: &mut Region, geo: &RegionGeo, layers: usize) {
    let mut lv = vec![0u8; SLOTS * layers];
    let mut open = vec![layers; SLOTS];
    let mut col = vec![crate::world::Voxel::default(); layers];
    for &t in &geo.tiles {
        let s = t as usize % SLOTS;
        region.cells.copy_column(s, &mut col);
        open[s] = light_column(&col, &mut lv[s * layers..(s + 1) * layers]);
    }
    let mut queue: VecDeque<u32> = VecDeque::new();
    for &t in &geo.tiles {
        let Some(g) = geo.tile(t) else { continue };
        let s = t as usize % SLOTS;
        // above the highest open layer of the column and its neighbours every cell is open sky
        let band = g.nbr[..g.sides as usize].iter().filter_map(|&n| geo.tile(n).map(|_| open[n as usize % SLOTS])).fold(open[s], usize::max);
        for k in 0..(band + 1).min(layers) {
            if lv[s * layers + k] != 0 {
                queue.push_back((s * layers + k) as u32);
            }
        }
    }
    while let Some(i) = queue.pop_front() {
        let (s, k) = (i as usize / layers, i as usize % layers);
        let v = lv[i as usize];
        let t = (geo.region * SLOTS + s) as u32;
        let Some(g) = geo.tile(t) else { continue };
        let side = g.nbr[..g.sides as usize].iter().filter(|&&n| geo.tile(n).is_some()).map(|&n| (n as usize % SLOTS, k, false));
        let below = (k > 0).then_some((s, k.wrapping_sub(1), true));
        let above = (k + 1 < layers).then_some((s, k + 1, false));
        for (ns, nk, down) in side.chain(below).chain(above) {
            let j = ns * layers + nk;
            let cur = lv[j];
            let next = brighter(cur, spread(v, region.cells.get(ns, nk).block().def(), down));
            if next != cur {
                lv[j] = next;
                queue.push_back(j as u32);
            }
        }
    }
    region.light = LightStore::from_cells(&lv, layers);
    region.lit = true;
}

/// Sky light falling down one column and the light its blocks give off.
/// Returns the lowest layer from which every cell up is open sky.
fn light_column(cells: &[crate::world::Voxel], out: &mut [u8]) -> usize {
    let mut above = OPEN_SKY;
    let mut open = cells.len();
    for k in (0..cells.len()).rev() {
        let d = cells[k].block().def();
        let v = brighter(pack(sky(spread(above, d, true)), 0), pack(0, glow(cells[k].block(), cells[k].state())));
        out[k] = v;
        if v == OPEN_SKY && open == k + 1 {
            open = k;
        }
        above = v;
    }
    open
}
