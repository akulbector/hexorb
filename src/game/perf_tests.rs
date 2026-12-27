//! Per-frame CPU cost measurements for recently added gameplay systems on a
//! Standard planet: signal circuits with a clock, tamed/wild creatures with a
//! ridden horse, arrows in flight, and experience motes.

use super::*;
use crate::defs::shots::Shot;
use crate::world::{Voxel, REPEATER, SIGNAL_TORCH, WIRE, WIRE_LIT};
use std::time::Instant;

fn standard_game() -> Game {
    let grid = Grid::new(planet::PlanetSize::STANDARD.spec());
    let mut g = Game::new(World::flat(grid, 50), GameOpts { smoke: true });
    let up = g.player.up();
    g.player = Player::new(&g.realm.world, up, 51.01);
    g
}

fn measure_frames(frames: usize, mut step: impl FnMut(usize)) -> (f64, f64) {
    let mut sum_ms = 0.0f64;
    let mut worst_ms = 0.0f64;
    for f in 0..frames {
        let t0 = Instant::now();
        step(f);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        sum_ms += ms;
        if ms > worst_ms {
            worst_ms = ms;
        }
    }
    (sum_ms / frames as f64, worst_ms)
}

#[test]
fn recent_systems_stay_within_frame_budget_on_standard_world() {
    // 1. 200 lit wire cells driven by a running torch/repeater clock.
    let mut g = standard_game();
    let k = 51;
    let a = g.player.body.tile;
    let nb_a = g.realm.world.grid.neighbors(a);
    let cl = signal::line(&g.realm.world, a, nb_a[0], 3);
    let (rep, d) = (cl[1], cl[2]);
    let beside = |w: &World, u: u32, v: u32, not: &[u32]| -> u32 {
        let nb = w.grid.neighbors(v);
        *w.grid.neighbors(u).iter().find(|n| nb.contains(n) && !not.contains(n)).unwrap()
    };
    let c = beside(&g.realm.world, a, rep, &[]);
    let e = beside(&g.realm.world, c, d, &[rep]);
    let torch_in = g.realm.world.grid.neighbors(a).iter().position(|&n| n == rep).unwrap() as u8;
    let rep_out = g.realm.world.grid.neighbors(rep).iter().position(|&n| n == a).unwrap() as u8;
    g.realm.world.set_edit(a, k, Voxel::new(SIGNAL_TORCH, torch_in));
    g.realm.world.set_edit(rep, k, Voxel::new(REPEATER, rep_out | (3 << 3)));
    for t in [c, e, d] {
        g.realm.world.set_edit(t, k, WIRE);
    }
    // Spread 200 connected wire cells around the clock in a compact 200-cell patch
    // fed by the clock (like a real base contraption) plus repeaters so all 200 stay powered.
    let mut wire_cells = Vec::new();
    let mut used = HashSet::from([a, rep, c, e, d]);
    let mut frontier = VecDeque::new();
    for &n in nb_a.iter() {
        if used.insert(n) {
            g.realm.world.set_edit(n, k, WIRE);
            wire_cells.push(n);
            frontier.push_back((n, 1u8));
        }
    }
    while wire_cells.len() < 200 {
        let Some((cur, dist)) = frontier.pop_front() else { break };
        for &n in g.realm.world.grid.neighbors(cur).iter() {
            if wire_cells.len() >= 200 {
                break;
            }
            if !used.insert(n) {
                continue;
            }
            if dist >= 10 {
                let face = g.realm.world.grid.neighbors(cur).iter().position(|&x| x == n).unwrap() as u8;
                // Place a repeater on `n` pointing outward if possible, else wire.
                let next_out = g.realm.world.grid.neighbors(n).iter().copied().find(|x| !used.contains(x));
                if let Some(nn) = next_out {
                    let f_out = g.realm.world.grid.neighbors(n).iter().position(|&x| x == nn).unwrap() as u8;
                    g.realm.world.set_edit(n, k, Voxel::new(REPEATER, f_out));
                    let _ = face;
                    used.insert(nn);
                    g.realm.world.set_edit(nn, k, WIRE);
                    wire_cells.push(nn);
                    frontier.push_back((nn, 1));
                }
            } else {
                g.realm.world.set_edit(n, k, WIRE);
                wire_cells.push(n);
                frontier.push_back((n, dist + 1));
            }
        }
    }
    assert_eq!(wire_cells.len(), 200);
    // Warm up so pulses propagate down all 200 wires.
    let mut max_lit = 0usize;
    let mut min_lit = usize::MAX;
    for _ in 0..240 {
        g.step_signals();
        g.realm.world.update_light(world::light::STEP_BUDGET);
        let lit = wire_cells.iter().filter(|&&t| g.realm.world.get(t, k) == WIRE_LIT).count();
        max_lit = max_lit.max(lit);
        min_lit = min_lit.min(lit);
    }
    assert!(max_lit >= 90 && min_lit < max_lit, "clock must oscillate wires (min_lit={min_lit}, max_lit={max_lit})");
    g.realm.world.changed.clear();
    let mut dirty_cells = 0usize;
    let mut remeshed = 0usize;
    let mut min_run_lit = usize::MAX;
    let mut max_run_lit = 0usize;
    let mut touched = HashSet::new();
    let mut wire_sim_ms = 0.0f64;
    let mut wire_mesh_ms = 0.0f64;
    let (wire_avg, wire_worst) = measure_frames(180, |_| {
        let t0 = Instant::now();
        g.step_signals();
        g.realm.world.update_light(world::light::STEP_BUDGET);
        wire_sim_ms += t0.elapsed().as_secs_f64() * 1000.0;
        touched.clear();
        for &(t, y) in &g.realm.world.changed {
            if let Some(ck) = ChunkKey::of_cell(&g.realm.world, t, y) {
                touched.insert(ck);
            }
        }
        dirty_cells += g.realm.world.changed.len();
        g.realm.world.changed.clear();
        let t1 = Instant::now();
        for &ck in &touched {
            let _ = mesh::mesh_chunk_mode(&g.realm.world, ck, MeshMode::Full);
            remeshed += 1;
        }
        wire_mesh_ms += t1.elapsed().as_secs_f64() * 1000.0;
        let lit = wire_cells.iter().filter(|&&t| g.realm.world.get(t, k) == WIRE_LIT).count();
        min_run_lit = min_run_lit.min(lit);
        max_run_lit = max_run_lit.max(lit);
    });
    let wire_sim_avg = wire_sim_ms / 180.0;
    let wire_mesh_avg = wire_mesh_ms / 180.0;
    assert!(dirty_cells > 200, "clock must keep toggling wires during measurement (changed={dirty_cells})");
    assert!(
        dirty_cells <= 4500 && remeshed <= 65,
        "wire fall-off must settle without bounce edits (changed={dirty_cells}, remeshed={remeshed})"
    );

    // 2. 30 tamed and wild creatures with a horse ridden.
    let mut g = standard_game();
    let up = g.player.up();
    let (tx, tz) = planet::tangent_frame(up);
    let key = mobs::owner_key("");
    let horse_i = g.realm.mobs.spawn(&g.realm.world, Kind::Horse, up, 51.01);
    g.realm.mobs.list[horse_i].state.bond = mobs::Bond { owner: Some(key), saddle: true, ..Default::default() };
    g.target_mob = Some(horse_i);
    assert!(g.board_mount());
    let kinds = [Kind::Horse, Kind::Dog, Kind::Cat, Kind::Cow, Kind::Sheep, Kind::Pig, Kind::Chicken, Kind::Mossback];
    for idx in 1..30 {
        let ang = idx as f32 * 0.42;
        let rad = 0.015 + (idx % 5) as f32 * 0.004;
        let dir = (up + (tx * ang.cos() + tz * ang.sin()) * rad).normalize();
        let kind = kinds[idx % kinds.len()];
        let mi = g.realm.mobs.spawn(&g.realm.world, kind, dir, 51.01);
        if idx < 15 {
            g.realm.mobs.list[mi].state.bond.owner = Some(key);
        }
    }
    assert_eq!(g.realm.mobs.list.len(), 30);
    let ride_in = Input { forward: 1.0, ..Input::none() };
    for _ in 0..20 {
        g.step_riding_mount(&ride_in, STEP);
        g.update_mobs(STEP, false);
    }
    let (mobs_sim_avg, mobs_sim_worst) = measure_frames(180, |_| {
        g.step_riding_mount(&ride_in, STEP);
        g.update_mobs(STEP, false);
    });
    let (mobs_mesh_avg, mobs_mesh_worst) = measure_frames(180, |_| {
        g.mesh_figures();
    });

    // 3. 20 arrows in flight.
    let mut g = standard_game();
    let eye = g.player.eye_world(g.realm.world.spec());
    let up = g.player.up();
    let (tx, tz) = planet::tangent_frame(up);
    let fire_20 = |g: &mut Game| {
        g.realm.shots.list.clear();
        for idx in 0..20 {
            let ang = idx as f32 * std::f32::consts::TAU / 20.0;
            let aim = (up * 0.85 + (tx * ang.cos() + tz * ang.sin()) * 0.52).normalize();
            let kind = match idx % 3 {
                0 => Shot::Arrow,
                1 => Shot::FireArrow,
                _ => Shot::GlowArrow,
            };
            g.realm.shots.fire(g.realm.world.spec(), kind, eye + up * 4.0, aim, 1.0, shots::Owner::Player(0));
        }
    };
    fire_20(&mut g);
    let mut verts = Vec::with_capacity(4096);
    let (arrows_avg, arrows_worst) = measure_frames(180, |f| {
        if f % 30 == 0 {
            fire_20(&mut g);
        }
        g.update_shots(STEP);
        verts.clear();
        g.realm.shots.mesh(g.realm.world.spec(), &mut verts);
        let _ = g.realm.shots.lights();
    });

    // 4. 50 experience motes.
    let mut g = standard_game();
    let up = g.player.up();
    let (tx, tz) = planet::tangent_frame(up);
    let base = g.player.body.world_at(g.realm.world.spec(), 0.8);
    for idx in 0..50 {
        let ang = idx as f32 * 0.25;
        let d = 9.0 + (idx % 5) as f32 * 0.5;
        let p = (base + (tx * ang.cos() + tz * ang.sin()) * d).normalize() * base.length();
        g.realm.motes.give(p, experience::Source::Hunt);
    }
    let (motes_avg, motes_worst) = measure_frames(180, |_| {
        g.collect_motes(STEP);
        verts.clear();
        g.realm.motes.mesh(g.realm.world.spec(), g.time, &mut verts);
    });

    println!(
        "Standard perf: wire200 sim={wire_sim_avg:.3}ms mesh={wire_mesh_avg:.3}ms total={wire_avg:.3}ms worst={wire_worst:.3}ms (lit={min_run_lit}..{max_run_lit}, changed={dirty_cells}, remeshed={remeshed}); \
         mobs30+horse sim={mobs_sim_avg:.3}ms (worst {mobs_sim_worst:.3}) mesh={mobs_mesh_avg:.3}ms (worst {mobs_mesh_worst:.3}); \
         arrows20 avg={arrows_avg:.3}ms worst={arrows_worst:.3}ms; \
         motes50 avg={motes_avg:.3}ms worst={motes_worst:.3}ms"
    );
    // On an idle machine each system is well under 0.30 ms/frame (~0.11, 0.06, 0.01, 0.004 ms);
    // allow slack here for parallel `cargo test` CPU contention while still catching regressions.
    assert!(wire_avg < 2.0, "200 lit wires regressed: {wire_avg:.3} ms (sim {wire_sim_avg:.3} + mesh {wire_mesh_avg:.3})");
    assert!(mobs_sim_avg + mobs_mesh_avg < 2.0, "30 creatures + ridden horse regressed: {:.3} ms (sim {mobs_sim_avg:.3} + mesh {mobs_mesh_avg:.3})", mobs_sim_avg + mobs_mesh_avg);
    assert!(arrows_avg < 1.0, "20 arrows regressed: {arrows_avg:.3} ms");
    assert!(motes_avg < 1.0, "50 motes regressed: {motes_avg:.3} ms");
}

#[test]
fn sea_systems_stay_within_frame_budget_on_standard_world() {
    let grid = Grid::new(planet::PlanetSize::STANDARD.spec());
    let mut w = World::flat(grid, 42);
    let sea = w.spec().sea_level;
    let center = w.grid.locate(Vec3::Y);
    // Build a lively ocean patch with kelp forest, coral reef, vents, and schooling fish.
    let ring: Vec<u32> = w.grid.ring(center, 10);
    for (idx, &t) in ring.iter().enumerate() {
        for k in 43..=sea {
            w.set_raw(t, k, world::WATER);
        }
        if idx % 3 == 0 {
            for k in 43..=45 {
                w.set_raw(t, k, world::KELP);
            }
        } else if idx % 3 == 1 {
            let coral = [world::CORAL_ROSE, world::CORAL_AMBER, world::CORAL_TEAL][idx % 3];
            w.set_raw(t, 43, coral);
        } else if idx % 9 == 2 {
            w.set_raw(t, 42, world::BRINE_VENT);
        }
    }
    let mut g = Game::new(w, GameOpts { smoke: true });
    let up = g.realm.world.grid.center(center);
    g.player = Player::new(&g.realm.world, up, sea as f32 - 3.0);
    let (tx, tz) = planet::tangent_frame(up);
    for idx in 0..16 {
        let ang = idx as f32 * std::f32::consts::TAU / 16.0;
        let d = (up + (tx * ang.cos() + tz * ang.sin()) * (5.0 / g.realm.world.spec().r_sea)).normalize();
        g.realm.mobs.spawn(&g.realm.world, Kind::ShoalFin, d, sea as f32 - 2.5);
    }
    for (idx, kind) in [Kind::InkSquid, Kind::SandTurtle, Kind::TideRunner, Kind::TrenchMaw].into_iter().enumerate() {
        let ang = idx as f32 * std::f32::consts::FRAC_PI_2;
        let d = (up + (tx * ang.cos() + tz * ang.sin()) * (8.0 / g.realm.world.spec().r_sea)).normalize();
        g.realm.mobs.spawn(&g.realm.world, kind, d, sea as f32 - 3.5);
    }
    for _ in 0..20 {
        g.update_mobs(STEP, false);
    }
    let eye = g.player.eye_world(g.realm.world.spec());
    let (sea_avg, sea_worst) = measure_frames(180, |_| {
        g.update_mobs(STEP, false);
        g.mesh_figures();
        g.particles.emit_ambient_embers(&g.realm.world, eye, center, crate::settings::ParticleAmount::Full);
        g.particles.update(&g.realm.world, STEP, crate::settings::ParticleAmount::Full);
        g.realm.world.tick_blocks(&[up]);
    });
    println!("Standard sea perf (kelp+coral+20 sea mobs+bubbles): avg={sea_avg:.3}ms worst={sea_worst:.3}ms");
    assert!(sea_avg < 1.5, "sea systems regressed: {sea_avg:.3} ms");
}

#[test]
fn storm_systems_stay_within_frame_budget_on_standard_world() {
    let mut g = standard_game();
    g.realm.weather.set_forced_storm();
    let up = g.player.up();
    let eye = g.player.eye_world(g.realm.world.spec());
    let tile = g.player.body.tile;
    let lw = g.local_weather();
    // Fill particle pool with heavy storm rain and trigger a live lightning bolt.
    for _ in 0..40 {
        g.particles.emit_weather_local(&g.realm.world, eye, tile, &lw, crate::settings::ParticleAmount::Full);
        g.particles.update(&g.realm.world, STEP, crate::settings::ParticleAmount::Full);
    }
    let _ = g.trigger_lightning(tile);
    assert!(g.particles.len() >= 200, "storm should have many particles ({})", g.particles.len());
    let mut bolt_verts = Vec::with_capacity(512);
    let (storm_avg, storm_worst) = measure_frames(180, |f| {
        if f % 20 == 0 {
            let _ = g.trigger_lightning(tile);
        }
        let lw = g.local_weather();
        let _ = g.local_haze(&lw, up);
        g.step_storm(false, STEP);
        g.particles.emit_weather_local(&g.realm.world, eye, tile, &lw, crate::settings::ParticleAmount::Full);
        g.particles.update(&g.realm.world, STEP, crate::settings::ParticleAmount::Full);
        g.particles.build_instances(&g.realm.world);
        bolt_verts.clear();
        g.storm.mesh_bolts(&mut bolt_verts);
    });
    println!(
        "Standard storm perf ({} particles + bolt + regional weather): avg={storm_avg:.3}ms worst={storm_worst:.3}ms",
        g.particles.len()
    );
    assert!(storm_avg < 1.5, "storm systems regressed: {storm_avg:.3} ms");
}

#[test]
fn rail_and_cart_systems_stay_within_frame_budget_on_standard_world() {
    let mut g = standard_game();
    let start = g.player.body.tile;
    let east = planet::tangent_frame(g.realm.world.grid.center(start)).0;
    // Build a 200-cell connected closed-style rail corridor across the Standard world.
    let mut line = Vec::with_capacity(200);
    let mut visited = std::collections::HashSet::with_capacity(256);
    let mut cur = start;
    line.push(cur);
    visited.insert(cur);
    let mut heading = east;
    while line.len() < 200 {
        let c = g.realm.world.grid.center(cur);
        let next = g.realm.world.grid.neighbors(cur).iter().copied()
            .filter(|t| !visited.contains(t))
            .max_by(|&a, &b| {
                let da = (g.realm.world.grid.center(a) - c).normalize_or_zero().dot(heading);
                let db = (g.realm.world.grid.center(b) - c).normalize_or_zero().dot(heading);
                da.total_cmp(&db)
            });
        let Some(nt) = next else { break };
        heading = (g.realm.world.grid.center(nt) - c).reject_from_normalized(g.realm.world.grid.center(nt)).normalize_or(heading);
        line.push(nt);
        visited.insert(nt);
        cur = nt;
    }
    assert_eq!(line.len(), 200, "built 200 connected rail cells");
    for (i, &t) in line.iter().enumerate() {
        let prev = if i > 0 { g.realm.world.grid.center(line[i - 1]) } else { g.realm.world.grid.center(t) - east * 0.1 };
        let s = crate::world::rail::place_state(&g.realm.world, t, 51, prev);
        let blk = match i % 20 {
            0 => world::POWERED_RAIL_LIT,
            10 => world::DETECTOR_RAIL,
            _ => world::TRACK_RAIL,
        };
        g.realm.world.set_edit(t, 51, world::Voxel::new(blk, s));
        crate::world::rail::join_neighbors(&mut g.realm.world, t, 51);
    }
    // Spawn 10 moving carts (mix of Ride, Crate, Fuel) spaced along the 200-cell rail line.
    for k in 0..10 {
        let idx = k * 18 + 2;
        let t = line[idx];
        let dir_fwd = (g.realm.world.grid.center(line[idx + 1]) - g.realm.world.grid.center(t)).normalize();
        let kind = match k % 3 {
            0 => crate::game::cart::CartKind::Ride,
            1 => crate::game::cart::CartKind::Crate,
            _ => crate::game::cart::CartKind::Fuel,
        };
        let id = g.realm.carts.spawn(&g.realm.world, kind, g.realm.world.grid.center(t), 51.08, dir_fwd);
        let c = g.realm.carts.by_id_mut(id).unwrap();
        c.speed = 7.0;
        if kind == crate::game::cart::CartKind::Fuel {
            c.fuel = 60.0;
        }
    }
    assert_eq!(g.realm.carts.list.len(), 10);
    let mut cart_verts = Vec::with_capacity(4096);
    let (rail_avg, rail_worst) = measure_frames(180, |_| {
        g.update_carts(STEP);
        cart_verts.clear();
        g.realm.carts.mesh(g.realm.world.spec(), &mut cart_verts);
    });
    println!("Standard rail+cart perf (200 rails + 10 moving carts): avg={rail_avg:.3}ms worst={rail_worst:.3}ms");
    assert!(rail_avg < 1.0, "200 rails + 10 carts regressed: {rail_avg:.3} ms");
}
