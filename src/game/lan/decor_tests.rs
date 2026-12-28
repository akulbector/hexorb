//! Combwicks and hanging lanterns between a host and a guest.

use super::tests::*;
use super::*;
use crate::defs::blocks::{candles, AIR, COMBWICK, COMBWICK_LIT, HANG, HANGCHAIN, LANTERN};

/// The guest right-clicks `target` with what it holds.
fn click(g: &mut Game, h: &mut Game, target: ((u32, i32), Option<(u32, i32)>)) {
    g.target = Some(target);
    g.pending_place = true;
    g.place_block();
    settle(&mut [h, g]);
}

#[test]
fn a_guest_adds_combwicks_one_at_a_time_and_lights_and_puts_them_out() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let lit = || {
        let mut w = flat_world();
        w.relight();
        w
    };
    let (mut h, addr) = host_of(lit());
    let mut g = join(&mut h, &addr, "Chandler", lit());
    step_all(&mut [&mut h, &mut g], 120);
    let t = h.realm.world.grid.ring(g.player.body.tile, 2)[8];
    let at = (t, 101);
    h.give_guest_item(1, craft::COMBWICK, 5);
    h.give_guest_item(1, craft::CINDER, 1);
    settle(&mut [&mut h, &mut g]);
    g.hotbar = g.inv.find_in_hotbar(craft::COMBWICK).unwrap();
    click(&mut g, &mut h, ((t, 100), Some(at)));
    let mut counts = Vec::new();
    for _ in 0..4 {
        counts.push(candles(h.realm.world.voxel(t, 101).state()));
        click(&mut g, &mut h, (at, Some((t, 102))));
    }
    assert_eq!(counts, [1, 2, 3, 4]);
    for game in [&h, &g] {
        assert_eq!(game.realm.world.voxel(t, 101), world::Voxel::new(COMBWICK_LIT, 3), "both see four lit combwicks");
        assert_eq!(game.realm.world.get(t, 102), AIR);
    }
    assert_eq!(g.inv.count(craft::COMBWICK), 1, "a fifth does not fit");
    step_all(&mut [&mut h, &mut g], 4);
    assert_eq!((h.realm.world.block_light(t, 101), g.realm.world.block_light(t, 101)), (12, 12));
    // an empty hand puts them out and a cinder lights them again, for both
    g.hotbar = (0..craft::HOTBAR_SLOTS).find(|&s| g.inv.hotbar_item(s) == craft::NOTHING).unwrap();
    click(&mut g, &mut h, (at, None));
    for game in [&h, &g] {
        assert_eq!(game.realm.world.voxel(t, 101), world::Voxel::new(COMBWICK, 3));
    }
    g.hotbar = g.inv.find_in_hotbar(craft::CINDER).unwrap();
    click(&mut g, &mut h, (at, None));
    for game in [&h, &g] {
        assert_eq!(game.realm.world.voxel(t, 101), world::Voxel::new(COMBWICK_LIT, 3));
    }
    assert_eq!(g.inv.count(craft::CINDER), 1, "lighting keeps the cinder");
}

#[test]
fn a_guest_hangs_a_lantern_from_a_hangchain_and_breaking_the_chain_drops_both() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Hanger", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let t = h.realm.world.grid.ring(g.player.body.tile, 2)[8];
    h.realm.world.set_edit(t, 104, world::STONE);
    h.give_guest_item(1, craft::HANGCHAIN, 1);
    h.give_guest_item(1, craft::LANTERN, 1);
    settle(&mut [&mut h, &mut g]);
    for (item, hit, cell) in [(craft::HANGCHAIN, (t, 104), (t, 103)), (craft::LANTERN, (t, 103), (t, 102))] {
        g.hotbar = g.inv.find_in_hotbar(item).unwrap();
        g.target = Some((hit, Some(cell)));
        g.pending_place = true;
        g.place_block();
        settle(&mut [&mut h, &mut g]);
    }
    for game in [&h, &g] {
        assert_eq!(game.realm.world.get(t, 103), HANGCHAIN);
        assert_eq!(game.realm.world.voxel(t, 102), world::Voxel::new(LANTERN, HANG));
    }
    g.change_block(t, 103, AIR);
    settle(&mut [&mut h, &mut g]);
    for game in [&h, &g] {
        assert_eq!((game.realm.world.get(t, 103), game.realm.world.get(t, 102)), (AIR, AIR));
    }
    let dropped: Vec<craft::Item> = h.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
    assert!(dropped.contains(&craft::LANTERN), "the lantern drops when its hangchain goes");
}
