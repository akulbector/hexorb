//! Deterministic ore vein generation driven by `defs/ores.rs`.
//!
//! Veins replace host rock (`STONE` or `BASALT`) within each ore's depth range
//! and are seeded at higher frequency directly on cave walls.

use crate::defs::ores::{OreDef, ORES};
use crate::noise::hash01;
use crate::world::{Block, World, BASALT, STONE};

#[inline]
fn is_host_rock(b: Block) -> bool {
    b == STONE || b == BASALT
}

/// Grow a compact connected cluster of `target` ore blocks starting at `(t0, k0)`,
/// staying strictly inside `ore.min_k..=ore.max_k` and replacing only host rock.
fn grow_vein(world: &mut World, t0: u32, k0: i32, target: usize, ore: &OreDef, seed: u64) {
    if !is_host_rock(world.get(t0, k0)) {
        return;
    }
    let mut cur_t = t0;
    let mut cur_k = k0;
    world.set_raw(cur_t, cur_k, ore.block);
    let mut placed = 1usize;
    for step in 1..(target * 3) {
        if placed >= target {
            break;
        }
        let h_dir = hash01(cur_t as i64, cur_k as i64, step as i64 * 17 + ore.block.0 as i64, seed);
        let nbs = world.grid.neighbors(cur_t);
        let choice = (h_dir * (nbs.len() + 2) as f32) as usize;
        let (nt, nk) = if choice < nbs.len() {
            (nbs[choice], cur_k)
        } else if choice == nbs.len() {
            (cur_t, (cur_k + 1).min(ore.max_k))
        } else {
            (cur_t, (cur_k - 1).max(ore.min_k))
        };
        if nk >= ore.min_k && nk <= ore.max_k && nk < (world.heights[nt as usize] as i32) - 3 {
            cur_t = nt;
            cur_k = nk;
            if is_host_rock(world.get(cur_t, cur_k)) {
                world.set_raw(cur_t, cur_k, ore.block);
                placed += 1;
            }
        }
    }
}

/// Find a solid host-rock cell adjacent to cave air at `(t, ck)` inside `ore.min_k..=ore.max_k`.
fn find_cave_wall(world: &World, t: u32, ck: i32, ore: &OreDef) -> Option<(u32, i32)> {
    for &nb in world.grid.neighbors(t) {
        if ck < (world.heights[nb as usize] as i32) - 3 && is_host_rock(world.get(nb, ck)) {
            return Some((nb, ck));
        }
    }
    for dk in [-1, 1] {
        let nk = ck + dk;
        if nk >= ore.min_k && nk <= ore.max_k && nk < (world.heights[t as usize] as i32) - 3 && is_host_rock(world.get(t, nk)) {
            return Some((t, nk));
        }
    }
    None
}

/// Place ore veins deterministically across the planet in fixed tile order.
pub fn place_ore_veins(world: &mut World, cave_samples: &[u8]) {
    let seed = world.seed ^ 0x0A57_AA11;
    let layers = world.spec().layers;
    for t in 0..world.spec().tile_count() as u32 {
        let h = world.heights[t as usize] as i32;
        let max_rock = (h - 4).min(layers - 2);
        if max_rock < 3 {
            continue;
        }
        let cave_k = cave_samples[t as usize] as i32;
        for (oi, ore) in ORES.iter().enumerate() {
            let hi = ore.max_k.min(max_rock);
            if hi < ore.min_k {
                continue;
            }
            let span = (ore.max_vein - ore.min_vein + 1) as f32;
            // Bulk underground vein.
            if hash01(t as i64, oi as i64, 101, seed) < ore.chance {
                let k_span = (hi - ore.min_k + 1) as f32;
                let k0 = ore.min_k + (hash01(t as i64, oi as i64, 107, seed) * k_span) as i32;
                let size = ore.min_vein + (hash01(t as i64, oi as i64, 113, seed) * span) as usize;
                grow_vein(world, t, k0.min(hi), size, ore, seed ^ (oi as u64 * 31337));
            }
            // Extra cave-wall vein exposed to underground tunnels/chambers.
            if cave_k >= ore.min_k
                && cave_k <= hi
                && hash01(t as i64, oi as i64, 211, seed) < ore.cave_chance
                && let Some((wt, wk)) = find_cave_wall(world, t, cave_k, ore)
            {
                let size = ore.min_vein + (hash01(t as i64, oi as i64, 223, seed) * span) as usize;
                grow_vein(world, wt, wk, size, ore, seed ^ (oi as u64 * 9187 + 17));
            }
        }
    }
}

/// True if `(t, k)` touches a cave air cell (adjacent horizontally or vertically).
#[cfg(test)]
fn exposed_to_cave(world: &World, t: u32, k: i32) -> bool {
    use crate::world::AIR;
    let h = world.heights[t as usize] as i32;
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

        for t in 0..w.spec().tile_count() as u32 {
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
