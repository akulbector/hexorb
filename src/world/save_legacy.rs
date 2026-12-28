//! Readers for save formats 1 and 2, which stored one byte per cell and
//! per item: block ids, flowing fluid levels as extra block ids, and item
//! ids shared with blocks.

use super::*;
use crate::craft::{self, Item};
use crate::net::R;

/// Item ids as save formats 1 and 2 wrote them: a placeable item by the id
/// of its block, the others from 100 up.
const LEGACY_ITEMS: [(u8, Item); 6] = [
    (100, craft::STICK),
    (101, craft::WOOD_PICK),
    (102, craft::STONE_PICK),
    (103, craft::GLIMMER_PICK),
    (104, craft::WOOD_SHOVEL),
    (105, craft::GLIMMER),
];

/// The item a format 1 or 2 id stands for; None for ids no item has.
pub fn item_from_legacy(id: u8) -> Option<Item> {
    match id {
        0 => Some(craft::NOTHING),
        1..=2 | 4..=8 | 10..=11 | 13..=14 => Item::placing(Block(id as u16)),
        _ => LEGACY_ITEMS.iter().find(|(l, _)| *l == id).map(|(_, i)| *i),
    }
}

/// One cell as formats 1 and 2 wrote it: the block id, except flowing
/// water of level 1..=7 as 15 + level and flowing lava of level 1..=3 as
/// 23 + level. Values no block ever had become air.
pub fn voxel_from_legacy(b: u8) -> Voxel {
    match b {
        16..=22 => water_flow(b - 15),
        24..=26 => lava_flow(b - 23),
        _ if b <= LAVA.0 as u8 => Block(b as u16).into(),
        _ => AIR.into(),
    }
}

/// A player as formats 1 and 2 wrote it: 8 floats, 9 one-byte item ids,
/// then a u32 count of (one-byte item id, u32 count) pairs.
fn get_v1_state(r: &mut R) -> Result<SaveState, String> {
    let mut player = [0f32; 8];
    for p in player.iter_mut() {
        *p = r.f32()?;
    }
    let mut hotbar = [craft::NOTHING; 9];
    for h in hotbar.iter_mut() {
        *h = item_from_legacy(r.u8()?).unwrap_or(craft::NOTHING);
    }
    let n = r.count(5)?;
    let mut inventory = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        let (id, count) = (r.u8()?, r.u32()?);
        if let Some(i) = item_from_legacy(id) {
            inventory.push((i, count));
        }
    }
    let inv = craft::Inventory::from_legacy(&inventory, hotbar);
    Ok(SaveState { vitals:Default::default(), player, slots: *inv.slots(), spawn: None, pitch: 0.0, hotbar: 0, look: 0 })
}

/// Read a format 1 or 2 file; `data` starts after the 8-byte header.
pub fn parse_v1_v2(version: u32, data: &[u8]) -> Option<SaveFile> {
    let mut r = R::new(data);
    let seed = r.u64().ok()?;
    let state = get_v1_state(&mut r).ok()?;
    let ne = r.count(5).ok()?;
    let mut edits = Vec::with_capacity(ne.min(1 << 24));
    for _ in 0..ne {
        let i = r.u32().ok()?;
        let b = r.u8().ok()?;
        edits.push((i, voxel_from_legacy(b)));
    }
    let mut players = Vec::new();
    if version >= 2 {
        let n = r.count(47).ok()?;
        for _ in 0..n.min(10_000) {
            let name = r.str().ok()?;
            let st = get_v1_state(&mut r).ok()?;
            players.push((name, st));
        }
    }
    Some(SaveFile { seed, gen_version: 1, state, edits, players, maps: Default::default(), weather: None, entities: Vec::new(), kept: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file written by the single-player game before LAN play existed.
    #[test]
    fn reads_format_1_save_files() {
        let mut data = b"HEXW0001".to_vec();
        data.extend_from_slice(&77u64.to_le_bytes());
        for v in [1.0f32, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend_from_slice(&[10, 101, 0, 0, 0, 0, 0, 0, 3]);
        data.extend_from_slice(&1u32.to_le_bytes());
        data.push(10);
        data.extend_from_slice(&12u32.to_le_bytes());
        data.extend_from_slice(&2u32.to_le_bytes());
        for (i, b) in [(5u32, BRICK), (900u32, AIR)] {
            data.extend_from_slice(&i.to_le_bytes());
            data.push(b.0 as u8);
        }
        let f = World::parse_save(&data).unwrap();
        assert_eq!(f.seed, 77);
        assert_eq!(f.state.player[6], 55.0);
        assert_eq!(f.state.slots[0], craft::Stack::new(craft::PLANKS, 12));
        // hotbar slot 1 pointed at WOOD_PICK which had count 0, so it becomes empty
        assert_eq!(f.state.slots[1], None);
        assert_eq!(f.edits, vec![(5, BRICK.into()), (900, AIR.into())]);
        assert!(f.players.is_empty());
        assert!(World::parse_save(&data[..data.len() - 1]).is_none());
    }

    /// Files written by the game before format 3. They must keep loading
    /// with the same edits, player and inventory mapped into slots.
    #[test]
    fn reads_old_fixture_files() {
        let v1 = World::parse_save(include_bytes!("fixtures/save_v1.bin")).unwrap();
        let v2 = World::parse_save(include_bytes!("fixtures/save_v2.bin")).unwrap();
        let edits: Vec<(u32, Voxel)> = vec![(5, BRICK.into()), (900, AIR.into()), (12_345, LAMP.into()), (40_001, WATER.into()), (40_002, water_flow(3)), (40_003, LAVA.into()), (40_004, lava_flow(2)), (2_000_000, PLANKS.into())];
        use craft::{GLIMMER, SLOTS, STICK, STONE_PICK, WOOD_PICK};
        let mut slots = [None; SLOTS];
        slots[0] = craft::Stack::new(craft::PLANKS, 12);
        slots[1] = craft::Stack::new(WOOD_PICK, 1);
        slots[2] = craft::Stack::new(GLIMMER, 3);
        slots[7] = craft::Stack::new(STICK, 4);
        slots[8] = craft::Stack::new(craft::LAVA, 1);
        let state = SaveState { vitals:Default::default(), player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0], slots, spawn: None, pitch: 0.0, hotbar: 0, look: 0 };
        let mut gslots = [None; SLOTS];
        gslots[0] = craft::Stack::new(craft::DIRT, 7);
        gslots[1] = craft::Stack::new(STONE_PICK, 1);
        let guest = SaveState { vitals:Default::default(), player: [9.0, 8.0, 7.0, 1.0, 0.0, 0.0, 55.0, 6.5], slots: gslots, spawn: None, pitch: 0.0, hotbar: 0, look: 0 };
        for f in [&v1, &v2] {
            assert_eq!(f.seed, 1);
            assert_eq!(f.edits, edits);
            assert_eq!(f.state, state);
        }
        assert!(v1.players.is_empty());
        assert_eq!(v2.players, vec![("Guest".to_string(), guest)]);
    }

    /// Every item formats 1 and 2 could hold comes back as the same item;
    /// ids no item ever had are refused.
    #[test]
    fn old_item_ids_map_to_items() {
        let old = [(1, craft::STONE), (2, craft::DIRT), (4, craft::SAND), (5, craft::WATER), (6, craft::LOG), (7, craft::LEAVES), (8, craft::SNOW)];
        let old2 = [(10, craft::PLANKS), (11, craft::BRICK), (13, craft::LAMP), (14, craft::LAVA), (100, craft::STICK), (101, craft::WOOD_PICK)];
        let old3 = [(102, craft::STONE_PICK), (103, craft::GLIMMER_PICK), (104, craft::WOOD_SHOVEL), (105, craft::GLIMMER), (0, craft::NOTHING)];
        for (id, item) in old.into_iter().chain(old2).chain(old3) {
            assert_eq!(item_from_legacy(id), Some(item), "old id {id}");
        }
        assert_eq!(item_from_legacy(GRASS.0 as u8), None);
        assert_eq!(item_from_legacy(106), None);
    }

    /// Flowing fluid levels, stored as extra block ids in formats 1 and 2,
    /// come back as the fluid block with the level in its state.
    #[test]
    fn old_fluid_ids_become_state() {
        assert_eq!(voxel_from_legacy(18), water_flow(3));
        assert_eq!(fluid_level(voxel_from_legacy(18)), 3);
        assert_eq!(voxel_from_legacy(25), lava_flow(2));
        assert_eq!(voxel_from_legacy(WATER.0 as u8), Voxel::from(WATER));
        for b in 0..=14u8 {
            assert_eq!(voxel_from_legacy(b), Voxel::from(Block(b as u16)));
        }
        for level in 1..=7u8 {
            assert_eq!(voxel_from_legacy(15 + level), Voxel::new(WATER, level));
        }
        for level in 1..=3u8 {
            assert_eq!(voxel_from_legacy(23 + level), Voxel::new(LAVA, level));
        }
        assert_eq!(voxel_from_legacy(15), Voxel::from(AIR));
        assert_eq!(voxel_from_legacy(200), Voxel::from(AIR));
    }
}
