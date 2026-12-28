//! A guest who comes into Hollowheart while the host fights the
//! Heartkeeper sees the fight as it is, makes the keeper tougher by
//! standing on the floor, and can hurt it.

use super::tests::{host_of, join, step_all, NET_LOCK};
use super::*;
use crate::defs::realms::RealmId;
use crate::game::boss::machine::{Keeper, Phase, BASE_HEALTH};
use crate::planet::{Grid, PlanetSize};
use crate::world::heart;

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
        h.stream_step();
        g.stream_step();
    }
}

/// Send the guest to stand at `dir` and layer `y` in Hollowheart, as the
/// host does at the end of a journey.
fn send_guest(h: &mut Game, dir: Vec3, y: f32) {
    // take in the poses already sent from the surface first; a real
    // guest sends none while sinking into a gate
    step_all(&mut [&mut *h], 1);
    h.ensure_realm(RealmId::HOLLOW);
    let Role::Host(x) = &mut h.role else { panic!("not hosting") };
    let c = &mut x.clients[0];
    c.realm = RealmId::HOLLOW;
    c.regions.clear();
    c.waiting.clear();
    c.body = None;
    c.track = Default::default();
    c.start_dir = dir;
    c.conn.send(&Msg::Moved { realm: RealmId::HOLLOW.0, dir: dir.into(), y });
}

#[test]
fn a_guest_who_joins_mid_fight_sees_the_stage_toughens_the_keeper_and_hurts_it() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Late", small());
    step_all(&mut [&mut h, &mut g], 10);
    // the host stands on the keep's floor and wakes the keeper
    h.enter_realm(RealmId::HOLLOW, Vec3::Y, 120.0);
    let plan = heart::keep_plan(&h.realm.world.grid.lat, h.realm.world.seed);
    let centre = h.realm.world.grid.center(plan.centre);
    let map = world::stream::RegionMap::new(&h.realm.world.grid);
    h.realm.world.load_near(&map, &[centre], 30.0, 2);
    let altar = h.keep_altar().expect("the keep is loaded");
    h.player = crate::player::Player::new(&h.realm.world, h.realm.world.grid.center(plan.tethers[0]), altar.1 as f32 + 1.0);
    until(&mut h, &mut g, "the keeper never woke", |h, _| h.realm.boss.k.phase == Phase::Hover);
    h.hurt_keeper(h.realm.boss.k.max_health * 0.4, crate::game::boss::machine::Hit::Shard);
    assert_eq!(h.realm.boss.k.stage(), 1, "the second stage");
    // the guest arrives mid-fight and sees the same stage and health
    let home = h.realm.world.grid.center(plan.home);
    send_guest(&mut h, home, altar.1 as f32 + 0.01);
    until(&mut h, &mut g, "the guest never saw the fight", |h, g| {
        g.realm.id == RealmId::HOLLOW && g.realm.boss.k.awake() && g.realm.boss.k.stage() == h.realm.boss.k.stage() && g.keep_altar().is_some()
    });
    assert_eq!(g.realm.boss.k.wins, 0);
    assert!((g.realm.boss.k.health - h.realm.boss.k.health).abs() < 1.0);
    // standing on the floor too, the guest makes it half as tough again
    until(&mut h, &mut g, "the keeper never grew for two", |h, g| {
        h.realm.boss.k.max_health == Keeper::scaled(2) && g.realm.boss.k.max_health == Keeper::scaled(2)
    });
    assert_eq!(Keeper::scaled(2), BASE_HEALTH * 1.5);
    // the guest's sword reaches the stunned keeper through the host
    h.realm.boss.k.phase = Phase::Stunned;
    h.realm.boss.height = 0.9;
    let before = h.realm.boss.k.health;
    let blow = crate::combat::Blow { damage: 8.0, knockback: 0.0, from: g.player.up() };
    g.swing_at_keeper(blow);
    until(&mut h, &mut g, "the guest's blow never landed", |h, _| h.realm.boss.k.health < before);
}

#[test]
fn every_first_time_winner_on_the_floor_sees_the_ending() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host_of(small());
    let mut g = join(&mut h, &addr, "Birch", small());
    step_all(&mut [&mut h, &mut g], 10);
    h.enter_realm(RealmId::HOLLOW, Vec3::Y, 120.0);
    let plan = heart::keep_plan(&h.realm.world.grid.lat, h.realm.world.seed);
    let centre = h.realm.world.grid.center(plan.centre);
    let map = world::stream::RegionMap::new(&h.realm.world.grid);
    h.realm.world.load_near(&map, &[centre], 30.0, 2);
    let altar = h.keep_altar().expect("the keep is loaded");
    h.player = crate::player::Player::new(&h.realm.world, h.realm.world.grid.center(plan.tethers[0]), altar.1 as f32 + 1.0);
    let home = h.realm.world.grid.center(plan.home);
    send_guest(&mut h, home, altar.1 as f32 + 0.01);
    until(&mut h, &mut g, "the keeper never grew for two", |h, g| {
        g.realm.id == RealmId::HOLLOW && h.realm.boss.k.max_health == Keeper::scaled(2) && h.realm.boss.k.phase == Phase::Hover
    });
    h.hurt_keeper(h.realm.boss.k.max_health + 1.0, crate::game::boss::machine::Hit::Shard);
    until(&mut h, &mut g, "the keeper never fell", |h, _| h.realm.boss.k.phase == Phase::Dormant);
    assert!(h.ending.is_some(), "the host sees the ending");
    until(&mut h, &mut g, "the guest never saw the ending", |_, g| g.ending.is_some());
}
