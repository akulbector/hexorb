use super::*;
use crate::defs::blocks::{HEART_ALTAR, HOME_LIGHT, TETHER_SPENT};
use crate::defs::items;
use crate::game::realm::Realm;
use shots::Owner;

/// A lone player standing on the keep's floor in Hollowheart, three tiles
/// from the altar, with the keep loaded.
fn hollow_game() -> (Game, (u32, i32), heart::KeepPlan) {
    let mut g = Game::new(World::flat(Grid::new(PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.enter_realm(RealmId::HOLLOW, Vec3::Y, 120.0);
    let plan = heart::keep_plan(&g.realm.world.grid.lat, g.realm.world.seed);
    let dir = g.realm.world.grid.center(plan.centre);
    let map = world::stream::RegionMap::new(&g.realm.world.grid);
    g.realm.world.load_near(&map, &[dir], 30.0, 2);
    let altar = g.keep_altar().expect("the keep is loaded");
    stand(&mut g, plan.home, altar.1);
    (g, altar, plan)
}

fn stand(g: &mut Game, t: u32, k: i32) {
    g.player = Player::new(&g.realm.world, g.realm.world.grid.center(t), k as f32);
}

/// Steps of the keeper and the projectiles; the player is kept alive.
fn steps(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.sim_steps += 1;
        g.player.health = MAX_HEALTH;
        g.step_keeper(STEP);
        g.update_shots(STEP);
    }
}

fn until(g: &mut Game, what: &str, done: impl Fn(&Game) -> bool) {
    for _ in 0..60 * 60 {
        if done(g) {
            return;
        }
        steps(g, 1);
    }
    panic!("{what}");
}

/// The keeper awake and hovering, as after waking.
fn hovering(g: &mut Game) {
    steps(g, 1);
    until(g, "it never woke and rose", |g| g.realm.boss.k.phase == Phase::Hover);
}

fn dropped(g: &Game, item: Item) -> usize {
    g.realm.drops.list.iter().filter(|d| d.state.stack.item == item).map(|d| d.state.stack.count as usize).sum()
}

#[test]
fn the_wave_warning_is_long_and_rings_pulse_over_the_floor() {
    assert!(machine::tell(Attack::Wave) >= 1.8, "time to see the rings and get ready to jump");
    let (mut g, ..) = hollow_game();
    hovering(&mut g);
    g.realm.boss.k.phase = Phase::Hover;
    g.mob_buf.clear();
    g.mesh_keeper();
    let calm = g.mob_buf.len();
    g.realm.boss.k.phase = Phase::Tell(Attack::Wave);
    g.realm.boss.k.t = 0.2;
    g.mob_buf.clear();
    g.mesh_keeper();
    assert!(g.mob_buf.len() > calm, "a ring is drawn on the floor during the warning");
}

#[test]
fn a_player_on_the_floor_wakes_it_and_its_volley_flies_at_them() {
    let (mut g, _, _) = hollow_game();
    assert_eq!(g.realm.boss.k.phase, Phase::Dormant);
    hovering(&mut g);
    until(&mut g, "no shard flew", |g| g.realm.shots.list.iter().any(|s| s.kind == Shot::KeeperShard && s.owner == Owner::Creature(KEEPER_ID)));
    let s = g.realm.shots.list.iter().find(|s| s.kind == Shot::KeeperShard).unwrap();
    let to_player = (g.player.body.world_at(g.realm.world.spec(), 1.0) - s.pos).normalize();
    assert!(s.vel.normalize().dot(to_player) > 0.9, "the shard flies at the player");
}

#[test]
fn an_arrow_hurts_the_open_core_and_glances_off_closed_plates() {
    let (mut g, altar, _) = hollow_game();
    hovering(&mut g);
    let shoot = |g: &mut Game| {
        let spec = g.realm.world.spec().clone();
        let core = g.realm.boss.core(&spec, altar);
        let side = planet::tangent_frame(core.normalize()).0;
        let from = core + side * 5.0 * core.length() * (spec.q - 1.0);
        g.realm.shots.fire(&spec, Shot::Arrow, from, core - from, 1.0, Owner::Player(0));
        for _ in 0..30 {
            g.update_shots(STEP);
        }
    };
    let full = g.realm.boss.k.health;
    shoot(&mut g);
    assert_eq!(g.realm.boss.k.health, full, "closed plates turn the arrow aside");
    g.realm.boss.k.phase = Phase::Stunned;
    shoot(&mut g);
    assert!(g.realm.boss.k.health < full, "the open core takes the arrow");
}

#[test]
fn a_raised_shield_sends_a_shard_back_into_the_core() {
    let (mut g, altar, _) = hollow_game();
    hovering(&mut g);
    g.inv.add(craft::SHIELD, 1);
    let i = (0..craft::SLOTS).find(|&i| g.inv.slot(i).is_some_and(|s| s.item == craft::SHIELD)).unwrap();
    g.inv_swap(i, craft::OFF_HAND);
    g.hotbar = 8;
    g.mouse_right = true;
    let spec = g.realm.world.spec().clone();
    let core = g.realm.boss.core(&spec, altar);
    let me = g.player.up();
    g.player.heading = (core.normalize() - me * core.normalize().dot(me)).normalize();
    assert!(g.guarding());
    let chest = g.player.body.world_at(&spec, 1.2);
    let full = g.realm.boss.k.health;
    g.realm.shots.fire(&spec, Shot::KeeperShard, core, chest - core, 1.0, Owner::Creature(KEEPER_ID));
    for _ in 0..60 * 4 {
        g.player.health = MAX_HEALTH;
        g.update_shots(STEP);
    }
    assert_eq!(g.realm.boss.k.health, full - Shot::KeeperShard.def().damage, "its own shard bit it");
    assert_eq!(g.player.health, MAX_HEALTH, "the shield took the shard");
}

#[test]
fn pulling_a_tether_stone_drags_it_down_and_the_stone_recharges() {
    let (mut g, altar, plan) = hollow_game();
    hovering(&mut g);
    let t = plan.tethers[0];
    stand(&mut g, t, altar.1 + 1);
    let body = crate::player::Body::new(&g.realm.world, g.player.body.dir, g.player.body.y, 0.3, 1.8);
    assert!(farm::use_cell(&mut g.realm.world, &mut g.inv, 0, &body, (t, altar.1)));
    assert_eq!(g.realm.world.get(t, altar.1), TETHER_SPENT);
    steps(&mut g, 1);
    assert_eq!(g.realm.boss.k.phase, Phase::Stunned);
    assert!(g.realm.boss.k.open() && g.realm.boss.k.low());
    assert!(matches!(TETHER_SPENT.def().tick, Some((_, _, crate::defs::Tick::Burnout(TETHER_STONE)))));
}

#[test]
fn the_first_win_drops_the_prizes_opens_the_way_home_and_shows_the_ending_once() {
    let (mut g, altar, plan) = hollow_game();
    hovering(&mut g);
    g.hurt_keeper(g.realm.boss.k.max_health + 1.0, Hit::Shard);
    assert_eq!(g.realm.boss.k.phase, Phase::Dying);
    until(&mut g, "it never died", |g| g.realm.boss.k.phase == Phase::Dormant);
    assert_eq!(g.realm.boss.k.wins, 1);
    assert_eq!((dropped(&g, items::SAILWING), dropped(&g, items::KEEPER_TROPHY)), (1, 1));
    assert_eq!(dropped(&g, items::SKYQUILL), 3);
    assert!(g.realm.motes.snapshots(true).count() > 0, "a lump of experience");
    for up in 0..3 {
        assert_eq!(g.realm.world.get(plan.home, altar.1 + up), HOME_LIGHT);
    }
    assert!(g.wells.get((RealmId::HOLLOW, plan.home, altar.1)).is_some(), "the way home is a well");
    assert_eq!(HOME_LIGHT.def().leads, Some(RealmId::SURFACE));
    assert!(g.ending.is_some() && g.seen_ending.contains(""));
    assert!(g.skip_ending() && g.ending.is_none());
    steps(&mut g, 120);
    assert_eq!(g.realm.boss.k.phase, Phase::Dormant, "a beaten keeper stays down");
    // summoned again with a heartkey in the altar
    g.inv.add(items::HEARTKEY, 1);
    g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == items::HEARTKEY).unwrap();
    let body = crate::player::Body::new(&g.realm.world, g.player.body.dir, g.player.body.y, 0.3, 1.8);
    assert!(farm::use_in_mode(false, &mut g.realm.world, &mut g.inv, g.hotbar, &body, altar));
    assert_eq!(g.inv.count(items::HEARTKEY), 0, "the key is spent");
    hovering(&mut g);
    g.hurt_keeper(g.realm.boss.k.max_health + 1.0, Hit::Shard);
    until(&mut g, "it never died again", |g| g.realm.boss.k.phase == Phase::Dormant);
    assert_eq!(g.realm.boss.k.wins, 2);
    assert_eq!((dropped(&g, items::SAILWING), dropped(&g, items::KEEPER_TROPHY)), (1, 1), "the prizes drop once");
    assert_eq!(dropped(&g, items::SKYQUILL), 6);
    assert!(g.ending.is_none(), "the ending shows once");
    assert_eq!(g.realm.world.get(altar.0, altar.1), HEART_ALTAR, "the altar is ready for another key");
}

#[test]
fn a_beaten_keeper_rests_until_a_key_is_set_in_the_altar() {
    let (mut g, _, _) = hollow_game();
    g.realm.boss.k.wins = 1;
    steps(&mut g, 300);
    assert_eq!(g.realm.boss.k.phase, Phase::Dormant);
}

#[test]
fn a_fight_saved_and_loaded_goes_on_where_it_was() {
    let (mut g, _, _) = hollow_game();
    hovering(&mut g);
    until(&mut g, "no slam came", |g| g.realm.boss.k.phase == Phase::Tell(Attack::Slam));
    g.hurt_keeper(10.0, Hit::Shard);
    let saved = g.realm.entities(true);
    let (mut back, _, _) = hollow_game();
    back.realm.restore_entities(&saved);
    let (a, b) = (&g.realm.boss, &back.realm.boss);
    assert_eq!(a.k, b.k);
    assert!(a.mark.distance(b.mark) < 1e-5 && a.at.distance(b.at) < 1e-5);
    assert_eq!(back.realm.boss.k.stage(), g.realm.boss.k.stage());
    assert!(back.realm.entities(true).iter().filter_map(read_keeper).count() == 1);
    let surface = Realm::new(RealmId::SURFACE, World::flat(Grid::new(PlanetSpec::new(40)), 50));
    assert!(surface.entities(true).iter().all(|e| e.kind != KEEPER_KIND), "only Hollowheart keeps a keeper");
}

#[test]
fn damaged_keeper_entities_are_skipped() {
    let (g, _, _) = hollow_game();
    let good = keeper_entity(g.realm.world.spec(), &g.realm.boss);
    assert!(read_keeper(&good).is_some());
    let mut bad = Vec::new();
    bad.push(NetEntity { id: 1, ..good.clone() });
    bad.push(NetEntity { pos: [f32::NAN; 3], ..good.clone() });
    bad.push(NetEntity { body: good.body[..good.body.len() - 1].to_vec(), ..good.clone() });
    let mut long = good.body.clone();
    long.push(0);
    bad.push(NetEntity { body: long, ..good.clone() });
    for (at, v) in [(0, 9u8), (1, 7)] {
        let mut b = good.body.clone();
        b[at] = v;
        bad.push(NetEntity { body: b, ..good.clone() });
    }
    let mut nan = good.body.clone();
    nan[6..10].copy_from_slice(&f32::NAN.to_le_bytes());
    bad.push(NetEntity { body: nan, ..good.clone() });
    let mut over = good.body.clone();
    over[6..10].copy_from_slice(&1.0e9f32.to_le_bytes());
    bad.push(NetEntity { body: over, ..good.clone() });
    for (i, e) in bad.iter().enumerate() {
        assert!(read_keeper(e).is_none(), "bad keeper {i} was read");
    }
    let mut r = Realm::new(RealmId::HOLLOW, World::flat(Grid::new(PlanetSpec::new(40)), 50));
    r.restore_entities(&bad);
    assert_eq!(r.boss, Boss::default());
}

#[test]
fn leaving_the_realm_mid_fight_lets_it_heal_and_rest() {
    let (mut g, _, _) = hollow_game();
    hovering(&mut g);
    g.hurt_keeper(40.0, Hit::Shard);
    g.enter_realm(RealmId::SURFACE, Vec3::Y, 51.0);
    let hollow = g.away.iter().find(|r| r.id == RealmId::HOLLOW).unwrap();
    assert_eq!(hollow.boss.k.phase, Phase::Dormant);
    assert_eq!(hollow.boss.k.health, hollow.boss.k.max_health);
}

#[test]
fn the_ending_section_round_trips_and_rejects_damage() {
    let seen: std::collections::HashSet<String> = ["".to_string(), "deep".to_string()].into();
    assert_eq!(reward::decode(&reward::encode(&seen)).unwrap(), seen);
    let good = reward::encode(&seen);
    assert!(reward::decode(&good[..good.len() - 1]).is_err());
    assert!(reward::decode(&[2, 0, 0, 0, 0]).is_err());
    assert!(reward::decode(&[1, 255, 255, 255, 255]).is_err());
    let mut long = good.clone();
    long.push(1);
    assert!(reward::decode(&long).is_err());
}

#[test]
fn a_player_thrown_into_the_air_by_the_last_blow_still_sees_the_ending() {
    let (mut g, altar, plan) = hollow_game();
    hovering(&mut g);
    g.hurt_keeper(g.realm.boss.k.max_health + 1.0, Hit::Shard);
    // high over the floor as it falls; steps() keeps the player in place
    stand(&mut g, plan.home, altar.1 + 20);
    until(&mut g, "it never died", |g| g.realm.boss.k.phase == Phase::Dormant);
    assert!(g.ending.is_some());
}

#[test]
fn every_floor_tile_is_in_the_fight_and_the_wall_is_not() {
    let (mut g, altar, plan) = hollow_game();
    for &t in &plan.floor {
        let dir = g.realm.world.grid.center(t);
        assert!(g.on_floor(altar, dir, altar.1 as f32 + 1.0), "floor tile {t} counts as out of the keep");
    }
    for &t in &plan.wall {
        let dir = g.realm.world.grid.center(t);
        assert!(!g.on_floor(altar, dir, altar.1 as f32 + 1.0), "wall tile {t} counts as in the keep");
    }
    // backed into a corner by the inner wall for longer than the reset takes
    hovering(&mut g);
    g.hurt_keeper(20.0, Hit::Shard);
    let corner = plan.floor.iter().copied().max_by(|&a, &b| {
        let c = g.realm.world.grid.center(plan.centre);
        let d = |t| g.realm.world.spec().blocks_between(c, g.realm.world.grid.center(t));
        d(a).total_cmp(&d(b))
    }).unwrap();
    stand(&mut g, corner, altar.1 + 1);
    steps(&mut g, 60 * 15);
    assert_ne!(g.realm.boss.k.phase, Phase::Dormant, "it rested with a player in the corner");
    assert!(g.realm.boss.k.health < g.realm.boss.k.max_health);
}

#[test]
fn it_still_rests_once_everyone_has_left_the_keep() {
    let (mut g, altar, plan) = hollow_game();
    hovering(&mut g);
    g.hurt_keeper(20.0, Hit::Shard);
    let outside = plan.wall[0];
    let out = g.realm.world.grid.tile(outside).nbr.iter().copied().find(|&n| !plan.floor.contains(&n) && !plan.wall.contains(&n)).unwrap();
    stand(&mut g, out, altar.1 + 1);
    until(&mut g, "it never rested", |g| g.realm.boss.k.phase == Phase::Dormant);
    assert_eq!(g.realm.boss.k.health, g.realm.boss.k.max_health);
}

#[test]
fn a_beaten_keeper_rests_dark_to_one_side_and_its_prizes_lie_by_the_altar() {
    let (mut g, altar, _) = hollow_game();
    hovering(&mut g);
    g.hurt_keeper(g.realm.boss.k.max_health + 1.0, Hit::Shard);
    until(&mut g, "it never died", |g| g.realm.boss.k.phase == Phase::Dormant);
    let (rest, loot) = heart::keep_rest(&g.realm.world.grid.lat, g.realm.world.seed);
    let spec = g.realm.world.spec().clone();
    for d in g.realm.drops.list.iter() {
        let at = d.body.dir;
        assert!(spec.blocks_between(at, g.realm.world.grid.center(loot)) < 1.5, "a prize fell away from its tile");
        assert!(spec.blocks_between(at, g.realm.world.grid.center(altar.0)) > 1.0, "a prize lies on the altar");
    }
    steps(&mut g, 60 * 8);
    assert!(g.realm.boss.beaten());
    assert!(spec.blocks_between(g.realm.boss.at, g.realm.world.grid.center(rest)) < 0.5, "it moved aside");
    assert!(g.realm.boss.height < 0.5, "it lies on the floor");
}

#[test]
fn the_keep_cannot_be_dug_in_survival_while_the_keeper_is_awake() {
    let (mut g, altar, plan) = hollow_game();
    let brick = (plan.floor[0], altar.1 - 1);
    assert_ne!(g.realm.world.get(brick.0, brick.1), world::AIR, "the floor is brick");
    assert!(!g.keep_guarded(brick), "asleep, the keep is like any other building");
    hovering(&mut g);
    assert!(g.keep_guarded(brick) && g.keep_guarded(altar) && g.keep_guarded((plan.wall[0], altar.1 + 1)));
    g.target = Some((brick, None));
    g.mouse_left = true;
    for _ in 0..60 * 20 {
        g.dig_block(STEP);
    }
    assert_ne!(g.realm.world.get(brick.0, brick.1), world::AIR, "the brick was dug out mid-fight");
    g.hurt_keeper(g.realm.boss.k.max_health + 1.0, Hit::Shard);
    until(&mut g, "it never died", |g| g.realm.boss.k.phase == Phase::Dormant);
    assert!(!g.keep_guarded(brick));
}
