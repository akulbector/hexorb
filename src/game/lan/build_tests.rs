//! Firerings, hexcanvases and rigpoles between a host and a guest.

use super::tests::*;
use super::*;
use crate::defs::blocks::{canvas_picture, canvas_upper, AIR, FIRERING, FIRERING_COLD, HEXCANVAS, RIGPOLE, TALL_HEXCANVAS};

/// The guest right-clicks `target` with hotbar slot `slot`.
fn click(g: &mut Game, h: &mut Game, slot: usize, target: ((u32, i32), Option<(u32, i32)>)) {
    g.hotbar = slot;
    g.target = Some(target);
    g.pending_place = true;
    g.place_block();
    settle(&mut [h, g]);
}

fn empty_slot(g: &Game) -> usize {
    (0..craft::HOTBAR_SLOTS).find(|&s| g.inv.hotbar_item(s) == craft::NOTHING).unwrap()
}

#[test]
fn a_guest_cooks_on_a_firering_and_puts_it_out() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Cook", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let t = h.realm.world.grid.ring(g.player.body.tile, 2)[8];
    let at = (t, 101);
    h.realm.world.set_edit(t, 101, FIRERING);
    h.give_guest_item(1, craft::RAW_MEAT, 2);
    settle(&mut [&mut h, &mut g]);
    let meat = g.inv.find_in_hotbar(craft::RAW_MEAT).unwrap();
    click(&mut g, &mut h, meat, (at, None));
    for game in [&h, &g] {
        assert_eq!(game.realm.storage.slots_at(at, 4)[0].map(|s| s.item), Some(craft::RAW_MEAT), "both see the meat on the fire");
    }
    assert_eq!(g.inv.count(craft::RAW_MEAT), 1);
    for _ in 0..crate::game::firering::COOK_TIME {
        h.realm.step_firerings();
    }
    settle(&mut [&mut h, &mut g]);
    assert!(h.realm.drops.list.iter().any(|d| d.state.stack.item == craft::ROAST), "the roast jumps off the fire");
    assert!(g.realm.storage.slots_at(at, 4).iter().all(Option::is_none), "the guest sees the fire empty");
    let hand = empty_slot(&g);
    click(&mut g, &mut h, hand, (at, None));
    for game in [&h, &g] {
        assert_eq!(game.realm.world.get(t, 101), FIRERING_COLD, "an empty hand puts it out for both");
    }
}

#[test]
fn a_guest_hangs_a_hexcanvas_and_cycles_its_picture() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Painter", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let t = h.realm.world.grid.ring(g.player.body.tile, 2)[8];
    let wall = h.realm.world.grid.neighbors(t)[0];
    for k in 101..=102 {
        h.realm.world.set_edit(wall, k, world::STONE);
    }
    h.give_guest_item(1, craft::HEXCANVAS, 1);
    settle(&mut [&mut h, &mut g]);
    let canvas = g.inv.find_in_hotbar(craft::HEXCANVAS).unwrap();
    click(&mut g, &mut h, canvas, ((wall, 101), Some((t, 101))));
    let hung = h.realm.world.voxel(t, 101);
    assert!(hung.block() == HEXCANVAS || hung.block() == TALL_HEXCANVAS, "the host hangs it");
    assert_eq!(g.realm.world.voxel(t, 101), hung);
    if hung.block() == TALL_HEXCANVAS {
        let top = h.realm.world.voxel(t, 102);
        assert!(canvas_upper(top.state()));
        assert_eq!(g.realm.world.voxel(t, 102), top, "the guest sees the upper half");
    }
    assert_eq!(g.inv.count(craft::HEXCANVAS), 0);
    let hand = empty_slot(&g);
    click(&mut g, &mut h, hand, ((t, 101), None));
    let next = h.realm.world.voxel(t, 101);
    assert_eq!(canvas_picture(next.state()), (canvas_picture(hung.state()) + 1) % 4, "the picture moves on");
    for k in 101..=102 {
        assert_eq!(g.realm.world.voxel(t, k), h.realm.world.voxel(t, k));
    }
}

#[test]
fn a_rig_falls_for_a_guest_who_breaks_its_base() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Rigger", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let t = h.realm.world.grid.ring(g.player.body.tile, 2)[8];
    for k in 101..=103 {
        h.realm.world.set_edit(t, k, RIGPOLE);
    }
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.realm.world.get(t, 103), RIGPOLE);
    g.change_block(t, 100, AIR);
    step_all(&mut [&mut h, &mut g], 40);
    settle(&mut [&mut h, &mut g]);
    for game in [&h, &g] {
        assert!((100..=103).all(|k| game.realm.world.get(t, k) == AIR), "the column has fallen for both");
    }
    // the guest may already have walked over some of them
    let lying = h.realm.drops.list.iter().filter(|d| d.state.stack.item == craft::RIGPOLE).count() as u32;
    assert_eq!(lying + g.inv.count(craft::RIGPOLE) + h.inv.count(craft::RIGPOLE), 3, "each rigpole drops");
}
