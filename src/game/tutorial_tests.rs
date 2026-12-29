//! Tests of the tutorial chain, its hints, its save section and LAN sync.
use super::*;
use crate::defs::tutorial::{self as td, HINTS, STEPS};

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.realm.world.relight();
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g.time = noon_at(g.player.up());
    g.start_tutorial();
    g
}

/// Run one round of checks.
fn check(g: &mut Game) {
    for _ in 0..61 {
        g.step_tutorial(STEP);
    }
}

fn done(g: &Game, id: u8) -> bool {
    g.tutorial.rec.steps & (1 << id) != 0
}

#[test]
fn records_round_trip_and_bad_bytes_are_refused() {
    let mut saved = HashMap::new();
    saved.insert("ada".to_string(), Record { steps: 5, hints: 3, pages: 9, unread: 1, flags: ON });
    let own = Record { steps: 1, ..Record::fresh() };
    let data = encode(own, &saved, &[("Bo", Record::fresh())]);
    let back = decode(&data).unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!(back[""], own);
    assert_eq!(back["ada"], saved["ada"]);
    assert_eq!(back["bo"], Record::fresh());
    for cut in 0..data.len() {
        assert!(decode(&data[..cut]).is_err(), "a save cut at {cut} bytes is refused");
    }
    let mut extra = data.clone();
    extra.push(0);
    assert!(decode(&extra).is_err());
    let mut version = data.clone();
    version[0] = 9;
    assert!(decode(&version).is_err());
    // a huge count is refused before anything is read
    assert!(decode(&[1, 0xff, 0xff, 0xff, 0x7f]).is_err());
    // two records under one name are refused
    let mut w = crate::net::W::default();
    w.u8(1);
    w.u32(2);
    for _ in 0..2 {
        w.str("ada");
        Record::fresh().write(&mut w);
    }
    assert!(decode(&w.0).is_err());
}

#[test]
fn unknown_bits_from_a_save_or_a_guest_are_dropped() {
    let rec = Record::from_message(u32::MAX, u64::MAX, 0b11 | 1 << 63, u64::MAX, 0xff);
    assert_eq!(rec.pages, 0b11, "bits past the last page are dropped");
    assert_eq!(rec.steps, td::ALL_STEPS);
    assert_eq!(rec.hints, td::ALL_HINTS);
    assert_eq!(rec.unread, 0b11, "only opened pages can be unread");
    assert_eq!(rec.flags, ON | HIDDEN);
}

#[test]
fn the_chain_starts_at_walking_and_skips_what_is_already_done() {
    let mut g = game();
    assert_eq!(g.current_step().map(|s| s.id), Some(0));
    g.inv.add(craft::STONE_PICK, 1);
    g.inv.add(craft::LOG, 2);
    check(&mut g);
    assert!(done(&g, 1) && done(&g, 4) && done(&g, 6), "the log and both pick steps are done at once");
    assert!(!done(&g, 5), "stone has not been dug");
    assert_eq!(g.current_step().map(|s| s.id), Some(0), "walking still comes first");
    g.tutorial.rec.steps |= 1;
    assert_eq!(g.current_step().map(|s| s.id), Some(2));
}

#[test]
fn eating_waits_for_hunger_and_the_outward_chain_for_the_first_day() {
    let mut g = game();
    g.tutorial.rec.steps = (1 << 13) - 1;
    g.needs.vitals.food = 100.;
    assert_eq!(g.current_step().map(|s| s.id), Some(14), "a full player is not asked to eat");
    g.needs.vitals.food = 50.;
    assert_eq!(g.current_step().map(|s| s.id), Some(13));
    // an outward step done early still counts, but does not show early
    g.tutorial.rec.steps = 0;
    g.earn_goal(crate::defs::goals::COURT_TRADE);
    check(&mut g);
    assert!(done(&g, 18));
    g.tutorial.rec.steps = td::ALL_STEPS & !(1 << 20);
    assert_eq!(g.current_step().map(|s| s.id), Some(20));
    g.tutorial.rec.steps = td::ALL_STEPS;
    assert!(g.current_step().is_none());
}

#[test]
fn a_done_step_flashes_its_tick_then_the_next_slides_in() {
    let mut g = game();
    g.tutorial.rec.steps = 1;
    g.inv.add(craft::LOG, 1);
    check(&mut g);
    assert_eq!(g.tutorial.flash.map(|f| f.0), Some(1));
    for _ in 0..(tutorial::FLASH_SECS / STEP) as usize + 2 {
        if g.tutorial.flash.is_none() {
            break;
        }
        g.step_tutorial(STEP);
    }
    assert_eq!(g.tutorial.flash, None);
    assert!(g.tutorial.slide > 0.);
    assert_eq!(g.current_step().map(|s| s.id), Some(2));
}

#[test]
fn dusk_without_shelter_or_bed_shows_the_night_advice_until_dawn() {
    let mut g = game();
    assert!(!g.night_guidance());
    g.time = dusk_at(g.player.up()) + 5.;
    assert!(g.night_guidance());
    g.tutorial.rec.steps |= 1 << td::SHELTER;
    assert!(!g.night_guidance(), "a player with a shelter goes back to the chain");
    g.tutorial.rec.steps = 0;
    g.creative = true;
    assert!(!g.night_guidance());
    g.creative = false;
    g.time = noon_at(g.player.up());
    assert!(!g.night_guidance(), "the chain comes back at day");
}

#[test]
fn a_roof_over_the_head_counts_as_shelter() {
    let mut g = game();
    assert!(!g.sheltered());
    let t = g.player.body.tile;
    g.realm.world.set_edit(t, 54, world::STONE);
    for n in g.realm.world.grid.neighbors(t) {
        for k in 51..54 {
            g.realm.world.set_edit(n, k, world::STONE);
        }
    }
    g.realm.world.settle_light();
    assert!(g.sheltered());
    check(&mut g);
    assert!(done(&g, td::SHELTER));
}

#[test]
fn each_hint_shows_once_and_creative_keeps_hints_but_not_the_chain() {
    let mut g = game();
    g.creative = true;
    assert!(g.current_step().is_none());
    g.inv.add(craft::SAILWING, 1);
    g.hotbar = 0;
    check(&mut g);
    let sail = HINTS.iter().find(|h| matches!(h.picture, td::Picture::Item(i) if i == craft::SAILWING)).unwrap().id;
    assert_eq!(g.tutorial.hint.map(|h| h.0), Some(sail));
    for _ in 0..(tutorial::HINT_SECS / STEP) as usize + 2 {
        g.step_tutorial(STEP);
    }
    assert_eq!(g.tutorial.hint, None);
    check(&mut g);
    assert_eq!(g.tutorial.hint, None, "a seen hint does not come back");
    // and hints can be switched off
    let mut g = game();
    g.settings.hints = false;
    g.inv.add(craft::SAILWING, 1);
    check(&mut g);
    assert_eq!(g.tutorial.hint, None);
}

#[test]
fn a_resident_nearby_gives_the_trading_hint() {
    let mut g = game();
    let near = g.ahead(2., 0.);
    g.realm.mobs.spawn(&g.realm.world, crate::defs::creatures::JOBS[0], near, 51.01);
    check(&mut g);
    assert_eq!(g.tutorial.hint.map(|h| h.0), Some(td::RESIDENT));
}

#[test]
fn hiding_restarting_and_the_setting() {
    let mut g = game();
    assert!(g.tutorial_card_shown());
    g.toggle_tutorial_panel();
    assert!(!g.tutorial_card_shown());
    g.toggle_tutorial_panel();
    g.settings.tutorial = false;
    assert!(g.current_step().is_none());
    g.settings.tutorial = true;
    g.tutorial.rec.steps = td::ALL_STEPS;
    g.toggle_tutorial_panel();
    g.restart_tutorial();
    assert_eq!(g.tutorial.rec.steps, 0);
    assert_eq!(g.tutorial.rec.flags & HIDDEN, 0, "a restart shows the panel again");
    assert_eq!(g.current_step().map(|s| s.id), Some(0));
    // the panel stays out of the way of open screens
    g.craft_open = true;
    assert!(!g.tutorial_card_shown());
}

#[test]
fn a_world_without_progress_starts_the_chain_and_damage_is_skipped() {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    assert!(!g.tutorial_on(), "a game that loaded no world has no tutorial");
    g.load_tutorial();
    assert_eq!(g.tutorial.rec, Record::fresh());
    let mut g = game();
    g.realm.world.kept_sections.push((SECTION.into(), vec![1, 2, 3]));
    g.load_tutorial();
    assert_eq!(g.tutorial.rec, Record::fresh());
    let mut g = game();
    let mine = Record { steps: 7, ..Record::fresh() };
    g.realm.world.kept_sections.push((SECTION.into(), encode(mine, &HashMap::new(), &[])));
    g.load_tutorial();
    assert_eq!(g.tutorial.rec, mine);
}

#[test]
fn guests_get_their_own_record_and_a_new_guest_starts_fresh() {
    let mut g = game();
    g.tutorial.saved.insert("ada".into(), Record { steps: 0b111, ..Record::fresh() });
    assert_eq!(g.guest_guide("Ada"), (Record { steps: 0b111, ..Record::fresh() }, false));
    assert_eq!(g.guest_guide("Newcomer"), (Record::fresh(), true));
    let Msg::Guide { steps, hints, pages, unread, flags } = Record { steps: 9, ..Record::fresh() }.message() else { panic!() };
    let mut guest = game();
    guest.apply_guest_guide(Record::from_message(steps, hints, pages, unread, flags));
    assert_eq!(guest.tutorial.rec.steps, 9);
    assert!(STEPS.iter().all(|s| s.text.split_whitespace().count() <= td::MAX_WORDS));
}

#[test]
fn an_idle_player_gets_a_marker_over_the_nearest_example() {
    let mut g = game();
    g.tutorial.rec.steps = 1;
    let t = g.realm.world.grid.ring(g.player.body.tile, 3).pop().unwrap();
    g.realm.world.set_edit(t, 51, world::LOG);
    check(&mut g);
    assert_eq!(g.tutorial.marker, None, "no marker before the player is stuck");
    g.tutorial.idle = tutorial::IDLE_SECS;
    check(&mut g);
    let at = g.tutorial.marker.expect("a marker over the log");
    assert!(g.realm.world.grid.center(t).dot(at.normalize()) > 0.99999);
    g.inv.add(craft::LOG, 1);
    check(&mut g);
    assert_eq!(g.tutorial.marker, None, "the marker goes once the step is done");
}
