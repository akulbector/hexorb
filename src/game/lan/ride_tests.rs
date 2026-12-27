//! A guest riding a mount that the host simulates.

use super::tests::{flat_world, host, join, settle, step_all, NET_LOCK};
use super::*;

/// Step both games at the speed of play, as snapshots are timed.
fn real_time(h: &mut Game, g: &mut Game, steps: usize) {
    for _ in 0..steps {
        step_all(&mut [&mut *h, &mut *g], 1);
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[test]
fn a_guest_boards_steers_and_leaves_its_mount_and_nobody_else_rides_it() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Rider", flat_world());
    settle(&mut [&mut h, &mut g]);
    let i = h.realm.mobs.spawn(&h.realm.world, Kind::Horse, g.ahead(1.5, 0.), 101.01);
    h.realm.mobs.list[i].state.bond = mobs::Bond { owner: Some(mobs::owner_key("Rider")), saddle: true, ..Default::default() };
    let id = h.realm.mobs.list[i].id;
    step_all(&mut [&mut h, &mut g], 12);
    g.target_mob = g.realm.mobs.list.iter().position(|m| m.id == id);
    assert!(g.board_mount());
    step_all(&mut [&mut h, &mut g], 12);
    let horse = |h: &Game| h.realm.mobs.list.iter().find(|m| m.id == id).map(|m| m.body.dir).unwrap();
    assert_eq!(h.realm.mobs.mount_of(1).map(|i| h.realm.mobs.list[i].id), Some(id), "the host seated the guest");
    // the guest draws creatures a tenth of a second late
    real_time(&mut h, &mut g, 15);
    assert!(g.mount_health().is_some(), "the guest sees that it rides");
    let start = horse(&h);
    g.grabbed = true;
    g.keys.insert(winit::keyboard::KeyCode::KeyW);
    real_time(&mut h, &mut g, 60);
    g.keys.clear();
    real_time(&mut h, &mut g, 15);
    let spec = h.realm.world.spec();
    let run = spec.blocks_between(start, horse(&h));
    assert!(run > 4., "the guest rode the horse {run} blocks");
    assert!(spec.blocks_between(g.player.body.dir, horse(&g)) < 0.5, "the guest sits on the horse it sees");
    g.leave_mount();
    settle(&mut [&mut h, &mut g]);
    assert!(h.realm.mobs.mount_of(1).is_none(), "the guest got off");
    let by = crate::player::Body::new(&h.realm.world, horse(&h), 101.01, 0.3, 1.8);
    assert!(!h.realm.mobs.board(&h.realm.world, &by, (0, mobs::owner_key("")), id), "the host may not ride the guest's horse");
}

#[test]
fn empty_hand_opens_a_loaded_pack_on_the_host() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Pack", flat_world());
    settle(&mut [&mut h, &mut g]);
    let i = h.realm.mobs.spawn(&h.realm.world, Kind::Horse, g.ahead(1.5, 0.), 101.01);
    let m = &mut h.realm.mobs.list[i];
    m.state.bond = mobs::Bond { owner: Some(mobs::owner_key("Pack")), pack: true, ..Default::default() };
    let id = m.id;
    let key = net::StoreKey::Creature(id);
    let bread = craft::Stack::new(craft::LOAF, 2);
    h.realm.storage.ensure(key, 9).slots[8] = bread;
    real_time(&mut h, &mut g, 18);
    g.target_mob = g.realm.mobs.index_of(id);
    g.keys.insert(winit::keyboard::KeyCode::ShiftLeft);
    assert!(!g.board_mount());
    assert!(g.use_field());
    step_all(&mut [&mut h, &mut g], 15);
    let open = g.inv_ui.store.as_ref().unwrap();
    assert_eq!(open.cell, key);
    assert_eq!(open.slots[8], bread);
}

#[test]
fn guest_swaps_in_a_shield_then_draws_and_fires_a_bow() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Bowyer", flat_world());
    settle(&mut [&mut h, &mut g]);
    for item in [craft::SHIELD, craft::BOW, craft::ARROW] {
        h.give_guest_item(1, item, 1);
    }
    step_all(&mut [&mut h, &mut g], 15);
    assert!(g.inv_swap(0, craft::OFF_HAND));
    g.grabbed = true;
    g.mouse_right = true;
    real_time(&mut h, &mut g, 20);
    assert_eq!(h.remotes[0].off_hand, craft::SHIELD);
    assert!(h.remotes[0].guarding);
    g.hotbar = 1;
    real_time(&mut h, &mut g, 32);
    assert!(!h.remotes[0].guarding);
    assert!(h.remotes[0].draw > 0.);
    g.mouse_right = false;
    step_all(&mut [&mut h, &mut g], 10);
    assert_eq!(g.inv.count(craft::ARROW), 0);
    assert_eq!(g.inv.off_hand(), craft::SHIELD);
    assert!(!h.realm.shots.list.is_empty());
}

#[test]
fn guest_boards_and_rides_cart_smoothly_on_host_simulated_rails() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "RailRider", flat_world());
    settle(&mut [&mut h, &mut g]);

    // Build a 10-tile boosted rail line starting near the guest on host & guest.
    let start = g.realm.world.grid.locate(g.ahead(1.5, 0.0));
    let east = planet::tangent_frame(h.realm.world.grid.center(start)).0;
    let mut tiles = vec![start];
    let mut cur = start;
    for _ in 1..10 {
        let c = h.realm.world.grid.center(cur);
        let next = h.realm.world.grid.neighbors(cur).iter().copied().max_by(|&a, &b| {
            (h.realm.world.grid.center(a) - c).dot(east).total_cmp(&(h.realm.world.grid.center(b) - c).dot(east))
        }).unwrap();
        tiles.push(next);
        cur = next;
    }
    for (idx, &t) in tiles.iter().enumerate() {
        let s = crate::world::rail::place_state(&h.realm.world, t, 101, h.realm.world.grid.center(t) - east * 0.1);
        let block = if idx == 1 { world::POWERED_RAIL_LIT } else { world::TRACK_RAIL };
        h.realm.world.set_edit(t, 101, world::Voxel::new(block, s));
        crate::world::rail::join_neighbors(&mut h.realm.world, t, 101);
    }
    // Place a switched-on lever next to the powered rail so signals keep it lit.
    if let Some(&side_t) = h.realm.world.grid.neighbors(tiles[1]).iter().find(|&&n| !tiles.contains(&n)) {
        h.realm.world.set_edit(side_t, 101, world::Voxel::new(world::LEVER, 1));
    }
    let id = h.realm.carts.spawn(
        &h.realm.world,
        crate::game::cart::CartKind::Ride,
        h.realm.world.grid.center(tiles[0]),
        101.08,
        east,
    );
    real_time(&mut h, &mut g, 12);
    assert!(g.realm.carts.by_id(id).is_some(), "guest sees host cart");
    g.target_cart = Some(id);
    assert!(g.use_cart(), "guest requests boarding the ride cart");
    real_time(&mut h, &mut g, 12);
    assert_eq!(h.realm.carts.rider_cart(1).map(|i| h.realm.carts.list[i].id), Some(id), "host seated guest in cart");
    // Place the cart on the powered booster tile and let the host accelerate it along the line.
    let start_dir = h.realm.world.grid.center(tiles[1]);
    if let Some(c) = h.realm.carts.by_id_mut(id) {
        c.body.dir = start_dir;
        c.body.tile = tiles[1];
        c.heading = (h.realm.world.grid.center(tiles[2]) - start_dir).normalize();
        c.fix_heading();
        c.speed = 6.0;
    }
    real_time(&mut h, &mut g, 45);
    let spec = h.realm.world.spec();
    let run = spec.blocks_between(start_dir, h.realm.carts.by_id(id).unwrap().body.dir);
    assert!(run > 4.0, "host-simulated boosted cart moved guest {run:.2} blocks");
    let guest_cart = g.realm.carts.by_id(id).unwrap().body.dir;
    assert!(spec.blocks_between(g.player.body.dir, guest_cart) < 0.6, "guest sits smoothly in the cart it sees");
    g.leave_cart();
    settle(&mut [&mut h, &mut g]);
    assert!(h.realm.carts.rider_cart(1).is_none(), "guest dismounted cleanly");
}
