//! A guest fishing on a host's world.

use super::tests::{flat_world, host, join, step_all, NET_LOCK};
use super::*;
use crate::game::shots::Owner;

/// Water three tiles around `t`, two blocks deep, in both worlds.
fn pond(games: &mut [&mut Game], t: u32) {
    for g in games.iter_mut() {
        for n in g.realm.world.grid.ring(t, 3) {
            for k in 99..=100 {
                g.realm.world.set_edit(n, k, world::WATER);
            }
        }
    }
}

#[test]
fn a_guests_float_shows_on_both_sides_and_reeling_in_on_a_bite_lands_a_catch() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Angler", flat_world());
    step_all(&mut [&mut h, &mut g], 20);
    let gid = g.local_player_id();
    h.give_guest_item(gid, craft::LINE, 1);
    let t = g.player.body.tile;
    pond(&mut [&mut h, &mut g], t);
    step_all(&mut [&mut h, &mut g], 20);
    g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::LINE).expect("the guest has the line");
    // a short click casts a short way
    let up = g.player.up();
    let eye = g.player.eye_world(g.realm.world.spec());
    g.look_at(eye + (planet::tangent_frame(up).0 - up) * 10.0);
    g.mouse_right = true;
    g.aim(crate::game::STEP);
    g.mouse_right = false;
    g.aim(crate::game::STEP);
    let ours = |x: &Game| x.realm.shots.list.iter().find(|s| s.owner == Owner::Player(gid)).cloned();
    let start = Instant::now();
    while !(ours(&h).is_some_and(|s| s.vel == Vec3::ZERO) && ours(&g).is_some_and(|s| s.vel == Vec3::ZERO)) {
        step_all(&mut [&mut h, &mut g], 1);
        std::thread::sleep(Duration::from_millis(2));
        assert!(start.elapsed() < Duration::from_secs(10), "the float never settled on both sides");
    }
    let lines = |x: &mut Game| {
        x.mob_buf.clear();
        x.mesh_floats();
        x.mob_buf.len()
    };
    assert!(lines(&mut g) > lines(&mut h) / 2 && lines(&mut h) > 0, "both draw the float and its line");
    // the guest reels in early in a bite it sees
    while g.float_bite(&ours(&g).unwrap()).is_none_or(|b| b > 0.3) {
        step_all(&mut [&mut h, &mut g], 1);
        std::thread::sleep(Duration::from_millis(2));
        assert!(start.elapsed() < Duration::from_secs(40), "no bite came");
    }
    assert!(h.float_bite(&ours(&h).unwrap()).is_some(), "the host sees the same bite");
    g.mouse_right = true;
    g.aim(crate::game::STEP);
    assert!(ours(&g).is_none(), "the line comes in at once on the guest");
    let caught = |x: &Game| crate::defs::loot::catch::CATCHES.iter().map(|r| r.item).chain([x.realm.world.biome(t).def().fish]).map(|i| x.inv.count(i)).sum::<u32>();
    let before = caught(&g);
    step_all(&mut [&mut h, &mut g], 3);
    assert!(ours(&h).is_none());
    let start = Instant::now();
    while caught(&g) == before && start.elapsed() < Duration::from_secs(3) {
        step_all(&mut [&mut h, &mut g], 1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(caught(&g) > before, "the catch lands at the guest's feet and is picked up");
}
