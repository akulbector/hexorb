use super::*;
use crate::net::Msg;
use crate::planet::Grid;

fn game() -> Game {
    Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true })
}

/// A cow standing `blocks` away from the player, and the point to aim at.
fn cow_ahead(g: &mut Game, blocks: f32) -> (usize, Vec3) {
    let up = g.player.up();
    let angle = blocks * block_size(g.realm.world.spec(), up * g.realm.world.spec().radius(101.0)) / g.realm.world.spec().radius(101.0);
    let dir = (up * angle.cos() + planet::tangent_frame(up).0 * angle.sin()).normalize();
    let i = g.realm.mobs.spawn(&g.realm.world, Kind::Cow, dir, 101.01);
    let m = &g.realm.mobs.list[i];
    (i, m.body.world_at(g.realm.world.spec(), m.body.height * 0.5))
}

fn fly(g: &mut Game, seconds: f32) {
    for _ in 0..(seconds / STEP) as usize {
        g.update_shots(STEP);
    }
}

#[test]
fn holding_and_releasing_a_sling_throws_one_stone() {
    let mut g = game();
    g.inv = Inventory::new();
    g.inv.add(craft::SLING, 1);
    g.inv.add(craft::SLING_STONE, 3);
    g.hotbar = 0;
    let wear = g.inv.slot(0).unwrap().durability;
    // a tap is too short to throw
    g.mouse_right = true;
    g.aim(STEP);
    g.mouse_right = false;
    g.aim(STEP);
    assert!(g.realm.shots.list.is_empty());
    assert_eq!(g.inv.count(craft::SLING_STONE), 3);
    // a full draw throws at full power
    g.mouse_right = true;
    for _ in 0..90 {
        g.aim(STEP);
    }
    assert!((g.draw_fraction() - 1.0).abs() < 1e-6, "the draw stops at full");
    g.mouse_right = false;
    g.aim(STEP);
    assert_eq!(g.realm.shots.list.len(), 1);
    let s = &g.realm.shots.list[0];
    assert_eq!((s.kind, s.owner, s.damage), (Shot::SlingStone, Owner::Player(0), Shot::SlingStone.def().damage));
    assert_eq!(g.inv.count(craft::SLING_STONE), 2);
    assert_eq!(g.inv.slot(0).unwrap().durability, wear - 1, "the sling wears");
    // with no ammunition the sling does not draw
    g.inv.remove(craft::SLING_STONE, 2);
    g.mouse_right = true;
    g.aim(1.0);
    assert_eq!(g.draw_fraction(), 0.0);
}

#[test]
fn a_stone_hits_the_creature_in_its_path_and_pushes_it() {
    let mut g = game();
    let (i, at) = cow_ahead(&mut g, 6.0);
    let eye = g.player.eye_world(g.realm.world.spec());
    let id = g.realm.mobs.list[i].id;
    let before = g.realm.mobs.list[i].state.health;
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, at - eye, 1.0, Owner::Player(0));
    fly(&mut g, 0.6);
    assert!(g.realm.shots.list.is_empty(), "the stone stopped at the cow");
    let m = &g.realm.mobs.list[g.realm.mobs.index_of(id).unwrap()];
    assert_eq!(m.state.health, before - Shot::SlingStone.def().damage);
    assert!(m.body.vel.dot(at - eye) > 0.0, "pushed along the throw");
}

#[test]
fn a_wall_stops_a_stone_and_a_miss_falls_and_expires() {
    let mut g = game();
    let (i, at) = cow_ahead(&mut g, 6.0);
    let eye = g.player.eye_world(g.realm.world.spec());
    let before = g.realm.mobs.list[i].state.health;
    let mid = g.realm.world.grid.locate((eye + at) * 0.5);
    for k in 101..105 {
        g.realm.world.set_raw(mid, k, world::STONE);
    }
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, at - eye, 1.0, Owner::Player(0));
    fly(&mut g, 0.6);
    assert!(g.realm.shots.list.is_empty(), "the wall stopped the stone");
    assert_eq!(g.realm.mobs.list[i].state.health, before);
    for k in 101..105 {
        g.realm.world.set_raw(mid, k, world::AIR);
    }
    // thrown up and away from the cow: it slows, turns and falls apart
    let away = g.player.up() * 3.0 - (at - eye).normalize();
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, away, 0.5, Owner::Player(0));
    let vy = |s: &Flying| s.vel.dot(s.pos.normalize());
    let rising = vy(&g.realm.shots.list[0]);
    fly(&mut g, 0.5);
    assert!(vy(&g.realm.shots.list[0]) < rising, "gravity pulls it down");
    fly(&mut g, Shot::SlingStone.def().lifetime);
    assert!(g.realm.shots.list.is_empty());
    assert_eq!(g.realm.mobs.list[i].state.health, before);
}

#[test]
fn a_stone_never_hits_its_thrower_and_other_players_only_with_pvp() {
    let mut g = game();
    let feet = g.player.feet_world(g.realm.world.spec());
    let eye = g.player.eye_world(g.realm.world.spec());
    // straight down from the eyes: through the thrower and into the ground
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, -g.player.up(), 1.0, Owner::Player(0));
    fly(&mut g, 0.3);
    assert!(g.realm.shots.list.is_empty());
    assert_eq!(g.player.health, MAX_HEALTH);
    // a creature's stone hits the player
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye + (eye - feet), -g.player.up(), 1.0, Owner::Creature(7));
    fly(&mut g, 0.3);
    assert!(g.player.health < MAX_HEALTH);
    // another player's stone passes through unless pvp is on
    let targets = g.shot_targets();
    let s = Flying { tonic: None, impact: None, id: 1, kind: Shot::SlingStone, pos: eye + (eye - feet), vel: -g.player.up(), owner: Owner::Player(3), damage: 1.0, age: 0.0, pierce: 0, hit_mobs: Vec::new(), no_stick: false, spear: None };
    let down = -g.player.up();
    assert_eq!(first_hit(&g.realm.world, &g.realm.mobs, &Targets { players: &targets, keeper: None, quake: None, pvp: false }, &s, down, 4.0).map(|h| h.1), Some(Struck::Terrain));
    assert_eq!(first_hit(&g.realm.world, &g.realm.mobs, &Targets { players: &targets, keeper: None, quake: None, pvp: true }, &s, down, 4.0).map(|h| h.1), Some(Struck::Player(0)));
}

#[test]
fn shots_survive_a_save_and_a_snapshot() {
    let mut g = game();
    let eye = g.player.eye_world(g.realm.world.spec());
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, g.player.look_dir(), 0.7, Owner::Player(2));
    g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, g.player.up(), 1.0, Owner::Creature(9));
    fly(&mut g, 0.1);
    let saved = g.realm.entities(true);
    let path = std::env::temp_dir().join(format!("hexorb-shots-{}.bin", std::process::id()));
    let path = path.to_str().unwrap();
    g.realm.world.save(path, &g.save_state(), &[], &saved).unwrap();
    let file = World::read_save(path).unwrap();
    std::fs::remove_file(path).unwrap();
    let before = g.realm.shots.list.clone();
    g.realm.shots = Shots::default();
    g.realm.restore_entities(&file.entities);
    assert_eq!(g.realm.shots.list, before);
    assert_ne!(g.realm.shots.fire(g.realm.world.spec(), Shot::SlingStone, eye, g.player.up(), 1.0, Owner::Player(0)).id, before[1].id);
    let snap = Msg::Snapshot { host_t: 1.0, time: 2.0, players: vec![], entities: saved.clone() }.encode();
    let Ok(Msg::Snapshot { entities, .. }) = Msg::decode(&snap[4..]) else { panic!("snapshot did not decode") };
    let spec = g.realm.world.spec().clone();
    let seen: Vec<Flying> = entities.iter().filter_map(|e| read_shot(&spec, e)).collect();
    assert_eq!(seen, before);
    let e = shot_entity(&before[0]);
    assert!(read_shot(&spec, &NetEntity { body: vec![0, 2, 0, 0, 0, 0], ..e.clone() }).is_none(), "short body");
    assert!(read_shot(&spec, &NetEntity { id: 5, ..e }).is_none(), "not a projectile id");
}

/// Let a Cinderstilt 10 blocks away throw once, then let the ember fly,
/// moving the player `dodge` blocks sideways as soon as it is thrown.
fn ember_at_player(dodge: f32) -> (Game, f32) {
    let mut g = game();
    let up = g.player.up();
    let (e1, e2) = planet::tangent_frame(up);
    let r = g.realm.world.spec().radius(101.0);
    g.realm.mobs.spawn(&g.realm.world, Kind::Cinderstilt, (up + e1 * 10.0 / r).normalize(), 101.01);
    let night = -up;
    for _ in 0..200 {
        let events = g.realm.mobs.update_safe(&g.realm.world, &[&g.player.body], &[0.0], night, &mobs::Spawning::OFF, STEP);
        if let Some(MobEvent::Shoot { owner, shot, from, aim, .. }) = events.into_iter().find(|e| matches!(e, MobEvent::Shoot { .. })) {
            g.realm.shots.fire(g.realm.world.spec(), shot, from, aim, 1.0, Owner::Creature(owner));
            break;
        }
    }
    assert_eq!(g.realm.shots.list.len(), 1, "it threw");
    let b = &mut g.player.body;
    b.dir = (b.dir + e2 * dodge / r).normalize();
    b.tile = g.realm.world.grid.locate(b.dir);
    let before = g.player.health;
    fly(&mut g, 2.0);
    assert!(g.realm.shots.list.is_empty(), "the ember came down");
    (g, before)
}

#[test]
fn a_cinderstilt_ember_hits_a_player_who_stands_and_misses_one_who_steps_aside() {
    let (g, before) = ember_at_player(0.0);
    assert_eq!(g.player.health, before - Shot::Ember.def().damage);
    let (g, before) = ember_at_player(2.5);
    assert_eq!(g.player.health, before);
}

#[test]
fn one_float_per_line_rests_only_on_water() {
    let mut g = game();
    let tile = g.player.body.tile;
    g.inv.add(craft::LINE, 1);
    assert_eq!(load(&mut g.inv, 0, false), Some((Shot::Float, None)));
    let dir = g.player.up();
    let from = dir * g.realm.world.spec().radius(103.);
    g.realm.world.set_edit(tile, 101, world::WATER);
    for _ in 0..2 {
        g.realm.shots.fire(g.realm.world.spec(), Shot::Float, from, -dir, 1., Owner::Player(0));
    }
    assert_eq!(g.realm.shots.list.len(), 1);
    fly(&mut g, 1.);
    assert_eq!(g.realm.shots.list[0].vel, Vec3::ZERO);
    fly(&mut g, 30.);
    assert_eq!(g.realm.shots.list.len(), 1, "it waits on the water");
    assert!(g.realm.drops.list.is_empty(), "nothing comes back without reeling in");
    g.realm.world.set_edit(tile, 101, AIR);
    g.realm.shots.fire(g.realm.world.spec(), Shot::Float, from, -dir, 1., Owner::Player(0));
    fly(&mut g, 5.);
    assert!(g.realm.shots.list.is_empty(), "a float on dry ground goes");
}

#[test]
fn bow_draw_uses_arrows_and_prefers_the_off_hand() {
    let mut g = game();
    g.inv = Inventory::new();
    g.hotbar = 0;
    for item in [craft::BOW, craft::SLING_STONE, craft::ARROW, craft::CINDER_ARROW] {
        g.inv.add(item, 1);
    }
    assert!(g.inv.swap(3, craft::OFF_HAND));
    g.mouse_right = true;
    g.aim(0.55);
    let half = g.draw_fraction();
    assert!((0.4..0.45).contains(&half));
    g.mouse_right = false;
    g.aim(STEP);
    let quick = g.realm.shots.list[0].clone();
    assert_eq!(quick.kind, Shot::FireArrow);
    assert_eq!(g.inv.off_hand(), craft::NOTHING);
    g.mouse_right = true;
    g.aim(2.);
    assert_eq!(g.draw_fraction(), 1.);
    g.mouse_right = false;
    g.aim(STEP);
    let full = &g.realm.shots.list[1];
    assert_eq!(full.kind, Shot::Arrow);
    assert!(full.vel.length() > quick.vel.length() && full.damage > quick.damage);
    assert!(load(&mut g.inv, 0, false).is_none());
    assert_eq!(g.inv.count(craft::SLING_STONE), 1);
    let draw = craft::boon::offers(11, craft::BOW).find(|m| m.boon == craft::boon::Boon::Draw).unwrap();
    let mut slots = *g.inv.slots();
    slots[0].as_mut().unwrap().mark = Some(draw);
    g.inv.set_slots(slots);
    g.drawn = 0.55;
    assert!(g.draw_fraction() > half);
}

#[test]
fn arrows_stick_return_once_and_leave_glimmer_light() {
    let mut g = game();
    g.inv = Inventory::new();
    g.player = Player::new(&g.realm.world, g.player.up(), 101.01);
    for kind in [Shot::Arrow, Shot::GlowArrow] {
        let eye = g.player.eye_world(g.realm.world.spec());
        g.realm.shots.fire(g.realm.world.spec(), kind, eye, -g.player.up(), 1., Owner::Player(0));
        fly(&mut g, 0.22);
        let s = &g.realm.shots.list[0];
        assert_eq!(s.impact, Some(Impact::Stuck));
        let mut e = shot_entity(s);
        assert_eq!(read_shot(g.realm.world.spec(), &e).as_ref(), Some(s));
        e.body.push(42);
        assert!(read_shot(g.realm.world.spec(), &e).is_none());
        fly(&mut g, 1.);
        assert_eq!(g.inv.count(kind.def().arrow.unwrap()), 1);
        assert_eq!(g.realm.shots.lights()[0][3] > 0., kind.def().glow);
        fly(&mut g, 21.);
        assert!(g.realm.shots.list.is_empty());
        assert_eq!(g.realm.shots.lights()[0][3], 0.);
        assert_eq!(g.inv.count(kind.def().arrow.unwrap()), 1);
    }
}

#[test]
fn a_cinder_arrow_burns_until_water_puts_it_out() {
    let mut g = game();
    let (i, at) = cow_ahead(&mut g, 6.);
    let eye = g.player.eye_world(g.realm.world.spec());
    g.realm.shots.fire(g.realm.world.spec(), Shot::FireArrow, eye, at - eye, 1., Owner::Player(0));
    fly(&mut g, 0.5);
    let hp = g.realm.mobs.list[i].state.health;
    assert!(matches!(g.realm.shots.list[0].impact, Some(Impact::Burning(_))));
    fly(&mut g, 1.);
    assert_eq!(g.realm.mobs.list[i].state.health, hp - 1.);
    g.realm.mobs.list[i].body.in_water = true;
    fly(&mut g, 2.);
    assert!(g.realm.shots.list.is_empty());
    assert_eq!(g.realm.mobs.list[i].state.health, hp - 1.);
}

#[test]
fn burst_flasks_fly_with_their_dose_and_reach_nearby_creatures_only() {
    use crate::effects::Effect::Drag;
    let mut g = game();
    let t = craft::tonics::Tonic { kind: Drag, rank: 1, thrown: true };
    let (near, at) = cow_ahead(&mut g, 2.);
    let (far, _) = cow_ahead(&mut g, 6.);
    g.inv = Inventory::new();
    g.inv.add(t.item(), 1);
    g.mouse_right = true;
    g.aim(0.5);
    g.mouse_right = false;
    g.aim(STEP);
    assert_eq!(g.inv.count(t.item()), 0);
    let shot = &g.realm.shots.list[0];
    let mut e = shot_entity(shot);
    assert_eq!(read_shot(g.realm.world.spec(), &e).as_ref(), Some(shot));
    e.body.pop();
    assert!(read_shot(g.realm.world.spec(), &e).is_none());
    g.shot_landed(Struck::Creature(near), &shot.clone(), at);
    assert_eq!(g.realm.mobs.list[near].state.effects.level(Drag), 2.);
    assert_eq!(g.needs.vitals.effects.level(Drag), 2.);
    assert_eq!(g.realm.mobs.list[far].state.effects.level(Drag), 0.);
}

#[test]
fn a_murkbrewer_flask_carries_drag_over_lan_and_slows_the_player_where_it_bursts() {
    use crate::effects::Effect::Drag;
    let mut g = game();
    let up = g.player.up();
    g.time = noon_at(up) + DAY_LENGTH * 0.5;
    g.safe = 0.0;
    let r = g.realm.world.spec().radius(101.0);
    let (e1, _) = planet::tangent_frame(up);
    g.realm.mobs.spawn(&g.realm.world, Kind::Murkbrewer, (up + e1 * 7.0 / r).normalize(), 101.01);
    let mut thrown = None;
    for _ in 0..600 {
        g.update_mobs(STEP, false);
        if thrown.is_none() {
            thrown = g.realm.shots.list.first().cloned();
        }
        g.update_shots(STEP);
        if g.needs.vitals.effects.level(Drag) > 0. {
            break;
        }
    }
    let s = thrown.expect("it threw");
    assert_eq!((s.kind, s.tonic, s.damage), (Shot::Flask, Kind::Murkbrewer.flask(), 0.0));
    assert!(matches!(s.owner, Owner::Creature(_)));
    let snap = Msg::Snapshot { host_t: 1.0, time: 2.0, players: vec![], entities: vec![shot_entity(&s)] }.encode();
    let Ok(Msg::Snapshot { entities, .. }) = Msg::decode(&snap[4..]) else { panic!("snapshot did not decode") };
    assert_eq!(read_shot(g.realm.world.spec(), &entities[0]), Some(s), "a guest sees the same flask and dose");
    assert_eq!(g.needs.vitals.effects.level(Drag), 1., "the burst slowed the player");
    assert_eq!(g.player.health, MAX_HEALTH, "the flask itself does no damage");
}

#[test]
fn crank_bow_loads_carries_loaded_and_supports_forked_and_skewer() {
    use crate::craft::boon::{Boon, Mark};
    let mut g = game();
    g.inv = Inventory::new();
    g.hotbar = 0;
    g.inv.add(craft::CRANK_BOW, 1);
    g.inv.add(craft::ARROW, 3);

    // Slow to load: 1.0 s is not full yet; 2.0 s locks the arrow in.
    g.mouse_right = true;
    g.aim(1.0);
    assert_eq!(g.inv.slot(0).unwrap().charge, 0);
    g.aim(1.0);
    assert_ne!(g.inv.slot(0).unwrap().charge, 0, "full draw locks the arrow into the crank bow");
    assert_eq!(g.inv.count(craft::ARROW), 2);
    assert!(g.realm.shots.list.is_empty(), "loading does not immediately fire");

    // Can be carried loaded across slot switch and save/wire round-trip.
    g.hotbar = 1;
    g.mouse_right = false;
    g.aim(STEP);
    let loaded = g.inv.slot(0).unwrap();
    let mut w = crate::net::W::default();
    loaded.write(&mut w);
    assert_eq!(craft::Stack::read(&mut crate::net::R::new(&w.0)).unwrap(), Some(loaded));
    g.hotbar = 0;

    // Clicking fires immediately at high damage.
    g.mouse_right = true;
    g.aim(STEP);
    assert_eq!(g.inv.slot(0).unwrap().charge, 0);
    assert_eq!(g.realm.shots.list.len(), 1);
    assert!(g.realm.shots.list[0].damage > Shot::Arrow.def().damage);
    g.realm.shots.list.clear();
    g.mouse_right = false;
    g.aim(STEP);

    // Forked multi-shot launches 3 arrows from 1 loaded shot.
    let mut slots = *g.inv.slots();
    slots[0].as_mut().unwrap().mark = Some(Mark { boon: Boon::Forked, rank: 1 });
    g.inv.set_slots(slots);
    g.mouse_right = true;
    g.aim(2.0);
    g.mouse_right = false;
    g.aim(STEP);
    g.mouse_right = true;
    g.aim(STEP);
    assert_eq!(g.realm.shots.list.len(), 3, "Forked fires three arrows");
    assert_eq!(g.inv.count(craft::ARROW), 1, "Forked consumes one arrow");
    g.realm.shots.list.clear();
    g.mouse_right = false;
    g.aim(STEP);

    // Skewer pierces through two creatures lined up ahead.
    let mut slots = *g.inv.slots();
    slots[0].as_mut().unwrap().mark = Some(Mark { boon: Boon::Skewer, rank: 2 });
    g.inv.set_slots(slots);
    let (c1, at1) = cow_ahead(&mut g, 4.0);
    let (c2, _) = cow_ahead(&mut g, 7.0);
    let hp1 = g.realm.mobs.list[c1].state.health;
    let hp2 = g.realm.mobs.list[c2].state.health;
    g.mouse_right = true;
    g.aim(2.0);
    g.mouse_right = false;
    g.aim(STEP);
    let eye = g.player.eye_world(g.realm.world.spec());
    let dir = (at1 - eye).normalize();
    g.fire_crank(0, eye, dir, Owner::Player(0));
    fly(&mut g, 0.5);
    assert!(g.realm.mobs.list[c1].state.health < hp1, "Skewer hit first creature");
    assert!(g.realm.mobs.list[c2].state.health < hp2, "Skewer pierced into second creature");
}

#[test]
fn tide_spear_flies_underwater_returns_with_recall_and_calls_storm_lightning() {
    use crate::craft::boon::{Boon, Mark};
    let mut g = game();
    g.inv = Inventory::new();
    g.hotbar = 0;
    g.player = Player::new(&g.realm.world, g.player.up(), 101.01);

    // Fill a water pool ahead and compare underwater speed of Arrow vs Tide spear.
    let eye = g.player.eye_world(g.realm.world.spec());
    let fwd = g.player.look_dir();
    let tiles: Vec<u32> = g.realm.world.grid.ring(g.player.body.tile, 10).into_iter().collect();
    for t in tiles {
        for k in 101..=105 {
            g.realm.world.set_edit(t, k, world::WATER);
        }
    }
    g.realm.shots.fire(g.realm.world.spec(), Shot::Arrow, eye, fwd, 1.0, Owner::Player(0));
    g.realm.shots.fire(g.realm.world.spec(), Shot::Spear, eye, fwd, 1.0, Owner::Player(0));
    let arrow_v0 = g.realm.shots.list[0].vel.length();
    let spear_v0 = g.realm.shots.list[1].vel.length();
    for _ in 0..15 {
        g.update_shots(STEP);
    }
    let arrow_ratio = g.realm.shots.list[0].vel.length() / arrow_v0;
    let spear_ratio = g.realm.shots.list[1].vel.length() / spear_v0;
    assert!(spear_ratio > arrow_ratio + 0.15, "spear keeps speed underwater ({spear_ratio:.2} vs arrow {arrow_ratio:.2})");
    g.realm.shots.list.clear();

    // Plain spear lands and drops its stack for pickup; Recall returns straight to inventory.
    let mut plain = craft::Stack::new(craft::TIDE_SPEAR, 1).unwrap();
    plain.durability = 200;
    let mut slots = *g.inv.slots();
    slots[0] = Some(plain);
    g.inv.set_slots(slots);
    g.throw_spear(0, eye, -g.player.up(), 1.0, Owner::Player(0));
    assert!(g.inv.slot(0).is_none());
    fly(&mut g, 0.3);
    assert!(g.realm.drops.list.iter().any(|d| d.state.stack.item == craft::TIDE_SPEAR && d.state.stack.durability == 199));
    g.realm.drops.list.clear();

    let mut recall = craft::Stack::new(craft::TIDE_SPEAR, 1).unwrap();
    recall.mark = Some(Mark { boon: Boon::Recall, rank: 1 });
    let mut slots = *g.inv.slots();
    slots[0] = Some(recall);
    g.inv.set_slots(slots);
    g.throw_spear(0, eye, -g.player.up(), 1.0, Owner::Player(0));
    assert!(g.inv.slot(0).is_none());
    fly(&mut g, 0.3);
    assert_eq!(g.inv.slot(0).unwrap().item, craft::TIDE_SPEAR);
    assert_eq!(g.inv.slot(0).unwrap().mark, recall.mark);

    // Stormcall calls lightning during a storm and not in clear weather.
    let mut storm_spear = craft::Stack::new(craft::TIDE_SPEAR, 1).unwrap();
    storm_spear.mark = Some(Mark { boon: Boon::Stormcall, rank: 1 });
    let t_land = g.realm.world.grid.neighbors(g.player.body.tile)[0];
    for k in 101..=105 { g.realm.world.set_edit(t_land, k, world::AIR); }
    let hit_pos = g.realm.world.grid.center(t_land) * g.realm.world.spec().radius(101.0);
    g.realm.weather.set_forced(0.0);
    let mut sf = g.realm.shots.fire(g.realm.world.spec(), Shot::Spear, eye, -g.player.up(), 1.0, Owner::Player(0)).clone();
    sf.spear = Some(storm_spear);
    g.shot_landed(Struck::Terrain, &sf, hit_pos);
    assert!(g.storm.bolts.is_empty(), "no lightning in clear weather");

    g.realm.weather.set_forced_storm();
    g.shot_landed(Struck::Terrain, &sf, hit_pos);
    assert!(!g.storm.bolts.is_empty(), "Stormcall calls lightning in a storm");
}
