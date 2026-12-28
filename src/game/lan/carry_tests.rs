//! Carrysacks, haul crates and kinchests between a host and a guest.

use super::tests::*;
use super::*;
use crate::craft::Stack;
use crate::net::{StoreKey, StoreOp};

fn client_inv(h: &Game) -> craft::Inventory {
    match &h.role {
        Role::Host(n) => n.clients[0].inv.clone(),
        _ => unreachable!(),
    }
}

#[test]
fn a_guest_fills_a_carrysack_and_the_host_keeps_it_through_a_save() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Packer", flat_world());
    step_all(&mut [&mut h, &mut g], 60);
    h.give_guest_item(1, craft::CARRYSACK, 1);
    h.give_guest_item(1, craft::CARRYSACK, 1);
    h.give_guest_item(1, craft::GLIMMER, 70);
    settle(&mut [&mut h, &mut g]);
    let sack = g.inv.find_in_hotbar(craft::CARRYSACK).unwrap();
    g.hotbar = sack;
    g.pending_place = true;
    g.place_block();
    settle(&mut [&mut h, &mut g]);
    assert!(g.inv_ui.store.as_ref().is_some_and(|s| s.cell == StoreKey::Sack(sack as u8)), "the host opens the guest's sack panel");
    let glimmer = g.inv.find_in_hotbar(craft::GLIMMER).unwrap();
    assert!(g.store_op(StoreOp::QuickMove { slot: glimmer as u8 }));
    settle(&mut [&mut h, &mut g]);
    let on_host = client_inv(&h).slot(sack).unwrap();
    assert_eq!(on_host.packed.slots()[0], Stack::new(craft::GLIMMER, 64), "the host puts one stack's worth in");
    assert_eq!(g.inv.slot(sack), Some(on_host), "the guest's pack shows the same sack");
    assert_eq!(g.inv.count(craft::GLIMMER), 6);
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots[0], Stack::new(craft::GLIMMER, 64));
    // the second sack cannot go in, not even when the guest asks
    let other = (0..craft::HOTBAR_SLOTS).find(|&i| i != sack && g.inv.hotbar_item(i) == craft::CARRYSACK).unwrap();
    assert!(!g.store_op(StoreOp::QuickMove { slot: other as u8 }));
    h.host_store_action(1, StoreKey::Sack(sack as u8), StoreOp::MoveOrSwap { from: other as u8, to: craft::SLOTS as u8 + 1 });
    settle(&mut [&mut h, &mut g]);
    assert_eq!(client_inv(&h).slot(other).map(|s| s.item), Some(craft::CARRYSACK), "the host refuses a sack in a sack");
    // the host saves the guest's sack with its contents by name
    let saved = h.all_player_saves().into_iter().find(|(n, _)| n == "Packer").unwrap().1;
    assert_eq!(saved.slots[sack], Some(on_host));
}

#[test]
fn a_guest_breaks_a_haul_crate_and_places_it_again_with_its_contents() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Hauler", flat_world());
    step_all(&mut [&mut h, &mut g], 60);
    let ring = h.realm.world.grid.ring(g.player.body.tile, 1);
    let at = (ring[0], 101);
    h.realm.world.set_edit(at.0, at.1, world::HAUL_CRATE);
    h.realm.storage.ensure(at, 9).slots[2] = Stack::new(craft::BRICK, 30);
    settle(&mut [&mut h, &mut g]);
    g.break_cell(at);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.realm.world.get(at.0, at.1), world::AIR);
    let dropped: Vec<Stack> = h.realm.drops.list.iter().map(|d| d.state.stack).collect();
    assert_eq!(dropped.len(), 1, "only the crate drops");
    assert_eq!(dropped[0].packed.slots()[2], Stack::new(craft::BRICK, 30));
    // the guest picks it up and places it on the other side
    step_all(&mut [&mut h, &mut g], 120);
    settle(&mut [&mut h, &mut g]);
    let slot = g.inv.find_in_hotbar(craft::HAUL_CRATE).expect("the guest picks up the crate");
    assert_eq!(g.inv.slot(slot).unwrap().packed, dropped[0].packed, "the guest's crate still holds the bricks");
    let there = ring[3];
    g.hotbar = slot;
    g.target = Some(((there, 100), Some((there, 101))));
    g.pending_place = true;
    g.place_block();
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.realm.world.get(there, 101), world::HAUL_CRATE);
    assert_eq!(h.realm.storage.slots_at((there, 101), 9)[2], Stack::new(craft::BRICK, 30), "the host puts the bricks back in");
    assert!(client_inv(&h).slot(slot).is_none());
}

#[test]
fn a_guest_dyes_two_kinchests_and_the_host_keeps_their_store_private() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Keeper", flat_world());
    step_all(&mut [&mut h, &mut g], 60);
    let ring = h.realm.world.grid.ring(g.player.body.tile, 1);
    let (a, b) = ((ring[0], 101), (ring[3], 101));
    for at in [a, b] {
        h.realm.world.set_edit(at.0, at.1, world::KINCHEST);
    }
    for d in [craft::ROSE_DYE, craft::MINT_DYE, craft::ROSE_DYE] {
        h.give_guest_item(1, d, 2);
    }
    h.give_guest_item(1, craft::GLIMMER, 12);
    h.give_guest_item(1, craft::NAME_TAG, 1);
    settle(&mut [&mut h, &mut g]);
    let click = |g: &mut Game, item: craft::Item, at: (u32, i32)| {
        g.hotbar = g.inv.find_in_hotbar(item).unwrap_or(craft::HOTBAR_SLOTS - 1);
        g.target = Some((at, None));
        g.pending_place = true;
        g.place_block();
    };
    for at in [a, b] {
        for d in [craft::ROSE_DYE, craft::MINT_DYE, craft::ROSE_DYE] {
            click(&mut g, d, at);
            settle(&mut [&mut h, &mut g]);
        }
    }
    let code = crate::game::kinchest::code_at(&h.realm.world, a);
    assert!(code.is_some() && code == crate::game::kinchest::code_at(&h.realm.world, b), "the host dyes both chests alike");
    assert_eq!(g.inv.count(craft::ROSE_DYE) + g.inv.count(craft::MINT_DYE), 0);
    click(&mut g, craft::NOTHING, a);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv_ui.store.as_ref().map(|s| s.cell), Some(StoreKey::Block(a)), "the guest opens the first chest");
    let glimmer = g.inv.find_in_hotbar(craft::GLIMMER).unwrap();
    assert!(g.store_op(StoreOp::QuickMove { slot: glimmer as u8 }));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.realm.storage.kin.slots(code.unwrap())[0], Stack::new(craft::GLIMMER, 12), "the host keeps the store");
    g.close_craft();
    click(&mut g, craft::NOTHING, b);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv_ui.store.as_ref().map(|s| (s.cell, s.slots[0])), Some((StoreKey::Block(b), Stack::new(craft::GLIMMER, 12))), "the second chest shows the same glimmer");
    g.close_craft();
    // the code is the guest's, so the host's own player cannot open it
    h.player = crate::player::Player::new(&h.realm.world, g.player.up(), g.player.body.y + 0.01);
    h.open_storage(b);
    assert!(h.inv_ui.store.is_none(), "the host's player is refused");
    click(&mut g, craft::NAME_TAG, b);
    settle(&mut [&mut h, &mut g]);
    h.open_storage(b);
    assert!(h.inv_ui.store.as_ref().is_some_and(|s| s.slots[0] == Stack::new(craft::GLIMMER, 12)), "a shared code opens for the host too");
}
