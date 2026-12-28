//! Kinchests as a single player uses them.
use super::*;
use crate::craft::SLOTS;
use crate::net::{StoreKey, StoreOp};

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g.inv = Inventory::new();
    g
}

/// Right-click the block at `at` with whatever is in hotbar slot 0.
fn click(g: &mut Game, at: Cell) {
    g.hotbar = 0;
    g.target = Some((at, None));
    g.pending_place = true;
    g.place_block();
}

/// Dye the kinchest at `at` with each dye in turn.
fn dye(g: &mut Game, at: Cell, dyes: &[craft::Item]) {
    for &d in dyes {
        g.inv.add(d, 1);
        click(g, at);
    }
}

fn open_cell(g: &Game) -> Option<StoreKey> {
    g.inv_ui.store.as_ref().map(|s| s.cell)
}

#[test]
fn kinchests_with_the_same_marks_share_one_store_that_saves() {
    let mut g = game();
    let ring = g.realm.world.grid.neighbors(g.player.body.tile);
    let (a, b, c) = ((ring[0], 51), (ring[2], 51), (ring[4], 51));
    for at in [a, b, c] {
        g.realm.world.set_edit(at.0, at.1, world::KINCHEST);
    }
    click(&mut g, a);
    assert_eq!(open_cell(&g), None, "an undyed kinchest does not open");
    // the oldest mark drops off, so the code is the last three dyes
    dye(&mut g, a, &[craft::EMBER_DYE, craft::GOLD_DYE, craft::SKY_DYE, craft::INK]);
    dye(&mut g, b, &[craft::GOLD_DYE, craft::SKY_DYE, craft::INK]);
    dye(&mut g, c, &[craft::SKY_DYE, craft::GOLD_DYE, craft::INK]);
    assert_eq!(g.inv.count(craft::GOLD_DYE) + g.inv.count(craft::INK), 0, "each dye is used up");
    let v = g.realm.world.voxel(a.0, a.1);
    assert_eq!(kin_marks(v.block(), v.state()), Some([1, 2, 6]));
    assert_eq!(code_at(&g.realm.world, a), code_at(&g.realm.world, b));
    assert_ne!(code_at(&g.realm.world, a), code_at(&g.realm.world, c));
    g.inv.add(craft::STONE, 30);
    click(&mut g, a);
    assert_eq!(open_cell(&g), Some(StoreKey::Block(a)));
    assert!(g.store_op(StoreOp::QuickMove { slot: 0 }));
    g.close_craft();
    click(&mut g, b);
    assert_eq!(open_cell(&g), Some(StoreKey::Block(b)));
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots[0], craft::Stack::new(craft::STONE, 30), "the other chest shows the stone");
    assert!(g.store_op(StoreOp::QuickMove { slot: SLOTS as u8 }));
    assert_eq!(g.inv.count(craft::STONE), 30, "the stone comes out of the other chest");
    assert!(g.store_op(StoreOp::QuickMove { slot: 0 }));
    g.close_craft();
    click(&mut g, c);
    assert!(g.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none), "a chest with other marks has its own store");
    g.close_craft();
    // breaking a kinchest leaves the shared store alone
    g.break_cell(b);
    assert!(g.realm.drops.list.iter().all(|d| d.state.stack.item == craft::KINCHEST));
    let code = code_at(&g.realm.world, a).unwrap();
    assert_eq!(g.realm.storage.kin.slots(code)[0], craft::Stack::new(craft::STONE, 30));
    let dir = std::env::temp_dir().join(format!("hexorb-kin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    g.place = Some(Place { dir: dir.clone(), about: world::About::new("Kin", 40, g.world_seed), old_file: None });
    g.write_place().unwrap();
    let mut back = game();
    back.open_place(Place::at(dir.clone()).unwrap());
    assert_eq!(back.realm.storage.kin, g.realm.storage.kin, "the shared stores load again");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_kinchest_code_is_private_until_its_owner_shares_it() {
    let mut g = game();
    let at = (g.realm.world.grid.neighbors(g.player.body.tile)[0], 51);
    let (b, state) = crate::defs::blocks::kin_block([3, 4, 5]);
    g.realm.world.set_edit(at.0, at.1, world::Voxel::new(b, state));
    let code = code_at(&g.realm.world, at).unwrap();
    let other = mobs::owner_key("Wren");
    assert!(g.realm.storage.kin.open_for(code, other), "the first to open a code owns it");
    click(&mut g, at);
    assert_eq!(open_cell(&g), None, "another player cannot open it");
    assert!(g.message_failed);
    g.inv.add(craft::NAME_TAG, 1);
    click(&mut g, at);
    assert_eq!(g.message.0, "Not your chest", "only the owner can share it");
    assert_eq!(g.realm.use_kinchest(false, &mut g.inv, 0, &g.player.body, at, other), Some(Kined::Shared));
    g.inv.set_slots([None; SLOTS]);
    click(&mut g, at);
    assert_eq!(open_cell(&g), Some(StoreKey::Block(at)), "a shared code opens for everyone");
    g.close_craft();
    g.inv.add(craft::NAME_TAG, 1);
    assert_eq!(g.realm.use_kinchest(false, &mut g.inv, 0, &g.player.body, at, other), Some(Kined::Private));
    assert_eq!(g.inv.count(craft::NAME_TAG), 1, "the name tag is kept");
    g.inv.set_slots([None; SLOTS]);
    click(&mut g, at);
    assert_eq!(open_cell(&g), None);
}
