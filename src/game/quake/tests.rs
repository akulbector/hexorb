use super::*;
use crate::defs::blocks::CINDER_BRICK;
use crate::defs::realms::RealmId;

/// A lone player on a flat world with ground up to layer 50, standing
/// three blocks from a hex tile where a cairn can stand on the ground.
fn flat_game() -> (Game, u32) {
    let mut g = Game::new(World::flat(Grid::new(PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    let up = g.player.up();
    let w = &g.realm.world;
    let t = w.grid.locate(up);
    let t = if w.grid.is_pentagon(t) { w.grid.neighbors(t)[0] } else { t };
    let centre = g.realm.world.grid.center(t);
    let side = planet::tangent_frame(centre).0;
    let spot = forward(g.realm.world.spec(), centre, side, 3.0);
    g.player = Player::new(&g.realm.world, spot, 51.01);
    g.player.body.on_ground = true;
    (g, t)
}

/// A whole cairn on the ground at tile `t`.
fn build(g: &mut Game, t: u32) -> Cell {
    for c in g.realm.world.grid.neighbors(t) {
        g.realm.world.set_edit(c, 51, CINDER_BRICK);
    }
    g.realm.world.set_edit(t, 51, QUAKESTONE);
    (t, 51)
}

/// Right-click the quakestone at `cell` holding a raid banner.
fn set_banner(g: &mut Game, cell: Cell) {
    g.inv = craft::Inventory::new();
    g.inv.add(craft::RAID_BANNER, 1);
    g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::RAID_BANNER).unwrap();
    g.target = Some((cell, Some((cell.0, cell.1 + 1))));
    g.pending_place = true;
    g.place_block();
}

/// Steps of the Quakeback alone; the player stands still on the ground.
fn steps(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.sim_steps += 1;
        g.player.body.on_ground = true;
        g.step_quake(STEP);
    }
}

/// A Quakeback already out and walking `blocks` from `from` towards
/// `side`, facing back the other way.
fn walking_at(g: &mut Game, from: Vec3, side: Vec3, blocks: f32) {
    let at = forward(g.realm.world.spec(), from, side, blocks);
    let heading = -side;
    let altar = build(g, g.realm.world.grid.locate(at));
    let mut q = Quakeback::new(altar, at, 51.0, flat(at, heading, planet::tangent_frame(at).0), 1);
    q.k.phase = Phase::Walk;
    g.realm.quake = Some(q);
}

fn dropped(g: &Game, item: craft::Item) -> usize {
    g.realm.drops.list.iter().filter(|d| d.state.stack.item == item).map(|d| d.state.stack.count as usize).sum()
}

#[test]
fn a_whole_cairn_takes_the_banner_and_rouses_it() {
    let (mut g, t) = flat_game();
    let altar = build(&mut g, t);
    assert!(cairn::whole(&g.realm.world, altar));
    set_banner(&mut g, altar);
    assert_eq!(g.realm.world.get(t, 51), QUAKESTONE_LIT, "the banner lights the stone");
    assert_eq!(g.inv.count(craft::RAID_BANNER), 0, "and is spent");
    let q = g.realm.quake.as_ref().expect("the Quakeback rouses");
    assert_eq!((q.k.phase, q.altar), (Phase::Rousing, altar));
    let from = g.realm.world.grid.center(t);
    assert!((g.realm.world.spec().blocks_between(q.at, from) - RISE_FROM_CAIRN).abs() < 0.5, "it comes up beyond the cairn");
    assert!(q.at.dot(g.player.body.dir) < from.dot(g.player.body.dir), "on the far side from the player");
    // it rises after the build-up and the stone goes dark
    steps(&mut g, (machine::ROUSE_SECS * 60.0) as usize + 2);
    assert_eq!(g.realm.quake.as_ref().unwrap().k.phase, Phase::Emerging);
    assert_eq!(g.realm.world.get(t, 51), QUAKESTONE);
    // a second banner is refused while it is up
    set_banner(&mut g, altar);
    assert_eq!(g.inv.count(craft::RAID_BANNER), 1);
    assert_eq!(g.message.0, "Quakeback already awake");
}

#[test]
fn a_cairn_that_is_not_whole_keeps_the_banner() {
    let (mut g, t) = flat_game();
    let n: Vec<u32> = g.realm.world.grid.neighbors(t).into_iter().collect();
    let breaks: [&dyn Fn(&mut World); 4] = [
        &|w| { w.set_edit(n[2], 51, AIR); },
        &|w| { w.set_edit(n[4], 51, world::STONE); },
        &|w| { w.set_edit(t, 52, world::DIRT); },
        &|w| { w.set_edit(n[0], 51, world::BRICK); },
    ];
    for spoil in breaks {
        let altar = build(&mut g, t);
        spoil(&mut g.realm.world);
        assert!(!cairn::whole(&g.realm.world, altar));
        g.message = (String::new(), 0.0);
        set_banner(&mut g, altar);
        assert_eq!(g.inv.count(craft::RAID_BANNER), 1, "the banner is kept");
        assert_eq!(g.realm.world.get(t, 51), QUAKESTONE);
        assert!(g.realm.quake.is_none());
        assert_eq!(g.message.0, "Cairn not whole");
        g.realm.world.set_edit(t, 52, AIR);
    }
    // a quakestone on a pentagon has only five sides
    let mut w = World::flat(Grid::new(PlanetSpec::new(40)), 50);
    let p = w.grid.lat.corner_tile(0);
    assert!(w.grid.is_pentagon(p));
    for c in w.grid.neighbors(p) {
        w.set_edit(c, 51, CINDER_BRICK);
    }
    w.set_edit(p, 51, QUAKESTONE);
    assert!(!cairn::whole(&w, (p, 51)));
    // only a raid banner lights it
    assert_eq!(g.realm.cairn_refusal((t, 51), craft::CINDER_PEARL), None);
}

/// Step until the Quakeback starts warning of `a`; then the seconds
/// until the player is first hurt.
fn warned_for(g: &mut Game, a: Attack) -> f32 {
    for _ in 0..60 * 30 {
        steps(g, 1);
        if g.realm.quake.as_ref().unwrap().k.phase == Phase::Tell(a) {
            break;
        }
    }
    assert_eq!(g.realm.quake.as_ref().unwrap().k.phase, Phase::Tell(a), "no warning of {a:?}");
    let mut t = 0.0;
    while g.player.health >= MAX_HEALTH {
        steps(g, 1);
        t += STEP;
        assert!(t < 10.0, "{a:?} never landed");
    }
    t
}

#[test]
fn each_attack_warns_before_it_hurts() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    // far away it charges
    walking_at(&mut g, me, side, 11.0);
    let t = warned_for(&mut g, Attack::Charge);
    assert!(t >= machine::tell(Attack::Charge, 0), "the charge hit {t} s after its warning began");
    // close by it stomps
    let (mut g, _) = flat_game();
    walking_at(&mut g, me, side, 3.5);
    let t = warned_for(&mut g, Attack::Stomp);
    assert!(t >= machine::tell(Attack::Stomp, 0), "the stomp hit {t} s after its warning began");
    // at the second stage it hurls a boulder at the player's spot
    let (mut g, _) = flat_game();
    walking_at(&mut g, me, side, 11.0);
    let q = g.realm.quake.as_mut().unwrap();
    q.k.health = q.k.max_health * 0.5;
    q.k.shown = 1;
    q.k.turn = 1;
    let t = warned_for(&mut g, Attack::Hurl);
    assert!(t >= machine::tell(Attack::Hurl, 1), "the boulder hit {t} s after its warning began");
    let mark = g.realm.quake.as_ref().unwrap().mark;
    assert!(g.realm.world.spec().blocks_between(mark, g.player.body.dir) < 0.5, "the boulder's mark was on the player");
}

#[test]
fn a_stomp_misses_a_player_in_the_air() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    walking_at(&mut g, me, side, 3.5);
    for _ in 0..60 * 10 {
        g.sim_steps += 1;
        g.player.body.on_ground = false;
        g.step_quake(STEP);
        if g.realm.quake.as_ref().unwrap().k.phase == Phase::Walk && g.realm.quake.as_ref().unwrap().k.turn == 1 {
            break;
        }
    }
    assert_eq!(g.realm.quake.as_ref().unwrap().k.turn, 1, "it stomped once");
    assert_eq!(g.player.health, MAX_HEALTH, "a jump clears the stomp");
}

#[test]
fn it_breaks_soft_blocks_and_never_protected_ones() {
    for b in [world::DIRT, world::GRASS, world::SAND, world::SNOW, world::LOG, world::LEAVES, world::PLANKS, world::GLASS] {
        assert!(walk::crushable(b), "{} is soft", b.name());
    }
    for b in [world::STONE, world::BEDROCK, world::BRICK, CINDER_BRICK, QUAKESTONE, QUAKESTONE_LIT, world::CRATE, world::COFFER, world::KINCHEST, world::HAUL_CRATE, world::FURNACE, world::SIGN, world::BED, world::SHELF, world::IRON_BLOCK, world::WIRE, world::TRACK_RAIL, world::WELL_LIGHT, world::HEX_FRAME, world::WATER, AIR] {
        assert!(!walk::crushable(b), "{} is never broken", b.name());
    }
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    let start = forward(g.realm.world.spec(), me, side, 8.0);
    let wall = g.realm.world.grid.locate(forward(g.realm.world.spec(), start, -side, 1.0 + FRONT));
    // a wall of dirt six layers high in its way
    for k in 51..57 {
        g.realm.world.set_edit(wall, k, world::DIRT);
    }
    walking_at(&mut g, me, side, 8.0);
    g.realm.quake.as_mut().unwrap().k.turn = 0;
    match walk::way(&g.realm.world, wall, 51) {
        Way::Crush { feet, cells } => assert_eq!((feet, cells), (52, vec![52, 53, 54]), "it breaks its body's height above the step"),
        w => panic!("{w:?}"),
    }
    steps(&mut g, 60);
    assert_eq!(g.realm.world.get(wall, 51), world::DIRT, "it never breaks the block it steps onto");
    assert!((52..55).all(|k| g.realm.world.get(wall, k) == AIR), "it broke through");
    assert_eq!(g.realm.world.get(wall, 55), world::DIRT, "and nothing above its back");
    assert_eq!(g.realm.quake.as_ref().unwrap().crushed, 3);
    assert_eq!(dropped(&g, craft::DIRT), 3, "broken blocks drop as if dug by hand");
    // the same wall with a crate in it, or of stone, stops it
    for (k, b) in [(53, world::CRATE), (52, world::STONE), (54, world::BEDROCK)] {
        for j in 51..57 {
            g.realm.world.set_edit(wall, j, world::DIRT);
        }
        g.realm.world.set_edit(wall, k, b);
        assert_eq!(walk::way(&g.realm.world, wall, 51), Way::Blocked, "{} stops it", b.name());
    }
    // it stops breaking at its limit
    let q = g.realm.quake.as_mut().unwrap();
    q.crushed = walk::CRUSH_LIMIT - 1;
    let mut q = g.realm.quake.take().unwrap();
    for j in 51..57 {
        g.realm.world.set_edit(wall, j, world::DIRT);
    }
    q.at = start;
    q.heading = flat(start, -side, side);
    q.crush_cd = 0.0;
    assert!(!g.quake_advance(&mut q, 1.0), "no more than {} blocks", walk::CRUSH_LIMIT);
    assert_eq!(g.realm.world.get(wall, 52), world::DIRT);
    q.crushed = 0;
    assert!(g.quake_advance(&mut q, 1.0), "below the limit it breaks through");
    assert_eq!(g.realm.world.get(wall, 52), AIR);
}

#[test]
fn a_charge_into_stone_leaves_it_winded() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    let start = forward(g.realm.world.spec(), me, side, 12.0);
    let wall = g.realm.world.grid.locate(forward(g.realm.world.spec(), start, -side, 4.0));
    for k in 51..56 {
        g.realm.world.set_edit(wall, k, world::STONE);
    }
    walking_at(&mut g, me, side, 12.0);
    // at the end of its walk, so it charges at once
    g.realm.quake.as_mut().unwrap().k.t = 2.3;
    for _ in 0..60 * 8 {
        steps(&mut g, 1);
        if g.realm.quake.as_ref().unwrap().k.phase == Phase::Winded {
            break;
        }
    }
    let q = g.realm.quake.as_ref().unwrap();
    assert_eq!(q.k.phase, Phase::Winded);
    assert!(q.k.t < 0.2 && g.realm.world.get(wall, 52) == world::STONE, "the wall held and it stopped at once");
    assert_eq!(g.player.health, MAX_HEALTH, "the wall was between it and the player");
}

#[test]
fn beaten_it_drops_a_tusk_for_the_quakepick() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    walking_at(&mut g, me, planet::tangent_frame(me).1, 10.0);
    g.hurt_quake(10_000.0);
    assert_eq!(g.realm.quake.as_ref().unwrap().k.phase, Phase::Dying);
    steps(&mut g, 60 * 4);
    assert!(g.realm.quake.is_none(), "it is gone once dead");
    assert_eq!(dropped(&g, craft::QUAKE_TUSK), 1);
    assert_eq!(dropped(&g, craft::SEAM_CRYSTAL), 2);
    assert_eq!(dropped(&g, craft::RAID_BANNER), 0, "the banner was spent");
    use crate::defs::recipes::{matching, RECIPES};
    let e = craft::NOTHING;
    let pick = [craft::STICK, craft::QUAKE_TUSK, craft::HEARTSTONE, e, craft::STICK, e, craft::HEARTSTONE];
    let turned = [craft::STICK, craft::HEARTSTONE, e, craft::STICK, e, craft::HEARTSTONE, craft::QUAKE_TUSK];
    for cells in [pick, turned] {
        assert_eq!(matching(cells, None).map(|r| RECIPES[r].output), Some((craft::QUAKEPICK, 1)));
    }
    let shale = craft::ABYSS_STONE;
    let chime = craft::CHIMESTONE;
    let stone = [craft::SEAM_CRYSTAL, shale, chime, shale, chime, shale, chime];
    assert_eq!(matching(stone, None).map(|r| RECIPES[r].output), Some((craft::QUAKESTONE, 1)));
}

#[test]
fn the_quakepick_digs_three_blocks_high() {
    let (mut g, t) = flat_game();
    for k in 51..56 {
        g.realm.world.set_edit(t, k, world::STONE);
    }
    g.realm.world.set_edit(t, 55, world::CRATE);
    let dig = |g: &mut Game, tool: craft::Item, k: i32| {
        g.inv = craft::Inventory::new();
        g.inv.add(tool, 1);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == tool).unwrap();
        g.target = Some(((t, k), None));
        g.mouse_left = true;
        g.dig = Some(((t, k), 0.99));
        g.dig_block(5.0);
    };
    dig(&mut g, craft::QUAKEPICK, 53);
    assert!((52..55).all(|k| g.realm.world.get(t, k) == AIR), "the block and the ones above and below it");
    assert_eq!(dropped(&g, craft::STONE), 3);
    assert_eq!(g.realm.world.get(t, 51), world::STONE);
    assert_eq!(g.realm.world.get(t, 55), world::CRATE, "a crate above stays");
    assert_eq!(g.inv.slot(g.hotbar).unwrap().durability, craft::QUAKEPICK.def().durability - 1, "one dig wears it once");
    // an iron pick digs one block
    g.realm.world.set_edit(t, 52, world::STONE);
    g.realm.world.set_edit(t, 53, world::STONE);
    dig(&mut g, craft::IRON_PICK, 52);
    assert_eq!((g.realm.world.get(t, 51), g.realm.world.get(t, 52), g.realm.world.get(t, 53)), (world::STONE, AIR, world::STONE));
    // the ground below a dug floor block goes too, but never bedrock
    g.realm.world.set_edit(t, 50, world::BEDROCK);
    dig(&mut g, craft::QUAKEPICK, 51);
    assert_eq!((g.realm.world.get(t, 50), g.realm.world.get(t, 51), g.realm.world.get(t, 52)), (world::BEDROCK, AIR, AIR));
}

#[test]
fn alone_it_burrows_away_and_gives_the_banner_back() {
    let (mut g, t) = flat_game();
    let altar = build(&mut g, t);
    set_banner(&mut g, altar);
    // the player walks far off while it rouses
    let far = forward(g.realm.world.spec(), g.player.body.dir, planet::tangent_frame(g.player.body.dir).0, 60.0);
    g.player = Player::new(&g.realm.world, far, 51.01);
    steps(&mut g, ((machine::ALONE_SECS + 1.0) * 60.0) as usize);
    assert_eq!(g.realm.quake.as_ref().unwrap().k.phase, Phase::Burrow);
    steps(&mut g, 60 * 3);
    assert!(g.realm.quake.is_none());
    assert_eq!(g.realm.world.get(t, 51), QUAKESTONE, "the cairn is dark");
    let banner = g.realm.drops.list.iter().find(|d| d.state.stack.item == craft::RAID_BANNER).expect("the banner comes back");
    assert!(g.realm.world.spec().blocks_between(banner.body.dir, g.realm.world.grid.center(t)) < 1.5, "on the cairn");
}

#[test]
fn leaving_the_realm_sends_it_away_at_once() {
    let (mut g, t) = flat_game();
    let altar = build(&mut g, t);
    set_banner(&mut g, altar);
    steps(&mut g, 60 * 5);
    assert!(g.realm.quake.is_some());
    g.enter_realm(RealmId::CORE, Vec3::Y, 120.0);
    let (gone, banners) = g.in_realm(RealmId::SURFACE, |g| (g.realm.quake.is_none(), dropped(g, craft::RAID_BANNER))).unwrap();
    assert!(gone && banners == 1, "gone, with the banner left on the cairn");
}

#[test]
fn it_saves_and_loads_with_its_realm() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    walking_at(&mut g, me, planet::tangent_frame(me).1, 10.0);
    let q = g.realm.quake.as_mut().unwrap();
    q.k.health = 123.0;
    q.k.phase = Phase::Tell(Attack::Hurl);
    q.crushed = 17;
    let before = q.clone();
    let saved = g.realm.entities(true);
    g.realm.quake = None;
    g.realm.restore_entities(&saved);
    let back = g.realm.quake.as_ref().expect("it comes back");
    assert_eq!((back.k, back.altar, back.crushed), (before.k, before.altar, before.crushed));
    assert!(back.at.distance(before.at) < 1e-5 && (back.y - before.y).abs() < 1e-5);
    // a damaged entry is skipped
    let e = saved.iter().find(|e| e.kind == QUAKE_KIND).unwrap();
    let spec = g.realm.world.spec().clone();
    assert!(read_quake(&spec, &NetEntity { body: e.body[..e.body.len() - 2].to_vec(), ..e.clone() }).is_none());
    let mut bad = e.clone();
    bad.body[2..6].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(read_quake(&spec, &bad).is_none());
}

#[test]
fn a_blow_on_its_body_lands() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    walking_at(&mut g, me, side, 3.0);
    let (c, _) = g.quake_ball().unwrap();
    g.look_at(c);
    g.update_targets();
    assert_eq!(g.target_boss, Some(BossAim::Quake));
    let full = g.realm.quake.as_ref().unwrap().k.health;
    g.pending_attack = true;
    g.attack(STEP);
    assert!(g.realm.quake.as_ref().unwrap().k.health < full, "the swing hurt it");
    // an arrow at it lands too
    let spec = g.realm.world.spec().clone();
    let from = g.player.eye_world(&spec);
    g.realm.shots.fire(&spec, crate::defs::shots::Shot::Arrow, from, c - from, 1.0, shots::Owner::Player(0));
    let hurt = g.realm.quake.as_ref().unwrap().k.health;
    for _ in 0..30 {
        g.update_shots(STEP);
    }
    assert!(g.realm.quake.as_ref().unwrap().k.health < hurt, "the arrow hurt it");
}

#[test]
fn overlapping_quake_pushes_sideways_and_passes_below_high_players() {
    let (mut g, _) = flat_game();
    let up = g.player.up();
    walking_at(&mut g, up, planet::tangent_frame(up).0, 0.0);
    g.player.body.y = 55.;
    g.clear_quake_body();
    assert_eq!(g.player.up(), up);
    g.player.body.y = 51.01;
    g.realm.world.set_edit(g.player.body.tile, 51, AIR);
    for t in g.realm.world.grid.neighbors(g.player.body.tile).to_vec() { g.realm.world.set_edit(t, 51, AIR); }
    g.clear_quake_body();
    let b = &g.player.body;
    assert!(g.realm.world.spec().blocks_between(up, b.dir) > 2.);
    assert!(!b.overlaps(&g.realm.world, b.dir, b.tile, b.y));
    assert_eq!(b.y, 51.01);
}

#[test]
fn walking_quakeback_stops_at_stand_off_gap() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    walking_at(&mut g, me, side, 7.0);
    // Walk toward the player for 2 seconds (stays in Walk phase).
    for _ in 0..120 {
        g.realm.quake.as_mut().unwrap().k.t = 0.0;
        g.step_quake(STEP);
    }
    let q = g.realm.quake.as_ref().unwrap();
    let dist = g.realm.world.spec().blocks_between(me, q.at);
    assert!(dist >= STAND_OFF - 0.2, "quakeback pressed too close: dist={dist}");
    assert!(dist <= STAND_OFF + 0.5, "quakeback failed to close to stand-off: dist={dist}");
}

#[test]
fn a_quakeback_above_the_player_stands_farther_off() {
    let (mut g, _) = flat_game();
    // the player stands in a dip three layers below it
    let tile = g.player.body.tile;
    for k in 48..=50 {
        g.realm.world.set_edit(tile, k, AIR);
    }
    g.player.body.y = 48.01;
    let me = g.player.body.dir;
    let side = planet::tangent_frame(me).1;
    walking_at(&mut g, me, side, 10.0);
    for _ in 0..240 {
        g.realm.quake.as_mut().unwrap().k.t = 0.0;
        g.step_quake(STEP);
    }
    let q = g.realm.quake.as_ref().unwrap();
    let dist = g.realm.world.spec().blocks_between(me, q.at);
    let off = stand_off(q.y - g.player.body.y);
    assert!(off > STAND_OFF + 2.5, "a higher stand-off when it is higher: {off}");
    assert!(dist >= off - 0.2 && dist <= off + 0.5, "it stops {dist} blocks off, wanting {off}");
    assert_eq!(stand_off(-3.0), STAND_OFF, "no change when it is lower");
}

#[test]
fn boss_bars_draw_attack_symbol_and_timer_during_wind_up() {
    let (mut g, _) = flat_game();
    let me = g.player.body.dir;
    walking_at(&mut g, me, planet::tangent_frame(me).1, 6.0);
    let mut hud_walk = Hud::from_buf(Vec::new(), 1280.0, 720.0);
    g.draw_quake_bar(&mut hud_walk);
    let base_verts = hud_walk.v.len();
    assert!(base_verts > 0);
    for a in [Attack::Charge, Attack::Stomp, Attack::Hurl] {
        let q = g.realm.quake.as_mut().unwrap();
        q.k.phase = Phase::Tell(a);
        q.k.t = 0.2;
        let mut hud_tell = Hud::from_buf(Vec::new(), 1280.0, 720.0);
        g.draw_quake_bar(&mut hud_tell);
        assert!(hud_tell.v.len() > base_verts, "quake tell {a:?} draws cue above bar");
    }
    // Check all six shared cues (including Heartkeeper's Volley, Slam, Wave) draw cleanly.
    use crate::game::boss::draw::{draw_boss_tell, BossTell};
    for cue in [BossTell::Charge, BossTell::Stomp, BossTell::Hurl, BossTell::Volley, BossTell::Slam, BossTell::Wave] {
        let mut h = Hud::from_buf(Vec::new(), 1280.0, 720.0);
        draw_boss_tell(&mut h, 640.0, 60.0, cue, 0.75);
        assert!(h.v.len() >= 30, "cue {cue:?} drew symbol and timer");
    }
}
