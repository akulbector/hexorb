use super::*;
use crate::craft::{self, Item};
use std::io::{Read, Write};

/// What a save file holds besides the world edits.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveState {
    pub player: [f32; 8], // position xyz, heading xyz, time, health
    pub inventory: Vec<(Item, u32)>,
    pub hotbar: [Item; 9],
}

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

pub fn legacy_item_id(i: Item) -> u8 {
    match i.def().places {
        Some(b) => b.0,
        None => LEGACY_ITEMS.iter().find(|(_, it)| *it == i).map_or(0, |(id, _)| *id),
    }
}

/// The item a format 1 or 2 id stands for; None for ids no item has.
pub fn item_from_legacy(id: u8) -> Option<Item> {
    match id {
        0 => Some(craft::NOTHING),
        1..64 => Item::placing(Block(id)),
        _ => LEGACY_ITEMS.iter().find(|(l, _)| *l == id).map(|(_, i)| *i),
    }
}

/// A save file: the world edits, the local player, and (from version 2 on)
/// every LAN guest by name.
pub struct SaveFile {
    pub seed: u64,
    pub state: SaveState,
    pub edits: Vec<(u32, Block)>,
    pub players: Vec<(String, SaveState)>,
}

impl World {
    /// Write the save file (format 2: format 1 plus a list of LAN players).
    pub fn save(&self, path: &str, state: &SaveState, players: &[(String, SaveState)]) -> std::io::Result<()> {
        let mut out = Vec::with_capacity(128 + self.edits.len() * 5);
        out.extend_from_slice(b"HEXW0002");
        out.extend_from_slice(&self.seed.to_le_bytes());
        let mut w = crate::net::W(out);
        crate::net::put_save(&mut w, state);
        let mut out = w.0;
        out.extend_from_slice(&(self.edits.len() as u32).to_le_bytes());
        // sorted so the file does not depend on hash map order
        let mut edits: Vec<(u32, Block)> = self.edits.iter().map(|(&i, &b)| (i, b)).collect();
        edits.sort_unstable_by_key(|e| e.0);
        for (i, b) in edits {
            out.extend_from_slice(&i.to_le_bytes());
            out.push(b.0);
        }
        let mut w = crate::net::W(out);
        w.u32(players.len() as u32);
        for (name, st) in players {
            w.str(name);
            crate::net::put_save(&mut w, st);
        }
        let tmp = format!("{path}.tmp");
        std::fs::File::create(&tmp)?.write_all(&w.0)?;
        std::fs::rename(tmp, path)
    }

    /// Load a save file of format 1 (single player) or 2 (with LAN players).
    pub fn read_save(path: &str) -> Option<SaveFile> {
        let mut data = Vec::new();
        std::fs::File::open(path).ok()?.read_to_end(&mut data).ok()?;
        Self::parse_save(&data)
    }

    pub fn parse_save(data: &[u8]) -> Option<SaveFile> {
        if data.len() < 16 {
            return None;
        }
        let version = match &data[..8] {
            b"HEXW0001" => 1,
            b"HEXW0002" => 2,
            _ => return None,
        };
        let seed = u64::from_le_bytes(data[8..16].try_into().ok()?);
        let mut r = crate::net::R::new(&data[16..]);
        // format 1 wrote the same fields in the same order as put_save
        let state = crate::net::get_save(&mut r).ok()?;
        let ne = r.u32().ok()? as usize;
        let mut edits = Vec::with_capacity(ne.min(1 << 24));
        for _ in 0..ne {
            let i = r.u32().ok()?;
            let b = r.u8().ok()?;
            edits.push((i, Block(b)));
        }
        let mut players = Vec::new();
        if version >= 2 {
            let n = r.u32().ok()? as usize;
            for _ in 0..n.min(10_000) {
                let name = r.str().ok()?;
                let st = crate::net::get_save(&mut r).ok()?;
                players.push((name, st));
            }
        }
        Some(SaveFile { seed, state, edits, players })
    }

    pub fn apply_edits(&mut self, edits: &[(u32, Block)]) {
        for &(i, b) in edits {
            if (i as usize) < self.blocks.len() {
                self.blocks[i as usize] = b;
                self.edits.insert(i, b);
                if let Some(d) = &mut self.net_dirty {
                    d.push(i);
                }
                let t = i / LAYERS as u32;
                let k = (i % LAYERS as u32) as i32;
                self.note_edit_visibility(t, k, b);
                if is_fluid(b) && !is_source(b) {
                    self.wake(t, k);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hotbar(first: &[Item]) -> [Item; 9] {
        let mut h = [craft::NOTHING; 9];
        h[..first.len()].copy_from_slice(first);
        h
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut w = World::flat(Grid::new(), 40);
        w.set_edit(5, 41, BRICK);
        w.set_edit(77, 40, AIR);
        w.set_edit(1000, 45, LAMP);
        let state = SaveState {
            player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0],
            inventory: vec![(craft::PLANKS, 12), (craft::WOOD_PICK, 1)],
            hotbar: hotbar(&[craft::PLANKS, craft::WOOD_PICK]),
        };
        let path = std::env::temp_dir().join("hexorb_save_test.bin");
        let path = path.to_str().unwrap();
        let others = vec![("Guest".to_string(), SaveState { player: [9.0; 8], inventory: vec![(craft::SAND, 2)], hotbar: hotbar(&[craft::SAND]) })];
        w.save(path, &state, &others).unwrap();
        let f = World::read_save(path).unwrap();
        let _ = std::fs::remove_file(path);
        let (seed, st, edits) = (f.seed, f.state, f.edits);
        assert_eq!(seed, w.seed);
        assert_eq!(st, state);
        assert_eq!(f.players, others);
        let mut w2 = World::flat(Grid::new(), 40);
        w2.apply_edits(&edits);
        assert_eq!(w2.get(5, 41), BRICK);
        assert_eq!(w2.get(77, 40), AIR);
        assert_eq!(w2.get(1000, 45), LAMP);
        assert_eq!(w2.blocks, w.blocks);
    }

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
            data.push(b.0);
        }
        let f = World::parse_save(&data).unwrap();
        assert_eq!(f.seed, 77);
        assert_eq!(f.state.player[6], 55.0);
        assert_eq!(f.state.inventory, vec![(craft::PLANKS, 12)]);
        assert_eq!(f.state.hotbar[1], craft::WOOD_PICK);
        assert_eq!(f.edits, vec![(5, BRICK), (900, AIR)]);
        assert!(f.players.is_empty());
        assert!(World::parse_save(&data[..data.len() - 1]).is_none());
    }

    /// Files written by the game before format 3. They must keep loading
    /// with the same edits, player and inventory.
    #[test]
    fn reads_old_fixture_files() {
        let v1 = World::parse_save(include_bytes!("fixtures/save_v1.bin")).unwrap();
        let v2 = World::parse_save(include_bytes!("fixtures/save_v2.bin")).unwrap();
        let edits: Vec<(u32, Block)> = vec![(5, BRICK), (900, AIR), (12_345, LAMP), (40_001, WATER), (40_002, Block(18)), (40_003, LAVA), (40_004, Block(25)), (2_000_000, PLANKS)];
        use craft::{GLIMMER, NOTHING, STICK, STONE_PICK, WOOD_PICK};
        let state = SaveState {
            player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0],
            inventory: vec![(craft::PLANKS, 12), (craft::LAVA, 1), (STICK, 4), (WOOD_PICK, 1), (GLIMMER, 3)],
            hotbar: [craft::PLANKS, WOOD_PICK, GLIMMER, NOTHING, NOTHING, NOTHING, NOTHING, STICK, craft::LAVA],
        };
        let guest = SaveState { player: [9.0, 8.0, 7.0, 1.0, 0.0, 0.0, 55.0, 6.5], inventory: vec![(craft::DIRT, 7), (STONE_PICK, 1)], hotbar: hotbar(&[craft::DIRT, STONE_PICK]) };
        for f in [&v1, &v2] {
            assert_eq!(f.seed, 1);
            assert_eq!(f.edits, edits);
            assert_eq!(f.state, state);
        }
        assert!(v1.players.is_empty());
        assert_eq!(v2.players, vec![("Guest".to_string(), guest)]);
    }

    /// Every item that formats 1 and 2 could hold maps to its old id and
    /// back; ids no item ever had are refused.
    #[test]
    fn old_item_ids_map_both_ways() {
        for i in 0..craft::ITEMS.len() as u16 {
            let item = Item(i);
            let old = legacy_item_id(item);
            assert_eq!(item_from_legacy(old), Some(item), "{}", item.name());
        }
        assert_eq!(legacy_item_id(craft::GLIMMER), 105);
        assert_eq!(legacy_item_id(craft::BRICK), BRICK.0);
        assert_eq!(item_from_legacy(GRASS.0), None);
        assert_eq!(item_from_legacy(106), None);
    }
}
