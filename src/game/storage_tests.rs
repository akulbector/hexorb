//! Tests of containers and their save file.
use super::*;
use crate::defs::realms::RealmId;

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g
}

#[test]
fn store_ops_move_merge_split_quick_move_and_guard_armour() {
    let mut inv = Inventory::new();
    inv.add(craft::STONE, 10);
    inv.add(craft::IRON_HELM, 1);
    let mut bx = vec![None; 18];
    let b0 = SLOTS as u8;
    let b1 = (SLOTS + 1) as u8;
    // Split half of player slot 0 (10 stone) into container slot 0.
    assert!(apply_store_op(&mut inv, &mut bx, StoreOp::Split { from: 0, to: b0 }));
    assert_eq!(inv.slot(0), Stack::new(craft::STONE, 5));
    assert_eq!(bx[0], Stack::new(craft::STONE, 5));
    // Merge remaining 5 into container slot 0.
    assert!(apply_store_op(&mut inv, &mut bx, StoreOp::MoveOrSwap { from: 0, to: b0 }));
    assert_eq!(inv.slot(0), None);
    assert_eq!(bx[0], Stack::new(craft::STONE, 10));
    // Non-armour from container cannot swap into head armour slot.
    let head = craft::armour_slot(crate::defs::items::ArmourSlot::Head) as u8;
    assert!(!apply_store_op(&mut inv, &mut bx, StoreOp::MoveOrSwap { from: b0, to: head }));
    // Quick-move helm into container, then stone back to player.
    assert!(apply_store_op(&mut inv, &mut bx, StoreOp::QuickMove { slot: 1 }));
    assert_eq!(inv.slot(1), None);
    assert_eq!(bx[1], Stack::new(craft::IRON_HELM, 1));
    assert!(apply_store_op(&mut inv, &mut bx, StoreOp::QuickMove { slot: b0 }));
    assert_eq!(bx[0], None);
    assert_eq!(inv.count(craft::STONE), 10);
    // Quick-move helm straight into player's head armour via MoveOrSwap works.
    assert!(apply_store_op(&mut inv, &mut bx, StoreOp::MoveOrSwap { from: b1, to: head }));
    assert_eq!(inv.slot(head as usize), Stack::new(craft::IRON_HELM, 1));
}

#[test]
fn storage_save_roundtrips_and_rejects_bad_input() {
    let grid = Grid::new(planet::PlanetSpec::new(40));
    let mut s = Storage::default();
    let c = s.ensure((5, 51), 18);
    c.slots[0] = Stack::new(craft::BRICK, 12);
    c.slots[17] = Stack::with_durability(craft::IRON_PICK, 1, 77);
    c.slots[17].as_mut().unwrap().mark = Some(craft::boon::Mark{boon:craft::boon::Boon::Mend,rank:1});
    c.slots[17].as_mut().unwrap().name = craft::mend::item_name("Deep pick").unwrap();
    let bytes = s.encode();
    let back = Storage::decode(&bytes, &grid).unwrap();
    assert_eq!(back, s);
    // format 6 ends before the kinchest stores, and formats 4 and 5 also
    // before the firering cooking times
    let mut six = bytes[..bytes.len() - 2].to_vec();
    six[..8].copy_from_slice(b"HEXS0006");
    assert_eq!(Storage::decode(&six, &grid).unwrap(), s, "format 6 still loads");
    let mut older = bytes[..bytes.len() - 6].to_vec();
    for magic in [b"HEXS0004", b"HEXS0005"] {
        older[..8].copy_from_slice(magic);
        assert_eq!(Storage::decode(&older, &grid).unwrap(), s, "format {} still loads", magic[7] - b'0');
    }
    // Legacy HEXS0002 payload without rolled count still loads cleanly.
    let mut legacy = b"HEXS0002".to_vec();
    legacy.extend_from_slice(&bytes[8..12]);
    legacy.extend_from_slice(&bytes[13..bytes.len() - 10]);
    assert_eq!(Storage::decode(&legacy, &grid).unwrap(), s);
    legacy[..8].copy_from_slice(b"HEXS0003");
    legacy.extend_from_slice(&[0; 4]);
    assert_eq!(Storage::decode(&legacy, &grid).unwrap(), s);
    let key = StoreKey::Creature(5);
    s.ensure(key, 9).slots[8] = Stack::new(craft::LOAF, 3);
    let mut encoded = s.encode();
    assert_eq!(Storage::decode(&encoded, &grid).unwrap(), s);
    encoded[12] = 2;
    assert!(Storage::decode(&encoded, &grid).is_err());
    // Cooking times on a firering survive a round trip.
    s.cooked.insert((5, 51), [0, 12, 0, 299]);
    assert_eq!(Storage::decode(&s.encode(), &grid).unwrap(), s);
    s.cooked.clear();
    // Rolled crates survive round-trip even when emptied.
    s.rolled.insert((5, 51));
    s.boxes.clear();
    let rolled_bytes = s.encode();
    assert_eq!(Storage::decode(&rolled_bytes, &grid).unwrap(), s);
    for cut in 0..rolled_bytes.len() {
        assert!(Storage::decode(&rolled_bytes[..cut], &grid).is_err(), "cut at {cut}");
    }
    let mut huge = MAGIC.to_vec();
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(Storage::decode(&huge, &grid).is_err());
    let mut huge_rolled = MAGIC.to_vec();
    huge_rolled.extend_from_slice(&0u32.to_le_bytes());
    huge_rolled.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(Storage::decode(&huge_rolled, &grid).is_err());
    let mut bad_cap = MAGIC.to_vec();
    bad_cap.extend_from_slice(&1u32.to_le_bytes());
    bad_cap.push(0);
    bad_cap.extend_from_slice(&5u32.to_le_bytes());
    bad_cap.extend_from_slice(&51u16.to_le_bytes());
    bad_cap.push(99); // cap > MAX_STORE_SLOTS
    bad_cap.push(0);
    assert!(Storage::decode(&bad_cap, &grid).is_err());
    let mut bad_idx = MAGIC.to_vec();
    bad_idx.extend_from_slice(&1u32.to_le_bytes());
    bad_idx.push(0);
    bad_idx.extend_from_slice(&5u32.to_le_bytes());
    bad_idx.extend_from_slice(&51u16.to_le_bytes());
    bad_idx.push(18);
    bad_idx.push(1);
    bad_idx.push(18); // slot >= cap
    bad_idx.extend_from_slice(&[1, 0, 1, 0, 0, 0]);
    assert!(Storage::decode(&bad_idx, &grid).is_err());
}

#[test]
fn breaking_a_container_drops_all_contents_and_closes_screen() {
    let mut g = game();
    let t = g.realm.world.grid.neighbors(g.player.body.tile)[0];
    g.realm.world.set_edit(t, 51, world::CRATE);
    g.inv.add(craft::LOAF, 5);
    g.open_storage((t, 51));
    assert!(g.craft_open && g.inv_ui.store.is_some());
    assert!(g.store_op(StoreOp::QuickMove { slot: 0 }));
    assert_eq!(g.inv.count(craft::LOAF), 0);
    g.drop_storage((t, 51), g.realm.world.get(t, 51), g.player.up());
    assert!(!g.craft_open && g.inv_ui.store.is_none());
    assert!(g.realm.storage.boxes.is_empty());
    assert_eq!(g.realm.drops.list.len(), 1);
    assert_eq!(g.realm.drops.list[0].state.stack, Stack::new(craft::LOAF, 5).unwrap());
}

#[test]
fn storage_saves_and_loads_in_both_realms() {
    let dir = std::env::temp_dir().join(format!("hexorb-storage-realms-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut g = game();
    g.place = Some(Place { dir: dir.clone(), about: world::About::new("Store", 40, g.world_seed), old_file: None });
    let t = g.player.body.tile;
    g.realm.world.set_edit(t, 52, world::CRATE);
    g.realm.storage.ensure((t, 52), 18).slots[2] = Stack::new(craft::GLIMMER, 9);
    let up = g.player.up();
    g.enter_realm(RealmId::CORE, up, 80.0);
    let map = world::stream::RegionMap::new(&g.realm.world.grid);
    g.realm.world.load_near(&map, &[up], 20.0, 2);
    let ct = g.player.body.tile;
    g.realm.world.set_edit(ct, 70, world::COFFER);
    g.realm.storage.ensure((ct, 70), 36).slots[30] = Stack::new(craft::HEARTSTONE, 4);
    g.write_place().unwrap();
    let mut back = game();
    back.open_place(Place::at(dir.clone()).unwrap());
    assert_eq!(back.realm.id, RealmId::CORE);
    assert_eq!(back.realm.storage.slots_at((ct, 70), 36)[30], Stack::new(craft::HEARTSTONE, 4));
    let surf = back.in_realm(RealmId::SURFACE, |g| g.realm.storage.slots_at((t, 52), 18)[2]);
    assert_eq!(surf, Some(Stack::new(craft::GLIMMER, 9)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn loot_crate_rolls_once_and_stays_empty_after_emptying_and_reload() {
    let dir = std::env::temp_dir().join(format!("hexorb-loot-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut g = game();
    g.place = Some(Place { dir: dir.clone(), about: world::About::new("Loot", 40, g.world_seed), old_file: None });
    let t = g.realm.world.grid.neighbors(g.player.body.tile)[0];
    g.realm.world.set_raw(t, 51, world::CRATE);
    g.realm.world.region_mut(Grid::region_of(t)).unwrap().loot_crates.push((t, 51, crate::defs::loot::LootTable::Mine));
    g.open_storage((t, 51));
    let first = g.inv_ui.store.as_ref().unwrap().slots.clone();
    assert!(first.iter().any(Option::is_some), "first open populates crate");
    assert_eq!(first, crate::defs::loot::roll_loot(g.realm.world.seed, t, 51, crate::defs::loot::LootTable::Mine, 18));
    // Empty every slot from the crate into inventory.
    for i in 0..18 {
        if g.inv_ui.store.as_ref().unwrap().slots[i].is_some() {
            assert!(g.store_op(StoreOp::QuickMove { slot: (SLOTS + i) as u8 }));
        }
    }
    assert!(g.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none));
    g.close_craft();
    // Re-opening must NOT refill it.
    g.open_storage((t, 51));
    assert!(g.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none));
    // Saving and reloading must ALSO keep it empty.
    g.write_place().unwrap();
    let mut back = game();
    back.realm.world.set_raw(t, 51, world::CRATE);
    back.realm.world.region_mut(Grid::region_of(t)).unwrap().loot_crates.push((t, 51, crate::defs::loot::LootTable::Mine));
    back.open_place(Place::at(dir.clone()).unwrap());
    back.open_storage((t, 51));
    assert!(back.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none), "emptied loot crate must stay empty on reload");
    std::fs::remove_dir_all(&dir).unwrap();
}
