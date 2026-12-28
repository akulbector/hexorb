//! Deterministic ore vein generation driven by `defs/ores.rs`.
//!
//! Veins replace host rock (`STONE` or `BASALT`) within each ore's depth range
//! and are seeded at higher frequency directly on cave walls.
//!
//! A vein's path depends only on the seed and the generated terrain, and
//! stays within `VEIN_REACH` blocks of where it starts, so a region can
//! work out every vein that reaches it from the tiles around it. Where two
//! veins cross, the one that starts first in the original sweep order wins.

use super::regiongen::Scratch;
use super::Voxel;
use crate::defs::ores::{OreDef, ORES};
use crate::noise::hash01;
use crate::world::{Block, BASALT, STONE};
#[cfg(test)]
use crate::world::World;

/// How far a vein may wander from its first block, in blocks.
const VEIN_REACH: f32 = 3.0;
/// Rings of tiles around a region where veins that reach it can start: a
/// cave-wall vein starts one tile from its column and reaches VEIN_REACH
/// further.
pub const ORIGIN_RINGS: usize = 5;

#[inline]
fn is_host_rock(b: Block) -> bool {
    b == STONE || b == BASALT
}

/// Cells of a compact connected vein of up to `target` cells starting at
/// `(t0, k0)`, inside `ore.min_k..=ore.max_k`. Every cell the walk visits
/// counts, so the path does not depend on other veins; only host rock
/// among them becomes ore.
fn vein_path(s: &mut Scratch<'_>, t0: u32, k0: i32, target: usize, ore: &OreDef, seed: u64) -> Vec<(u32, i32)> {
    if !is_host_rock(s.base(t0, k0)) {
        return Vec::new();
    }
    let start = s.center(t0);
    let mut cells = vec![(t0, k0)];
    let (mut cur_t, mut cur_k) = (t0, k0);
    for step in 1..(target * 3) {
        if cells.len() >= target {
            break;
        }
        let h_dir = hash01(s.legacy(cur_t) as i64, cur_k as i64, step as i64 * 17 + ore.block.0 as i64, seed);
        let nbs = s.neighbors(cur_t);
        let choice = (h_dir * (nbs.len() + 2) as f32) as usize;
        let (nt, nk) = if choice < nbs.len() {
            (nbs[choice], cur_k)
        } else if choice == nbs.len() {
            (cur_t, (cur_k + 1).min(ore.max_k))
        } else {
            (cur_t, (cur_k - 1).max(ore.min_k))
        };
        let near = s.ctx.spec.blocks_between(start, s.center(nt)) <= VEIN_REACH;
        if near && nk >= ore.min_k && nk <= ore.max_k && nk < s.climate_height(nt) - 3 {
            (cur_t, cur_k) = (nt, nk);
            if !cells.contains(&(nt, nk)) {
                cells.push((nt, nk));
            }
        }
    }
    cells
}

/// A host-rock cell next to the cave air at `(t, ck)`, inside `ore.min_k..=ore.max_k`.
fn find_cave_wall(s: &mut Scratch<'_>, t: u32, ck: i32, ore: &OreDef) -> Option<(u32, i32)> {
    for nb in s.neighbors(t) {
        if ck < s.climate_height(nb) - 3 && is_host_rock(s.base(nb, ck)) {
            return Some((nb, ck));
        }
    }
    for dk in [-1, 1] {
        let nk = ck + dk;
        if nk >= ore.min_k && nk <= ore.max_k && nk < s.climate_height(t) - 3 && is_host_rock(s.base(t, nk)) {
            return Some((t, nk));
        }
    }
    None
}

/// The veins starting in column `t`, in order, with their ore.
fn veins_from(s: &mut Scratch<'_>, t: u32) -> Vec<(Block, Vec<(u32, i32)>)> {
    let seed = s.ctx.seed ^ 0x0A57_AA11;
    let layers = s.ctx.spec.layers;
    let mut out = Vec::new();
    let h = s.climate_height(t);
    let max_rock = (h - 4).min(layers - 2);
    if max_rock < 3 {
        return out;
    }
    let l = s.legacy(t) as i64;
    let cave_k = s.cave_k(t);
    for (oi, ore) in ORES.iter().enumerate() {
        if ore.block == crate::defs::blocks::SLAG_ORE && s.ctx.gen_version < 18 {
            continue;
        }
        let hi = ore.max_k.min(max_rock);
        if hi < ore.min_k {
            continue;
        }
        let span = (ore.max_vein - ore.min_vein + 1) as f32;
        // Bulk underground vein.
        if hash01(l, oi as i64, 101, seed) < ore.chance {
            let k_span = (hi - ore.min_k + 1) as f32;
            let k0 = ore.min_k + (hash01(l, oi as i64, 107, seed) * k_span) as i32;
            let size = ore.min_vein + (hash01(l, oi as i64, 113, seed) * span) as usize;
            out.push((ore.block, vein_path(s, t, k0.min(hi), size, ore, seed ^ (oi as u64 * 31337))));
        }
        // Extra cave-wall vein exposed to underground tunnels and chambers.
        if cave_k >= ore.min_k
            && cave_k <= hi
            && hash01(l, oi as i64, 211, seed) < ore.cave_chance
            && let Some((wt, wk)) = find_cave_wall(s, t, cave_k, ore)
        {
            let size = ore.min_vein + (hash01(l, oi as i64, 223, seed) * span) as usize;
            out.push((ore.block, vein_path(s, wt, wk, size, ore, seed ^ (oi as u64 * 9187 + 17))));
        }
    }
    out
}

/// Put every vein that reaches the region into its cells. `rings` are the
/// region's tiles and the rings of tiles around it.
pub fn place_region_veins(s: &mut Scratch<'_>, cells: &mut [Voxel], rings: &[Vec<u32>]) {
    let lay = s.ctx.spec.layers as usize;
    let mut origins: Vec<(u32, u32)> = rings.iter().take(ORIGIN_RINGS + 1).flatten().map(|&t| (s.legacy(t), t)).collect();
    origins.sort_unstable();
    for (_, t) in origins {
        for (block, vein) in veins_from(s, t) {
            for (ct, ck) in vein {
                if !s.in_region(ct) {
                    continue;
                }
                let cell = &mut cells[super::region::slot(ct) * lay + ck as usize];
                if is_host_rock(cell.block()) {
                    *cell = block.into();
                }
            }
        }
    }
}

#[cfg(test)]
fn exposed_to_cave(world: &World, t: u32, k: i32) -> bool {
    use crate::world::AIR;
    let h = world.height(t) as i32;
    if k >= h - 2 {
        return false;
    }
    if (k > 0 && world.get(t, k - 1) == AIR) || (k + 1 < world.spec().layers && world.get(t, k + 1) == AIR) {
        return true;
    }
    world.grid.neighbors(t).iter().any(|&nb| world.get(nb, k) == AIR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    #[test]
    fn ores_respect_depth_range_frequency_and_cave_exposure() {
        let w = World::generate(Grid::new(crate::planet::PlanetSpec::default_size()), 20261225, 4);
        let mut counts = vec![0usize; ORES.len()];
        let mut exposed = vec![0usize; ORES.len()];
        let layers = w.spec().layers;
        let mut min_seen = vec![layers; ORES.len()];
        let mut max_seen = vec![0i32; ORES.len()];

        for t in w.tiles() {
            for k in 0..layers {
                let b = w.get(t, k);
                if let Some(oi) = ORES.iter().position(|o| o.block == b) {
                    counts[oi] += 1;
                    min_seen[oi] = min_seen[oi].min(k);
                    max_seen[oi] = max_seen[oi].max(k);
                    if exposed_to_cave(&w, t, k) {
                        exposed[oi] += 1;
                    }
                }
            }
        }
        for (oi, ore) in ORES.iter().enumerate() {
            assert!(counts[oi] > 1_000, "ore {} too scarce: {}", ore.block.name(), counts[oi]);
            assert!(min_seen[oi] >= ore.min_k, "ore {} found below min_k: {}", ore.block.name(), min_seen[oi]);
            assert!(max_seen[oi] <= ore.max_k, "ore {} found above max_k: {}", ore.block.name(), max_seen[oi]);
            assert!(exposed[oi] > 100, "ore {} should be exposed on cave walls (found {})", ore.block.name(), exposed[oi]);
        }
        // Frequency order: coal > copper/iron > glimmer > rare corestone.
        assert!(counts[0] > counts[3], "coal ({}) > glimmer ({})", counts[0], counts[3]);
        assert!(counts[2] > counts[3], "iron ({}) > glimmer ({})", counts[2], counts[3]);
        assert!(counts[3] > counts[4], "glimmer ({}) > corestone ({})", counts[3], counts[4]);
    }
}
