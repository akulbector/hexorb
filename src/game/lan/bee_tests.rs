//! Bees and hives between a host and a guest.

use super::tests::*;
use super::*;
use crate::defs::creatures::HONEY_FULL;

#[test]
fn a_guest_sees_the_host_s_bees_and_empties_a_hive_through_the_host() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Keeper", flat_world());
    h.time = crate::game::noon_at(h.player.up());
    let t = h.realm.world.grid.ring(g.player.body.tile, 2)[10];
    h.realm.world.set_edit(t, 104, world::Voxel::new(world::WILD_HIVE, HONEY_FULL));
    h.realm.world.set_edit(h.realm.world.grid.neighbors(t)[0], 101, world::SKYBELL);
    step_all(&mut [&mut h, &mut g], 200);
    settle(&mut [&mut h, &mut g]);
    assert!(g.realm.mobs.list.iter().any(|m| m.state.kind == Kind::Bee), "the guest sees the bees");
    assert_eq!(g.realm.world.voxel(t, 104).state(), HONEY_FULL, "and the full hive");
    h.give_guest_item(1, craft::SMOKE_POT, 1);
    settle(&mut [&mut h, &mut g]);
    g.hotbar = 0;
    g.target = Some(((t, 104), None));
    assert!(g.use_field());
    settle(&mut [&mut h, &mut g]);
    for game in [&h, &g] {
        assert_eq!(game.realm.world.voxel(t, 104).state(), 0, "the hive is empty for both");
    }
    assert_eq!((g.inv.count(craft::HONEY), g.inv.count(craft::HONEYCOMB)), (2, 1));
    assert_eq!(h.realm.mobs.list.iter().filter(|m| m.state.kind == Kind::Bee).count(), h.realm.mobs.bees_out((t, 104)), "no guards came out");
}
