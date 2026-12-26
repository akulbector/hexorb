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
    let surface_edits = h.realm.world.edits.len();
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
    for _ in 0..4 {
        h.stream_step();
    }
    let c = core(&h);
    assert_eq!(c.world.loaded_count(), 0);
    assert!(c.stream.is_none());
    assert!(c.parked_entities.values().flatten().any(|e| Some(e.id) == cow), "the cow waits with its region");
}
