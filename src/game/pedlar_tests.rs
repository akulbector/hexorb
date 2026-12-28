use super::*;
use crate::defs::creatures::JOBS;

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.body.dir, 51.01);
    g.spawn = (g.player.body.dir, 51.01);
    g
}

/// Run the visit and the creatures for `secs` seconds.
fn run(g: &mut Game, secs: f32) {
    for _ in 0..(secs / STEP) as usize {
        g.sim_steps += 1;
        g.time += STEP;
        g.step_pedlar();
        g.update_mobs(STEP, false);
    }
}

fn far(g: &Game, id: u32, t: u32) -> f32 {
    let w = &g.realm.world;
    let m = &g.realm.mobs.list[g.realm.mobs.index_of(id).unwrap()];
    w.spec().blocks_between(m.body.dir, w.grid.center(t))
}

/// A game where the wayfarer has just come, and where it is going.
fn visited(g: &mut Game) -> u32 {
    g.realm.pedlar.next = Some(g.time);
    g.sim_steps = 0;
    g.step_pedlar();
    assert!(g.realm.pedlar.visitor != 0, "the visit starts when it is due");
    g.realm.pedlar.goal
}

#[test]
fn visits_come_three_to_five_days_apart_by_the_seed_and_the_day() {
    let mut seen = Vec::new();
    for seed in [1u64, 7, 99, 12345, u64::MAX] {
        for day in 0..40 {
            let after = day as f32 * DAY_LENGTH + 37.;
            let gap = (visit_after(seed, after) - after) / DAY_LENGTH;
            assert!((GAP_DAYS.0..=GAP_DAYS.1).contains(&gap), "{gap} days");
            assert_eq!(visit_after(seed, after), visit_after(seed, after), "the same seed and day give the same visit");
            assert!((visit_after(seed, after + 10.) - (after + 10.) - gap * DAY_LENGTH).abs() < 0.01, "the same all day long");
            seen.push((gap * 100.) as u32);
        }
    }
    seen.sort_unstable();
    seen.dedup();
    assert!(seen.len() > 20, "the gap changes with the seed and the day");
}

#[test]
fn the_wayfarer_walks_in_to_the_bed_with_its_haulhorns() {
    let mut g = game();
    let bed = g.realm.world.grid.locate(g.spawn.0);
    assert_eq!(g.pedlar_goal(), bed, "with no court it goes to the bed");
    let goal = visited(&mut g);
    assert_eq!(goal, bed);
    let v = &g.realm.pedlar;
    let (id, packs) = (v.visitor, v.packs.clone());
    assert!((1..=2).contains(&packs.len()));
    let start = far(&g, id, bed);
    assert!((WALK_IN - 2. ..WALK_IN + 2.).contains(&start), "it appears {start} blocks out");
    for &p in &packs {
        assert_eq!(g.realm.mobs.list[g.realm.mobs.index_of(p).unwrap()].state.kind, Kind::Haulhorn);
        assert!(far(&g, p, bed) > WALK_IN - 4.);
    }
    run(&mut g, 40.);
    assert!(far(&g, id, bed) < 3.5, "it reached the bed: {} blocks", far(&g, id, bed));
    for &p in &packs {
        assert!(far(&g, p, bed) < 6., "the haulhorns came with it");
    }
}

#[test]
fn the_wayfarer_goes_to_the_nearest_court_where_a_player_traded() {
    let mut g = game();
    let me = g.player.body.tile;
    let w = &g.realm.world;
    let edge = |n: usize| *w.grid.ring(me, n).last().unwrap();
    let (near, nearer, far_court) = (edge(12), edge(8), edge(20));
    for (t, score) in [(near, 1), (nearer, -2), (far_court, 4)] {
        let mut c = barter_court();
        c.reward("", score);
        g.realm.courts.records.insert(t, c);
    }
    assert_eq!(g.pedlar_goal(), near, "the nearer court has only bad standing");
    let goal = visited(&mut g);
    assert_eq!(goal, near);
    let id = g.realm.pedlar.visitor;
    run(&mut g, 40.);
    assert!(far(&g, id, near) < 3.5, "it reached the court");
}

fn barter_court() -> court::Court {
    court::Court {
        lenses: 0, standing: HashMap::new(), people: [1, 2, 3, 4, 5, 6, 0], food: 3, growth: 0., restock: 0., stock: [4; 6],
        biome: world::biomes::MEADOW, alarm_timer: 0., favor_timer: 0., rest_until: 0.,
    }
}

#[test]
fn the_wayfarer_sells_far_goods_dearer_than_residents_for_glimmer() {
    let c = barter_court();
    // every glimmer price residents ask, by what they give for it
    let mut resident = Vec::new();
    for (slot, &kind) in JOBS.iter().take(6).enumerate() {
        for row in 0..4 {
            if let Some(q) = c.quote(Deal { id: slot as u32 + 1, row, give: 1 }, kind, "")
                && q.want == craft::GLIMMER
            {
                resident.push((q.offer, q.need));
            }
        }
    }
    let cheapest = resident.iter().map(|r| r.1).min().unwrap();
    for seed in [3u64, 40, 512] {
        for here in [MEADOW, SUN_DUNES, POLAR_CAP, PRISM_REACH] {
            for day in 0..12 {
                let stall = wares(seed, day, here);
                assert_eq!(stall.len(), STALL);
                for w in &stall {
                    let from: Vec<Biome> = FAR_GOODS.iter().map(|g| (g.0, g.1)).chain(RARE_GOODS.iter().map(|g| (g.0, g.1))).filter(|g| g.1 == w.item).map(|g| g.0).collect();
                    assert!(!from.contains(&here) && w.item != here.def().fish, "{} is not from {}", w.item.name(), here.def().name);
                    assert!(w.price > cheapest, "{} costs more glimmer than anything residents sell", w.item.name());
                    for &(_, need) in resident.iter().filter(|r| r.0 == w.item) {
                        assert!(w.price > need);
                    }
                }
                assert_eq!(stall, wares(seed, day, here), "the same visit sells the same goods");
            }
        }
    }
    assert!(RARE_GOODS.iter().all(|g| g.0.def().realm != RealmId::SURFACE), "the rare good comes from below the surface");
}

#[test]
fn a_player_buys_from_the_wayfarer_until_its_stock_runs_out() {
    let mut g = game();
    visited(&mut g);
    let id = g.realm.pedlar.visitor;
    let i = g.realm.mobs.index_of(id).unwrap();
    g.player.body = player::Body::new(&g.realm.world, g.realm.mobs.list[i].body.dir, 51.01, 0.3, 1.8);
    let ware = g.realm.pedlar.wares[0];
    g.inv.add(craft::GLIMMER, 40);
    let short = Deal { id, row: 0, give: ware.price - 1 };
    assert!(!g.realm.trade(false, &g.player.body, &mut g.inv, short, ""), "below the price");
    let d = Deal { give: ware.price, ..short };
    for _ in 0..ware.left {
        assert!(g.realm.trade(false, &g.player.body, &mut g.inv, d, ""));
    }
    assert!(!g.realm.trade(false, &g.player.body, &mut g.inv, d, ""), "sold out");
    assert_eq!(g.inv.count(ware.item), u32::from(ware.count * ware.left));
    assert_eq!(g.inv.count(craft::GLIMMER), 40 - u32::from(ware.price * ware.left));
    assert_eq!(g.deal_quote(d).unwrap().left, 0);
    g.realm.pedlar.visitor = 0;
    assert!(!g.realm.trade(false, &g.player.body, &mut g.inv, Deal { row: 1, ..d }, ""), "a wayfarer that is not visiting sells nothing");
}

#[test]
fn the_wayfarer_leaves_after_a_day_and_is_gone() {
    let mut g = game();
    let goal = visited(&mut g);
    let (id, packs) = (g.realm.pedlar.visitor, g.realm.pedlar.packs.clone());
    run(&mut g, 40.);
    assert!(far(&g, id, goal) < 3.5);
    g.time = g.realm.pedlar.leave_at - 5.;
    run(&mut g, 4.);
    assert!(g.realm.pedlar.visitor == id && far(&g, id, goal) < 3.5, "it stays the whole day");
    let (mut furthest, leave_at): (f32, f32) = (0., g.realm.pedlar.leave_at);
    while g.realm.pedlar.visitor != 0 {
        run(&mut g, 1.);
        if g.realm.mobs.index_of(id).is_some() {
            furthest = furthest.max(far(&g, id, goal));
        }
        assert!(g.time < leave_at + LEAVE_LIMIT + 2.);
    }
    assert!(furthest > 20., "it walked away first: {furthest} blocks");
    assert!(g.realm.mobs.list.iter().all(|m| m.id != id && !packs.contains(&m.id)), "it and its haulhorns are gone");
    let next = g.realm.pedlar.next.unwrap();
    assert!(next > g.time + GAP_DAYS.0 * DAY_LENGTH - 1. && next < g.time + GAP_DAYS.1 * DAY_LENGTH + 1., "the next visit is planned");
}

#[test]
fn killing_the_wayfarer_puts_the_next_visit_off() {
    let mut g = game();
    visited(&mut g);
    let (id, packs) = (g.realm.pedlar.visitor, g.realm.pedlar.packs.clone());
    let i = g.realm.mobs.index_of(id).unwrap();
    g.realm.mobs.list[i].state.health = 0.;
    let now = g.time;
    g.update_mobs(STEP, false);
    let v = &g.realm.pedlar;
    assert_eq!(v.visitor, 0);
    assert!(v.wares.is_empty());
    let next = v.next;
    let usual = visit_after(g.realm.world.seed, now);
    assert!(next.unwrap() >= usual + KILL_DELAY_DAYS * DAY_LENGTH - 1., "the next visit waits three more days");
    assert!(g.realm.drops.list.is_empty(), "it drops nothing");
    run(&mut g, LEAVE_LIMIT + 2.);
    assert!(g.realm.mobs.list.iter().all(|m| !packs.contains(&m.id)), "its haulhorns walk off and are gone");
    assert!(g.realm.pedlar.packs.is_empty());
    assert_eq!(g.realm.pedlar.next, next, "their going does not plan the visit again");
}

#[test]
fn hostile_creatures_go_for_players_and_leave_the_wayfarer_alone() {
    let mut g = game();
    visited(&mut g);
    let id = g.realm.pedlar.visitor;
    let i = g.realm.mobs.index_of(id).unwrap();
    let dir = g.realm.mobs.list[i].body.dir;
    g.realm.mobs.spawn(&g.realm.world, Kind::Gloomstalker, dir, 51.01);
    let health = Kind::Wayfarer.def().health;
    for _ in 0..300 {
        g.update_mobs(STEP, false);
    }
    let i = g.realm.mobs.index_of(id).unwrap();
    assert_eq!(g.realm.mobs.list[i].state.health, health, "a stalker beside it does not attack it");
}

#[test]
fn the_visit_saves_and_reads_back_and_refuses_bad_input() {
    let mut g = game();
    visited(&mut g);
    g.realm.pedlar.wares[1].left = 1;
    let v = g.realm.pedlar.encode();
    let back = Visit::decode(&g.realm.world.grid, &v).unwrap();
    assert_eq!(back, g.realm.pedlar);
    g.save_pedlar();
    let before = std::mem::take(&mut g.realm.pedlar);
    g.load_pedlar();
    assert_eq!(g.realm.pedlar, before, "the section in the world save reads back");
    let none = Visit { next: None, ..Default::default() };
    assert_eq!(Visit::decode(&g.realm.world.grid, &none.encode()).unwrap(), none);
    let mut bad = v.clone();
    bad[0] = 2;
    assert!(Visit::decode(&g.realm.world.grid, &bad).is_err(), "unknown version");
    assert!(Visit::decode(&g.realm.world.grid, &v[..v.len() - 1]).is_err(), "cut short");
    let mut long = v.clone();
    long.push(0);
    assert!(Visit::decode(&g.realm.world.grid, &long).is_err(), "extra bytes");
    let mut price = v.clone();
    let n = price.len();
    price[n - 3] = 0;
    assert!(Visit::decode(&g.realm.world.grid, &price).is_err(), "a free ware");
    g.realm.world.kept_sections.retain(|(n, _)| n != SECTION);
    g.load_pedlar();
    assert_eq!(g.realm.pedlar, Visit::default(), "a world saved before visits has none planned yet");
}

#[test]
fn a_called_wayfarer_offers_practice_trades_in_creative_only() {
    let mut g = game();
    let dir = g.player.body.dir;
    let i = g.realm.mobs.spawn(&g.realm.world, Kind::Wayfarer, dir, 51.01);
    let id = g.realm.mobs.list[i].id;
    let stall = g.realm.wayfarer_stall(true, id).unwrap();
    let ware = stall.wares[0];
    g.inv.add(craft::GLIMMER, 20);
    let d = Deal { id, row: 0, give: ware.price };
    assert!(!g.realm.trade(false, &g.player.body, &mut g.inv, d, ""));
    assert!(g.realm.trade(true, &g.player.body, &mut g.inv, d, ""));
    assert_eq!(g.inv.count(ware.item), u32::from(ware.count));
    assert!(g.realm.wayfarer_stall(false, id).is_none());
}
