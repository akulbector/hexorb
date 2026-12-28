//! Frames, stands and pots between a host and a guest.

use super::tests::*;
use super::*;
use crate::defs::blocks::{pot_plant, BLOOM_POT, DRESSED, GEAR_STAND, HEX_FRAME, STAND_HAND, STAND_SLOTS};

/// A frame on a new stone wall in cell `at`, which must have a neighbour
/// free for the wall.
fn hang(h: &mut Game, at: (u32, i32)) {
    let wall = h.realm.world.grid.neighbors(at.0)[0];
    h.realm.world.set_edit(wall, at.1, world::STONE);
    let state = h.realm.world.frame_state_at(at, (wall, at.1)).unwrap();
    h.realm.world.set_edit(at.0, at.1, world::Voxel::new(HEX_FRAME, state));
}

#[test]
fn a_guest_sees_frames_filled_by_the_host_and_fills_and_empties_them() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Shower", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let ring = h.realm.world.grid.ring(g.player.body.tile, 2);
    let (first, second) = ((ring[8], 101), (ring[14], 101));
    hang(&mut h, first);
    hang(&mut h, second);
    h.player = crate::player::Player::new(&h.realm.world, g.player.up(), g.player.body.y);
    h.inv.add(craft::IRON_SWORD, 1);
    h.hotbar = 0;
    h.target = Some((first, None));
    assert!(h.use_display_block(false));
    settle(&mut [&mut h, &mut g]);
    let sword = g.realm.storage.slots_at(first, 1)[0];
    assert_eq!(sword.map(|s| s.item), Some(craft::IRON_SWORD), "the guest sees the host's sword in the frame");
    assert!(g.shows(first));

    h.give_guest_item(1, craft::GLIMMER, 3);
    settle(&mut [&mut h, &mut g]);
    g.hotbar = g.inv.find_in_hotbar(craft::GLIMMER).unwrap();
    g.target = Some((second, None));
    assert!(g.use_display_block(false));
    settle(&mut [&mut h, &mut g]);
    for game in [&h, &g] {
        assert_eq!(game.realm.storage.slots_at(second, 1)[0], craft::Stack::new(craft::GLIMMER, 1), "both see the guest's glimmer");
    }
    assert_eq!(g.inv.count(craft::GLIMMER), 2);

    assert!(g.hit_display(first));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.count(craft::IRON_SWORD), 1, "the guest took the sword");
    assert!(!h.shows(first) && !g.shows(first));
}

#[test]
fn a_guest_that_joins_later_sees_what_frames_hold() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let ring = h.realm.world.grid.ring(h.player.body.tile, 2);
    let at = (ring[8], 101);
    hang(&mut h, at);
    h.realm.storage.ensure(at, 1).slots[0] = craft::Stack::new(craft::HONEY, 1);
    let mut g = join(&mut h, &addr, "Late", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.realm.world.get(at.0, at.1), HEX_FRAME);
    assert_eq!(g.realm.storage.slots_at(at, 1)[0], craft::Stack::new(craft::HONEY, 1));
}

#[test]
fn a_guest_sees_a_dressed_stand_and_swaps_gear_with_it() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Dresser", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let at = (h.realm.world.grid.ring(g.player.body.tile, 2)[8], 101);
    h.realm.world.set_edit(at.0, at.1, world::Voxel::new(GEAR_STAND, 0));
    h.player = crate::player::Player::new(&h.realm.world, g.player.up(), g.player.body.y);
    h.inv.add(craft::IRON_HELM, 1);
    h.inv.add(craft::STONE_AXE, 1);
    h.target = Some((at, None));
    for slot in 0..2 {
        h.hotbar = slot;
        assert!(h.use_display_block(false));
    }
    settle(&mut [&mut h, &mut g]);
    let gear = g.realm.storage.slots_at(at, STAND_SLOTS);
    assert_eq!(gear[0].map(|s| s.item), Some(craft::IRON_HELM), "the guest sees the helm");
    assert_eq!(gear[STAND_HAND].map(|s| s.item), Some(craft::STONE_AXE), "the guest sees the axe");
    assert_ne!(g.realm.world.voxel(at.0, at.1).state() & DRESSED, 0);

    g.hotbar = 0;
    g.target = Some((at, None));
    assert!(g.use_display_block(true));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.worn()[0], craft::IRON_HELM, "the guest wears the helm");
    assert_eq!(g.inv.hotbar_item(0), craft::STONE_AXE, "the guest holds the axe");
    for game in [&h, &g] {
        assert!(game.realm.storage.slots_at(at, STAND_SLOTS).iter().all(Option::is_none));
        assert_eq!(game.realm.world.voxel(at.0, at.1).state() & DRESSED, 0);
    }
}

#[test]
fn a_guest_plants_a_pot_and_takes_the_plant_back() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Grower", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let at = (h.realm.world.grid.ring(g.player.body.tile, 2)[8], 101);
    h.realm.world.set_edit(at.0, at.1 - 1, world::STONE);
    h.realm.world.set_edit(at.0, at.1, world::Voxel::new(BLOOM_POT, 0));
    h.give_guest_item(1, craft::SKYBELL, 1);
    settle(&mut [&mut h, &mut g]);
    g.hotbar = g.inv.find_in_hotbar(craft::SKYBELL).unwrap();
    g.target = Some((at, None));
    assert!(g.use_display_block(false));
    settle(&mut [&mut h, &mut g]);
    for game in [&h, &g] {
        assert_eq!(pot_plant(game.realm.world.voxel(at.0, at.1).state()), Some(craft::SKYBELL), "both see the skybell");
    }
    assert!(g.hit_display(at));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.count(craft::SKYBELL), 1, "the guest has its skybell back");
    assert_eq!(h.realm.world.voxel(at.0, at.1).state(), 0);
}
