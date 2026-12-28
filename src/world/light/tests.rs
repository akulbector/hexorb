use super::*;
use crate::planet::{Grid, PlanetSpec};
use crate::world::{stream::make_region, regiongen::GenCtx, Cell, World, AIR, LAMP, LEAVES, STONE, WATER};
use glam::Vec3;

fn small() -> Grid {
    Grid::new(PlanetSpec::new(40))
}

/// Light of every cell of the loaded regions worked out the plain way, all
/// regions at once, brightest first: the answer the incremental code must
/// reach.
fn reference(w: &World) -> Vec<(Cell, Light)> {
    let layers = w.spec().layers;
    let cells: Vec<Cell> = w.loaded_regions().flat_map(|r| w.grid.region_geo(r).map(|g| g.tiles.clone()).unwrap_or_default()).flat_map(|t| (0..layers).map(move |k| t as Cell * layers as Cell + k as Cell)).collect();
    let mut value: std::collections::HashMap<Cell, Light> = cells.iter().map(|&c| (c, 0)).collect();
    for ch in 0..2 {
        let get = |l: Light| if ch == 0 { sky(l) } else { block(l) };
        let put = |l: Light, v: u8| if ch == 0 { pack(v, block(l)) } else { pack(sky(l), v) };
        let mut buckets: Vec<Vec<Cell>> = vec![Vec::new(); 16];
        for &c in &cells {
            let (t, k) = w.cell_of(c);
            let v = get(source(w.voxel(t, k), k == layers - 1));
            if v > 0 {
                let e = value.get_mut(&c).unwrap();
                *e = put(*e, v);
                buckets[v as usize].push(c);
            }
        }
        for level in (1..16).rev() {
            while let Some(c) = buckets[level].pop() {
                let here = get(value[&c]);
                if here as usize != level {
                    continue;
                }
                let (t, k) = w.cell_of(c);
                let mut nbrs: Vec<(u32, i32, bool)> = w.grid.neighbors(t).into_iter().map(|n| (n, k, false)).collect();
                nbrs.extend([(t, k - 1, true), (t, k + 1, false)]);
                for (n, nk, down) in nbrs {
                    let Some(&cur) = value.get(&(n as Cell * layers as Cell + nk as Cell)) else { continue };
                    if nk < 0 || nk >= layers {
                        continue;
                    }
                    let cand = get(spread(put(0, here), w.get(n, nk).def(), down));
                    if cand > get(cur) {
                        let i = n as Cell * layers as Cell + nk as Cell;
                        value.insert(i, put(cur, cand));
                        buckets[cand as usize].push(i);
                    }
                }
            }
        }
    }
    let mut out: Vec<(Cell, Light)> = value.into_iter().collect();
    out.sort_unstable();
    out
}

fn stored(w: &World) -> Vec<(Cell, Light)> {
    let mut out: Vec<(Cell, Light)> = reference(w).into_iter().map(|(c, _)| (c, w.light(w.cell_of(c).0, w.cell_of(c).1))).collect();
    out.sort_unstable();
    out
}

fn assert_matches_reference(w: &World) {
    let want = reference(w);
    let got = stored(w);
    let wrong: Vec<_> = want.iter().zip(&got).filter(|(a, b)| a != b).take(5).map(|(a, b)| (w.cell_of(a.0), a.1, b.1)).collect();
    assert!(wrong.is_empty(), "cells (tile, layer), wanted, stored: {wrong:?}");
}

/// A stone world on the small planet with its surface at layer 50.
fn stone() -> World {
    let mut w = World::flat(small(), 50);
    w.relight();
    w
}

fn pentagon(w: &World) -> u32 {
    w.tiles().find(|&t| w.grid.is_pentagon(t)).unwrap()
}

#[test]
fn lamp_light_falls_off_one_level_per_step_around_hexagons_and_pentagons() {
    let mut w = stone();
    for t in [w.grid.locate(Vec3::new(0.3, 0.8, 0.2).normalize()), pentagon(&w)] {
        for p in w.grid.ring(t, 4) {
            w.set_edit(p, 40, AIR);
        }
        w.set_edit(t, 40, LAMP);
        w.settle_light();
        assert_eq!(w.block_light(t, 40), 15);
        let ring1 = w.grid.neighbors(t);
        assert_eq!(ring1.len(), if w.grid.is_pentagon(t) { 5 } else { 6 });
        assert!(ring1.iter().all(|&n| w.block_light(n, 40) == 14));
        for (d, p) in w.grid.ring(t, 4).into_iter().enumerate().skip(1) {
            let steps = (1..=4).find(|&r| w.grid.ring(t, r).contains(&p)).unwrap();
            assert_eq!(w.block_light(p, 40), 15 - steps as u8, "tile {d}");
        }
        // sealed in rock: no sky light reaches it, and the rock around stays dark
        assert_eq!(w.sky_light(ring1[0], 40), 0);
        assert_eq!(w.light(ring1[0], 42), 0);
        assert_eq!(w.block_light(t, 41), 0, "rock above the lamp");
    }
    assert_matches_reference(&w);
}

#[test]
fn sky_light_falls_through_open_columns_and_dims_in_leaves_and_water() {
    let mut w = stone();
    let t = w.grid.locate(Vec3::new(-0.5, 0.2, 0.8).normalize());
    assert_eq!(w.sky_light(t, 51), 15);
    assert_eq!(w.sky_light(t, 50), 0);
    // a shaft down to layer 30 is open sky all the way down
    for k in 30..=50 {
        w.set_edit(t, k, AIR);
    }
    w.settle_light();
    assert!((30..=50).all(|k| w.sky_light(t, k) == 15));
    // the cells beside its bottom get it one level down
    for k in 30..=31 {
        w.set_edit(w.grid.neighbors(t)[0], k, AIR);
    }
    w.settle_light();
    assert_eq!(w.sky_light(w.grid.neighbors(t)[0], 30), 14);
    // leaves (dim 1) and water (dim 1) take two levels for each block
    let u = w.grid.locate(Vec3::new(0.5, 0.2, 0.8).normalize());
    for p in w.grid.ring(u, 2) {
        w.set_edit(p, 53, LEAVES);
        w.set_edit(p, 52, LEAVES);
    }
    w.settle_light();
    assert_eq!((w.sky_light(u, 53), w.sky_light(u, 52)), (13, 11));
    // under the canopy more light comes in from the open sky around it than through it
    assert_eq!(w.sky_light(u, 51), 12);
    let pool = w.grid.locate(Vec3::new(0.6, -0.3, 0.6).normalize());
    for k in 45..=50 {
        w.set_edit(pool, k, WATER);
    }
    w.settle_light();
    assert_eq!(w.sky_light(pool, 50), 13);
    assert_eq!(w.sky_light(pool, 48), 9);
    assert_matches_reference(&w);
}

#[test]
fn removing_a_lamp_or_a_roof_leaves_nothing_stale() {
    let mut w = stone();
    let t = w.grid.locate(Vec3::new(0.1, -0.9, 0.3).normalize());
    let room = w.grid.ring(t, 3);
    for &p in &room {
        for k in 44..=46 {
            w.set_edit(p, k, AIR);
        }
    }
    w.set_edit(t, 44, LAMP);
    w.settle_light();
    assert!(w.block_light(room[room.len() - 1], 45) > 0);
    w.set_edit(t, 44, AIR);
    w.settle_light();
    assert!(room.iter().all(|&p| (44..=46).all(|k| w.light(p, k) == 0)), "no light left behind");
    // open the roof: the room fills with sky light with no dark cells left
    for k in 47..=50 {
        w.set_edit(t, k, AIR);
    }
    w.settle_light();
    assert_eq!(w.sky_light(t, 44), 15);
    assert!(room.iter().all(|&p| (44..=46).all(|k| w.sky_light(p, k) > 10)));
    assert_matches_reference(&w);
    // and close it again: dark once more
    w.set_edit(t, 50, STONE);
    w.settle_light();
    assert!(room.iter().all(|&p| (44..=46).all(|k| w.light(p, k) == 0)));
    assert_matches_reference(&w);
}

#[test]
fn a_big_change_spreads_over_steps_within_the_budget() {
    let mut w = stone();
    let t = w.grid.locate(Vec3::new(0.7, 0.7, 0.1).normalize());
    let hall = w.grid.ring(t, 20);
    for &p in &hall {
        for k in 30..=49 {
            w.set_edit(p, k, AIR);
        }
    }
    w.settle_light();
    for &p in &hall {
        w.set_edit(p, 50, AIR);
    }
    let mut steps = 0;
    while w.light_pending() > 0 {
        assert!(w.update_light(STEP_BUDGET) <= STEP_BUDGET);
        steps += 1;
        assert!(steps < 100);
    }
    assert!(steps > 1, "the roof's light took {steps} step");
    assert_matches_reference(&w);
}

#[test]
fn random_edits_end_where_a_fresh_start_does() {
    let mut w = stone();
    let center = w.grid.locate(Vec3::new(-0.2, 0.4, -0.9).normalize());
    let area = w.grid.ring(center, 6);
    let blocks = [AIR, AIR, AIR, STONE, LAMP, LEAVES, WATER, crate::world::FENCE];
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for i in 0..1500 {
        let t = area[next(area.len())];
        let k = 38 + next(14) as i32;
        w.set_raw(t, k, blocks[next(blocks.len())]);
        if i % 7 == 0 {
            w.update_light(next(400));
        }
    }
    w.settle_light();
    assert_matches_reference(&w);
}

/// Regions 0 and 1 of the small planet share a border.
fn pair() -> (World, GenCtx, usize, usize) {
    let w = World::unloaded(small(), 5);
    let ctx = GenCtx::new(&w.grid, w.seed);
    let geo = crate::planet::RegionGeo::build(&w.grid.lat, 0);
    let b = geo.tiles.iter().flat_map(|&t| geo.tile(t).unwrap().nbr).map(Grid::region_of).find(|&r| r != 0 && r < w.grid.region_count()).unwrap();
    (w, ctx, 0, b)
}

fn install(w: &mut World, ctx: &GenCtx, r: usize) {
    let (r, region, geo) = make_region(ctx, r, &w.region_edits(r));
    w.install_region(r, region, geo);
    w.settle_light();
}

#[test]
fn borders_light_the_same_in_either_load_order_and_after_unloading() {
    let (mut ab, ctx, a, b) = pair();
    // a lamp in a cave near the border lights the region next door
    install(&mut ab, &ctx, a);
    install(&mut ab, &ctx, b);
    let edge = ab.grid.region_geo(a).unwrap().tiles.iter().copied().find(|&t| ab.grid.neighbors(t).iter().any(|&n| Grid::region_of(n) == b)).unwrap();
    let k = 20;
    for p in ab.grid.ring(edge, 3) {
        ab.set_edit(p, k, AIR);
    }
    ab.set_edit(edge, k, LAMP);
    ab.settle_light();
    let across = ab.grid.neighbors(edge).into_iter().find(|&n| Grid::region_of(n) == b).unwrap();
    assert_eq!(ab.block_light(across, k), 14);
    let (mut ba, ..) = pair();
    for (i, v) in ab.region_edits(a).into_iter().chain(ab.region_edits(b)) {
        ba.edits.insert(i, v);
    }
    install(&mut ba, &ctx, b);
    install(&mut ba, &ctx, a);
    assert_eq!(stored(&ab), stored(&ba));
    assert_matches_reference(&ab);
    // with region a gone, b's light is as if a had never loaded
    ab.unload_region(a);
    ab.settle_light();
    assert_eq!(ab.block_light(across, k), 0);
    let (mut alone, ..) = pair();
    for (i, v) in ab.region_edits(b) {
        alone.edits.insert(i, v);
    }
    install(&mut alone, &ctx, b);
    assert_eq!(stored(&ab), stored(&alone));
    install(&mut ab, &ctx, a);
    assert_eq!(stored(&ab), stored(&ba));
}

#[test]
fn a_generated_region_keeps_its_light_small() {
    let (w, ctx, a, _) = pair();
    let (_, region, _) = make_region(&ctx, a, &w.region_edits(a));
    let bytes = region.light.bytes();
    let dense = crate::planet::SLOTS * w.spec().layers as usize;
    assert!(bytes * 2 < dense, "{bytes} bytes against {dense} for a byte per cell");
}

#[test]
fn glimmer_ore_glows_faintly_into_a_cave_without_being_drawn_self_lit() {
    let mut w = stone();
    let t = w.grid.locate(Vec3::new(0.3, 0.8, 0.2).normalize());
    let n = w.grid.neighbors(t)[0];
    w.set_edit(n, 40, AIR);
    w.set_edit(t, 40, crate::world::ORE);
    w.settle_light();
    assert_eq!(w.block_light(n, 40), crate::world::ORE.def().light - 1);
    assert!(w.block_light(n, 40) < HOSTILE_DARK, "too faint to keep hostiles away");
    assert!(!crate::world::ORE.coarse_emissive() && LAMP.coarse_emissive());
}

#[test]
fn more_lit_combwicks_give_more_light_and_put_out_they_give_none() {
    use crate::world::{Voxel, COMBWICK, COMBWICK_LIT};
    let mut w = stone();
    let t = w.grid.locate(Vec3::new(0.1, -0.9, 0.4).normalize());
    for p in w.grid.ring(t, 3) {
        w.set_edit(p, 40, AIR);
    }
    let mut seen = Vec::new();
    for state in 0..4 {
        w.set_edit(t, 40, Voxel::new(COMBWICK_LIT, state));
        w.settle_light();
        seen.push(w.block_light(t, 40));
        assert_eq!(w.block_light(w.grid.neighbors(t)[0], 40), seen[state as usize] - 1);
    }
    assert_eq!(seen, [3, 6, 9, 12]);
    assert_matches_reference(&w);
    w.set_edit(t, 40, Voxel::new(COMBWICK, 3));
    w.settle_light();
    assert_eq!(w.block_light(t, 40), 0);
    assert_matches_reference(&w);
}

#[test]
fn glass_tintglass_and_sheerpanes_let_sky_and_lamp_light_through() {
    use crate::world::{BLACK_SHEERPANE, GLASS, GOLD_TINTGLASS, SHEERPANE};
    let mut w = stone();
    for (dir, b) in [(Vec3::X, GLASS), (Vec3::Y, GOLD_TINTGLASS), (Vec3::Z, SHEERPANE), (Vec3::NEG_X, BLACK_SHEERPANE)] {
        let t = w.grid.locate(dir);
        // a pane over a shaft keeps the sky light below at full strength
        for k in 44..50 {
            w.set_edit(t, k, AIR);
        }
        w.set_edit(t, 50, b);
        w.settle_light();
        assert_eq!(w.sky_light(t, 44), 15, "{}", b.name());
        // lamp light loses only the usual level passing into it
        let n = w.grid.neighbors(t)[0];
        w.set_edit(n, 44, LAMP);
        w.set_edit(t, 44, b);
        w.settle_light();
        assert_eq!(w.block_light(t, 44), 14, "{}", b.name());
    }
    assert_matches_reference(&w);
}

#[test]
fn unloading_a_region_drops_its_pending_light_without_burning_budget() {
    let (mut w, ctx, a, b) = pair();
    install(&mut w, &ctx, a);
    install(&mut w, &ctx, b);
    let edge = w.grid.region_geo(a).unwrap().tiles.iter().copied().find(|&t| w.grid.neighbors(t).iter().any(|&n| Grid::region_of(n) == b)).unwrap();
    for p in w.grid.ring(edge, 2) {
        w.set_edit(p, 24, AIR);
    }
    w.set_edit(edge, 24, LAMP);
    assert!(w.light_pending() > 0);
    w.unload_region(a);
    let used = w.update_light(64);
    assert!(used <= 64);
    w.settle_light();
    assert_matches_reference(&w);
}
