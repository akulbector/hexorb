//! Tests of the guide book: unlocking, reading, keys and clicks.
use super::*;
use crate::defs::guide::{self as gd, PAGES};
use crate::defs::tutorial as td;

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.realm.world.relight();
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g.time = noon_at(g.player.up());
    g.start_tutorial();
    g
}

fn check(g: &mut Game) {
    for _ in 0..61 {
        g.step_tutorial(STEP);
    }
}

fn page_named(title: &str) -> usize {
    PAGES.iter().position(|p| p.title == title).unwrap()
}

/// The pixel at book point (`u`, `v`) on the game's screen.
fn pixel(g: &Game, u: f32, v: f32) -> (f32, f32) {
    let (w, h) = g.screen;
    let s = scale(w, h);
    (w * 0.5 + u * s, h * 0.5 + v * s)
}

#[test]
fn the_page_table_passes_its_checks() {
    assert_eq!(gd::check(), Ok(()));
    assert_eq!(gd::ALL_PAGES.count_ones() as usize, PAGES.len());
}

#[test]
fn basic_pages_are_open_at_once_and_others_open_when_met() {
    let mut g = game();
    check(&mut g);
    let open: Vec<usize> = (0..PAGES.len()).filter(|&i| g.page_open(i)).collect();
    let always: Vec<usize> = (0..PAGES.len()).filter(|&i| matches!(PAGES[i].unlock, gd::Unlock::Always)).collect();
    assert_eq!(open, always, "only the pages open from the start");
    assert_eq!(g.tutorial.rec.unread, g.tutorial.rec.pages, "a newly opened page is unread");
    let food = page_named("Food");
    g.inv.add(craft::SEEDS, 1);
    check(&mut g);
    assert!(g.page_open(food) && g.tutorial.rec.unread & 1 << food != 0, "carrying seeds opens the food page");
    let crafting = page_named("Crafting");
    assert!(!g.page_open(crafting));
    g.goals.bits |= 1 << crate::defs::goals::FIRST_LOG;
    check(&mut g);
    assert!(g.page_open(crafting), "a goal opens its page");
    let courts = page_named("Courts");
    let near = g.ahead(2., 0.);
    g.realm.mobs.spawn(&g.realm.world, crate::defs::creatures::JOBS[0], near, 51.01);
    check(&mut g);
    assert!(g.page_open(courts), "a resident nearby opens the courts page");
    // a page stays open after the thing is gone
    g.inv = Default::default();
    check(&mut g);
    assert!(g.page_open(food));
}

#[test]
fn the_setting_and_creative_open_every_page() {
    let mut g = game();
    assert!(!(0..PAGES.len()).all(|i| g.page_open(i)));
    g.settings.all_pages = true;
    assert!((0..PAGES.len()).all(|i| g.page_open(i)));
    g.settings.all_pages = false;
    g.creative = true;
    assert!((0..PAGES.len()).all(|i| g.page_open(i)));
}

#[test]
fn reading_a_page_clears_its_mark_and_keys_turn_pages() {
    let mut g = game();
    check(&mut g);
    let last = PAGES.len() - 1;
    assert!(g.tutorial.rec.unread & 1 != 0);
    g.open_guide();
    assert!(g.craft_open);
    assert_eq!(g.inv_ui.guide, Some(GuideView { page: 0 }));
    assert_eq!(g.tutorial.rec.unread & 1, 0, "opening the book reads the first page");
    g.guide_key(KeyCode::ArrowLeft);
    assert_eq!(g.inv_ui.guide.map(|v| v.page), Some(last), "pages wrap round");
    assert_eq!(g.tutorial.rec.unread & 1 << last, 0);
    g.guide_key(KeyCode::ArrowRight);
    g.guide_key(KeyCode::PageDown);
    assert_eq!(g.inv_ui.guide.map(|v| v.page), Some(1));
    g.guide_key(KeyCode::Escape);
    assert!(!g.craft_open && g.inv_ui.guide.is_none());
    // the book opens again at the start, and the item opens it too
    g.inv.add(craft::GUIDE_BOOK, 1);
    g.hotbar = (0..9).find(|&k| g.inv.slots()[k].is_some_and(|s| s.item == craft::GUIDE_BOOK)).unwrap();
    assert!(g.use_held());
    assert_eq!(g.inv_ui.guide, Some(GuideView { page: 0 }));
}

#[test]
fn clicks_pick_tabs_buttons_and_jump_from_an_ingredient_to_its_page() {
    let mut g = game();
    g.settings.all_pages = true;
    g.open_guide();
    let (u, v) = tab_at(5);
    let (x, y) = pixel(&g, u + TAB * 0.5, v + TAB * 0.5);
    g.guide_click(x, y);
    assert_eq!(g.inv_ui.guide.map(|v| v.page), Some(5));
    let (x, y) = pixel(&g, button_at(2).0, button_at(2).1);
    g.guide_click(x, y);
    assert_eq!(g.inv_ui.guide.map(|v| v.page), Some(6), "Next");
    let (x, y) = pixel(&g, button_at(0).0, button_at(0).1);
    g.guide_click(x, y);
    assert_eq!(g.inv_ui.guide.map(|v| v.page), Some(5), "Prev");
    // the stone pick recipe on the tools page has sticks in it
    let tools = page_named("Tools");
    g.read_page(tools);
    let recipe = tutorial_draw::recipe_of(craft::STONE_PICK).unwrap();
    let k = (0..7).find(|&k| recipe.cells[k] == craft::STICK).unwrap();
    let (cx, cy) = recipe_spot(0);
    let (cu, cv) = recipe_cell_spot(cx, cy, k, false);
    let (x, y) = pixel(&g, cu, cv);
    g.guide_click(x, y);
    assert_eq!(g.inv_ui.guide.map(|v| v.page), Some(page_named("Crafting")), "sticks are on the crafting page");
    let (x, y) = pixel(&g, button_at(1).0, button_at(1).1);
    g.guide_click(x, y);
    assert!(g.inv_ui.guide.is_none(), "Done closes the book");
}

#[test]
fn a_locked_page_has_no_clickable_recipes() {
    let mut g = game();
    let tools = page_named("Tools");
    g.open_guide();
    g.read_page(tools);
    let recipe = tutorial_draw::recipe_of(craft::STONE_PICK).unwrap();
    let k = (0..7).find(|&k| recipe.cells[k] == craft::STICK).unwrap();
    let (cx, cy) = recipe_spot(0);
    let (cu, cv) = recipe_cell_spot(cx, cy, k, false);
    let (x, y) = pixel(&g, cu, cv);
    assert_eq!(g.guide_spot(x, y), None);
}

#[test]
fn a_new_world_gives_the_book_once_and_holding_it_gives_its_hint() {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.realm.world.relight();
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g.time = noon_at(g.player.up());
    g.load_tutorial();
    assert!(g.tutorial_on());
    assert_eq!(g.inv.count(craft::GUIDE_BOOK), 1);
    g.hotbar = (0..9).find(|&k| g.inv.slots()[k].is_some_and(|s| s.item == craft::GUIDE_BOOK)).unwrap();
    check(&mut g);
    assert_eq!(g.tutorial.hint.map(|h| h.0), Some(td::GUIDE));
}

#[test]
fn every_page_fits_one_screen() {
    for (i, p) in PAGES.iter().enumerate() {
        let lines: usize = p.text.iter().map(|t| Hud::wrap(t, 1.8, HALF_W - PAGE_X - 30.).len()).sum();
        let bottom = text_top(p) + lines as f32 * LINE + p.text.len() as f32 * 5.;
        let recipe_top = recipe_spot(0).1 - 3. * RECIPE_R;
        assert!(bottom <= recipe_top, "page {i} text runs into its recipes");
        if p.extra == gd::Extra::Keys {
            let rows = gd::KEYS_WORLD.len().max(gd::KEYS_PANELS.len()) as f32;
            assert!(bottom + 4. + rows * 12. <= button_at(0).1 - 20., "the key table runs into the buttons");
        }
        if p.extra == gd::Extra::Effects {
            assert!(bottom + 6. + 4. * 30. <= recipe_top, "page {i} table runs into its recipes");
        }
    }
}

#[test]
fn every_effect_in_the_table_has_its_tonic_name() {
    for kind in crate::effects::ALL {
        assert!(!crate::defs::items::tonics::effect_name(kind).is_empty(), "{kind:?}");
    }
    assert_eq!(crate::defs::items::tonics::effect_name(crate::effects::Effect::Sight), "Dusk sight");
}

#[test]
fn the_book_goes_in_the_last_hotbar_slot_and_is_given_once() {
    let last = craft::HOTBAR_SLOTS - 1;
    let mut inv = craft::Inventory::new();
    tutorial::give_guide_book(&mut inv);
    tutorial::give_guide_book(&mut inv);
    assert_eq!(inv.hotbar_item(last), craft::GUIDE_BOOK);
    assert_eq!(inv.count(craft::GUIDE_BOOK), 1);
    let mut inv = craft::Inventory::new();
    inv.set_slot(last, craft::Stack::new(craft::LOG, 1));
    tutorial::give_guide_book(&mut inv);
    assert_eq!(inv.hotbar_item(0), craft::GUIDE_BOOK, "a full last slot puts the book in the first free one");
}
