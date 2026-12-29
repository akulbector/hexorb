//! A host with a guest in another realm: the host simulates both realms,
//! keeps the regions around each player loaded in their own realm, and
//! empties a realm when the last player leaves it.

use super::tests::{host_of, join, step_all, NET_LOCK};
use super::*;
use crate::defs::realms::RealmId;
use crate::planet::{Grid, PlanetSize};

fn small() -> World {
    World::flat(Grid::new(PlanetSize::by_name("Small").unwrap().spec()), 40)
}

fn set_guest_realm(h: &mut Game, realm: RealmId) {
    h.ensure_realm(realm);
    if let Role::Host(x) = &mut h.role {
        for c in &mut x.clients {
            c.realm = realm;
            c.regions.clear();
        }
    }
}

fn core(h: &Game) -> &crate::game::realm::Realm {
    h.away.iter().find(|r| r.id == RealmId::CORE).expect("the core is open")
}

#[test]
fn the_host_simulates_a_realm_only_a_guest_is_in() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Deep", small());
    step_all(&mut [&mut h, &mut g], 20);
    set_guest_realm(&mut h, RealmId::CORE);
    let dir = g.player.up();
    let t = std::time::Instant::now();
    while core(&h).world.region(Grid::region_of(core(&h).world.grid.locate(dir))).is_none() {
        assert!(t.elapsed() < Duration::from_secs(30), "the core never loaded around the guest");
        step_all(&mut [&mut h, &mut g], 1);
        h.stream_step();
    }
    h.player.health = 13.;
    for _ in 0..3 { super::tests::settle(&mut [&mut h,&mut g]); }
    assert_eq!(g.chat.roster.unwrap()[0],(0,13));
    let surface_edits = h.realm.world.edits.len();
    h.in_realm(RealmId::CORE, |h| {
        let Role::Host(host) = &mut h.role else { unreachable!() };
        let c = &mut host.clients[0];
        let w = &mut h.realm.world;
        let body = crate::player::Body::new(w, dir, 108., 0.3, 1.8);
        w.set_edit(body.tile, 107, world::STEEPER);
        c.inv.add(craft::WATER_FLASK, 1);
        c.inv.add(craft::ROOT, 1);
        let brew = craft::tonics::plain(crate::effects::Effect::Mend);
        let id = craft::RECIPES.iter().position(|r| r.output.0 == brew).unwrap();
        assert!(c.needs.steep.start(id, &c.inv, w, &body));
        c.body = Some(body);
    });
    h.step_away(crate::game::STEP);
    let Role::Host(host) = &h.role else { unreachable!() };
    assert!(host.clients[0].needs.steep.progress() > 0.);
    let cow = h.in_realm(RealmId::CORE, |h| {
        let i = h.realm.mobs.spawn(&h.realm.world, Kind::Cow, dir, 115.0);
        h.realm.mobs.list[i].id
    });
    step_all(&mut [&mut h, &mut g], 40);
    let y = core(&h).mobs.list.iter().find(|m| Some(m.id) == cow).map(|m| m.body.y);
    assert!(y.is_some_and(|y| y < 114.0), "the core's creatures move while a guest is there: {y:?}");
    assert!(h.realm.mobs.list.iter().all(|m| m.body.y < 100.0), "the cow is in the core only");
    assert_eq!(h.realm.world.edits.len(), surface_edits);
    assert_eq!(h.realm.id, RealmId::SURFACE);
    // the guest comes home: the core unloads and keeps the cow aside
    set_guest_realm(&mut h, RealmId::SURFACE);
    // The core's streamer thread may still be busy and needs time to stop.
    let t = std::time::Instant::now();
    for i in 0.. {
        h.stream_step();
        if i >= 4 && core(&h).stream.is_none() {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(10), "the core's streamer never stopped");
        std::thread::sleep(Duration::from_millis(2));
    }
    let c = core(&h);
    assert_eq!(c.world.loaded_count(), 0);
    assert!(c.stream.is_none());
    assert!(c.parked_entities.values().flatten().any(|e| Some(e.id) == cow), "the cow waits with its region");
}

/// Step both games with streaming until `done`, or fail with `what`.
fn until(h: &mut Game, g: &mut Game, what: &str, done: impl Fn(&Game, &Game) -> bool) {
    let t = std::time::Instant::now();
    while !done(h, g) {
        assert!(t.elapsed() < Duration::from_secs(40), "{what}");
        step_all(&mut [&mut *h, &mut *g], 1);
        h.stream_step();
        g.stream_step();
    }
}

/// Wellstone round tile `t` at layer 41 of the flat ground, in both worlds.
fn ring(h: &mut Game, g: &mut Game, t: u32) {
    let ns: Vec<u32> = h.realm.world.grid.neighbors(t).into_iter().collect();
    for n in ns {
        h.realm.world.set_edit(n, 41, crate::defs::blocks::WELLSTONE);
        g.realm.world.set_edit(n, 41, crate::defs::blocks::WELLSTONE);
    }
}

fn stands_in_light(g: &Game) -> bool {
    let b = &g.player.body;
    g.travel.is_none() && g.realm.world.get(b.tile, b.y.floor() as i32) == crate::defs::blocks::WELL_LIGHT
}

#[test]
fn a_guest_lights_a_well_goes_through_it_and_the_host_follows() {
    use crate::defs::blocks::WELL_LIGHT;
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Deep", small());
    step_all(&mut [&mut h, &mut g], 20);
    let t = g.player.body.tile;
    ring(&mut h, &mut g, t);
    // the host hovers out of the way
    h.player.flying = true;
    h.player.body.y = 70.0;
    // the guest rings a bell the host gave it, and the host lights the well
    if let Role::Host(x) = &mut h.role {
        x.clients[0].inv.add(craft::DELVING_BELL, 1);
        x.clients[0].sync_inventory();
    }
    until(&mut h, &mut g, "the bell never reached the guest", |_, g| g.inv.count(craft::DELVING_BELL) == 1);
    g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::DELVING_BELL).unwrap();
    // a ring across the planet is out of the guest's reach
    let far = h.realm.world.grid.locate(-g.player.up());
    ring(&mut h, &mut g, far);
    let far_stone = h.realm.world.grid.neighbors(far).into_iter().next().unwrap();
    if let Role::Guest(x) = &mut g.role {
        x.conn.send(&Msg::RingBell { cell: h.realm.world.cell_index(far_stone, 41), slot: g.hotbar as u8 });
    }
    step_all(&mut [&mut h, &mut g], 10);
    assert_ne!(h.realm.world.get(far, 41), WELL_LIGHT, "a bell rung from afar does nothing");
    assert_eq!(g.inv.count(craft::DELVING_BELL), 1);
    let n = g.realm.world.grid.neighbors(t).into_iter().next().unwrap();
    g.target = Some(((n, 41), None));
    g.player.body.y = 41.0;
    g.well_lock = true;
    assert!(g.ring_bell());
    until(&mut h, &mut g, "the host never lit the guest's well", |h, g| h.realm.world.get(t, 41) == WELL_LIGHT && g.realm.world.get(t, 41) == WELL_LIGHT);
    assert_eq!(g.inv.count(craft::DELVING_BELL), 0, "the host took the bell");
    // a dog for each of them waits by the well
    let dogs = |r: &crate::game::realm::Realm, key| r.mobs.list.iter().filter(|m| m.state.bond.owner == Some(key)).count();
    let (theirs, mine) = (mobs::owner_key("Deep"), mobs::owner_key(""));
    for key in [theirs, mine] {
        let i = h.realm.mobs.spawn(&h.realm.world, Kind::Dog, h.realm.world.grid.center(n), 42.01);
        h.realm.mobs.list[i].state.bond.owner = Some(key);
    }
    // the guest steps out and back in, and arrives in the core
    g.player.body.y = 42.5;
    step_all(&mut [&mut h, &mut g], 1);
    g.player.body.y = 41.0;
    until(&mut h, &mut g, "the guest never arrived in the core", |_, g| g.realm.id == RealmId::CORE && stands_in_light(g));
    assert_eq!(h.realm.id, RealmId::SURFACE, "the host stays on the surface");
    assert_eq!((dogs(core(&h), theirs), dogs(&h.realm, theirs), dogs(&h.realm, mine)), (1, 0, 1), "only the guest's dog went with the guest");
    assert_eq!(h.guest_realms(), vec![RealmId::CORE]);
    let arrival = (g.player.body.tile, g.player.body.y.floor() as i32);
    assert_eq!(core(&h).world.get(arrival.0, arrival.1), WELL_LIGHT, "the host built the partner well");
    assert_eq!(h.wells.get((RealmId::SURFACE, t, 41)).and_then(|w| w.partner), Some((RealmId::CORE, arrival.0, arrival.1)));
    // in different realms at once: the host's edit in the core reaches the guest
    let above = arrival.1 + 3;
    h.in_realm(RealmId::CORE, |h| h.change_block(arrival.0, above, world::BRICK));
    until(&mut h, &mut g, "a core edit never reached the guest", |_, g| g.realm.world.get(arrival.0, above) == world::BRICK);
    h.in_realm(RealmId::CORE, |h| h.change_block(arrival.0, above, world::AIR));
    // the host follows through the same well and arrives beside the guest
    h.player.flying = false;
    h.player.body = crate::player::Body::new(&h.realm.world, h.realm.world.grid.center(t), 41.0, h.player.body.half_w, h.player.body.height);
    until(&mut h, &mut g, "the host never followed", |h, _| h.realm.id == RealmId::CORE && h.travel.is_none());
    assert!(h.realm.world.grid.neighbors(arrival.0).contains(&h.player.body.tile), "the host stands on the ring of the partner well");
    assert_eq!(dogs(&h.realm, mine), 1, "the host's dog came with the host");
    let apart = h.realm.world.spec().blocks_between(h.player.body.dir, g.player.body.dir);
    assert!(apart >= 0.9, "the host is not inside the guest: {apart} blocks apart");
    assert!(h.away.iter().any(|r| r.id == RealmId::SURFACE), "the surface waits aside");
}

#[test]
fn a_guest_who_left_from_the_core_comes_back_there() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Deep", small());
    step_all(&mut [&mut h, &mut g], 20);
    set_guest_realm(&mut h, RealmId::CORE);
    g.guest_leave();
    let t = std::time::Instant::now();
    while h.guest_realms().len() == 1 {
        assert!(t.elapsed() < Duration::from_secs(10), "the host never saw the guest leave");
        step_all(&mut [&mut h], 1);
    }
    assert_eq!(h.player_realms(), vec![(String::new(), RealmId::SURFACE), ("deep".into(), RealmId::CORE)]);
    let mut back = join(&mut h, &addr, "Deep", small());
    assert_eq!(back.realm.id, RealmId::CORE);
    assert_eq!(h.guest_realms(), vec![RealmId::CORE]);
    until(&mut h, &mut back, "the core's regions never matched", |_, g| matches!(&g.role, Role::Guest(x) if x.checks_wanted == 0));
}

#[test]
fn a_guest_who_dies_in_the_core_comes_back_to_the_surface() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Deep", small());
    step_all(&mut [&mut h, &mut g], 20);
    let spawn = g.spawn;
    set_guest_realm(&mut h, RealmId::CORE);
    let up = g.player.up();
    g.enter_realm(RealmId::CORE, up, 100.0);
    g.player.flying = true;
    step_all(&mut [&mut h, &mut g], 6);
    let regions = g.away[0].world.grid.region_count();
    for _ in 0..30 {
        g.stream_away();
    }
    g.player.health = 0.0;
    until(&mut h, &mut g, "the guest never came home", |h, g| {
        g.realm.id == RealmId::SURFACE && h.guest_realms() == vec![RealmId::SURFACE] && matches!(&g.role, Role::Guest(x) if x.checks_wanted == 0)
    });
    assert_eq!(g.deaths, 1);
    assert_eq!(g.player.body.tile, g.realm.world.grid.locate(spawn.0));
    assert_eq!(g.realm.world.loaded_count(), regions, "the guest's whole surface is all there");
    step_all(&mut [&mut h, &mut g], 6);
    let Role::Host(x) = &h.role else { unreachable!() };
    let body = x.clients[0].body.as_ref().expect("the host places the guest again");
    assert!(body.dir.dot(spawn.0) > 0.999, "the host sees the guest at its spawn point");
    // a guest already on the surface cannot use the message to move realms
    if let Role::Guest(x) = &mut g.role {
        x.conn.send(&Msg::Respawned);
    }
    step_all(&mut [&mut h, &mut g], 6);
    assert_eq!(h.guest_realms(), vec![RealmId::SURFACE]);
}

#[test]
fn a_ring_stone_a_guest_breaks_puts_the_well_out() {
    use crate::defs::blocks::{WELLSTONE, WELL_LIGHT};
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Deep", small());
    step_all(&mut [&mut h, &mut g], 20);
    let t = g.player.body.tile;
    ring(&mut h, &mut g, t);
    h.light_well(t, 41);
    until(&mut h, &mut g, "the light never reached the guest", |_, g| g.realm.world.get(t, 41) == WELL_LIGHT);
    let n = g.realm.world.grid.neighbors(t).into_iter().next().unwrap();
    let cell = g.realm.world.cell_index(n, 41);
    let expect = g.realm.world.voxel(n, 41);
    if let Role::Guest(x) = &mut g.role {
        x.conn.send(&Msg::SetCell { cell, expect, to: world::Voxel::new(world::AIR, 0), slot: 0 });
    }
    until(&mut h, &mut g, "the well never went out", |h, g| h.realm.world.get(t, 41) == world::AIR && g.realm.world.get(t, 41) == world::AIR);
    assert_ne!(h.realm.world.get(n, 41), WELLSTONE);
}

#[test]
fn a_new_guest_who_spawns_on_a_lit_well_stays_until_stepping_off_and_on() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    // the host's spawn point has a lit well, as at a world's first well
    let t = h.realm.world.grid.locate(h.spawn.0);
    for n in h.realm.world.grid.neighbors(t).into_iter().collect::<Vec<u32>>() {
        h.realm.world.set_edit(n, 41, crate::defs::blocks::WELLSTONE);
    }
    h.light_well(t, 41);
    h.player.flying = true;
    h.player.body.y = 60.0;
    let mut g = join(&mut h, &addr, "Birch", small());
    g.player.body = crate::player::Body::new(&g.realm.world, g.realm.world.grid.center(t), 41.0, g.player.body.half_w, g.player.body.height);
    until(&mut h, &mut g, "the guest never saw the well", |_, g| {
        matches!(&g.role, Role::Guest(x) if x.in_world_at.is_some()) && g.realm.world.get(t, 41) == crate::defs::blocks::WELL_LIGHT
    });
    for _ in 0..120 {
        step_all(&mut [&mut h, &mut g], 1);
        g.player.body.y = 41.0;
        assert!(g.travel.is_none(), "the guest was taken down on joining");
    }
    assert!(g.lost_reason().is_none());
    // stepping off and back on takes the guest down, and the host agrees
    g.player.body.y = 42.5;
    step_all(&mut [&mut h, &mut g], 1);
    g.player.body.y = 41.0;
    until(&mut h, &mut g, "the guest never arrived in the core", |_, g| g.realm.id == RealmId::CORE && stands_in_light(g));
    assert!(g.lost_reason().is_none());
}

#[test]
fn a_sinking_guest_keeps_talking_to_the_host() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Birch", small());
    step_all(&mut [&mut h, &mut g], 20);
    // a journey the host will not accept: there is no well light there
    let t = g.player.body.tile;
    g.realm.world.set_edit(t, 41, crate::defs::blocks::WELL_LIGHT);
    g.player.body.y = 41.0;
    g.check_well();
    assert!(g.travel.is_some());
    // steps at the pace of real play, so the wait is as long as it would be
    for _ in 0..150 {
        step_all(&mut [&mut h, &mut g], 1);
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(g.travel.is_some(), "still waiting in the dark");
    let Role::Host(x) = &h.role else { unreachable!() };
    assert!(x.clients[0].conn.last_recv.elapsed() < Duration::from_millis(1500), "the host heard nothing for {:?}", x.clients[0].conn.last_recv.elapsed());
}

