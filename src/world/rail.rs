//! Hex-column rail geometry, auto-joining, slopes, and signal-switched junctions.
//!
//! State layout in `Voxel::state()` (6 bits, 0..=63):
//! - bits 0..5 (`0..15`): flat edge pair `(a, b)` with `0 <= a < b < 6`
//! - bits 0..5 (`15..21`): ascending slope rising by +1 layer toward edge `shape - 15`
//! - bit 5 (`SWITCHED = 32`): junction switch bit on `TRACK_RAIL` (powered = take side branch)

use super::{Block, Voxel, World};
use crate::defs::blocks::{RailKind, Signal};
use glam::Vec3;

/// First ascending-slope shape id (`15..21` correspond to ascending toward edge `0..6`).
pub const SLOPE_BASE: u8 = 15;
/// Total valid shapes (`0..21`).
pub const SHAPE_COUNT: u8 = 21;
/// Junction switch flag stored in bit 5 of `Voxel::state()`.
pub const SWITCHED: u8 = 32;

/// All 15 unordered edge pairs `(a, b)` with `0 <= a < b < 6`.
pub const FLAT_PAIRS: [(u8, u8); 15] = [
    (0, 1), (0, 2), (0, 3), (0, 4), (0, 5),
    (1, 2), (1, 3), (1, 4), (1, 5),
    (2, 3), (2, 4), (2, 5),
    (3, 4), (3, 5),
    (4, 5),
];

#[inline]
pub fn is_rail(b: Block) -> bool {
    matches!(b.def().signal, Some(Signal::Rail(_)))
}

#[inline]
pub fn rail_kind(b: Block) -> Option<RailKind> {
    match b.def().signal {
        Some(Signal::Rail(k)) => Some(k),
        _ => None,
    }
}

/// Encode two distinct edge indices `(a, b)` (`0..6`) as a flat shape `0..15`.
pub fn flat_shape(a: u8, b: u8) -> u8 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    FLAT_PAIRS
        .iter()
        .position(|&p| p == (lo, hi))
        .unwrap_or(2) as u8
}

/// Encode an ascending slope rising toward `up_edge` (`0..6`).
#[inline]
pub fn slope_shape(up_edge: u8) -> u8 {
    SLOPE_BASE + (up_edge % 6)
}

/// True if `state` is a valid rail state (`shape < 21`, bit 5 only on plain track).
pub fn valid_state(b: Block, state: u8) -> bool {
    let shape = state & 31;
    let hi_ok = state < 64 && (state & SWITCHED == 0 || rail_kind(b) == Some(RailKind::Track));
    shape < SHAPE_COUNT && hi_ok
}

/// Edge of column `t` pointing most nearly opposite to `edge`.
pub fn opposite_edge(w: &World, t: u32, edge: u8) -> u8 {
    let nb = w.grid.neighbors(t);
    let n = nb.len();
    if n == 0 {
        return 0;
    }
    let e = (edge as usize).min(n - 1);
    let c = w.grid.center(t);
    let dir = w.grid.center(nb[e]) - c;
    (0..n)
        .min_by(|&a, &b| {
            (w.grid.center(nb[a]) - c)
                .dot(dir)
                .total_cmp(&(w.grid.center(nb[b]) - c).dot(dir))
        })
        .unwrap_or(0) as u8
}

/// Edge of column `t` that borders column `u`, if adjacent.
pub fn edge_to(w: &World, t: u32, u: u32) -> Option<u8> {
    w.grid.neighbors(t).iter().position(|&n| n == u).map(|i| i as u8)
}

/// Whether a rail from edge `a` to edge `b` of column `t` would turn back
/// on itself: the two neighbours lie less than 90 degrees apart, as with
/// two edges side by side. Auto-joining never makes such a rail.
pub fn sharp(w: &World, t: u32, a: u8, b: u8) -> bool {
    let nb = w.grid.neighbors(t);
    let (Some(&na), Some(&nb_)) = (nb.get(a as usize), nb.get(b as usize)) else { return false };
    let c = w.grid.center(t);
    (w.grid.center(na) - c).dot(w.grid.center(nb_) - c) > 0.0
}

/// Decode the base endpoints `(edge_a, edge_b, ascending_edge)` for `shape = state & 31`.
pub fn base_edges(w: &World, t: u32, state: u8) -> (u8, u8, Option<u8>) {
    let n = w.grid.neighbors(t).len().max(1) as u8;
    let shape = state & 31;
    if (SLOPE_BASE..SHAPE_COUNT).contains(&shape) {
        let up_e = (shape - SLOPE_BASE) % n;
        let down_e = opposite_edge(w, t, up_e);
        (down_e, up_e, Some(up_e))
    } else {
        let (a, b) = FLAT_PAIRS[(shape as usize).min(FLAT_PAIRS.len() - 1)];
        let a = a % n;
        let mut b = b % n;
        if a == b {
            b = (a + 1) % n;
        }
        (a, b, None)
    }
}

/// Adjacent rail connections around `(t, k)`: returns `(edge, dy)` where `dy` is `-1`, `0`, or `+1`.
pub fn neighbor_rails(w: &World, t: u32, k: i32) -> [Option<(u8, i8)>; 6] {
    let mut out = [None; 6];
    let nb = w.grid.neighbors(t);
    let layers = w.spec().layers;
    let open_above = k + 1 < layers && !w.get(t, k + 1).is_solid();
    for (i, &nt) in nb.iter().enumerate() {
        if !w.is_loaded(nt) {
            continue;
        }
        if open_above && k + 1 < layers && is_rail(w.get(nt, k + 1)) {
            out[i] = Some((i as u8, 1));
        } else if is_rail(w.get(nt, k)) {
            out[i] = Some((i as u8, 0));
        } else if k > 0 && !w.get(nt, k).is_solid() && is_rail(w.get(nt, k - 1)) {
            out[i] = Some((i as u8, -1));
        }
    }
    out
}

/// Alternate junction branch edge for a plain `TRACK_RAIL` at `(t, k)` if 3+ rails meet here.
pub fn junction_branch(w: &World, t: u32, k: i32, state: u8) -> Option<u8> {
    let (a, b, slope) = base_edges(w, t, state);
    if slope.is_some() {
        return None;
    }
    let nbs = neighbor_rails(w, t, k);
    let mut best: Option<u8> = None;
    for (e, _) in nbs.into_iter().flatten() {
        if e != a && e != b {
            best = Some(e);
            break;
        }
    }
    best
}

/// Active rail endpoints `(edge_a, edge_b, ascending_edge)` accounting for junction switching.
pub fn active_edges(w: &World, t: u32, k: i32, state: u8) -> (u8, u8, Option<u8>) {
    let (a, b, slope) = base_edges(w, t, state);
    if state & SWITCHED != 0
        && slope.is_none()
        && let Some(alt) = junction_branch(w, t, k, state)
    {
        // keep the end that makes a curve with the branch, not a hairpin
        let keep = if sharp(w, t, a, alt) && !sharp(w, t, b, alt) { b } else { a };
        return (keep, alt, None);
    }
    (a, b, slope)
}

/// Next rail cell `(next_tile, next_layer)` reached by leaving `(t, k)` across `exit_edge`.
pub fn step_across(w: &World, t: u32, k: i32, exit_edge: u8, ascending: Option<u8>) -> Option<(u32, i32)> {
    let nb = w.grid.neighbors(t);
    let nt = *nb.get(exit_edge as usize)?;
    if !w.is_loaded(nt) {
        return Some((nt, if ascending == Some(exit_edge) { k + 1 } else { k }));
    }
    let layers = w.spec().layers;
    if ascending == Some(exit_edge) {
        if k + 1 < layers && is_rail(w.get(nt, k + 1)) {
            return Some((nt, k + 1));
        }
        if is_rail(w.get(nt, k)) {
            return Some((nt, k));
        }
        return None;
    }
    if is_rail(w.get(nt, k)) {
        return Some((nt, k));
    }
    if k > 0 && is_rail(w.get(nt, k - 1)) {
        return Some((nt, k - 1));
    }
    if k + 1 < layers && is_rail(w.get(nt, k + 1)) {
        return Some((nt, k + 1));
    }
    None
}

/// Choose the initial rail state when placed at `(t, k)` from player position `from`.
pub fn place_state(w: &World, t: u32, k: i32, from: Vec3) -> u8 {
    let nbs = neighbor_rails(w, t, k);
    let mut conns: [(u8, i8); 6] = [(0, 0); 6];
    let mut count = 0usize;
    for item in nbs.into_iter().flatten() {
        conns[count] = item;
        count += 1;
    }
    // Ascending slope if any neighbor rail is one layer higher.
    if let Some(&(up_e, _)) = conns[..count].iter().find(|&&(_, dy)| dy == 1) {
        return slope_shape(up_e);
    }
    if count >= 2 {
        // Pick the gentlest pair (most nearly opposite edges = straightest track).
        // If even that pair would turn back on itself, run straight from the
        // neighbour that already points here instead.
        let c = w.grid.center(t);
        let nb = w.grid.neighbors(t);
        let mut best = (conns[0].0, conns[1].0);
        let mut best_dot = 2.0f32;
        for i in 0..count {
            let da = (w.grid.center(nb[conns[i].0 as usize]) - c).normalize_or_zero();
            for j in (i + 1)..count {
                let db = (w.grid.center(nb[conns[j].0 as usize]) - c).normalize_or_zero();
                let d = da.dot(db);
                if d < best_dot {
                    best_dot = d;
                    best = (conns[i].0, conns[j].0);
                }
            }
        }
        if !sharp(w, t, best.0, best.1) {
            return flat_shape(best.0, best.1);
        }
        let pointing = conns[..count].iter().map(|&(e, _)| e).find(|&e| {
            let nt = nb[e as usize];
            let v = w.voxel(nt, k);
            let back = edge_to(w, nt, t);
            is_rail(v.block()) && back.is_some_and(|back| {
                let (a, b, _) = base_edges(w, nt, v.state());
                a == back || b == back
            })
        });
        let e = pointing.unwrap_or(conns[0].0);
        return flat_shape(e, opposite_edge(w, t, e));
    }
    if count == 1 {
        let e = conns[0].0;
        let opp = opposite_edge(w, t, e);
        return flat_shape(e, opp);
    }
    let toward = w.facing_edge(t, from);
    let opp = opposite_edge(w, t, toward);
    flat_shape(toward, opp)
}

/// Count how many endpoints of the rail at `(t, k)` already connect to a neighboring rail.
fn connected_endpoints(w: &World, t: u32, k: i32, state: u8) -> (usize, Option<u8>) {
    let (a, b, slope) = base_edges(w, t, state);
    let nbs = neighbor_rails(w, t, k);
    let has = |e: u8| nbs.into_iter().flatten().any(|(ne, _)| ne == e);
    let ha = has(a);
    let hb = has(b);
    let _ = slope;
    match (ha, hb) {
        (true, true) => (2, None),
        (true, false) => (1, Some(a)),
        (false, true) => (1, Some(b)),
        (false, false) => (0, None),
    }
}

/// After placing a rail at `(t, k)`, bend or slope open-ended neighbor rails to join it cleanly.
pub fn join_neighbors(w: &mut World, t: u32, k: i32) {
    let nb = w.grid.neighbors(t);
    let layers = w.spec().layers;
    for &nt in nb.iter() {
        if !w.is_loaded(nt) {
            continue;
        }
        let Some(back_e) = edge_to(w, nt, t) else { continue };
        // 1. Level neighbor rail at (nt, k): bend its open end to meet `t`.
        let v0 = w.voxel(nt, k);
        if is_rail(v0.block()) {
            let (a, b, slope) = base_edges(w, nt, v0.state());
            if slope.is_none() && back_e != a && back_e != b {
                let (conn_n, kept) = connected_endpoints(w, nt, k, v0.state());
                let other = kept.unwrap_or_else(|| opposite_edge(w, nt, back_e));
                if conn_n <= 1 && !sharp(w, nt, back_e, other) {
                    let new_shape = flat_shape(back_e, other);
                    let new_state = (v0.state() & SWITCHED) | new_shape;
                    if new_state != v0.state() {
                        w.set_edit(nt, k, Voxel::new(v0.block(), new_state));
                    }
                }
            }
        }
        // 2. Lower neighbor rail at (nt, k - 1): slope it up toward `t` if headroom is clear.
        if k > 0 && k < layers && !w.get(nt, k).is_solid() {
            let vd = w.voxel(nt, k - 1);
            if is_rail(vd.block()) {
                let (a, b, slope) = base_edges(w, nt, vd.state());
                if slope.is_none() {
                    let (conn_n, _) = connected_endpoints(w, nt, k - 1, vd.state());
                    if conn_n <= 1 || back_e == a || back_e == b {
                        let new_shape = slope_shape(back_e);
                        w.set_edit(nt, k - 1, Voxel::new(vd.block(), new_shape));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::{Grid, PlanetSpec};
    use crate::world::{DETECTOR_RAIL, POWERED_RAIL, TRACK_RAIL};

    fn flat_world() -> World {
        World::flat(Grid::new(PlanetSpec::default_size()), 50)
    }

    #[test]
    fn rail_joins_all_six_directions_curves_and_slopes() {
        let mut w = flat_world();
        let c = w.grid.locate(Vec3::Y);
        let nb = w.grid.neighbors(c);
        assert_eq!(nb.len(), 6);
        // Test straight line along each of the 6 hex directions.
        for e in 0..6u8 {
            let n1 = nb[e as usize];
            let opp = opposite_edge(&w, c, e);
            let n2 = nb[opp as usize];
            w.set_edit(n1, 51, Voxel::new(TRACK_RAIL, flat_shape(0, 3)));
            w.set_edit(n2, 51, Voxel::new(TRACK_RAIL, flat_shape(0, 3)));
            let s = place_state(&w, c, 51, w.grid.center(n1));
            let (a, b, slope) = base_edges(&w, c, s);
            assert_eq!(slope, None);
            assert!(
                (a == e && b == opp) || (a == opp && b == e),
                "direction {e} expected ({e}, {opp}), got ({a}, {b})"
            );
            w.set_edit(n1, 51, super::super::AIR);
            w.set_edit(n2, 51, super::super::AIR);
        }
        // Test gentle 120-degree curve joining on placement.
        let (e0, e1) = (0u8, 2u8);
        w.set_edit(nb[e0 as usize], 51, Voxel::new(TRACK_RAIL, 0));
        w.set_edit(nb[e1 as usize], 51, Voxel::new(TRACK_RAIL, 0));
        let sc = place_state(&w, c, 51, w.grid.center(c));
        assert_eq!(base_edges(&w, c, sc), (e0, e1, None));
        w.set_edit(c, 51, Voxel::new(TRACK_RAIL, sc));
        join_neighbors(&mut w, c, 51);
        // Neighbor on e0 should have joined back to c.
        let back0 = edge_to(&w, nb[e0 as usize], c).unwrap();
        let (na, nb_e, _) = base_edges(&w, nb[e0 as usize], w.voxel(nb[e0 as usize], 51).state());
        assert!(na == back0 || nb_e == back0, "neighbor rail must auto-join back to curve");

        // Test ascending slope auto-joining when placing a rail one layer higher.
        let mut w2 = flat_world();
        let n0 = nb[0];
        let s_lo = place_state(&w2, c, 51, w2.grid.center(n0));
        w2.set_edit(c, 51, Voxel::new(TRACK_RAIL, s_lo));
        w2.set_edit(n0, 51, super::super::STONE);
        let s_hi = place_state(&w2, n0, 52, w2.grid.center(c));
        w2.set_edit(n0, 52, Voxel::new(TRACK_RAIL, s_hi));
        join_neighbors(&mut w2, n0, 52);
        let (_, _, slope) = base_edges(&w2, c, w2.voxel(c, 51).state());
        assert_eq!(slope, Some(0), "lower rail must auto-slope up toward upper rail");
        assert_eq!(step_across(&w2, c, 51, 0, slope), Some((n0, 52)));
    }

    #[test]
    fn junction_switches_branch_when_bit_set_and_validates_states() {
        let mut w = flat_world();
        let c = w.grid.locate(Vec3::Y);
        let nb = w.grid.neighbors(c);
        // Main line (0 <-> 3) with side branch on edge 1.
        for &e in &[0usize, 1, 3] {
            w.set_edit(nb[e], 51, Voxel::new(TRACK_RAIL, 0));
        }
        let s = place_state(&w, c, 51, w.grid.center(c));
        w.set_edit(c, 51, Voxel::new(TRACK_RAIL, s));
        assert_eq!(active_edges(&w, c, 51, s), (0, 3, None));
        assert_eq!(junction_branch(&w, c, 51, s), Some(1));
        let switched = s | SWITCHED;
        // the branch on edge 1 curves off from edge 3; from edge 0 it would turn back
        assert_eq!(active_edges(&w, c, 51, switched), (3, 1, None));
        // Validation rejects out-of-range shapes and SWITCHED on powered/detector rails.
        assert!(valid_state(TRACK_RAIL, switched));
        assert!(!valid_state(POWERED_RAIL, switched));
        assert!(!valid_state(DETECTOR_RAIL, switched));
        assert!(!valid_state(TRACK_RAIL, SHAPE_COUNT));
    }

    #[test]
    fn rails_laid_in_any_order_never_turn_back_on_themselves() {
        let w0 = flat_world();
        let c = w0.grid.locate(Vec3::Y);
        // a patch of tiles round the centre
        let mut patch = vec![c];
        for _ in 0..2 {
            let more: Vec<u32> = patch.iter().flat_map(|&t| w0.grid.neighbors(t).to_vec()).collect();
            for t in more {
                if !patch.contains(&t) {
                    patch.push(t);
                }
            }
        }
        for seed in 0..40u64 {
            let mut w = flat_world();
            let mut order = patch.clone();
            for i in (1..order.len()).rev() {
                let j = (crate::noise::splitmix(seed * 977 + i as u64) % (i as u64 + 1)) as usize;
                order.swap(i, j);
            }
            for &t in order.iter().take(8 + (seed % 10) as usize) {
                let s = place_state(&w, t, 51, w.grid.center(c));
                w.set_edit(t, 51, Voxel::new(TRACK_RAIL, s));
                join_neighbors(&mut w, t, 51);
                for &u in &patch {
                    let v = w.voxel(u, 51);
                    if is_rail(v.block()) {
                        let (a, b, _) = base_edges(&w, u, v.state());
                        assert!(!sharp(&w, u, a, b), "seed {seed}: rail at {u} turns back ({a}, {b})");
                    }
                }
            }
        }
    }

    #[test]
    fn a_ring_laid_from_above_closes_into_a_loop() {
        let mut w = flat_world();
        let c = w.grid.locate(Vec3::Y);
        let nb = w.grid.neighbors(c).to_vec();
        for &t in &nb {
            let s = place_state(&w, t, 51, w.grid.center(t));
            w.set_edit(t, 51, Voxel::new(TRACK_RAIL, s));
            join_neighbors(&mut w, t, 51);
        }
        for &t in &nb {
            let (a, b, _) = base_edges(&w, t, w.voxel(t, 51).state());
            let ends = [w.grid.neighbors(t)[a as usize], w.grid.neighbors(t)[b as usize]];
            assert!(ends.iter().all(|e| nb.contains(e)), "rail at {t} leaves the ring");
        }
    }
}
