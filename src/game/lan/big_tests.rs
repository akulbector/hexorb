//! LAN play on the largest planet, which neither side can hold whole: the
//! guest generates its own regions and is sent only the changes in the ones
//! it holds, as it moves.

use super::tests::{host_of, join, step_all, NET_LOCK};
use super::*;
use crate::planet::{Grid, PlanetSize};
use crate::world::stream::{RegionMap, MAX_LOADED};

fn huge_world(dir: Vec3) -> World {
    let mut w = World::unloaded(Grid::new(PlanetSize::by_name("Huge").unwrap().spec()), 5);
    let map = RegionMap::new(&w.grid);
    w.load_near(&map, &[dir], 48.0, 4);
    w
}

/// Step both games and their region streaming until `done`, for at most 60 s.
fn run_until(h: &mut Game, g: &mut Game, what: &str, done: impl Fn(&Game, &Game) -> bool) {
    let t = Instant::now();
    while !done(h, g) {
        assert!(t.elapsed() < Duration::from_secs(60), "timed out waiting for {what}");
        step_all(&mut [&mut *h, &mut *g], 1);
        h.stream_step();
        g.stream_step();
    }
}

fn guest_holds(h: &Game, r: usize) -> bool {
    matches!(&h.role, Role::Host(x) if x.clients.iter().any(|c| c.regions.contains(&(r as u32))))
}

#[test]
fn a_guest_on_the_huge_planet_gets_edits_in_the_regions_it_reaches() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(huge_world(crate::game::first_spawn_dir()));
    let total = h.realm.world.grid.region_count();
    // an edit before the guest joins
    let t0 = h.player.body.tile;
    let k0 = h.realm.world.surface_height(t0) + 3;
    h.realm.world.set_edit(t0, k0, world::BRICK);
    let guest_world = huge_world(h.spawn.0);
    let mut g = join(&mut h, &addr, "Far", guest_world);
    run_until(&mut h, &mut g, "the join", |_, g| matches!(&g.role, Role::Guest(x) if x.in_world_at.is_some()));
    match &g.role {
        Role::Guest(x) => assert!(x.regions_differed == 0 && x.world_check.contains("match the host"), "{}", x.world_check),
        _ => unreachable!(),
    }
    assert_eq!(g.realm.world.get(t0, k0), world::BRICK, "the guest has the host's edit");
    // the guest flies a quarter of the way round the planet
    let up = h.spawn.0;
    let far = up.any_orthogonal_vector().normalize();
    g.player = crate::player::Player::new(&g.realm.world, far, 120.0);
    g.player.flying = true;
    let r_far = Grid::region_of(h.realm.world.grid.locate(far));
    let r_home = Grid::region_of(t0);
    run_until(&mut h, &mut g, "the far region", |h, g| guest_holds(h, r_far) && g.realm.world.region(r_far).is_some());
    // the host keeps both players' regions loaded, the guest only its own
    assert!(h.realm.world.region(r_home).is_some() && h.realm.world.region(r_far).is_some());
    run_until(&mut h, &mut g, "the guest to drop home", |h, _| !guest_holds(h, r_home));
    assert!(g.realm.world.region(r_home).is_none());
    assert!(g.realm.world.loaded_count() <= MAX_LOADED && h.realm.world.loaded_count() < total);
    // an edit in the far region reaches the guest; the one at home goes to nobody
    let tf = h.realm.world.grid.locate(far);
    let kf = h.realm.world.surface_height(tf) + 3;
    h.realm.world.set_edit(tf, kf, world::LAMP);
    h.realm.world.set_edit(t0, k0, world::PLANKS);
    run_until(&mut h, &mut g, "the far edit", |_, g| g.realm.world.get(tf, kf) == world::LAMP);
    match &g.role {
        Role::Guest(x) => assert_eq!(x.regions_differed, 0),
        _ => unreachable!(),
    }
}

#[test]
fn host_and_guest_agree_on_weather_on_join_and_change() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let small = || World::flat(Grid::new(PlanetSize::by_name("Small").unwrap().spec()), 40);
    let (mut h, addr) = host_of(small());
    h.realm.weather.set_forced(0.85);
    let mut g = join(&mut h, &addr, "StormGuest", small());
    step_all(&mut [&mut h, &mut g], 10);
    assert!((g.realm.weather.wet - 0.85).abs() < 0.05 && (g.realm.weather.target - 0.85).abs() < 0.01, "guest should inherit host weather on join: {:?}", g.realm.weather);

    // Host triggers a thunderstorm and a lightning bolt; guest receives both.
    h.realm.weather.set_forced_storm();
    h.broadcast_weather();
    let strike_t = h.player.body.tile;
    assert!(h.trigger_lightning(strike_t).is_some());
    step_all(&mut [&mut h, &mut g], 10);
    assert!(g.realm.weather.storm > 0.9 && g.realm.weather.forced_storm, "guest should inherit thunderstorm");
    assert!(g.storm.flash > 0.0 || !g.storm.thunder.is_empty(), "guest should receive host lightning strike");

    // Host clears the storm and notifies guests.
    h.realm.weather.set_forced(0.0);
    h.broadcast_weather();
    step_all(&mut [&mut h, &mut g], 15);
    assert!(g.realm.weather.wet < 0.05 && g.realm.weather.target == 0.0 && g.realm.weather.storm < 0.05, "guest should match cleared weather: {:?}", g.realm.weather);
}
