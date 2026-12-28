//! The carrysack and the haul crate as a player uses them.
use super::*;
use crate::craft::packed::SACK_ROOM;
use crate::craft::{Stack, SLOTS};
use crate::net::{StoreKey, StoreOp};

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g.inv = Inventory::new();
    g
}

fn put(g: &mut Game, slot: usize, st: Option<Stack>) {
    let mut all = *g.inv.slots();
    all[slot] = st;
    g.inv.set_slots(all);
}

#[test]
fn a_carrysack_takes_one_stacks_worth_and_refuses_another_sack() {
    let mut g = game();
    put(&mut g, 0, Stack::new(craft::CARRYSACK, 1));
    put(&mut g, 1, Stack::new(craft::STONE, 40));
    put(&mut g, 2, Stack::new(craft::NAME_TAG, 16));
    put(&mut g, 3, Stack::new(craft::CARRYSACK, 1));
    g.hotbar = 0;
    g.pending_place = true;
    g.place_block();
    assert!(g.craft_open && g.inv_ui.store.as_ref().is_some_and(|s| s.cell == StoreKey::Sack(0)), "a right-click opens the sack's panel");
    assert!(g.store_op(StoreOp::QuickMove { slot: 1 }), "forty stone go in");
    // each name tag is a sixteenth of a stack, so only six more fit
    assert!(g.store_op(StoreOp::QuickMove { slot: 2 }));
    assert_eq!(g.inv.slot(2), Stack::new(craft::NAME_TAG, 10));
    let inside = g.inv.slot(0).unwrap().packed.slots();
    assert_eq!(craft::packed::load(&inside), SACK_ROOM, "the sack is full");
    assert_eq!(inside[..2], [Stack::new(craft::STONE, 40), Stack::new(craft::NAME_TAG, 6)]);
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots, inside, "the panel shows what is inside");
    assert!(!g.store_op(StoreOp::QuickMove { slot: 2 }), "a full sack takes nothing more");
    // take the stone out, and the other sack still cannot go in
    let first = SLOTS as u8;
    assert!(g.store_op(StoreOp::QuickMove { slot: first }));
    assert_eq!(g.inv.count(craft::STONE), 40);
    assert!(!g.store_op(StoreOp::QuickMove { slot: 3 }), "a sack cannot hold a sack");
    assert!(!g.store_op(StoreOp::MoveOrSwap { from: 3, to: first }));
    assert!(!g.store_op(StoreOp::MoveOrSwap { from: 0, to: first }), "the open sack cannot go in itself");
    assert_eq!(g.inv.slot(3).map(|s| s.item), Some(craft::CARRYSACK));
    // the sack and what it holds stay together through a save
    let dir = std::env::temp_dir().join(format!("hexorb-sack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    g.place = Some(Place { dir: dir.clone(), about: world::About::new("Sack", 40, g.world_seed), old_file: None });
    g.write_place().unwrap();
    let mut back = game();
    back.open_place(Place::at(dir.clone()).unwrap());
    assert_eq!(back.inv.slot(0), g.inv.slot(0), "the sack loads with its contents");
    assert_eq!(back.inv.slot(0).unwrap().packed.slots()[1], Stack::new(craft::NAME_TAG, 6));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_haul_crate_keeps_its_contents_through_break_pickup_and_place() {
    let mut g = game();
    let (t, k) = (g.player.body.tile, 50);
    let beside = g.realm.world.grid.neighbors(t)[0];
    let at = (beside, 51);
    g.realm.world.set_edit(beside, 51, world::HAUL_CRATE);
    let mut book = Stack::new(craft::BOOK, 1).unwrap();
    assert!(book.book.write_page(0, "Notes"));
    {
        let c = g.realm.storage.ensure(at, 9);
        c.slots[0] = Stack::new(craft::STONE, 20);
        c.slots[4] = Stack::with_durability(craft::IRON_PICK, 1, 90);
        c.slots[8] = Some(book);
    }
    g.break_cell(at);
    let crates: Vec<Stack> = g.realm.drops.list.iter().map(|d| d.state.stack).filter(|s| s.item == craft::HAUL_CRATE).collect();
    assert_eq!(crates.len(), 1, "the crate drops as one item");
    let held = crates[0].packed.slots();
    assert_eq!((held[0], held[4], held[8]), (Stack::new(craft::STONE, 20), Stack::with_durability(craft::IRON_PICK, 1, 90), None));
    assert!(g.realm.drops.list.iter().any(|d| d.state.stack == book), "a written book falls out on its own");
    assert_eq!(g.realm.drops.list.len(), 2);
    // walking over it picks it up whole
    for _ in 0..240 {
        g.update_drops(STEP);
    }
    let slot = (0..craft::INV_SLOTS).find(|&i| g.inv.slot(i).is_some_and(|s| s.item == craft::HAUL_CRATE)).expect("the crate is picked up");
    assert_eq!(g.inv.slot(slot).unwrap().packed, crates[0].packed);
    assert_eq!(craft::HAUL_CRATE.def().max_stack, 1, "a crate never stacks with another");
    // placing it again puts the contents back
    let picked = g.inv.slot(slot);
    put(&mut g, 0, picked);
    if slot != 0 {
        put(&mut g, slot, None);
    }
    g.hotbar = 0;
    let other = g.realm.world.grid.neighbors(t)[2];
    g.target = Some(((other, k), Some((other, 51))));
    g.pending_place = true;
    g.place_block();
    assert_eq!(g.realm.world.get(other, 51), world::HAUL_CRATE);
    let back = g.realm.storage.slots_at((other, 51), 9);
    assert_eq!((back[0], back[4]), (Stack::new(craft::STONE, 20), Stack::with_durability(craft::IRON_PICK, 1, 90)));
    assert_eq!(g.inv.count(craft::HAUL_CRATE), 0);
}
