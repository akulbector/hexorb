//! Tests of creature movement, fighting and spawning.
use super::spawn::{MAX_HOSTILE, MAX_MOBS};
use super::*;
use crate::planet::Grid;

#[test]
fn mobs_walk_with_gravity_and_stalker_hits_player() {
    let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let mut mobs = Mobs::new(3);
    let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
    let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
    let (e1, _) = tangent_frame(pd);
    let near = Quat::from_axis_angle(pd.cross(e1).normalize(), 6.0 / world.spec().r_sea) * pd;
    mobs.spawn(&world, Kind::Gloomstalker, near, 55.0);
    mobs.spawn(&world, Kind::Mossback, near, 53.0);
    let mut hits = 0;
    for _ in 0..600 {
        for e in mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0) {
            if matches!(e, MobEvent::HitPlayer { .. }) {
                hits += 1;
            }
        }
    }
    assert_eq!(mobs.list.len(), 2);
    for m in &mobs.list {
        assert!(m.body.on_ground, "{:?} landed", m.state.kind);
        assert!((m.body.y - 51.0).abs() < 0.05, "{:?} stands on the floor at {}", m.state.kind, m.body.y);
    }
    assert!(hits >= 3, "stalker hit the player {hits} times");
    // hitting a mob enough kills it
    assert!(mobs.hit(0, 18.0, pd));
    let ev = mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0);
    assert!(ev.iter().any(|e| matches!(e, MobEvent::Died { .. })));
    assert_eq!(mobs.list.len(), 1);
}

#[test]
fn a_wind_up_comes_before_every_strike_and_stepping_back_dodges_it() {
    let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
    let (e1, _) = tangent_frame(pd);
    let at = |d: f32| Quat::from_axis_angle(pd.cross(e1).normalize(), d / world.spec().r_sea) * pd;
    let attack = Kind::Gloomstalker.def().attack;
    for dodge in [false, true] {
        let mut mobs = Mobs::new(4);
        mobs.spawn(&world, Kind::Gloomstalker, at(1.0), 51.01);
        let mut player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        let (mut wound_up, mut hits, mut steps) = (false, 0, 0);
        while hits == 0 && steps < 120 {
            steps += 1;
            let ev = mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0);
            hits += ev.iter().filter(|e| matches!(e, MobEvent::HitPlayer { .. })).count();
            let charge = mobs.list[0].state.charge;
            if charge > 0. && !wound_up {
                wound_up = true;
                assert_eq!(hits, 0, "no strike before the wind-up");
                if dodge {
                    player = Body::new(&world, at(-2.0), 51.0001, 0.3, 1.8);
                }
            }
            assert!(charge < 1.0);
            if wound_up && charge == 0. {
                break;
            }
        }
        assert!(wound_up, "the stalker wound up");
        if dodge {
            assert_eq!(hits, 0, "stepping back during the wind-up dodges the strike");
        } else {
            assert_eq!(hits, 1);
            assert!(steps as f32 / 60. >= attack.windup, "the strike came after the wind-up");
        }
    }
}

#[test]
fn stalker_chases_the_nearest_of_two_players() {
    let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let mut mobs = Mobs::new(5);
    let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
    let (e1, e2) = tangent_frame(pd);
    let rot = |axis: Vec3, d: f32| Quat::from_axis_angle(pd.cross(axis).normalize(), d / world.spec().r_sea) * pd;
    let far = Body::new(&world, rot(e2, 15.0), 51.0001, 0.3, 1.8);
    let near = Body::new(&world, rot(e1, 4.0), 51.0001, 0.3, 1.8);
    mobs.spawn(&world, Kind::Gloomstalker, pd, 51.01);
    let mut targets = Vec::new();
    for _ in 0..400 {
        for e in mobs.update_safe(&world, &[&far, &near], &[], -pd, &Spawning::OFF, 1.0 / 60.0) {
            if let MobEvent::HitPlayer { target, .. } = e {
                targets.push(target);
            }
        }
    }
    assert!(!targets.is_empty() && targets.iter().all(|&t| t == 1), "hits went to {targets:?}");
    assert!(mobs.list[0].id >= 1);
}

#[test]
fn respawn_safety_clears_and_calms_stalkers() {
    let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let mut mobs = Mobs::new(7);
    let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
    let (e1, e2) = tangent_frame(pd);
    let rot = |axis: Vec3, d: f32| Quat::from_axis_angle(pd.cross(axis).normalize(), d / world.spec().r_sea) * pd;
    let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
    mobs.spawn(&world, Kind::Gloomstalker, rot(e1, 3.0), 51.01);
    mobs.spawn(&world, Kind::Gloomstalker, rot(e2, 20.0), 51.01);
    mobs.spawn(&world, Kind::Gloomstalker, rot(e1, 45.0), 51.01);
    mobs.spawn(&world, Kind::Mossback, rot(e2, 4.0), 51.01);
    // just respawned: the two near stalkers go, the far one and the mossback stay
    let mut safe = SAFE_TIME;
    let dt = 1.0 / 60.0;
    mobs.update_safe(&world, &[&player], &[safe], -pd, &Spawning::ALL, dt);
    assert_eq!(mobs.hostile_count(), 1, "near stalkers removed");
    assert_eq!(mobs.list.len(), 2);
    // a stalker that walks up during the hidden part does not attack
    mobs.spawn(&world, Kind::Gloomstalker, rot(e2, 2.0), 51.01);
    let mut hits = 0;
    let mut spawned_near = 0;
    while safe > 0.0 {
        safe -= dt;
        if safe < SAFE_TIME - SAFE_HIDDEN {
            // the hidden part is over; put a stalker right next to the player
            if mobs.hostile_count() < 2 {
                mobs.spawn(&world, Kind::Gloomstalker, rot(e2, 2.0), 51.01);
            }
        }
        let n = mobs.list.len();
        let ev = mobs.update_safe(&world, &[&player], &[safe], -pd, &Spawning::ALL, dt);
        if mobs.list.len() > n {
            spawned_near += mobs.list[n..].iter().filter(|m| m.state.kind.hostile()).count();
        }
        for e in ev {
            if matches!(e, MobEvent::HitPlayer { .. }) {
                if safe > SAFE_TIME - SAFE_HIDDEN {
                    panic!("hit during the hidden part, {safe:.2} s of safety left");
                }
                hits += 1;
            }
        }
    }
    assert_eq!(spawned_near, 0, "no stalkers spawned during safety");
    assert!(hits > 0, "after the hidden part stalkers fight again");
}

#[test]
fn spawning_respects_day_night_and_caps() {
    let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    for t in 0..world.spec().tile_count() as u32 {
        world.set_raw(t, 50, world::GRASS);
    }
    let pd = Vec3::new(-0.4, 0.2, 0.9).normalize();
    let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
    let sun_up = pd;
    let mut mobs = Mobs::new(11);
    for _ in 0..(60 * 40) {
        mobs.update_safe(&world, &[&player], &[], sun_up, &Spawning::ALL, 1.0 / 60.0);
        assert!(mobs.list.len() <= MAX_MOBS);
    }
    assert_eq!(mobs.list.len(), MAX_MOBS - MAX_HOSTILE);
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..=64 {
        let mut sample = Mobs::new(seed);
        sample.try_spawn(&world, &player, sun_up, &Spawning::ALL, false, false);
        for m in sample.list {
            seen.insert(m.state.kind.net_kind());
        }
    }
    for &kind in Kind::ALL
        .iter()
        .filter(|k| k.def().habitat == Habitat::DayGrass && (k.def().biomes.is_empty() || k.def().biomes.contains(&world::biomes::MEADOW)))
    {
        assert!(seen.contains(&kind.net_kind()), "no {kind:?} on grass");
    }
    assert_eq!(mobs.hostile_count(), 0, "no stalkers by day");
    for _ in 0..(60 * 40) {
        mobs.update_safe(&world, &[&player], &[], -sun_up, &Spawning::ALL, 1.0 / 60.0);
        assert!(mobs.list.len() <= MAX_MOBS);
        assert!(mobs.hostile_count() <= MAX_HOSTILE);
    }
    assert!(mobs.hostile_count() > 0, "no stalkers at night");
}

#[test]
fn overlapping_animals_select_the_body_nearest_the_crosshair_ray() {
    let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
    let spec = world.spec();
    let up = Vec3::Y;
    let (e1, e2) = tangent_frame(up);
    let eye_dir = (up - e1 * (2.5 / spec.r_sea)).normalize();
    let eye = eye_dir * spec.radius(52.62);

    // Cow slightly closer along the ray and offset left; horse slightly behind and offset right, both overlapping one tile.
    let cow_dir = (up - e1 * (0.15 / spec.r_sea) - e2 * (0.28 / spec.r_sea)).normalize();
    let horse_dir = (up + e1 * (0.15 / spec.r_sea) + e2 * (0.28 / spec.r_sea)).normalize();
    let mut mobs = Mobs::new(1);
    let cow = mobs.spawn(&world, Kind::Cow, cow_dir, 51.0);
    let horse = mobs.spawn(&world, Kind::Horse, horse_dir, 51.0);

    // Aiming at the horse's body picks the horse even though the cow is closer along the ray.
    let horse_mid = mobs.list[horse].body.world_at(spec, 1.1);
    let aim_horse = (horse_mid - eye).normalize();
    assert_eq!(mobs.ray_hit(&world, 0.0, eye, aim_horse, 6.0).map(|(i, _)| i), Some(horse));

    // Aiming at the cow's body picks the cow.
    let cow_mid = mobs.list[cow].body.world_at(spec, 0.7);
    let aim_cow = (cow_mid - eye).normalize();
    assert_eq!(mobs.ray_hit(&world, 0.0, eye, aim_cow, 6.0).map(|(i, _)| i), Some(cow));
}

#[test]
fn stilljaw_hears_running_and_thrown_items_but_ignores_quiet_steps() {
    let w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 24);
    let dir = w.grid.center(100);
    let mut player = Body::new(&w, w.spec().along(dir, 0., 5.), 25., 0.3, 1.8);
    let mut mobs = Mobs::new(9);
    let i = mobs.spawn(&w, Kind::Stilljaw, dir, 25.);
    let step = |a: &mut Mobs, p: &Body| {
        a.update_safe(&w, &[p], &[0.], -dir, &Spawning::OFF, 1./60.);
    };
    player.vel = crate::planet::tangent_frame(player.dir).0 * 1.25;
    step(&mut mobs,&player);
    assert!(mobs.list[i].body.vel.length() < 0.1);
    player.vel *= 4.;
    step(&mut mobs,&player);
    assert!(mobs.list[i].state.heading.dot(toward(dir, player.dir)) > 0.9);
    mobs.vibrations.push((w.spec().along(dir, std::f32::consts::PI, 4.),25.));
    step(&mut mobs,&player);
    assert!(mobs.list[i].state.heading.dot(toward(dir, player.dir)) < -0.9);
}
