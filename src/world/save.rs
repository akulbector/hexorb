//! Save files.
//!
//! Formats 3–5 use an eight-byte header such as `HEXW0005`, then sections until the
//! end of the file. A section is its name (u16 length and UTF-8), then a
//! u32 byte length, then its body. A reader skips sections it does not
//! know and keeps them, so that saving again writes them back unchanged.
//! Inside a known section a reader reads the fields it knows and ignores
//! any bytes after them, so later versions may add fields at the end.
//!
//! Format 4 extends creature bodies with livestock timers and a persistence flag.
//! Format 5 adds `vitals` with food and air (two floats), then a count of
//! named guests followed by each name and the same two floats.
//! Sections shared with format 3:
//! - `world`: the seed (u64).
//! - `generator`: terrain generator version (u32); absent in saves before v2.
//! - `player`: the local player (8 floats, legacy hotbar and item counts,
//!   optionally followed by f32 look pitch and u8 selected hotbar slot).
//! - `players`: u32 count, then a name and a legacy player for each LAN guest.
//! - `slots`: exact slot inventories (item id, count, durability) for the
//!   local player and every named LAN guest.
//! - `entities`: u32 count then length-delimited snapshot entities.
//! - `spawns`: u32 count, then a name and a spawn point (direction xyz and
//!   layer, 4 floats) for each player who has one; "" is the local player.
//!   Saves without it use the world's spawn point.
//! - `edits`: u16 dimension (0 is the planet), u32 count, then a u32 cell
//!   index and a u16 cell value for every cell changed since generation.
//!   Edits of other dimensions are kept like unknown sections.
//!
//! To save something new, add a section name below, write it in `save`
//! and read it in `parse_v3`. Formats 1 and 2 are read by save_legacy.rs.

use super::*;
use crate::craft::{Inventory, Item, Stack, HOTBAR_SLOTS, NOTHING, SLOTS};
use crate::net::{get_entity, put_entity, NetEntity, R, W};
use std::io::{Read, Write};

const MAGIC_V5:&[u8;8]=b"HEXW0005";
const MAGIC_V4:&[u8;8]=b"HEXW0004";
const MAGIC_V3: &[u8; 8] = b"HEXW0003";
/// Terrain generator version stored in saves. Bumped when world generation
/// changes so older saves keep player state while dropping mismatched edits.
/// Version 3 makes trees and ore veins depend only on nearby tiles, so whole
/// regions can be made on their own. Version 5 adds ruined wells and
/// version 6 the ember hearth in Cinderdeep.
pub const GENERATOR_VERSION: u32 = 6;
/// Oldest generator whose saved edits still fit the current terrain. Version
/// 3 moved only a few trees and veins, version 5 only adds small ruins and
/// version 6 changes only the core, so edits from version 2 are kept.
pub const OLDEST_KEPT_GENERATOR: u32 = 2;

mod section {
    pub const WORLD: &str = "world";
    pub const GENERATOR: &str = "generator";
    pub const PLAYER: &str = "player";
    pub const PLAYERS: &str = "players";
    pub const SLOTS: &str = "slots";
    pub const ENTITIES: &str = "entities";
    pub const SPAWNS: &str = "spawns";
    pub const EDITS: &str = "edits";
}

/// What a save file holds about one player.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveState {
    pub vitals:Vitals,
    pub player: [f32; 8], // position xyz, heading xyz, time, health
    pub slots: [Option<Stack>; SLOTS],
    /// where they come back after dying (direction xyz and layer), when a
    /// bed set it; LAN messages do not carry it
    pub spawn: Option<[f32; 4]>,
    /// vertical look angle in radians (clamped to -1.55..=1.55)
    pub pitch: f32,
    /// selected hotbar slot (0..HOTBAR_SLOTS)
    pub hotbar: u8,
}

/// A save file: the world edits, the local player and every LAN guest by
/// name.
pub struct SaveFile {
    pub seed: u64,
    /// generator version that built the world edits (1 for older saves without the section)
    pub gen_version: u32,
    pub entities: Vec<NetEntity>,
    pub state: SaveState,
    pub edits: Vec<(u32, Voxel)>,
    pub players: Vec<(String, SaveState)>,
    /// sections this version does not read, to be written back as they are
    pub kept: Vec<(String, Vec<u8>)>,
}

/// Exact slot inventory: u16 slot count, then (u16 item, u16 count, u16 durability)
/// per slot. Unknown item ids and broken tools become empty slots.
/// One inventory's slots, as saved.
type Slots = [Option<Stack>; SLOTS];

pub fn put_slots(w: &mut W, slots: &[Option<Stack>; SLOTS]) {
    w.u16(SLOTS as u16);
    for s in slots {
        match s {
            Some(st) => {
                w.u16(st.item.0);
                w.u16(st.count);
                w.u16(st.durability);
            }
            None => {
                w.u16(0);
                w.u16(0);
                w.u16(0);
            }
        }
    }
}

pub fn get_slots(r: &mut R) -> Result<[Option<Stack>; SLOTS], String> {
    let n = r.u16()? as usize;
    if n.saturating_mul(6) > r.remaining() {
        return Err("slot list longer than message".into());
    }
    let mut slots = [None; SLOTS];
    for slot in slots.iter_mut().take(n) {
        let (id, count, dur) = (r.u16()?, r.u16()?, r.u16()?);
        if let Some(item) = Item::known(id) {
            *slot = Stack::with_durability(item, count, dur);
        }
    }
    for _ in SLOTS..n {
        let _ = (r.u16()?, r.u16()?, r.u16()?);
    }
    Ok(slots)
}

/// A player in LAN messages (protocol 3): 8 floats and the exact slot array.
pub fn put_state(w: &mut W, s: &SaveState) {
    for v in s.player {
        w.f32(v);
    }
    s.vitals.write(w);
    put_slots(w, &s.slots);
}

pub fn get_state(r: &mut R) -> Result<SaveState, String> {
    let mut player = [0f32; 8];
    for p in player.iter_mut() {
        *p = r.f32()?;
    }
    Ok(SaveState { vitals:Vitals::read(r)?, player, slots: get_slots(r)?, spawn: None, pitch: 0.0, hotbar: 0 })
}

/// Nine item ids (u16); ids this version does not know become empty.
fn put_legacy_hotbar(w: &mut W, hotbar: &[Item; HOTBAR_SLOTS]) {
    for i in hotbar {
        w.u16(i.0);
    }
}

fn get_legacy_hotbar(r: &mut R) -> Result<[Item; HOTBAR_SLOTS], String> {
    let mut hotbar = [NOTHING; HOTBAR_SLOTS];
    for h in hotbar.iter_mut() {
        *h = Item::known(r.u16()?).unwrap_or(NOTHING);
    }
    Ok(hotbar)
}

/// A u32 count of (u16 item id, u32 count) pairs; items this version does
/// not know are left out.
fn put_legacy_inventory(w: &mut W, items: &[(Item, u32)]) {
    w.u32(items.len() as u32);
    for &(i, n) in items {
        w.u16(i.0);
        w.u32(n);
    }
}

fn get_legacy_inventory(r: &mut R) -> Result<Vec<(Item, u32)>, String> {
    let n = r.count(6)?;
    let mut items = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        let (id, count) = (r.u16()?, r.u32()?);
        if let Some(i) = Item::known(id) {
            items.push((i, count));
        }
    }
    Ok(items)
}

/// Legacy v3 player encoding (8 floats, 9 hotbar ids, count-per-item list),
/// kept in `player` and `players` so old v3 readers and old v3 files still work.
fn put_legacy_state(w: &mut W, s: &SaveState) {
    let inv = Inventory::from_slots(s.slots);
    for v in s.player {
        w.f32(v);
    }
    put_legacy_hotbar(w, &inv.hotbar_items());
    put_legacy_inventory(w, &inv.items());
}

fn get_legacy_state(r: &mut R) -> Result<SaveState, String> {
    let mut player = [0f32; 8];
    for p in player.iter_mut() {
        *p = r.f32()?;
    }
    let hotbar = get_legacy_hotbar(r)?;
    let items = get_legacy_inventory(r)?;
    let inv = Inventory::from_legacy(&items, hotbar);
    Ok(SaveState { vitals:Default::default(), player, slots: *inv.slots(), spawn: None, pitch: 0.0, hotbar: 0 })
}

/// Replace the file at `path` with `bytes` so that a crash leaves either
/// the old file or the new one: write a temporary file, then rename it.
pub(super) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(tmp, path)
}

/// One section: name, then the body with its length.
fn put_section(out: &mut W, name: &str, body: impl FnOnce(&mut W)) {
    let mut b = W::default();
    body(&mut b);
    out.str(name);
    out.bytes(&b.0);
}

impl World {
    /// Write the save file in format 5.
    pub fn save(&self, path: &str, state: &SaveState, players: &[(String, SaveState)], entities: &[NetEntity]) -> std::io::Result<()> {
        let out = self.encode_save(state, players, entities, true);
        write_atomic(std::path::Path::new(path), &out.0)
    }

    /// A save in format 5; a world folder keeps its edits in other files.
    pub(super) fn encode_save(&self, state: &SaveState, players: &[(String, SaveState)], entities: &[NetEntity], with_edits: bool) -> W {
        let mut out = W(Vec::with_capacity(512 + self.edits.len() * 6));
        out.0.extend_from_slice(MAGIC_V5);
        put_section(&mut out, section::WORLD, |w| w.u64(self.seed));
        put_section(&mut out, section::GENERATOR, |w| w.u32(GENERATOR_VERSION));
        put_section(&mut out, section::PLAYER, |w| {
            put_legacy_state(w, state);
            w.f32(state.pitch);
            w.u8(state.hotbar);
        });
        put_section(&mut out, section::PLAYERS, |w| {
            w.u32(players.len() as u32);
            for (name, st) in players {
                w.str(name);
                put_legacy_state(w, st);
            }
        });
        put_section(&mut out, section::SLOTS, |w| {
            put_slots(w, &state.slots);
            w.u32(players.len() as u32);
            for (name, st) in players {
                w.str(name);
                put_slots(w, &st.slots);
            }
        });
        put_section(&mut out,"vitals",|w|{
            state.vitals.write(w);
            w.u32(players.len() as u32);
            for (name,st) in players {w.str(name);st.vitals.write(w);}
        });
        put_section(&mut out, section::SPAWNS, |w| {
            let all = std::iter::once(("", state)).chain(players.iter().map(|(n, s)| (n.as_str(), s)));
            let spawns: Vec<(&str, [f32; 4])> = all.filter_map(|(n, s)| Some((n, s.spawn?))).collect();
            w.u32(spawns.len() as u32);
            for (name, s) in spawns {
                w.str(name);
                for v in s {
                    w.f32(v);
                }
            }
        });
        put_section(&mut out, section::ENTITIES, |w| {
            w.u32(entities.len() as u32);
            for e in entities {
                put_entity(w, e);
            }
        });
        if with_edits {
            self.put_edits(&mut out);
        }
        for (name, body) in &self.kept_sections {
            out.str(name);
            out.bytes(body);
        }
        out
    }

    fn put_edits(&self, out: &mut W) {
        put_section(out, section::EDITS, |w| {
            // sorted so the file does not depend on hash map order
            // cells are numbered as in the original whole-planet sweep
            let mut edits: Vec<(u32, Voxel)> = self.edits.iter().filter_map(|(&i, &v)| Some((self.legacy_cell(i)?, v))).collect();
            edits.sort_unstable_by_key(|e| e.0);
            w.u16(0);
            w.u32(edits.len() as u32);
            for (i, v) in edits {
                w.u32(i);
                w.u16(v.0);
            }
        });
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
            m if m == MAGIC_V3 || m == MAGIC_V4 || m == MAGIC_V5 => parse_v3(body),
            _ => None,
        }
    }

    /// A cell's number in saves: its tile's number in the original
    /// whole-planet sweep times layers, plus layer.
    pub fn legacy_cell(&self, i: Cell) -> Option<u32> {
        let (t, k) = self.cell_of(i);
        let l = self.grid.legacy(t);
        u32::try_from(l as u64 * self.spec().layers as u64 + k as u64).ok().filter(|_| l != planet::NONE)
    }

    pub fn cell_from_legacy(&self, l: u32) -> Option<Cell> {
        let lay = self.spec().layers as u32;
        let t = self.grid.tile_of_legacy(l / lay)?;
        Some(self.cell_index(t, (l % lay) as i32))
    }

    /// Apply edits numbered as in single-file saves. Their region files
    /// need writing when the world is next saved to a folder.
    pub fn apply_edits(&mut self, edits: &[(u32, Voxel)]) {
        for &(l, v) in edits {
            if let Some(i) = self.cell_from_legacy(l) {
                self.apply_edit(i, v);
            }
        }
        self.settle_light();
    }
}

fn parse_v3(data: &[u8]) -> Option<SaveFile> {
    let mut r = R::new(data);
    let (mut seed, mut state) = (None, None);
    let mut gen_version: u32 = 1;
    let (mut edits, mut players, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    let mut entities = Vec::new();
    let mut saved_slots: Option<(Slots, Vec<(String, Slots)>)> = None;
    let mut vitals=HashMap::new();
    let mut spawns: Vec<(String, [f32; 4])> = Vec::new();
    while !r.done() {
        let name = r.str().ok()?;
        let body = r.bytes().ok()?;
        let mut b = R::new(&body);
        match name.as_str() {
            section::WORLD => seed = Some(b.u64().ok()?),
            section::GENERATOR => gen_version = b.u32().ok()?,
            section::PLAYER => {
                let mut st = get_legacy_state(&mut b).ok()?;
                if !b.done() {
                    if b.remaining() < 5 {
                        return None;
                    }
                    let pitch = b.f32().ok()?;
                    let hotbar = b.u8().ok()?;
                    if pitch.is_finite() {
                        st.pitch = pitch.clamp(-1.55, 1.55);
                    }
                    if (hotbar as usize) < HOTBAR_SLOTS {
                        st.hotbar = hotbar;
                    }
                }
                state = Some(st);
            }
            section::PLAYERS => {
                let n = b.count(56).ok()?;
                for _ in 0..n {
                    let name = b.str().ok()?;
                    players.push((name, get_legacy_state(&mut b).ok()?));
                }
            }
            section::ENTITIES => {
                let n = b.count(32).ok()?;
                for _ in 0..n {
                    entities.push(get_entity(&mut b).ok()?);
                }
            }
            "vitals" => {
                vitals.insert(String::new(),Vitals::read(&mut b).ok()?);
                for _ in 0..b.count(10).ok()? {
                    let name=b.str().ok()?;
                    if name.is_empty() || vitals.insert(name,Vitals::read(&mut b).ok()?).is_some(){return None;}
                }
                if !b.done(){return None;}
            }
            section::SPAWNS => {
                for _ in 0..b.count(18).ok()? {
                    let name = b.str().ok()?;
                    spawns.push((name, [b.f32().ok()?, b.f32().ok()?, b.f32().ok()?, b.f32().ok()?]));
                }
            }
            section::SLOTS => {
                let mine = get_slots(&mut b).ok()?;
                let n = b.count(4).ok()?;
                let mut others = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    let name = b.str().ok()?;
                    others.push((name, get_slots(&mut b).ok()?));
                }
                saved_slots = Some((mine, others));
            }
            section::EDITS if b.u16().ok()? == 0 => {
                let n = b.count(6).ok()?;
                edits.reserve(n.min(1 << 24));
                for _ in 0..n {
                    let i = b.u32().ok()?;
                    edits.push((i, Voxel(b.u16().ok()?).known().unwrap_or(AIR.into())));
                }
            }
            _ => kept.push((name, body)),
        }
    }
    let mut state = state?;
    if let Some(v)=vitals.remove(""){state.vitals=v;}
    for (name,st) in &mut players {if let Some(v)=vitals.remove(name){st.vitals=v;}}
    if let Some((mine, others)) = saved_slots {
        state.slots = mine;
        for (name, sl) in others {
            if let Some((_, p)) = players.iter_mut().find(|(n, _)| *n == name) {
                p.slots = sl;
            }
        }
    }
    for (name, s) in spawns.into_iter().filter(|(_, s)| s.iter().all(|v| v.is_finite())) {
        if name.is_empty() {
            state.spawn = Some(s);
        } else if let Some((_, p)) = players.iter_mut().find(|(n, _)| *n == name) {
            p.spawn = Some(s);
        }
    }
    Some(SaveFile { seed: seed?, gen_version, state, edits, players, kept, entities })
}

#[cfg(test)]
mod tests {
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
        };
        (w, state)
    }

    fn temp_path(name: &str) -> String {
        std::env::temp_dir().join(name).to_str().unwrap().to_string()
    }

    #[test]
    fn save_and_load_round_trip() {
        let (mut w, mut state) = sample_world();
        state.vitals=Vitals{food:39.,air:3.5};
        w.set_edit(501,40,WET);
        w.set_edit(501,41,Voxel::new(POD,2));
        let path = temp_path("hexorb_save_test.bin");
        let mut gslots = [None; SLOTS];
        gslots[0] = Stack::new(craft::SAND, 2);
        gslots[4] = Stack::with_durability(craft::STONE_AXE, 1, 41);
        gslots[20] = Stack::new(craft::IRON_BAR, 16);
        let others = vec![("Guest".to_string(), SaveState { vitals:Vitals{food:15.,air:5.}, player: [9.0; 8], slots: gslots, spawn: Some([1.0, 0.0, 0.0, 41.01]), pitch: 0.0, hotbar: 0 })];
        w.save(&path, &state, &others, &[]).unwrap();
        let data = std::fs::read(&path).unwrap();
        let f = World::read_save(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(&data[..8], MAGIC_V5);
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
}
