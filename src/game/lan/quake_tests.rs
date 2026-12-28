//! A guest sees the Quakeback the host called up, and can hurt it.

use super::tests::{host_of, join, step_all, NET_LOCK};
use super::*;
use crate::defs::blocks::{CINDER_BRICK, QUAKESTONE};
use crate::defs::realms::RealmId;
use crate::game::quake::machine::{Phase, Quake};
use crate::planet::{Grid, PlanetSize};

fn small() -> World {
    World::flat(Grid::new(PlanetSize::by_name("Small").unwrap().spec()), 40)
}

fn until(h: &mut Game, g: &mut Game, what: &str, done: impl Fn(&Game, &Game) -> bool) {
    let t = std::time::Instant::now();
    while !done(h, g) {
        assert!(t.elapsed() < Duration::from_secs(60), "{what}");
        h.player.health = 20.0;
        g.player.health = 20.0;
        step_all(&mut [&mut *h, &mut *g], 1);
    }
}

#[test]
fn a_guest_sees_the_quakeback_and_hurts_it() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Rowan", small());
    step_all(&mut [&mut h, &mut g], 10);
    // the host builds a cairn by its feet and sets a banner on it
    let t = h.realm.world.grid.neighbors(h.player.body.tile)[0];
    let t = if h.realm.world.grid.is_pentagon(t) { h.realm.world.grid.neighbors(t)[1] } else { t };
    for c in h.realm.world.grid.neighbors(t) {
        h.change_block(c, 41, CINDER_BRICK);
    }
    h.change_block(t, 41, QUAKESTONE);
    h.cairn_lit((t, 41), h.player.body.dir);
    assert!(h.realm.quake.is_some());
    until(&mut h, &mut g, "the guest never saw it rouse", |_, g| g.realm.quake.as_ref().is_some_and(|q| q.k.phase == Phase::Rousing));
    // the guest goes to stand beside where it comes up
    let at = h.realm.quake.as_ref().unwrap().at;
    let by = h.realm.world.spec().along(at, 0.0, 3.0);
    {
        let Role::Host(x) = &mut h.role else { panic!("not hosting") };
        let c = &mut x.clients[0];
        c.body = None;
        c.track = Default::default();
        c.conn.send(&Msg::Moved { realm: RealmId::SURFACE.0, dir: by.into(), y: 41.01 });
    }
    until(&mut h, &mut g, "it never came up for the guest", |h, g| {
        h.realm.quake.as_ref().is_some_and(|q| q.k.open()) && g.realm.quake.as_ref().is_some_and(|q| q.k.open())
    });
    let (hq, gq) = (h.realm.quake.as_ref().unwrap(), g.realm.quake.as_ref().unwrap());
    assert!((hq.k.health - gq.k.health).abs() < 1.0 && hq.altar == gq.altar);
    assert!(gq.at.distance(hq.at) < 0.05, "the guest sees it where it is");
    assert_eq!(hq.k.max_health, Quake::scaled(2), "both players were near when it was called");
    // the guest's blow reaches it through the host
    let before = hq.k.health;
    let blow = crate::combat::Blow { damage: 8.0, knockback: 0.0, from: g.player.up() };
    g.swing_at_quake(blow);
    until(&mut h, &mut g, "the guest's blow never landed", |h, _| h.realm.quake.as_ref().is_some_and(|q| q.k.health < before));
    until(&mut h, &mut g, "the guest never saw the blow", |h, g| {
        g.realm.quake.as_ref().is_some_and(|q| (q.k.health - h.realm.quake.as_ref().unwrap().k.health).abs() < 0.01)
    });
}
