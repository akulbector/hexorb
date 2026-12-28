//! Tests of reading and writing save files.

use super::*;
use crate::craft;

fn sample_world() -> (World, SaveState) {
    let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40);
    w.set_edit(5, 41, BRICK);
    w.set_edit(77, 40, AIR);
    w.set_edit(1000, 45, LAMP);
    w.set_edit(2000, 41, water_flow(5));
    let mut slots = [None; SLOTS];
    slots[0] = Stack::new(craft::PLANKS, 12);
    slots[craft::OFF_HAND] = Stack::new(craft::PITCH_TORCH, 7);
    slots[1] = Stack::with_durability(craft::IRON_PICK, 1, 117);
    slots[14] = Stack::new(craft::PLANKS, 5); // split stack in storage
    slots[29] = Stack::with_durability(craft::WOOD_SWORD, 1, 19);
    slots[craft::armour_slot(craft::ArmourSlot::Body)] = Stack::with_durability(craft::IRON_CUIRASS, 1, 77);
    let state = SaveState {
        vitals:Default::default(),
        player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0],
        slots,
        spawn: Some([0.0, 1.0, 0.0, 42.01]),
        pitch: -0.65,
        hotbar: 7,
        look: crate::player::PlayerLook { skin: 2, hair_col: 3, shirt: 4, pants: 1, hair_style: 2, cloak_style: 1, head_style: 2 }.pack(),
    };
    (w, state)
}

fn temp_path(name: &str) -> String {
    std::env::temp_dir().join(name).to_str().unwrap().to_string()
}

#[test]
fn save_and_load_round_trip() {
    let (mut w, mut state) = sample_world();
    state.vitals=Vitals{xp:53,food:39.,air:3.5,..Default::default()};
    state.vitals.effects.apply(crate::effects::Effect::Pace, 2, false);
    w.set_edit(501,40,WET);
    w.set_edit(501,41,Voxel::new(POD,2));
    let path = temp_path("hexorb_save_test.bin");
    let mut gslots = [None; SLOTS];
    gslots[0] = Stack::new(craft::SAND, 2);
    gslots[4] = Stack::with_durability(craft::STONE_AXE, 1, 41);
    gslots[4].as_mut().unwrap().mark = Some(craft::boon::Mark{boon:craft::boon::Boon::Cut,rank:2});
    gslots[4].as_mut().unwrap().name = craft::mend::item_name("Ridge axe").unwrap();
    gslots[20] = Stack::new(craft::IRON_BAR, 16);
    let others = vec![("Guest".to_string(), SaveState { vitals:Vitals{xp:0,food:15.,air:5.,..Default::default()}, player: [9.0; 8], slots: gslots, spawn: Some([1.0, 0.0, 0.0, 41.01]), pitch: 0.0, hotbar: 0, look: crate::player::PlayerLook { skin: 4, hair_col: 1, shirt: 2, pants: 3, hair_style: 1, cloak_style: 2, head_style: 3 }.pack() })];
    let mut weather = weather::Weather::new(w.seed);
    weather.set_forced_storm();
    w.saved_weather = Some(weather);
    w.save(&path, &state, &others, &[]).unwrap();
    let data = std::fs::read(&path).unwrap();
    let f = World::read_save(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(&data[..8], MAGIC_V16);
    let mut older = data.clone();
    for magic in [MAGIC_V13, MAGIC_V14, MAGIC_V15] {
        older[..8].copy_from_slice(magic);
        assert_eq!(World::parse_save(&older).unwrap().state, state);
    }
    older[..8].copy_from_slice(MAGIC_V12);
    assert_eq!(World::parse_save(&older).unwrap().state, state, "format 12 still loads");
    // A v15 save without a looks section loads cleanly with default look 0.
    let mut v15 = W(MAGIC_V15.to_vec());
    put_section(&mut v15, section::WORLD, |b| b.u64(42));
    put_section(&mut v15, section::PLAYER, |b| {
        for v in state.player { b.f32(v); }
        put_legacy_hotbar(b, &[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b, &[]);
    });
    assert_eq!(World::parse_save(&v15.0).unwrap().state.look, 0);
    assert_eq!(f.weather, Some(weather));
    assert_eq!(f.seed, w.seed);
    assert_eq!(f.gen_version, GENERATOR_VERSION);
    assert_eq!(f.state, state);
    assert_eq!(f.players, others);
    assert_eq!(f.state.slots[1].unwrap().durability, 117);
    assert_eq!(f.state.slots[14], Stack::new(craft::PLANKS, 5));
    assert_eq!(f.players[0].1.slots[4].unwrap().durability, 41);
    assert!(f.kept.is_empty());
    let mut w2 = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40);
    w2.apply_edits(&f.edits);
    assert_eq!(w2.get(5, 41), BRICK);
    assert_eq!(w2.get(77, 40), AIR);
    assert_eq!(w2.get(1000, 45), LAMP);
    assert_eq!(fluid_level(w2.voxel(2000, 41)), 5);
    assert_eq!(w2.all_cells(), w.all_cells());
}

/// A v3 save from before slot inventories (no `slots` section, only
/// count-per-item `player` and `players` sections) still loads cleanly
/// into slots, splitting counts above max_stack.
#[test]
fn old_v3_save_without_slots_loads_into_slots() {
    let mut out = W(MAGIC_V3.to_vec());
    put_section(&mut out, section::WORLD, |b| b.u64(42));
    put_section(&mut out, section::PLAYER, |b| {
        for v in [1.0f32, 2.0, 3.0, 0.0, 1.0, 0.0, 10.0, 20.0] {
            b.f32(v);
        }
        let mut hb = [NOTHING; HOTBAR_SLOTS];
        hb[0] = craft::STONE;
        hb[2] = craft::WOOD_PICK;
        put_legacy_hotbar(b, &hb);
        put_legacy_inventory(b, &[(craft::STONE, 150), (craft::WOOD_PICK, 1), (craft::DIRT, 9)]);
    });
    put_section(&mut out, section::PLAYERS, |b| {
        b.u32(1);
        b.str("Ada");
        for v in [4.0f32; 8] {
            b.f32(v);
        }
        let mut hb = [NOTHING; HOTBAR_SLOTS];
        hb[1] = craft::SAND;
        put_legacy_hotbar(b, &hb);
        put_legacy_inventory(b, &[(craft::SAND, 70)]);
    });
    let f = World::parse_save(&out.0).unwrap();
    assert_eq!(f.gen_version, 1);
    assert!(f.entities.is_empty());
    let inv = Inventory::from_slots(f.state.slots);
    assert_eq!(inv.slot(0), Stack::new(craft::STONE, 64));
    assert_eq!(inv.slot(2), Stack::new(craft::WOOD_PICK, 1));
    assert_eq!(inv.count(craft::STONE), 150);
    assert_eq!(inv.count(craft::DIRT), 9);
    assert_eq!(f.state.vitals,Vitals::default());
    assert_eq!(f.state.pitch, 0.0);
    assert_eq!(f.state.hotbar, 0);
    assert_eq!(f.players.len(), 1);
    let ginv = Inventory::from_slots(f.players[0].1.slots);
    assert_eq!(ginv.slot(1), Stack::new(craft::SAND, 64));
    assert_eq!(ginv.count(craft::SAND), 70);
}

/// Sections from a later version, and fields added at the end of a
/// known section, do not stop the file loading, and unknown sections
/// are written back when it is saved again.
#[test]
fn unknown_sections_are_skipped_and_kept() {
    let (mut w, state) = sample_world();
    let path = temp_path("hexorb_save_sections.bin");
    w.save(&path, &state, &[], &[]).unwrap();
    let mut data = std::fs::read(&path).unwrap();
    let mut extra = W::default();
    put_section(&mut extra, "creatures", |b| b.0.extend_from_slice(b"later data"));
    put_section(&mut extra, section::EDITS, |b| {
        b.u16(1);
        b.u32(1);
        b.u32(42);
        b.u16(BRICK.0);
    });
    put_section(&mut extra, section::WORLD, |b| {
        b.u64(w.seed);
        b.u32(0xFFFF_FFFF);
    });
    data.extend_from_slice(&extra.0);
    let f = World::parse_save(&data).unwrap();
    assert_eq!(f.state, state);
    assert_eq!(f.edits.len(), w.edits.len(), "edits of another dimension are not applied here");
    assert_eq!(f.kept.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["creatures", "edits"]);
    w.kept_sections = f.kept;
    w.save(&path, &state, &[], &[]).unwrap();
    let again = World::read_save(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(again.kept, w.kept_sections);
}

#[test]
fn damaged_or_unknown_files_are_refused() {
    let (w, state) = sample_world();
    let path = temp_path("hexorb_save_damaged.bin");
    w.save(&path, &state, &[], &[]).unwrap();
    let data = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    for cut in [0, 7, 9, 20, data.len() - 1] {
        assert!(World::parse_save(&data[..cut]).is_none(), "cut at {cut}");
    }
    let mut newer = data.clone();
    newer[..8].copy_from_slice(b"HEXW9999");
    assert!(World::parse_save(&newer).is_none());
}

/// Cells and items with ids this version does not have (from a later
/// version) load as air and are left out of the inventory.
#[test]
fn unknown_blocks_and_items_are_dropped() {
    let (w, state) = sample_world();
    let mut out = W(MAGIC_V3.to_vec());
    put_section(&mut out, section::WORLD, |b| b.u64(w.seed));
    put_section(&mut out, section::PLAYER, |b| {
        for v in state.player {
            b.f32(v);
        }
        put_legacy_hotbar(b, &[Item(9999), NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING]);
        put_legacy_inventory(b, &[(Item(9999), 1), (craft::SAND, 3)]);
    });
    put_section(&mut out, section::SLOTS, |b| {
        b.u16(2);
        b.u16(9999);
        b.u16(1);
        b.u16(0);
        b.u16(craft::SAND.0);
        b.u16(3);
        b.u16(0);
        b.u32(0);
    });
    put_section(&mut out, section::EDITS, |b| {
        b.u16(0);
        b.u32(1);
        b.u32(9);
        b.u16(999);
    });
    let f = World::parse_save(&out.0).unwrap();
    assert_eq!(f.edits, vec![(9, AIR.into())]);
    assert_eq!(f.state.slots[0], None);
    assert_eq!(f.state.slots[1], Stack::new(craft::SAND, 3));
    assert!(f.players.is_empty());
}

#[test]
fn a_slot_list_from_before_armour_loads_with_nothing_worn() {
    // the slot list as versions before armour wrote it: 36 slots
    let mut w = W::default();
    w.u16(36);
    for i in 0..36u16 {
        let (item, count) = if i == 35 { (craft::DIRT.0, 9) } else { (0, 0) };
        w.u16(item);
        w.u16(count);
        w.u16(0);
    }
    let slots = get_slots(&mut R::new(&w.0)).unwrap();
    assert_eq!(slots[35], Stack::new(craft::DIRT, 9));
    assert!(slots[craft::INV_SLOTS..].iter().all(Option::is_none));
    // and armour survives a round trip
    let (_, state) = sample_world();
    let mut w = W::default();
    put_slots(&mut w, &state.slots);
    let back = get_slots(&mut R::new(&w.0)).unwrap();
    assert_eq!(back, state.slots);
    assert_eq!(Inventory::from_slots(back).worn()[1], craft::IRON_CUIRASS);
}

#[test]
fn truncated_and_garbage_save_sections_are_refused() {
    let base = || {
        let mut w = W(MAGIC_V3.to_vec());
        put_section(&mut w, section::WORLD, |b| b.u64(1));
        put_section(&mut w, section::PLAYER, |b| {
            for v in [0.0f32; 8] {
                b.f32(v);
            }
            put_legacy_hotbar(b, &[NOTHING; HOTBAR_SLOTS]);
            put_legacy_inventory(b, &[]);
        });
        w
    };
    // bogus huge counts in every section must be refused without panicking or OOM
    for (name, body) in [
        ("vitals",vec![0;7]),
        ("vitals",[f32::NAN.to_le_bytes(),[0;4],[0;4]].concat()),
        ("vitals",[[0;4],[0;4],u32::MAX.to_le_bytes()].concat()),
        (section::WORLD, vec![1, 2, 3]),
        (section::GENERATOR, vec![1, 2]),
        (section::PLAYER, vec![0; 10]),
        (section::PLAYERS, u32::MAX.to_le_bytes().to_vec()),
        (section::SLOTS, vec![0xFF, 0xFF]),
        (section::ENTITIES, u32::MAX.to_le_bytes().to_vec()),
        (section::SPAWNS, u32::MAX.to_le_bytes().to_vec()),
        (section::EDITS, [0u8, 0, 0xFF, 0xFF, 0xFF, 0xFF].to_vec()),
    ] {
        let mut w = base();
        put_section(&mut w, name, |b| b.0.extend_from_slice(&body));
        assert!(World::parse_save(&w.0).is_none(), "accepted bad section {name}");
    }
    // NaN spawn coordinates are ignored rather than kept
    let mut w = base();
    put_section(&mut w, section::SPAWNS, |b| {
        b.u32(1);
        b.str("");
        for v in [f32::NAN, 1.0, 0.0, 50.0] {
            b.f32(v);
        }
    });
    let f = World::parse_save(&w.0).unwrap();
    assert_eq!(f.state.spawn, None);
    // v1 and v2 files with bogus huge counts are refused
    for magic in [b"HEXW0001", b"HEXW0002"] {
        let mut bad = magic.to_vec();
        bad.extend_from_slice(&1u64.to_le_bytes());
        bad.extend_from_slice(&[0u8; 32 + 9]);
        bad.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(World::parse_save(&bad).is_none());
    }
    // NaN pitch, out-of-range hotbar, and truncated player extensions
    let mut w = base();
    put_section(&mut w, section::PLAYER, |b| {
        for v in [0.0f32; 8] {
            b.f32(v);
        }
        put_legacy_hotbar(b, &[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b, &[]);
        b.f32(f32::NAN);
        b.u8(99);
    });
    let f = World::parse_save(&w.0).unwrap();
    assert_eq!(f.state.vitals,Vitals::default());
    assert_eq!(f.state.pitch, 0.0);
    assert_eq!(f.state.hotbar, 0);
    let mut w = base();
    put_section(&mut w, section::PLAYER, |b| {
        for v in [0.0f32; 8] {
            b.f32(v);
        }
        put_legacy_hotbar(b, &[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b, &[]);
        b.u16(0); // truncated pitch/hotbar tail
    });
    assert!(World::parse_save(&w.0).is_none());
    // garbage bytes with valid v3 header never panic
    let mut s = 0x1234_5678_9ABC_DEF0u64;
    for len in 0..=64 {
        let mut buf = MAGIC_V3.to_vec();
        for _ in 0..len {
            s = crate::noise::splitmix(s);
            buf.push((s >> 56) as u8);
        }
        let _ = World::parse_save(&buf);
    }
}

#[test]
fn format_five_food_and_air_start_without_points() {
    let mut w = W(MAGIC_V5.to_vec());
    put_section(&mut w,section::WORLD,|b| b.u64(72));
    put_section(&mut w,section::PLAYER,|b| {
        for _ in 0..8 { b.f32(0.); }
        put_legacy_hotbar(b,&[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b,&[]);
    });
    put_section(&mut w,"vitals",|b| { b.f32(45.); b.f32(8.); b.u32(0); });
    assert_eq!(World::parse_save(&w.0).unwrap().state.vitals,Vitals{food:45.,air:8.,xp:0,..Default::default()});
}

#[test]
fn format_six_gear_keeps_wear_without_a_mark() {
    let mut w = W(MAGIC_V6.to_vec());
    put_section(&mut w,section::WORLD,|b| b.u64(72));
    put_section(&mut w,section::PLAYER,|b| {
        for _ in 0..8 { b.f32(0.); }
        put_legacy_hotbar(b,&[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b,&[]);
    });
    put_section(&mut w,section::SLOTS,|b| {
        for n in [1,craft::IRON_PICK.0,1,42] { b.u16(n); }
        b.u32(0);
    });
    let state = World::parse_save(&w.0).unwrap().state;
    assert_eq!(state.slots[0], Stack::with_durability(craft::IRON_PICK,1,42));
}

#[test]
fn format_seven_keeps_boots_and_starts_with_an_empty_off_hand() {
    let mut w = W(MAGIC_V7.to_vec());
    put_section(&mut w, section::WORLD, |b| b.u64(72));
    put_section(&mut w, section::PLAYER, |b| {
        for _ in 0..8 { b.f32(0.); }
        put_legacy_hotbar(b, &[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b, &[]);
    });
    put_section(&mut w, section::SLOTS, |b| {
        b.u16(40);
        for _ in 0..39 { b.0.extend_from_slice(&[0; 6]); }
        Stack::with_durability(craft::IRON_BOOTS, 1, 35).unwrap().write(b);
        b.u32(0);
    });
    let slots = World::parse_save(&w.0).unwrap().state.slots;
    assert_eq!(slots[39], Stack::with_durability(craft::IRON_BOOTS, 1, 35));
    assert_eq!(slots[craft::OFF_HAND], None);
}

#[test]
fn format_eight_vitals_load_without_tonics() {
    let mut w = W(MAGIC_V8.to_vec());
    put_section(&mut w,section::WORLD,|b| b.u64(72));
    put_section(&mut w,section::PLAYER,|b| {
        for _ in 0..8 { b.f32(0.); }
        put_legacy_hotbar(b,&[NOTHING; HOTBAR_SLOTS]);
        put_legacy_inventory(b,&[]);
    });
    put_section(&mut w,"vitals",|b| { b.f32(45.); b.f32(8.); b.u32(45); b.u32(0); });
    assert_eq!(World::parse_save(&w.0).unwrap().state.vitals,Vitals{food:45.,air:8.,xp:45,..Default::default()});
}


#[test]
fn format_nine_inventories_load_without_book_text() {
    let (w, state) = sample_world();
    let mut bytes = w.encode_save(&state, &[], &[], true).0;
    bytes[..8].copy_from_slice(MAGIC_V9);
    let loaded = World::parse_save(&bytes).unwrap();
    assert_eq!(loaded.state.slots, state.slots);
}
