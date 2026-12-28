use super::*;
use crate::planet::Grid;

/// Walk (not fly) in a straight line on a flat planet starting on a
/// pentagon and check that we come back to the start.
#[test]
fn walk_around_planet_returns_to_start() {
    let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let tile_count = world.spec().tile_count() as u32;
    let pent = (0..tile_count).find(|&t| world.grid.is_pentagon(t)).unwrap();
    let start = world.grid.center(pent);
    let mut p = Player::new(&world, start, 51.0001);
    // head toward another pentagon so the path crosses several of them
    let other = (0..tile_count)
        .filter(|&t| t != pent && world.grid.is_pentagon(t))
        .min_by(|&a, &b| {
            let da = world.grid.center(a).angle_between(start);
            let db = world.grid.center(b).angle_between(start);
            da.partial_cmp(&db).unwrap()
        })
        .unwrap();
    let target = world.grid.center(other);
    p.heading = target - start * target.dot(start);
    p.fix_heading();
    let input = Input { forward: 1.0, strafe: 0.0, jump: false, down: false, sprint: false };
    let dt = 1.0 / 60.0;
    let mut travelled = 0.0f32;
    let mut prev = p.up();
    let mut closest = f32::MAX;
    let mut pentagons = std::collections::BTreeSet::new();
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for i in 0..40_000 {
        p.update(&world, &input, dt);
        let up = p.up();
        travelled += prev.angle_between(up);
        prev = up;
        if world.grid.is_pentagon(p.body.tile) {
            pentagons.insert(p.body.tile);
        }
        if i > 60 {
            min_y = min_y.min(p.body.y);
            max_y = max_y.max(p.body.y);
        }
        if travelled > std::f32::consts::PI * 1.5 {
            closest = closest.min(world.spec().blocks_between(up, start));
            if travelled > std::f32::consts::TAU + 0.05 {
                break;
            }
        }
    }
    assert!(travelled > std::f32::consts::TAU, "only travelled {travelled} rad");
    assert!(closest < 0.5, "closest return {closest} blocks");
    assert!(pentagons.len() >= 2, "crossed pentagons {pentagons:?}");
    assert!(min_y > 50.9 && max_y < 51.1, "stayed on the ground: {min_y}..{max_y}");
}

const DT: f32 = 1.0 / 60.0;

fn run(p: &mut Player, world: &World, input: &Input, frames: usize) {
    for _ in 0..frames {
        p.update(world, input, DT);
    }
}

/// Run until `done` holds (then 10 frames more without input), or `frames` pass.
fn run_until(p: &mut Player, world: &World, input: &Input, frames: usize, done: impl Fn(&Player) -> bool) {
    for _ in 0..frames {
        if done(p) {
            run(p, world, &Input::none(), 10);
            return;
        }
        p.update(world, input, DT);
    }
}

fn on_top(layer: f32) -> impl Fn(&Player) -> bool {
    move |p: &Player| p.body.on_ground && (p.body.y - layer).abs() < 0.01
}

fn walk(jump: bool, sprint: bool) -> Input {
    Input { forward: 1.0, strafe: 0.0, jump, down: false, sprint }
}

/// Flat stone to layer 50 with every tile further than `r` rings from
/// the returned tile raised to `top` (inclusive).
fn ledge_world(r: usize, top: i32) -> (World, u32) {
    let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let t0 = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
    let inner = world.grid.ring(t0, r);
    for t in world.grid.ring(t0, r + 12) {
        if !inner.contains(&t) {
            for k in 51..=top {
                world.set_raw(t, k, STONE_T);
            }
        }
    }
    (world, t0)
}

/// A round pool of radius `r` around the returned tile: water from
/// layer 41 up to `water_top`, and the ground around it solid up to
/// `bank_top`.
fn pool_world(r: usize, water_top: i32, bank_top: i32) -> (World, u32) {
    let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40);
    let t0 = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
    let inner = world.grid.ring(t0, r);
    for t in world.grid.ring(t0, r + 8) {
        let pool = inner.contains(&t);
        for k in 41..=55 {
            let b = if pool && k <= water_top {
                crate::world::WATER
            } else if !pool && k <= bank_top {
                STONE_T
            } else {
                crate::world::AIR
            };
            world.set_raw(t, k, b);
        }
    }
    (world, t0)
}

fn dist_from(p: &Player, world: &World, t: u32) -> f32 {
    world.spec().blocks_between(p.up(), world.grid.center(t))
}

#[test]
fn player_does_not_step_up_but_jumps_onto_a_ledge() {
    let (world, t0) = ledge_world(3, 51);
    let start = world.grid.center(t0);
    // walking into a one-block ledge without jumping stops at it
    let mut p = Player::new(&world, start, 51.0001);
    run(&mut p, &world, &walk(false, false), 300);
    assert!(p.body.y < 51.01, "stepped up without a jump: layer {}", p.body.y);
    let stop = dist_from(&p, &world, t0);
    assert!(stop < 4.0);
    // holding Space at the ledge climbs it, walking and sprinting
    for sprint in [false, true] {
        let mut p = Player::new(&world, start, 51.0001);
        run(&mut p, &world, &walk(false, sprint), 120);
        run_until(&mut p, &world, &walk(true, sprint), 60, on_top(52.0001));
        assert!(p.body.y > 51.99 && p.body.on_ground, "sprint {sprint}: not on the ledge, layer {}", p.body.y);
        assert!(dist_from(&p, &world, t0) > 3.2);
    }
    // one tap of Space while running at the ledge, at any distance
    // up to about a block before it
    for sprint in [false, true] {
        for lead in 0..12 {
            let mut p = Player::new(&world, start, 51.0001);
            let mut jumped = false;
            for _ in 0..400 {
                let d = dist_from(&p, &world, t0);
                // the walk without jumping stopped at `stop`
                let tap = !jumped && d > stop - 0.02 - (11 - lead) as f32 * 0.1;
                jumped |= tap;
                p.update(&world, &walk(tap, sprint), DT);
                if p.body.y > 51.99 && p.body.on_ground {
                    break;
                }
                assert!(dist_from(&p, &world, t0) < 6.0, "sprint {sprint}, lead {lead}: ran past the ledge");
            }
            assert!(p.body.y > 51.99, "sprint {sprint}, lead {lead}: tap jump did not clear the ledge, layer {}", p.body.y);
        }
    }
}

#[test]
fn two_high_wall_blocks_the_player() {
    let (world, t0) = ledge_world(3, 52);
    let mut p = Player::new(&world, world.grid.center(t0), 51.0001);
    run(&mut p, &world, &walk(true, true), 400);
    assert!(p.body.y < 52.5, "climbed a two-block wall: layer {}", p.body.y);
    assert!(dist_from(&p, &world, t0) < 3.6);
}

#[test]
fn creatures_still_step_over_a_ledge() {
    let (world, t0) = ledge_world(3, 51);
    let mut b = Body::new(&world, world.grid.center(t0), 51.0001, 0.35, 1.0);
    let heading = tangent_frame(b.dir).0;
    let mut h = heading;
    for _ in 0..300 {
        if b.y > 51.99 && b.on_ground {
            break;
        }
        h = (h - b.dir * h.dot(b.dir)).normalize();
        let q = b.step(&world, Move { wish_vel: h * 2.0, accel: 10.0, gravity: GRAVITY, jump_vy: None, vy_override: None }, DT);
        h = q * h;
    }
    assert!(b.y > 51.99, "creature did not get onto the ledge: layer {}", b.y);
}

#[test]
fn eye_height_changes_smoothly_over_uneven_ground() {
    // rings of ground alternately raised one block
    let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let t0 = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
    let mut prev = vec![t0];
    for r in 1..30 {
        let disc = world.grid.ring(t0, r);
        if (r / 3) % 2 == 1 {
            for &t in disc.iter().filter(|t| !prev.contains(t)) {
                world.set_raw(t, 51, STONE_T);
            }
        }
        prev = disc;
    }
    for sprint in [false, true] {
        let mut p = Player::new(&world, world.grid.center(t0), 51.0001);
        let mut last = p.body.y;
        let mut max_dy = 0.0f32;
        for _ in 0..600 {
            p.update(&world, &walk(true, sprint), DT);
            max_dy = max_dy.max((p.body.y - last).abs());
            last = p.body.y;
        }
        assert!(dist_from(&p, &world, t0) > 12.0, "did not get across the ground");
        assert!(max_dy < 0.2, "eye jumped {max_dy} layers in one frame");
    }
}

/// Swim from the middle of a pool toward its edge holding forward and
/// Space for `secs`; return the player.
fn swim_out(world: &World, t0: u32, secs: f32) -> Player {
    let mut p = Player::new(world, world.grid.center(t0), 44.0);
    run_until(&mut p, world, &walk(true, false), (secs * 60.0) as usize, |p| p.body.on_ground && !p.body.swimming() && p.body.y > 49.9);
    p
}

#[test]
fn swimmer_climbs_out_onto_a_bank_at_water_level() {
    // water surface at 49.88, land top at 50
    let (world, t0) = pool_world(4, 49, 49);
    let p = swim_out(&world, t0, 8.0);
    assert!(!p.body.swimming() && p.body.on_ground && (p.body.y - 50.0).abs() < 0.01, "layer {}", p.body.y);
    assert!(dist_from(&p, &world, t0) > 4.5);
}

#[test]
fn swimmer_climbs_out_onto_a_bank_one_block_above_the_water() {
    let (world, t0) = pool_world(4, 49, 50);
    let p = swim_out(&world, t0, 8.0);
    assert!(!p.body.swimming() && p.body.on_ground && (p.body.y - 51.0).abs() < 0.01, "layer {}", p.body.y);
    assert!(dist_from(&p, &world, t0) > 4.5);
}

#[test]
fn swimmer_cannot_climb_a_two_block_wall() {
    let (world, t0) = pool_world(4, 49, 51);
    let p = swim_out(&world, t0, 8.0);
    assert!(p.body.y < 50.0 && p.body.in_water, "climbed the wall: layer {}", p.body.y);
}

#[test]
fn swimmer_rises_and_floats_at_the_surface_without_bouncing() {
    let (world, t0) = pool_world(12, 49, 49);
    let surface = 49.88;
    let mut p = Player::new(&world, world.grid.center(t0), 42.0);
    let up = Input { forward: 0.0, strafe: 0.0, jump: true, down: false, sprint: false };
    run(&mut p, &world, &up, 240);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for _ in 0..300 {
        p.update(&world, &up, DT);
        assert!(p.body.in_water, "left the water while floating");
        lo = lo.min(p.body.y);
        hi = hi.max(p.body.y);
    }
    assert!(hi - lo < 0.02, "bobbing {lo}..{hi}");
    let eye = p.body.y + EYE;
    assert!(eye > surface + 0.3 && eye < surface + 0.8, "eye at {eye}, surface {surface}");
    // letting go of Space sinks the head under
    run(&mut p, &world, &Input::none(), 120);
    assert!(p.body.y + EYE < surface - 0.5);
}

#[test]
fn space_in_shallow_water_jumps() {
    // one block of water on the floor, land one block higher around it
    let (world, t0) = pool_world(4, 41, 41);
    let mut p = Player::new(&world, world.grid.center(t0), 41.0001);
    run(&mut p, &world, &Input::none(), 30);
    assert!(p.body.on_ground && p.body.in_water);
    let up = Input { forward: 0.0, strafe: 0.0, jump: true, down: false, sprint: false };
    let mut top = 0.0f32;
    for _ in 0..30 {
        p.update(&world, &up, DT);
        top = top.max(p.body.y);
    }
    assert!(top > 42.1, "jump from shallow water reached only {top}");
    // and walking out onto the bank with Space held works
    let mut p = Player::new(&world, world.grid.center(t0), 41.0001);
    run_until(&mut p, &world, &walk(true, false), 300, on_top(42.0001));
    assert!((p.body.y - 42.0).abs() < 0.01 && p.body.on_ground, "layer {}", p.body.y);
}
#[test]
fn tint_only_when_the_eye_is_under_the_surface() {
    use crate::world::{eye_fluid, water_flow, LAVA, WATER};
    let (mut world, t0) = pool_world(4, 41, 41);
    let mut p = Player::new(&world, world.grid.center(t0), 41.0001);
    let eye_of = |p: &Player| p.body.y + EYE;
    // toes to waist in water (one source block, surface at 41.88)
    run(&mut p, &world, &Input::none(), 10);
    assert!(p.body.in_water);
    assert_eq!(eye_fluid(&world, t0, eye_of(&p), None), None);
    // chest deep in flowing water that only half fills the eye's block
    world.set_raw(t0, 42, water_flow(4));
    assert!(eye_of(&p) > 42.0 && eye_of(&p) < 43.0);
    assert_eq!(eye_fluid(&world, t0, eye_of(&p), None), None);
    // full water over the head
    world.set_raw(t0, 42, WATER);
    world.set_raw(t0, 43, WATER);
    assert_eq!(eye_fluid(&world, t0, eye_of(&p), None), Some(false));
    // right at the surface the previous state holds, so no flicker
    world.set_raw(t0, 43, crate::world::AIR);
    let surface = 42.88;
    for e in [surface - 0.01, surface + 0.01] {
        assert_eq!(eye_fluid(&world, t0, e, None), None);
        assert_eq!(eye_fluid(&world, t0, e, Some(false)), Some(false));
    }
    assert_eq!(eye_fluid(&world, t0, surface + 0.05, Some(false)), None);
    assert_eq!(eye_fluid(&world, t0, surface - 0.05, None), Some(false));
    // lava over the eye
    world.set_raw(t0, 42, LAVA);
    assert_eq!(eye_fluid(&world, t0, 42.5, None), Some(true));
    assert_eq!(eye_fluid(&world, t0, 42.95, None), None);
}

const STONE_T: crate::world::Block = crate::world::STONE;

#[test]
fn closed_rails_block_jump_and_step_but_open_gates_clear_the_column() {
    let mut w=World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()),50);
    let dir=w.grid.center(100);
    let b=Body::new(&w,dir,51.01,0.3,1.);
    for rail in [crate::world::FENCE,crate::world::GATE] {
        w.set_edit(100,51,rail);
        assert!(b.overlaps(&w,dir,100,51.01));
        assert!(b.overlaps(&w,dir,100,52.32));
    }
    w.set_edit(100,51,crate::world::Voxel::new(crate::world::GATE,1));
    assert!(!b.overlaps(&w,dir,100,51.01));
}

#[test]
fn pitch_and_sprint_control_swimming_and_drag_slows_idle_motion(){
    let (world,t)=pool_world(12,53,53);
    let swim=|pitch,sprint|{
        let mut p=Player::new(&world,world.grid.center(t),46.);
        p.pitch=pitch;
        p.body.update_fluid(&world);
        run(&mut p,&world,&walk(false,sprint),60);
        p
    };
    let mut level=swim(0.,false);
    assert!(level.body.vel.length()<4.3);
    assert!(swim(0.,true).body.vel.length() > level.body.vel.length() * 1.2);
    assert!(swim(1.,false).body.y>47.);
    assert!(swim(-1.,false).body.y<45.);
    run(&mut level,&world,&Input::none(),60);
    assert!(level.body.vel.length()<0.1);
    assert!((45. ..46.).contains(&level.body.y));
}

#[test]
fn survival_player_climbs_up_holds_and_descends_ladders_and_ropes() {
    use crate::world::{Climb, Voxel, LADDER, ROPE};
    let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 50);
    let t = w.grid.locate(Vec3::new(0.2, 0.8, 0.5).normalize());
    let wall = w.grid.neighbors(t)[0];
    for k in 51..=56 {
        w.set_edit(wall, k, STONE_T);
        w.set_edit(t, k, Voxel::new(LADDER, 1));
    }
    let mut p = Player::new(&w, w.grid.center(t), 51.01);
    assert!(!p.flying && p.body.on_climb(&w));
    // Space climbs up the ladder.
    let up_in = Input { jump: true, ..Input::none() };
    run(&mut p, &w, &up_in, 70);
    assert!(p.body.y > 54.5, "did not climb ladder: y={}", p.body.y);
    // Releasing keys holds position on the ladder without falling.
    let held_y = p.body.y;
    run(&mut p, &w, &Input::none(), 40);
    assert!((p.body.y - held_y).abs() < 0.05, "slipped off ladder: {held_y} -> {}", p.body.y);
    // Shift descends smoothly.
    let down_in = Input { down: true, ..Input::none() };
    run(&mut p, &w, &down_in, 40);
    assert!(p.body.y < held_y - 1.5, "did not descend: {held_y} -> {}", p.body.y);
    // Hanging rope works the same way and arrests a fall.
    let rt = w.grid.neighbors(t)[2];
    w.set_edit(rt, 58, STONE_T);
    for k in (52..=57).rev() {
        assert!(w.holds_climb(rt, k, Climb::Hang, 0));
        w.set_edit(rt, k, Voxel::new(ROPE, 0));
    }
    let mut rp = Player::new(&w, w.grid.center(rt), 53.0);
    rp.body.vy = -24.0;
    run(&mut rp, &w, &Input::none(), 2);
    assert!(rp.body.vy.abs() < 0.1, "rope must stop fall velocity, got {}", rp.body.vy);
    run(&mut rp, &w, &up_in, 40);
    assert!(rp.body.y > 55.0, "did not climb rope: y={}", rp.body.y);
}

#[test]
fn a_player_climbs_a_rigpole_and_stands_on_a_rigplank() {
    use crate::world::{Voxel, RIGPLANK, RIGPOLE};
    let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 50);
    let t = w.grid.locate(Vec3::new(0.2, 0.8, 0.5).normalize());
    for k in 51..=59 {
        w.set_edit(t, k, RIGPOLE);
    }
    let mut p = Player::new(&w, w.grid.center(t), 51.01);
    assert!(p.body.on_climb(&w), "a rigpole is climbed from inside its column");
    run(&mut p, &w, &Input { jump: true, ..Input::none() }, 80);
    assert!(p.body.y > 54.5, "did not climb the rigpole: y={}", p.body.y);
    let held_y = p.body.y;
    run(&mut p, &w, &Input::none(), 40);
    assert!((p.body.y - held_y).abs() < 0.05, "slipped down the rigpole");
    // a rigplank beside the top holds a player up
    let side = w.grid.neighbors(t)[0];
    assert!(w.can_place(side, 55, Voxel::new(RIGPLANK, 1)));
    w.set_edit(side, 55, Voxel::new(RIGPLANK, 1));
    let mut q = Player::new(&w, w.grid.center(side), 56.5);
    run(&mut q, &w, &Input::none(), 90);
    assert!(q.body.on_ground && (q.body.y - 56.0).abs() < 0.05, "stands on the rigplank: y={}", q.body.y);
}

#[test]
fn shift_on_the_lip_of_a_shaft_takes_hold_of_the_rope_in_it() {
    use crate::world::{Voxel, AIR, ROPE};
    let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 50);
    let lip = w.grid.locate(Vec3::new(0.2, 0.8, 0.5).normalize());
    let shaft = w.grid.neighbors(lip)[0];
    for k in 40..=50 {
        w.set_edit(shaft, k, AIR);
    }
    for k in 44..=50 {
        w.set_edit(shaft, k, Voxel::new(ROPE, 0));
    }
    let down = Input { down: true, ..Input::none() };
    // Standing back from the edge, away from the shaft, still reaches the rope.
    let away = (w.grid.center(lip) * 2. - w.grid.center(shaft)).normalize();
    let mut p = Player::new(&w, w.grid.center(lip).lerp(away, 0.25).normalize(), 51.01);
    run(&mut p, &w, &Input::none(), 10);
    assert!(p.body.on_ground && !p.body.on_climb(&w));
    run(&mut p, &w, &down, 90);
    assert_eq!(p.body.tile, shaft);
    assert!(p.body.y < 49., "did not go down the rope: y={}", p.body.y);
    assert!(p.body.on_climb(&w));
    // A rope two columns away is out of reach.
    let from_shaft = |n: u32| w.grid.center(n).dot(w.grid.center(shaft));
    let far = w.grid.neighbors(lip).iter().copied().min_by(|&a, &b| from_shaft(a).total_cmp(&from_shaft(b))).unwrap();
    let mut q = Player::new(&w, w.grid.center(far), 51.01);
    run(&mut q, &w, &down, 30);
    assert_eq!(q.body.tile, far);
    assert!((q.body.y - 51.0).abs() < 0.05);
}

#[test]
fn player_walks_smoothly_up_slabs_and_steps_without_jumping() {
    use crate::world::{Voxel, BRICK_STEP, PLANK_SLAB, STONE_SLAB};
    let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 50);
    let t0 = w.grid.locate(Vec3::new(0.2, 0.8, 0.5).normalize());
    let heading = tangent_frame(w.grid.center(t0)).0;
    // Build a 3-tile sequence along `heading`: lower slab -> full block -> upper slab at +1 -> full at +1.
    let mut path = vec![t0];
    for _ in 0..5 {
        let cur = *path.last().unwrap();
        let next = w
            .grid
            .neighbors(cur)
            .into_iter()
            .max_by(|&a, &b| {
                let da = (w.grid.center(a) - w.grid.center(cur)).dot(heading);
                let db = (w.grid.center(b) - w.grid.center(cur)).dot(heading);
                da.total_cmp(&db)
            })
            .unwrap();
        path.push(next);
    }
    // Tile 1: lower plank slab (top 51.5), Tile 2: full block (top 52.0), Tile 3: brick step facing tile 2 (52.5 -> 53.0), Tile 4: double stone slab (top 53.0).
    w.set_edit(path[1], 51, Voxel::new(PLANK_SLAB, 0));
    w.set_edit(path[2], 51, STONE_T);
    let step_edge = w.facing_edge(path[3], w.grid.center(path[2]));
    w.set_edit(path[3], 51, STONE_T);
    w.set_edit(path[3], 52, Voxel::new(BRICK_STEP, step_edge));
    w.set_edit(path[4], 51, STONE_T);
    w.set_edit(path[4], 52, Voxel::new(STONE_SLAB, 2));
    let mut p = Player::new(&w, w.grid.center(t0), 51.0001);
    p.heading = (w.grid.center(path[4]) - w.grid.center(t0)).reject_from_normalized(p.up()).normalize();
    let mut eye_prev = p.eye_world(w.spec()).length();
    let mut max_eye_jump = 0.0f32;
    let mut saw_half = false;
    for _ in 0..160 {
        let dir_to_goal = (w.grid.center(path[4]) - p.up()).reject_from_normalized(p.up());
        if dir_to_goal.length() > 1e-4 {
            p.heading = dir_to_goal.normalize();
        }
        p.update(&w, &walk(false, false), DT);
        let eye_r = p.eye_world(w.spec()).length();
        max_eye_jump = max_eye_jump.max((eye_r - eye_prev).abs());
        eye_prev = eye_r;
        if (p.body.y - 51.5).abs() < 0.05 || (p.body.y - 52.5).abs() < 0.05 {
            saw_half = true;
        }
    }
    assert!(saw_half, "player should walk across a half-height tread");
    assert!(p.body.y > 52.95, "player should climb 2 full layers via slab + step without jumping, y={}", p.body.y);
    assert!(max_eye_jump < 0.15, "eye height jumped too abruptly on half-step: {max_eye_jump}");
}

#[test]
fn sprint_extends_jumps_and_speeds_up_ground_and_flight() {
    let world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
    let trial = |sprint, flying| {
        let mut p = Player::new(&world, world.grid.center(500), if flying { 55. } else { 51. });
        p.flying = flying;
        run(&mut p, &world, &walk(false, sprint), 60);
        let speed = p.body.vel.length();
        let start = p.body.dir;
        p.update(&world, &walk(true, sprint), DT);
        run(&mut p, &world, &walk(false, sprint), 26);
        (speed, (p.body.dir - start).length())
    };
    let (walk, short) = trial(false, false);
    let (run, long) = trial(true, false);
    assert!((run / walk - 1.3).abs() < 0.01 && long > short * 1.2);
    assert!(trial(true, true).0 > trial(false, true).0);
}

#[test]
fn a_sailwing_glide_sinks_slowly_carries_forward_and_dives_faster() {
    let world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
    // drop from layer 90 for two seconds, holding Space and forward
    let fall = |can_glide, pitch| {
        let mut p = Player::new(&world, world.grid.center(500), 90.);
        p.can_glide = can_glide;
        p.pitch = pitch;
        let start = p.body.dir;
        run(&mut p, &world, &walk(true, false), 120);
        (90. - p.body.y, world.spec().blocks_between(start, p.body.dir), p.gliding)
    };
    let (drop, _, gliding) = fall(false, 0.);
    assert!(!gliding && drop > 15., "without a sailwing the player falls: {drop}");
    let (sink, reach, gliding) = fall(true, 0.);
    assert!(gliding && sink < 7. && reach > 10., "a level glide: sank {sink}, went {reach}");
    let (dive_sink, dive_reach, _) = fall(true, -0.6);
    assert!(dive_sink > sink && dive_reach > reach, "a dive: sank {dive_sink}, went {dive_reach}");
    // landing ends the glide
    let mut p = Player::new(&world, world.grid.center(500), 53.);
    p.can_glide = true;
    run_until(&mut p, &world, &walk(true, false), 600, |p| p.body.on_ground);
    assert!(p.body.on_ground && !p.gliding);
}

#[test]
fn player_inside_a_solid_block_is_moved_to_the_nearest_free_spot() {
    let mut world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
    let t = world.grid.locate(Vec3::Y);
    // Build a 3-tall solid trunk around the player's position.
    for k in 51..=53 {
        world.set_raw(t, k, STONE_T);
    }
    let mut p = Player::new(&world, world.grid.center(t), 51.2);
    p.flying = true;
    assert!(p.body.overlaps(&world, p.body.dir, p.body.tile, p.body.y));
    assert!(p.unstuck(&world), "unstuck moves player out of solid block");
    assert!(!p.body.overlaps(&world, p.body.dir, p.body.tile, p.body.y), "player is clear after unstuck");
    assert!(world.spec().blocks_between(world.grid.center(t), p.body.dir) <= 1.5, "moved to an adjacent free tile");

    // Once free, unstuck is a no-op.
    assert!(!p.unstuck(&world));
}
