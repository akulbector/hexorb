//! Save files.
//!
//! Format 3 is the 8-byte header `HEXW0003` followed by sections until the
//! end of the file. A section is its name (u16 length and UTF-8), then a
//! u32 byte length, then its body. A reader skips sections it does not
//! know and keeps them, so that saving again writes them back unchanged.
//! Inside a known section a reader reads the fields it knows and ignores
//! any bytes after them, so later versions may add fields at the end.
//!
//! Sections in format 3:
//! - `world`: the seed (u64).
//! - `player`: the local player (see `put_state`).
//! - `players`: u32 count, then a name and a player for each LAN guest.
//! - `edits`: u16 dimension (0 is the planet), u32 count, then a u32 cell
//!   index and a u16 cell value for every cell changed since generation.
//!   Edits of other dimensions are kept like unknown sections.
//!
//! To save something new, add a section name below, write it in `save`
//! and read it in `parse_v3`. Formats 1 and 2 are read by save_legacy.rs.

use super::*;
use crate::craft::{Item, NOTHING};
use crate::net::{R, W};
use std::io::{Read, Write};

const MAGIC_V3: &[u8; 8] = b"HEXW0003";

mod section {
    pub const WORLD: &str = "world";
    pub const PLAYER: &str = "player";
    pub const PLAYERS: &str = "players";
    pub const EDITS: &str = "edits";
}

/// What a save file holds about one player.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveState {
    pub player: [f32; 8], // position xyz, heading xyz, time, health
    pub inventory: Vec<(Item, u32)>,
    pub hotbar: [Item; 9],
}

/// A save file: the world edits, the local player and every LAN guest by
/// name.
pub struct SaveFile {
    pub seed: u64,
    pub state: SaveState,
    pub edits: Vec<(u32, Voxel)>,
    pub players: Vec<(String, SaveState)>,
    /// sections this version does not read, to be written back as they are
    pub kept: Vec<(String, Vec<u8>)>,
}

/// Nine item ids (u16); ids this version does not know become empty.
pub fn put_hotbar(w: &mut W, hotbar: &[Item; 9]) {
    for i in hotbar {
        w.u16(i.0);
    }
}

pub fn get_hotbar(r: &mut R) -> Result<[Item; 9], String> {
    let mut hotbar = [NOTHING; 9];
    for h in hotbar.iter_mut() {
        *h = Item::known(r.u16()?).unwrap_or(NOTHING);
    }
    Ok(hotbar)
}

/// A u32 count of (u16 item id, u32 count) pairs; items this version does
/// not know are left out.
pub fn put_inventory(w: &mut W, items: &[(Item, u32)]) {
    w.u32(items.len() as u32);
    for &(i, n) in items {
        w.u16(i.0);
        w.u32(n);
    }
}

pub fn get_inventory(r: &mut R) -> Result<Vec<(Item, u32)>, String> {
    let n = r.u32()? as usize;
    let mut items = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        let (id, count) = (r.u16()?, r.u32()?);
        if let Some(i) = Item::known(id) {
            items.push((i, count));
        }
    }
    Ok(items)
}

/// A player in format 3 and in LAN messages: 8 floats, the hotbar, then
/// the inventory.
pub fn put_state(w: &mut W, s: &SaveState) {
    for v in s.player {
        w.f32(v);
    }
    put_hotbar(w, &s.hotbar);
    put_inventory(w, &s.inventory);
}

pub fn get_state(r: &mut R) -> Result<SaveState, String> {
    let mut player = [0f32; 8];
    for p in player.iter_mut() {
        *p = r.f32()?;
    }
    Ok(SaveState { player, hotbar: get_hotbar(r)?, inventory: get_inventory(r)? })
}

/// One section: name, then the body with its length.
fn put_section(out: &mut W, name: &str, body: impl FnOnce(&mut W)) {
    let mut b = W::default();
    body(&mut b);
    out.str(name);
    out.bytes(&b.0);
}

impl World {
    /// Write the save file in format 3.
    pub fn save(&self, path: &str, state: &SaveState, players: &[(String, SaveState)]) -> std::io::Result<()> {
        let mut out = W(Vec::with_capacity(256 + self.edits.len() * 6));
        out.0.extend_from_slice(MAGIC_V3);
        put_section(&mut out, section::WORLD, |w| w.u64(self.seed));
        put_section(&mut out, section::PLAYER, |w| put_state(w, state));
        put_section(&mut out, section::PLAYERS, |w| {
            w.u32(players.len() as u32);
            for (name, st) in players {
                w.str(name);
                put_state(w, st);
            }
        });
        put_section(&mut out, section::EDITS, |w| {
            // sorted so the file does not depend on hash map order
            let mut edits: Vec<(u32, Voxel)> = self.edits.iter().map(|(&i, &v)| (i, v)).collect();
            edits.sort_unstable_by_key(|e| e.0);
            w.u16(0);
            w.u32(edits.len() as u32);
            for (i, v) in edits {
                w.u32(i);
                w.u16(v.0);
            }
        });
        for (name, body) in &self.kept_sections {
            out.str(name);
            out.bytes(body);
        }
        let tmp = format!("{path}.tmp");
        std::fs::File::create(&tmp)?.write_all(&out.0)?;
        std::fs::rename(tmp, path)
    }

    /// Load a save file of any format this version can read.
    pub fn read_save(path: &str) -> Option<SaveFile> {
        let mut data = Vec::new();
        std::fs::File::open(path).ok()?.read_to_end(&mut data).ok()?;
        Self::parse_save(&data)
    }

    pub fn parse_save(data: &[u8]) -> Option<SaveFile> {
        let (magic, body) = data.split_at_checked(8)?;
        match magic {
            b"HEXW0001" => parse_v1_v2(1, body),
            b"HEXW0002" => parse_v1_v2(2, body),
            m if m == MAGIC_V3 => parse_v3(body),
            _ => None,
        }
    }

    pub fn apply_edits(&mut self, edits: &[(u32, Voxel)]) {
        for &(i, v) in edits {
            if (i as usize) < self.cells.len() {
                self.cells[i as usize] = v;
                self.edits.insert(i, v);
                if let Some(d) = &mut self.net_dirty {
                    d.push(i);
                }
                let (t, k) = cell_of(i);
                self.note_edit_visibility(t, k, v.block());
                if is_fluid(v.block()) && !is_source(v) {
                    self.wake(t, k);
                }
            }
        }
    }
}

fn parse_v3(data: &[u8]) -> Option<SaveFile> {
    let mut r = R::new(data);
    let (mut seed, mut state) = (None, None);
    let (mut edits, mut players, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    while !r.done() {
        let name = r.str().ok()?;
        let body = r.bytes().ok()?;
        let mut b = R::new(&body);
        match name.as_str() {
            section::WORLD => seed = Some(b.u64().ok()?),
            section::PLAYER => state = Some(get_state(&mut b).ok()?),
            section::PLAYERS => {
                let n = b.u32().ok()?;
                for _ in 0..n {
                    let name = b.str().ok()?;
                    players.push((name, get_state(&mut b).ok()?));
                }
            }
            section::EDITS if b.u16().ok()? == 0 => {
                let n = b.u32().ok()? as usize;
                edits.reserve(n.min(1 << 24));
                for _ in 0..n {
                    let i = b.u32().ok()?;
                    edits.push((i, Voxel(b.u16().ok()?).known().unwrap_or(AIR.into())));
                }
            }
            _ => kept.push((name, body)),
        }
    }
    Some(SaveFile { seed: seed?, state: state?, edits, players, kept })
}

/// A hotbar holding `first` in its first slots, for tests.
#[cfg(test)]
pub fn hotbar(first: &[Item]) -> [Item; 9] {
    let mut h = [NOTHING; 9];
    h[..first.len()].copy_from_slice(first);
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft;

    fn sample_world() -> (World, SaveState) {
        let mut w = World::flat(Grid::new(), 40);
        w.set_edit(5, 41, BRICK);
        w.set_edit(77, 40, AIR);
        w.set_edit(1000, 45, LAMP);
        w.set_edit(2000, 41, water_flow(5));
        let state = SaveState {
            player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0],
            inventory: vec![(craft::PLANKS, 12), (craft::WOOD_PICK, 1)],
            hotbar: hotbar(&[craft::PLANKS, craft::WOOD_PICK]),
        };
        (w, state)
    }

    fn temp_path(name: &str) -> String {
        std::env::temp_dir().join(name).to_str().unwrap().to_string()
    }

    #[test]
    fn save_and_load_round_trip() {
        let (w, state) = sample_world();
        let path = temp_path("hexorb_save_test.bin");
        let others = vec![("Guest".to_string(), SaveState { player: [9.0; 8], inventory: vec![(craft::SAND, 2)], hotbar: hotbar(&[craft::SAND]) })];
        w.save(&path, &state, &others).unwrap();
        let data = std::fs::read(&path).unwrap();
        let f = World::read_save(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(&data[..8], MAGIC_V3);
        assert_eq!(f.seed, w.seed);
        assert_eq!(f.state, state);
        assert_eq!(f.players, others);
        assert!(f.kept.is_empty());
        let mut w2 = World::flat(Grid::new(), 40);
        w2.apply_edits(&f.edits);
        assert_eq!(w2.get(5, 41), BRICK);
        assert_eq!(w2.get(77, 40), AIR);
        assert_eq!(w2.get(1000, 45), LAMP);
        assert_eq!(fluid_level(w2.voxel(2000, 41)), 5);
        assert_eq!(w2.cells, w.cells);
    }

    /// Sections from a later version, and fields added at the end of a
    /// known section, do not stop the file loading, and unknown sections
    /// are written back when it is saved again.
    #[test]
    fn unknown_sections_are_skipped_and_kept() {
        let (mut w, state) = sample_world();
        let path = temp_path("hexorb_save_sections.bin");
        w.save(&path, &state, &[]).unwrap();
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
        w.save(&path, &state, &[]).unwrap();
        let again = World::read_save(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(again.kept, w.kept_sections);
    }

    #[test]
    fn damaged_or_unknown_files_are_refused() {
        let (w, state) = sample_world();
        let path = temp_path("hexorb_save_damaged.bin");
        w.save(&path, &state, &[]).unwrap();
        let data = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        for cut in [0, 7, 9, 20, data.len() - 1] {
            assert!(World::parse_save(&data[..cut]).is_none(), "cut at {cut}");
        }
        let mut newer = data.clone();
        newer[..8].copy_from_slice(b"HEXW0009");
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
            put_state(b, &SaveState { inventory: vec![(Item(9999), 1), (craft::SAND, 3)], hotbar: hotbar(&[Item(9999)]), ..state.clone() })
        });
        put_section(&mut out, section::EDITS, |b| {
            b.u16(0);
            b.u32(1);
            b.u32(9);
            b.u16(999);
        });
        let f = World::parse_save(&out.0).unwrap();
        assert_eq!(f.edits, vec![(9, AIR.into())]);
        assert_eq!(f.state.inventory, vec![(craft::SAND, 3)]);
        assert_eq!(f.state.hotbar, [NOTHING; 9]);
        assert!(f.players.is_empty());
    }
}
