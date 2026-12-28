//! Compost bins between a host and a guest.

use super::tests::*;
use super::*;
use crate::defs::blocks::{BIN_FULL, BIN_GIVES, BIN_READY, COMPOST_BIN};

#[test]
fn a_guest_fills_a_bin_and_takes_out_the_compost() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Gardener", flat_world());
    step_all(&mut [&mut h, &mut g], 120);
    let at = (h.realm.world.grid.ring(g.player.body.tile, 2)[8], 101);
    h.realm.world.set_edit(at.0, at.1, COMPOST_BIN);
    h.give_guest_item(1, craft::LEAVES, 8);
    settle(&mut [&mut h, &mut g]);
    g.hotbar = g.inv.find_in_hotbar(craft::LEAVES).unwrap();
    g.target = Some((at, None));
    let mut uses = 0;
    while h.realm.world.voxel(at.0, at.1).state() < BIN_FULL && uses < 8 {
        assert!(g.use_field());
        settle(&mut [&mut h, &mut g]);
        uses += 1;
    }
    for game in [&h, &g] {
        assert_eq!(game.realm.world.voxel(at.0, at.1).state(), BIN_FULL, "both see the full bin");
    }
    assert_eq!(g.inv.count(craft::LEAVES), 8 - uses, "the host took one leaf a click");
    h.realm.world.set_edit(at.0, at.1, world::Voxel::new(COMPOST_BIN, BIN_READY));
    settle(&mut [&mut h, &mut g]);
    assert!(g.use_field());
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.count(craft::COMPOST), BIN_GIVES as u32);
    for game in [&h, &g] {
        assert_eq!(game.realm.world.voxel(at.0, at.1).state(), 0, "the bin is empty for both");
    }
}
