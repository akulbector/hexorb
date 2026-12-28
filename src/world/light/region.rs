//! Lighting one region on its own, on the thread that generated it.

use super::*;
use crate::planet::{RegionGeo, SLOTS};
use crate::world::Region;
use std::collections::VecDeque;

/// Work out the light of every cell of `region` as if no other region
/// were loaded, and store it in `region.light`.
pub fn light_region(region: &mut Region, geo: &RegionGeo, layers: usize) {
    let mut lv = vec![0u8; SLOTS * layers];
    let mut dims = vec![BLOCKS_LIGHT; SLOTS * layers];
    let mut open = vec![layers; SLOTS];
    let mut col = vec![crate::world::Voxel::default(); layers];
    for &t in &geo.tiles {
        let s = t as usize % SLOTS;
        region.cells.copy_column(s, &mut col);
        let base = s * layers;
        open[s] = light_column(&col, &mut lv[base..base + layers], &mut dims[base..base + layers]);
    }
    let mut queue: VecDeque<u32> = VecDeque::new();
    for &t in &geo.tiles {
        let Some(g) = geo.tile(t) else { continue };
        let s = t as usize % SLOTS;
        // above the highest open layer of the column and its neighbours every cell is open sky
        let band = g.nbr[..g.sides as usize].iter().filter_map(|&n| geo.tile(n).map(|_| open[n as usize % SLOTS])).fold(open[s], usize::max);
        let base = s * layers;
        for k in 0..(band + 1).min(layers) {
            let v = lv[base + k];
            if sky(v) > 1 || block(v) > 1 {
                queue.push_back((base + k) as u32);
            }
        }
    }
    let reg_id = geo.region;
    let spread_to = |ns: usize, nk: usize, v: Light, down: bool, lv: &mut [u8], queue: &mut VecDeque<u32>| {
        let j = ns * layers + nk;
        let dim = dims[j];
        if dim >= BLOCKS_LIGHT {
            return;
        }
        let cur = lv[j];
        let next = brighter(cur, spread_dim(v, dim, down));
        if next != cur {
            lv[j] = next;
            if sky(next) > 1 || block(next) > 1 {
                queue.push_back(j as u32);
            }
        }
    };
    while let Some(i) = queue.pop_front() {
        let (s, k) = (i as usize / layers, i as usize % layers);
        let v = lv[i as usize];
        let t = (reg_id * SLOTS + s) as u32;
        let Some(g) = geo.tile(t) else { continue };
        for &n in &g.nbr[..g.sides as usize] {
            if n as usize / SLOTS == reg_id && geo.tile(n).is_some() {
                spread_to(n as usize % SLOTS, k, v, false, &mut lv, &mut queue);
            }
        }
        if k > 0 {
            spread_to(s, k - 1, v, true, &mut lv, &mut queue);
        }
        if k + 1 < layers {
            spread_to(s, k + 1, v, false, &mut lv, &mut queue);
        }
    }
    region.light = LightStore::from_cells(&lv, layers);
    region.lit = true;
}

/// Sky light falling down one column and the light its blocks give off.
/// Returns the lowest layer from which every cell up is open sky.
fn light_column(cells: &[crate::world::Voxel], out: &mut [u8], dims: &mut [u8]) -> usize {
    let mut above = OPEN_SKY;
    let mut open = cells.len();
    for k in (0..cells.len()).rev() {
        let b = cells[k].block();
        let d = b.def();
        dims[k] = d.dim;
        let v = brighter(pack(sky(spread_dim(above, d.dim, true)), 0), pack(0, glow(b, cells[k].state())));
        out[k] = v;
        if v == OPEN_SKY && open == k + 1 {
            open = k;
        }
        above = v;
    }
    open
}
