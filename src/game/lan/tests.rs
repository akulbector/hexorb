use super::*;
use crate::game::{GameOpts, STEP};
use crate::planet::Grid;
use std::sync::Mutex;

/// The network tests each hold several worlds; run them one at a time.
pub(super) static NET_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn flat_world() -> World {
    let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100);
    for t in 0..w.spec().tile_count() as u32 {
        w.set_raw(t, 100, world::GRASS);
        w.set_raw(t, 0, world::BEDROCK);
    }
    w.compute_all_surface_floors();
    w.rehash_regions();
    w
}

pub(super) fn opts() -> GameOpts {
    GameOpts {
        smoke: false,
    }
}

pub(super) fn host() -> (Game, String) {
    host_of(flat_world())
}

pub(super) fn host_of(w: World) -> (Game, String) {
    let mut g = Game::new(w, opts());
    g.name = "Host".into();
    g.start_hosting(net::listen("127.0.0.1:0".parse().unwrap()).unwrap(), None, false);
    let addr = match &g.role {
        Role::Host(h) => h.address.clone(),
        _ => unreachable!(),
    };
    (g, addr)
}

pub(super) fn step_all(games: &mut [&mut Game], steps: usize) {
    for _ in 0..steps {
        for g in games.iter_mut() {
            g.net_frame_begin();
            g.update(STEP);
            g.net_step();
            g.net_frame_end();
        }
        std::thread::sleep(Duration::from_micros(300));
    }
}

/// Exchange messages without simulating, so nothing new changes and
/// everything already changed reaches everyone.
pub(super) fn settle(games: &mut [&mut Game]) {
    for _ in 0..8 {
        for g in games.iter_mut() {
            g.net_frame_begin();
            g.net_step();
            g.net_frame_end();
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

pub(super) fn join(hostg: &mut Game, addr: &str, name: &str, world: World) -> Game {
    let mut j = Joining::start(addr, name, planet::layout_hash());
    let t = Instant::now();
    loop {
        hostg.net_frame_begin();
        hostg.net_frame_end();
        match j.poll() {
            JoinPoll::Ready => break,
            JoinPoll::Failed(e) => panic!("join failed: {e}"),
            JoinPoll::Waiting(_) => {}
        }
        assert!(t.elapsed() < Duration::from_secs(10), "join timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
    Game::new_guest(world, j, opts())
}

fn mob_health(g: &Game, id: u32) -> Option<f32> {
    g.realm.mobs.list.iter().find(|m| m.id == id).map(|m| m.state.health)
}

#[test]
fn host_and_guests_reach_the_same_world() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    // edits before anyone joins
    let t0 = h.player.body.tile;
    let ring = h.realm.world.grid.ring(t0, 6);
    for &t in &ring[20..30] {
        h.realm.world.set_edit(t, 101, world::BRICK);
    }
    h.realm.world.set_edit(ring[40], 100, world::AIR);
    // a guest whose generated world differs in one region gets it fixed
    let mut gw = flat_world();
    gw.set_raw(ring[50], 60, world::DIRT);
    gw.rehash_regions();
    let mut g1 = join(&mut h, &addr, "Alice", gw);
    step_all(&mut [&mut h, &mut g1], 20);
    match &g1.role {
        Role::Guest(g) => assert!(g.regions_differed == 1 && g.in_world_at.is_some(), "{}", g.world_check),
        _ => unreachable!(),
    }
    assert_eq!(h.realm.world.all_cells(), g1.realm.world.all_cells(), "guest has the edited world after joining");
    // host gives the guest a lamp to place and a wood axe (4 dmg) for combat
    let g1_id = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(g1_id, craft::LAMP, 1);
    h.give_guest_item(g1_id, craft::WOOD_AXE, 1);
    step_all(&mut [&mut h, &mut g1], 10);
    assert_eq!(g1.inv.hotbar_item(0), craft::LAMP);
    assert_eq!(g1.inv.hotbar_item(1), craft::WOOD_AXE);
    // edits from both sides (guest places from slot 0, digs with slot 0)
    g1.hotbar = 0;
    g1.inv.take_from_slot(0, 1);
    g1.change_block(ring[60], 101, world::LAMP);
    g1.change_block(ring[61], 100, world::AIR);
    h.change_block(ring[62], 101, world::PLANKS);
    // fluid flow, simulated by the host only
    h.change_block(ring[70], 101, world::WATER);
    h.change_block(ring[80], 101, world::LAVA);
    // a mob, damaged from both sides
    let mdir = h.realm.world.grid.center(ring[90]);
    let mi = h.realm.mobs.spawn(&h.realm.world, Kind::Mossback, mdir, 101.01);
    let mid = h.realm.mobs.list[mi].id;
    step_all(&mut [&mut h, &mut g1], 30);
    let gi = g1.realm.mobs.index_of(mid).expect("guest sees the mob");
    g1.hotbar = 1;
    g1.strike_mob(gi, combat::swing(craft::NOTHING, false, g1.player.up()));
    // a second hit within the creature's invulnerable time would not count
    step_all(&mut [&mut h, &mut g1], 30);
    let hi = h.realm.mobs.index_of(mid).unwrap();
    h.strike_mob(hi, combat::swing(craft::NOTHING, false, h.player.up()));
    // a second and a third guest join late
    let mut g2 = join(&mut h, &addr, "Bob", flat_world());
    let mut g3 = join(&mut h, &addr, "Cleo", flat_world());
    step_all(&mut [&mut h, &mut g1, &mut g2, &mut g3], 360);
    settle(&mut [&mut h, &mut g1, &mut g2, &mut g3]);
    assert!(h.realm.world.stone_made > 0 || h.realm.world.get(ring[70], 101) == world::WATER);
    let wet = ring.iter().filter(|&&t| world::is_water(h.realm.world.get(t, 101))).count();
    assert!(wet > 5, "water flowed on the host ({wet} cells)");
    for g in [&g1, &g2, &g3] {
        assert_eq!(h.realm.world.all_cells(), g.realm.world.all_cells(), "{} sees the same blocks", g.name);
        assert_eq!(g.realm.world.get(ring[60], 101), world::LAMP);
        assert!(!g.realm.world.get(ring[61], 100).is_solid(), "the dug cell is open (water may have run in)");
        let hh = mob_health(&h, mid);
        let gh = mob_health(g, mid);
        assert!(hh.is_some() && gh.is_some(), "mob alive on both");
        assert!((hh.unwrap() - gh.unwrap()).abs() < 0.5, "mob health {hh:?} vs {gh:?}");
        assert!(hh.unwrap() < 8.0 - 3.9, "both hits landed: {hh:?}");
        assert!((g.time - h.time).abs() < 0.5, "time of day {} vs {}", g.time, h.time);
        assert_eq!(g.remotes.len(), 3, "{} sees the other three players", g.name);
    }
    assert_eq!(h.remotes.len(), 3);
    assert_eq!(h.players_online().len(), 4);
    // the guests see the host where the host is
    let hp = h.player.feet_world(h.realm.world.spec());
    let seen = g2.remotes.iter().find(|r| r.id == 0).unwrap().feet;
    assert!((seen - hp).length() < 0.5);
    // a refused change is corrected (bedrock cannot be dug, and placing an item the guest lacks is refused)
    let bed = h.realm.world.cell_index(ring[5], 0);
    g1.realm.world.set_synced(bed, world::AIR.into());
    if let Role::Guest(g) = &mut g1.role {
        g.conn.send(&Msg::SetCell {
            cell: bed,
            expect: world::BEDROCK.into(),
            to: world::AIR.into(),
            slot: 0,
        });
    }
    let fake_place = h.realm.world.cell_index(ring[6], 101);
    g1.realm.world.set_synced(fake_place, world::LAMP.into());
    if let Role::Guest(g) = &mut g1.role {
        g.conn.send(&Msg::SetCell {
            cell: fake_place,
            expect: world::AIR.into(),
            to: world::LAMP.into(),
            slot: 0,
        });
    }
    // and a guest cannot dig far from where it stands
    let far_tile = h.realm.world.grid.locate(-g1.player.up());
    let far = h.realm.world.cell_index(far_tile, 50);
    let far_was = h.realm.world.voxel_at(far);
    assert!(far_was.block().def().breakable() && far_was.block() != world::AIR);
    if let Role::Guest(g) = &mut g1.role {
        g.conn.send(&Msg::SetCell { cell: far, expect: far_was, to: world::AIR.into(), slot: 0 });
    }
    step_all(&mut [&mut h, &mut g1, &mut g2, &mut g3], 10);
    assert_eq!(g1.realm.world.voxel_at(bed).block(), world::BEDROCK);
    assert_eq!(g1.realm.world.voxel_at(fake_place).block(), world::AIR, "host refused unowned block placement");
    assert_eq!(h.realm.world.voxel_at(far), far_was, "host refused a dig across the planet");
    // the host leaving is reported to every guest
    h.host_shutdown();
    drop(h);
    step_all(&mut [&mut g1, &mut g2, &mut g3], 5);
    for g in [&g1, &g2, &g3] {
        assert!(g.lost_reason().is_some_and(|r| r.contains("host closed")), "{:?}", g.lost_reason());
    }
}

#[test]
fn rejoin_restores_player_state() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Dana", flat_world());
    let target = h.realm.world.grid.center(h.realm.world.grid.ring(h.player.body.tile, 9)[200]);
    g.player = crate::player::Player::new(&g.realm.world, target, 101.01);
    g.player.health = 13.0;
    let cid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    // host authoritatively gives Dana logs, bricks and a stone pick; Dana crafts,
    // splits a stack, and digs a block (wearing the pick's durability by 1)
    h.give_guest_item(cid, craft::BRICK, 7);
    h.give_guest_item(cid, craft::STONE_PICK, 1);
    h.give_guest_item(cid, craft::LOG, 2);
    step_all(&mut [&mut h, &mut g], 15);
    assert!(g.craft(0)); // 1 log -> 4 planks
    assert!(g.inv_split(0, 12)); // split 7 bricks -> 3 in slot 0, 4 in slot 12
    g.hotbar = 1; // stone pick
    let dig_tile = h.realm.world.grid.neighbors(g.player.body.tile)[0];
    g.change_block(dig_tile, 100, world::AIR);
    step_all(&mut [&mut h, &mut g], 30);
    let expected_dur = craft::STONE_PICK.def().durability - 1;
    assert_eq!(g.inv.slot(1).unwrap().durability, expected_dur, "host synced tool wear to guest");
    assert_eq!(g.inv.slot(0), craft::Stack::new(craft::BRICK, 3));
    assert_eq!(g.inv.slot(12), craft::Stack::new(craft::BRICK, 4));
    assert_eq!(g.inv.count(craft::PLANKS), 4);
    assert_eq!(g.inv.count(craft::DIRT), 1);
    let pos = g.player.feet_world(g.realm.world.spec());
    if let Role::Host(host) = &mut h.role {
        host.clients[0].needs.vitals=world::Vitals{xp:0,food:51.,air:7.,..Default::default()};
    }
    // a clean quit
    g.guest_leave();
    drop(g);
    step_all(&mut [&mut h], 5);
    assert!(matches!(&h.role, Role::Host(x) if x.clients.is_empty()));
    let mut g = join(&mut h, &addr, "dana", flat_world());
    assert!((g.player.feet_world(g.realm.world.spec()) - pos).length() < 0.05, "position restored");
    assert_eq!(g.player.health, 13.0);
    assert_eq!(g.needs.vitals,world::Vitals{xp:0,food:51.,air:7.,..Default::default()});
    assert_eq!(g.inv.slot(0), craft::Stack::new(craft::BRICK, 3));
    assert_eq!(g.inv.slot(12), craft::Stack::new(craft::BRICK, 4));
    assert_eq!(g.inv.slot(1).unwrap().durability, expected_dur, "partial tool durability restored");
    assert_eq!(g.inv.count(craft::PLANKS), 4);
    // losing the network (socket dropped without a goodbye)
    let cid2 = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(cid2, craft::SAND, 3);
    step_all(&mut [&mut h, &mut g], 10);
    assert_eq!(g.inv.count(craft::SAND), 3);
    drop(g);
    let t = Instant::now();
    while matches!(&h.role, Role::Host(x) if !x.clients.is_empty()) && t.elapsed() < Duration::from_secs(5) {
        step_all(&mut [&mut h], 1);
    }
    let g = join(&mut h, &addr, "Dana", flat_world());
    assert_eq!(g.inv.count(craft::SAND), 3);
    assert_eq!(g.inv.count(craft::BRICK), 7);
    assert_eq!(g.inv.slot(1).unwrap().durability, expected_dur);
    // the host's save holds the guest's exact slots and durability
    let saves = h.all_player_saves();
    assert!(
        saves.iter().any(|(n, s)| n.eq_ignore_ascii_case("dana")
            && s.slots[1].is_some_and(|st| st.item == craft::STONE_PICK && st.durability == expected_dur)
            && craft::Inventory::from_slots(s.slots).count(craft::SAND) == 3),
        "{saves:?}"
    );
}

/// Stalkers next to a body, for the respawn tests.
fn stalkers_near(g: &Game, dir: Vec3) -> usize {
    g.realm.mobs
        .list
        .iter()
        .filter(|m| m.state.kind == Kind::Gloomstalker && (m.body.dir - dir).length() * g.realm.world.spec().r_sea < 32.0)
        .count()
}

fn put_stalker_by(g: &mut Game, dir: Vec3, y: f32) {
    let ring = g.realm.world.grid.ring(g.realm.world.grid.locate(dir), 2);
    let near = g.realm.world.grid.center(*ring.last().unwrap());
    g.realm.mobs.spawn(&g.realm.world, Kind::Gloomstalker, near, y + 0.01);
}

#[test]
fn respawn_is_safe_and_closes_crafting() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Dana", flat_world());
    h.time = crate::game::noon_at(h.spawn.0) + crate::game::DAY_LENGTH * 0.5;
    step_all(&mut [&mut h, &mut g], 10);
    assert!(h.is_night() && g.is_night(), "night on both sides");

    // a hit while crafting closes the crafting screen
    h.craft_open = true;
    h.hurt(1.0, None);
    assert!(!h.craft_open && h.regrab, "a hit closes crafting");

    // the host dies with the crafting screen open and stalkers at the spawn point
    let (sd, sy) = (h.player.body.dir, h.player.body.y);
    for _ in 0..3 {
        put_stalker_by(&mut h, sd, sy);
    }
    h.craft_open = true;
    h.player.health = 0.0;
    step_all(&mut [&mut h, &mut g], 1);
    assert_eq!(h.deaths, 1);
    assert!(!h.craft_open, "death closes crafting");
    assert_eq!(stalkers_near(&h, h.player.body.dir), 0, "stalkers at the spawn point removed");
    // one that arrives during the first seconds is removed too and does no harm
    let (md, my) = (h.player.body.dir, h.player.body.y);
    put_stalker_by(&mut h, md, my);
    step_all(&mut [&mut h, &mut g], 4 * 60);
    assert_eq!(h.player.health, MAX_HEALTH, "no damage just after respawning");
    assert_eq!(h.deaths, 1);

    // the guest dies the same way; the host's mobs leave them alone too
    g.craft_open = true;
    g.player.health = 0.0;
    step_all(&mut [&mut h, &mut g], 1);
    assert!(!g.craft_open, "guest's crafting closes on death");
    step_all(&mut [&mut h, &mut g], 20);
    let (gd, gy) = match &h.role {
        Role::Host(x) => x.clients[0].body.as_ref().map(|b| (b.dir, b.y)).expect("guest body on host"),
        _ => unreachable!(),
    };
    for _ in 0..3 {
        put_stalker_by(&mut h, gd, gy);
    }
    step_all(&mut [&mut h, &mut g], 3 * 60);
    assert_eq!(stalkers_near(&h, gd), 0, "stalkers by the guest removed");
    assert_eq!(g.player.health, MAX_HEALTH, "guest unhurt just after respawning");
    assert_eq!(g.deaths, 1);
}

#[test]
fn mismatches_are_refused_clearly() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    // a different protocol version
    let mut raw = Conn::new(std::net::TcpStream::connect(&addr).unwrap()).unwrap();
    raw.send(&Msg::Hello {
        protocol: net::PROTOCOL + 1,
        version: "9.9.9".into(),
        name: "Old".into(),
        grid_hash: 0,
    });
    raw.flush();
    let mut got = Vec::new();
    let t = Instant::now();
    while got.is_empty() && t.elapsed() < Duration::from_secs(5) {
        h.net_frame_begin();
        h.net_frame_end();
        raw.recv(&mut got);
        std::thread::sleep(Duration::from_millis(2));
    }
    match &got[..] {
        [Msg::Refuse { reason }] => assert!(reason.contains("Version mismatch") && reason.contains("9.9.9"), "{reason}"),
        other => panic!("{other:?}"),
    }
    // a different grid
    let mut j = Joining::start(&addr, "Eve", 12345);
    let t = Instant::now();
    let msg = loop {
        h.net_frame_begin();
        h.net_frame_end();
        match j.poll() {
            JoinPoll::Failed(e) => break e,
            JoinPoll::Ready => panic!("joined with a wrong grid"),
            JoinPoll::Waiting(_) => {}
        }
        assert!(t.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(msg.contains("different planet grid"), "{msg}");
    // a name already in use
    let mut j = Joining::start(&addr, "host", planet::layout_hash());
    let t = Instant::now();
    let msg = loop {
        h.net_frame_begin();
        h.net_frame_end();
        match j.poll() {
            JoinPoll::Failed(e) => break e,
            JoinPoll::Ready => panic!("joined with a taken name"),
            JoinPoll::Waiting(_) => {}
        }
        assert!(t.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(msg.contains("already in this game"), "{msg}");
    // the port is in use
    let port = match &h.role {
        Role::Host(x) => x.port,
        _ => unreachable!(),
    };
    let e = net::listen(format!("127.0.0.1:{port}").parse().unwrap()).unwrap_err();
    assert!(e.contains("in use"), "{e}");
    // a wrong address
    let mut j = Joining::start("127.0.0.1:1", "Finn", 0);
    let t = Instant::now();
    let msg = loop {
        match j.poll() {
            JoinPoll::Failed(e) => break e,
            JoinPoll::Ready => panic!(),
            JoinPoll::Waiting(_) => {}
        }
        assert!(t.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(msg.contains("cannot connect"), "{msg}");
}

/// Creatures travel in snapshots as generic entities and come back with
/// the same kind and state; entity kinds a guest does not know are skipped.
#[test]
fn creatures_round_trip_as_entities() {
    let world = flat_world();
    let mut mobs = mobs::Mobs::new(3);
    let i = mobs.spawn(&world, Kind::Gloomstalker, world.grid.center(500), 101.01);
    mobs.list[i].state.health = 6.5;
    mobs.list[i].state.hurt_flash = 0.25;
    mobs.list[i].state.charge = 0.5;
    let e = mob_entity(world.spec(), &mobs.list[i], false);
    let one = Msg::Snapshot {
        host_t: 1.0,
        time: 2.0,
        players: vec![],
        entities: vec![e.clone()],
    }
    .encode();
    let Ok(Msg::Snapshot { entities, .. }) = Msg::decode(&one[4..]) else {
        panic!("snapshot did not decode")
    };
    let (kind, pose) = mob_pose(&entities[0], false).expect("a creature");
    assert_eq!(kind, Kind::Gloomstalker);
    assert_eq!((pose.health, pose.hurt, pose.charge), (6.5, 0.25, 0.5), "guests see the wind-up");
    assert!((pose.pos - mobs.list[i].body.feet_world(world.spec())).length() < 1e-4);
    assert!(mob_pose(&NetEntity { kind: 900, ..e.clone() }, false).is_none(), "unknown kind");
    assert!(mob_pose(&NetEntity { body: vec![1, 2], ..e }, false).is_none(), "short body");
}

#[test]
fn guests_see_tosses_and_the_host_awards_each_stack_once() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Ada", flat_world());
    let cid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(cid, craft::WOOL, 6);
    step_all(&mut [&mut h, &mut g], 15);
    g.hotbar = g.inv.find_in_hotbar(craft::WOOL).unwrap();
    g.drop_held(true);
    step_all(&mut [&mut h, &mut g], 20);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.count(craft::WOOL), 0);
    assert_eq!(h.realm.drops.list.len(), 1);
    assert_eq!(g.realm.drops.list[0].id, h.realm.drops.list[0].id);
    assert_eq!(g.realm.drops.list[0].state.stack.count, 6);
    let d = &mut h.realm.drops.list[0];
    d.body.vel = Vec3::ZERO;
    let dir = d.body.dir;
    g.player = crate::player::Player::new(&g.realm.world, dir, 101.01);
    // Establish an authoritative guest pose before allowing either pickup.
    d.state.delay = 0.45;
    step_all(&mut [&mut h, &mut g], 15);
    h.player = crate::player::Player::new(&h.realm.world, (dir + planet::tangent_frame(dir).0 / h.realm.world.spec().r_sea).normalize(), 101.01);
    step_all(&mut [&mut h, &mut g], 30);
    settle(&mut [&mut h, &mut g]);
    assert_eq!((g.inv.count(craft::WOOL), h.inv.count(craft::WOOL)), (6, 0));
    assert!(h.realm.drops.list.is_empty() && g.realm.drops.list.is_empty());
    // With a full guest inventory the same pickup goes to the host.
    if let Role::Host(h) = &mut h.role {
        h.clients[0].inv = craft::Inventory::new();
        h.clients[0].inv.add(craft::SAND, 64 * craft::INV_SLOTS as u32);
    }
    h.realm.drops.spawn(&h.realm.world, g.player.feet_world(h.realm.world.spec()), craft::Stack::new(craft::WOOL, 2).unwrap());
    h.update_drops(STEP);
    assert_eq!(h.inv.count(craft::WOOL), 2);
    assert!(h.realm.drops.list.is_empty());
}

#[test]
fn host_checks_recipe_id_materials_and_furnace_before_crafting() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Tess", flat_world());
    let id = match &h.role {
        Role::Host(host) => host.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(id, craft::RAW_IRON, 1);
    h.give_guest_item(id, craft::PLANKS, 1);
    h.give_guest_item(id, craft::LOG, 1);
    settle(&mut [&mut h, &mut g]);
    let before = g.inv.clone();
    for recipe in [u16::MAX, 2, 16] {
        g.send_inv_action(net::InvAction::Craft { recipe });
    }
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv, before);
    g.open_inventory(crate::game::inv_ui::InvFocus::Craft);
    g.choose_pattern(0);
    g.inv_key(winit::keyboard::KeyCode::Enter);
    settle(&mut [&mut h, &mut g]);
    let Role::Host(host) = &h.role else { unreachable!() };
    assert_eq!(host.clients[0].inv, g.inv);
    assert_eq!(g.inv.count(craft::LOG), 0);
    assert_eq!(g.inv.count(craft::PLANKS), 5);
}

#[test]
fn the_host_checks_and_moves_a_guests_sling_stones() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g1 = join(&mut h, &addr, "Alice", flat_world());
    step_all(&mut [&mut h, &mut g1], 20);
    let gid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(gid, craft::SLING, 1);
    h.give_guest_item(gid, craft::SLING_STONE, 2);
    let up = g1.player.up();
    let ahead = (up + planet::tangent_frame(up).0 * 0.025).normalize();
    let mi = h.realm.mobs.spawn(&h.realm.world, Kind::Cow, ahead, 101.01);
    let mid = h.realm.mobs.list[mi].id;
    step_all(&mut [&mut h, &mut g1], 20);
    let send = |g: &mut Game, h: &Game, slot: u8, from: Vec3| {
        let m = &h.realm.mobs.list[h.realm.mobs.index_of(mid).unwrap()];
        let aim = m.body.world_at(h.realm.world.spec(), m.body.height * 0.5) - from;
        if let Role::Guest(c) = &mut g.role {
            c.conn.send(&Msg::Shoot { slot, from: from.into(), aim: aim.into(), power: 1.0 });
        }
    };
    let eye = g1.player.eye_world(h.realm.world.spec());
    // refused: an empty slot, and a start far from the guest
    send(&mut g1, &h, 5, eye);
    send(&mut g1, &h, 0, eye + up * 20.0);
    step_all(&mut [&mut h, &mut g1], 30);
    assert_eq!(mob_health(&h, mid), Some(Kind::Cow.def().health));
    assert_eq!(g1.inv.count(craft::SLING_STONE), 2);
    // a real throw: the host takes the stone and decides the hit
    send(&mut g1, &h, 0, eye);
    step_all(&mut [&mut h, &mut g1], 40);
    let hit = Kind::Cow.def().health - crate::defs::shots::Shot::SlingStone.def().damage;
    assert_eq!(mob_health(&h, mid), Some(hit));
    // guests draw creatures a little behind the host, by the clock
    let t = Instant::now();
    while mob_health(&g1, mid) != Some(hit) && t.elapsed() < Duration::from_secs(3) {
        step_all(&mut [&mut h, &mut g1], 1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(mob_health(&g1, mid), Some(hit), "the guest sees the host's result");
    assert_eq!(g1.inv.count(craft::SLING_STONE), 1);
    assert!(h.realm.shots.list.is_empty() && g1.realm.shots.list.is_empty());
}

#[test]
fn the_host_applies_a_guests_armour_and_everyone_sees_it_worn() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g1 = join(&mut h, &addr, "Alice", flat_world());
    step_all(&mut [&mut h, &mut g1], 20);
    let gid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(gid, craft::IRON_CUIRASS, 1);
    h.inv.add(craft::GLIMMER_HELM, 1);
    step_all(&mut [&mut h, &mut g1], 10);
    // the guest puts it on with the right button; the host keeps the inventory
    g1.hotbar = 0;
    g1.pending_place = true;
    h.hotbar = h.inv.find_in_hotbar(craft::GLIMMER_HELM).unwrap();
    h.pending_place = true;
    step_all(&mut [&mut h, &mut g1], 20);
    let body = craft::armour_slot(craft::ArmourSlot::Body);
    let host_copy = |h: &Game| match &h.role {
        Role::Host(x) => x.clients[0].inv.clone(),
        _ => unreachable!(),
    };
    assert_eq!(host_copy(&h).worn()[1], craft::IRON_CUIRASS);
    assert_eq!(g1.inv.worn()[1], craft::IRON_CUIRASS);
    // a hit on the guest is reduced and wears the cuirass
    let before = g1.player.health;
    h.hurt_guest(gid, combat::Blow { damage: 10.0, knockback: 0.0, from: h.player.up() });
    step_all(&mut [&mut h, &mut g1], 20);
    let cut = 6.0 * combat::RULES.armour_per_point;
    assert!((before - g1.player.health - 10.0 * (1.0 - cut)).abs() < 1e-3, "took {}", before - g1.player.health);
    let full = craft::IRON_CUIRASS.def().durability;
    assert_eq!(host_copy(&h).slot(body).unwrap().durability, full - 1);
    assert_eq!(g1.inv.slot(body).unwrap().durability, full - 1, "the guest's copy follows");
    // each sees the other's armour on their figure
    let t = Instant::now();
    let seen = |g: &Game, id: u16| g.remotes.iter().find(|r| r.id == id).map(|r| r.armour);
    while (seen(&h, gid).map(|a| a[1]) != Some(craft::IRON_CUIRASS) || seen(&g1, 0).map(|a| a[0]) != Some(craft::GLIMMER_HELM))
        && t.elapsed() < Duration::from_secs(3)
    {
        step_all(&mut [&mut h, &mut g1], 1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(seen(&h, gid).unwrap()[1], craft::IRON_CUIRASS);
    assert_eq!(seen(&g1, 0).unwrap()[0], craft::GLIMMER_HELM);
}

#[test]
fn only_a_creative_host_grants_palette_stacks() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for creative in [false, true] {
        let (mut h, addr) = host();
        h.creative = creative;
        let mut g = join(&mut h, &addr, "Builder", flat_world());
        assert_eq!(g.creative, creative);
        settle(&mut [&mut h, &mut g]);
        g.send_inv_action(net::InvAction::Stock { slot: 4, item: craft::BRICK.0 });
        settle(&mut [&mut h, &mut g]);
        assert_eq!(g.inv.slot(4).is_some(), creative);
        use winit::keyboard::KeyCode::{KeyG, KeyI};
        assert!(!g.creative_key(KeyG));
        assert!(!g.creative_key(KeyI));
        if creative {
            step_all(&mut [&mut h, &mut g], 12);
            let tile = g.realm.world.grid.locate(g.ahead(3., 0.));
            g.hotbar = 4;
            g.target = Some(((tile, 100), Some((tile, 101))));
            g.pending_place = true;
            g.place_block();
            settle(&mut [&mut h, &mut g]);
            assert_eq!(h.realm.world.get(tile, 101), world::BRICK);
            assert_eq!(g.inv.slot(4), craft::Stack::new(craft::BRICK, 64));
            g.target = Some(((tile, 101), None));
            g.pending_attack = true;
            g.attack(crate::game::STEP);
            settle(&mut [&mut h, &mut g]);
            assert_eq!(h.realm.world.get(tile, 101), world::AIR);
            assert!(h.realm.drops.list.is_empty());
            g.send_inv_action(net::InvAction::Stock { slot: 4, item: craft::CALL_CINDERMITE.0 });
            settle(&mut [&mut h, &mut g]);
            g.target = Some(((tile, 100), Some((tile, 101))));
            g.pending_place = true;
            g.place_block();
            settle(&mut [&mut h, &mut g]);
            assert!(h.realm.mobs.list.iter().any(|m| m.state.kind == Kind::Cindermite));
            assert!(h.creative_key(KeyI));
            settle(&mut [&mut h, &mut g]);
            assert_eq!(g.realm.weather.forced, Some(world::weather::Precip::Snow));
        }
        assert!(h.creative_key(KeyG));
        settle(&mut [&mut h, &mut g]);
        assert_eq!(g.creative, !creative);
    }
}

#[test]
fn shared_container_syncs_between_host_and_guest_checks_reach_and_drops_on_break() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Keeper", flat_world());
    settle(&mut [&mut h, &mut g]);
    let near = g.realm.world.grid.locate(g.ahead(2.0, 0.0));
    let far = g.realm.world.grid.locate(g.ahead(18.0, 0.0));
    h.realm.world.set_edit(near, 101, world::CRATE);
    h.realm.world.set_edit(far, 101, world::CRATE);
    h.give_guest_item(1, craft::IRON_BAR, 6);
    settle(&mut [&mut h, &mut g]);
    // Guest cannot open a crate out of reach.
    g.open_storage((far, 101));
    settle(&mut [&mut h, &mut g]);
    assert!(g.inv_ui.store.is_none(), "far container must stay closed");
    // Both host and guest open the near crate.
    h.open_storage((near, 101));
    g.open_storage((near, 101));
    settle(&mut [&mut h, &mut g]);
    assert!(h.inv_ui.store.is_some() && g.inv_ui.store.is_some());
    // Guest quick-moves 6 iron bars into the crate; host sees them live.
    let slot = g.inv.find_in_hotbar(craft::IRON_BAR).unwrap();
    assert!(g.store_op(net::StoreOp::QuickMove { slot: slot as u8 }));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.inv_ui.store.as_ref().unwrap().slots[0], craft::Stack::new(craft::IRON_BAR, 6));
    assert_eq!(g.inv.count(craft::IRON_BAR), 0);
    // Host splits 3 iron bars into its own inventory; guest sees 3 remaining.
    let b0 = craft::SLOTS as u8;
    assert!(h.store_op(net::StoreOp::Split { from: b0, to: 0 }));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.inv.count(craft::IRON_BAR), 3);
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots[0], craft::Stack::new(craft::IRON_BAR, 3));
    // Breaking the crate drops the remaining 3 iron bars and closes both UIs.
    h.drop_storage((near, 101), world::CRATE, h.player.up());
    h.realm.world.set_edit(near, 101, world::AIR);
    settle(&mut [&mut h, &mut g]);
    assert!(h.inv_ui.store.is_none() && g.inv_ui.store.is_none());
    assert!(h.realm.drops.list.iter().any(|d| d.state.stack == craft::Stack::new(craft::IRON_BAR, 3).unwrap()));
}

#[test]
fn lan_guest_places_rides_steers_and_breaks_a_water_raft() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Sailor", flat_world());
    settle(&mut [&mut h, &mut g]);
    let pool = g.realm.world.grid.locate(g.ahead(2.5, 0.0));
    for t in h.realm.world.grid.ring(pool, 6) {
        h.realm.world.set_edit(t, 100, world::WATER);
        h.realm.world.set_edit(t, 99, world::WATER);
    }
    h.give_guest_item(1, craft::RAFT, 1);
    settle(&mut [&mut h, &mut g]);
    let slot = g.inv.find_in_hotbar(craft::RAFT).unwrap();
    let cell = g.realm.world.cell_index(pool, 100);
    if let Role::Guest(gn) = &mut g.role {
        gn.conn.send(&net::Msg::RaftAction { action: net::RaftAction::Place { cell, slot: slot as u8 } });
    }
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.realm.rafts.list.len(), 1);
    assert_eq!(g.realm.rafts.list.len(), 1, "guest sees the placed raft");
    assert_eq!(g.inv.count(craft::RAFT), 0);
    let rid = h.realm.rafts.list[0].id;
    let start_dir = h.realm.rafts.list[0].body.dir;
    // Guest boards and holds W to steer forward over LAN.
    if let Role::Guest(gn) = &mut g.role {
        gn.conn.send(&net::Msg::RaftAction { action: net::RaftAction::Board { id: rid } });
    }
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.realm.rafts.list[0].riders[0], Some(1));
    g.smoke = false;
    g.grabbed = true;
    g.keys.insert(winit::keyboard::KeyCode::KeyW);
    step_all(&mut [&mut h, &mut g], 45);
    g.keys.clear();
    g.smoke = true;
    settle(&mut [&mut h, &mut g]);
    assert!(h.realm.world.spec().blocks_between(start_dir, h.realm.rafts.list[0].body.dir) > 2.0);
    // Guest dismounts and breaks the raft back into an item.
    if let Role::Guest(gn) = &mut g.role {
        gn.conn.send(&net::Msg::RaftAction { action: net::RaftAction::Leave });
        gn.conn.send(&net::Msg::RaftAction { action: net::RaftAction::Break { id: rid } });
    }
    settle(&mut [&mut h, &mut g]);
    assert!(h.realm.rafts.list.is_empty());
    assert!(g.realm.rafts.list.is_empty());
}

#[test]
fn doors_and_hatches_sync_over_lan_pass_light_and_toggle_collision() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Doorman", flat_world());
    settle(&mut [&mut h, &mut g]);
    let door_t = g.realm.world.grid.locate(g.ahead(2.0, 0.0));
    let hatch_t = g.realm.world.grid.neighbors(door_t)[0];
    // Place a Fold door and a Hex hatch over a 2-block pit.
    h.realm.world.set_edit(door_t, 101, world::SHUTTER);
    h.realm.world.set_edit(hatch_t, 99, world::AIR);
    h.realm.world.set_edit(hatch_t, 100, world::HATCH);
    h.realm.world.settle_light();
    // Both let light pass (non-opaque, dim 1).
    assert!(!world::SHUTTER.is_opaque() && world::SHUTTER.def().dim == 1);
    assert!(!world::HATCH.is_opaque() && world::HATCH.def().dim == 1);
    settle(&mut [&mut h, &mut g]);
    // Closed hatch supports a player standing on top; open hatch drops them through.
    let body = Body::new(&h.realm.world, h.realm.world.grid.center(hatch_t), 100.9, 0.3, 1.8);
    assert!(body.overlaps(&h.realm.world, body.dir, hatch_t, 100.9), "closed hatch is solid floor");
    // Guest toggles both door and hatch via Use action.
    for (t, k) in [(door_t, 101), (hatch_t, 100)] {
        let cell = g.realm.world.cell_index(t, k);
        g.send_inv_action(net::InvAction::Use { slot: 0, cell });
    }
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.realm.world.voxel(door_t, 101).state(), 1);
    assert_eq!(g.realm.world.voxel(door_t, 101).state(), 1);
    assert_eq!(h.realm.world.voxel(hatch_t, 100).state(), 1);
    assert_eq!(g.realm.world.voxel(hatch_t, 100).state(), 1);
    assert!(!body.overlaps(&h.realm.world, body.dir, hatch_t, 100.9), "open hatch clears the shaft");
}

#[test]
fn a_guest_can_edit_only_nearby_signs() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Dana", flat_world());
    let t = g.player.body.tile;
    for k in [101, 120] {
        h.realm.world.set_edit(t,k-1,world::STONE);
        h.realm.world.set_edit(t,k,world::Voxel::new(world::SIGN,7));
    }
    settle(&mut [&mut h,&mut g]);
    for k in [101,120] {
        g.write_sign(None,g.realm.world.cell_index(t,k),"Pier".into());
    }
    settle(&mut [&mut h,&mut g]);
    let near = h.realm.world.cell_index(t,101);
    assert_eq!(h.realm.world.signs.get(&near).unwrap(),"Pier");
    assert_eq!(g.realm.world.signs,h.realm.world.signs);
    assert_eq!(h.realm.world.signs.len(),1);
}
