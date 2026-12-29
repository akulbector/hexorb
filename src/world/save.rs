//! Save files.
//!
//! Formats 3 through 15 use an eight-byte header such as `HEXW0005`, then sections until the
//! end of the file. A section is its name (u16 length and UTF-8), then a
//! u32 byte length, then its body. A reader skips sections it does not
//! know and keeps them, so that saving again writes them back unchanged.
//! Inside a known section a reader reads the fields it knows and ignores
//! any bytes after them, so later versions may add fields at the end.
//!
//! Format 4 extends creature bodies with livestock timers and a persistence flag.
//! Format 15 adds statistics. Format 14 adds rules. Both are optional sections.
//! Format 13 adds the packed contents of carrysacks and haul crates to stacks.
//! Format 12 adds optional typed names to stacks.
//! Format 10 adds optional book text to stacks.
//! Format 9 adds timed effects to player vitals and creature records.
//! Format 7 permits a tagged boon byte on durable gear.
//! Format 6 adds experience points after each pair of food and air values.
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

const MAGIC_V13: &[u8; 8] = b"HEXW0013";
const MAGIC_V14: &[u8; 8] = b"HEXW0014";
const MAGIC_V15: &[u8; 8] = b"HEXW0015";
const MAGIC_V16: &[u8; 8] = b"HEXW0016";
const MAGIC_V12: &[u8; 8] = b"HEXW0012";
const MAGIC_V11: &[u8; 8] = b"HEXW0011";
const MAGIC_V10: &[u8; 8] = b"HEXW0010";
const MAGIC_V9:&[u8;8]=b"HEXW0009";
const MAGIC_V8:&[u8;8]=b"HEXW0008";
const MAGIC_V7:&[u8;8]=b"HEXW0007";
const MAGIC_V6:&[u8;8]=b"HEXW0006";
const MAGIC_V5:&[u8;8]=b"HEXW0005";
const MAGIC_V4:&[u8;8]=b"HEXW0004";
const MAGIC_V3: &[u8; 8] = b"HEXW0003";
/// Terrain generator version stored in saves. Bumped when world generation
/// changes so older saves keep player state while dropping mismatched edits.
/// Version 3 makes trees and ore veins depend only on nearby tiles, so whole
/// regions can be made on their own. Version 5 adds ruined wells, version 6
/// adds the ember hearth in Cinderdeep, and version 7 adds mines, vaults,
/// wrecks, watchcairns, sun spires and court banner spires. Version 10
/// adds the three heart gates in Cinderdeep and the Hollowheart realm.
/// Version 11 adds the outer observatory and archive in Hollowheart.
/// Version 12 adds underwater sea biomes, flora, coral reefs, deep vents and ice floes.
/// Version 13 hangs wild hives in some trees of Hex Meadow and Ochre Scrub.
/// Version 14 gives half the courts a Steeper in place of a dye vat.
/// Version 15 dresses caves and deep halls. Version 16 adds Pitstone.
/// Version 17 adds Sun Crypt and Moss Vault trap temples.
/// Version 18 adds deep Cinderslag veins in surface caves and Cinderdeep.
pub const GENERATOR_VERSION: u32 = 19;
/// Oldest generator whose saved edits still fit the current terrain. Version
/// 3 moved only a few trees and veins, version 5 only adds small ruins and
/// versions 6 and 10 change only the core and add a realm, so edits from
/// version 2 are kept.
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
    pub const MAPS: &str = "maps";
    pub const WEATHER: &str = "weather";
    pub const LOOKS: &str = "looks";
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
    /// packed PlayerLook bits (0 = default look)
    pub look: u32,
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
    /// bound regional charts saved with the world
    pub maps: maps::MapBook,
    /// saved planet weather state (absent in saves before format 11)
    pub weather: Option<weather::Weather>,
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
            Some(st) => st.write(w),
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
        *slot = Stack::read(r)?;
    }
    for _ in SLOTS..n {
        let _ = Stack::read(r)?;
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
    Ok(SaveState { vitals:Vitals::read(r)?, player, slots: get_slots(r)?, spawn: None, pitch: 0.0, hotbar: 0, look: 0 })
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
    Ok(SaveState { vitals:Default::default(), player, slots: *inv.slots(), spawn: None, pitch: 0.0, hotbar: 0, look: 0 })
}

/// Replace the file at `path` with `bytes` so that a crash leaves either
/// the old file or the new one: write a temporary file, then rename it.
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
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
    /// Write the save file in format 10.
    pub fn save(&self, path: &str, state: &SaveState, players: &[(String, SaveState)], entities: &[NetEntity]) -> std::io::Result<()> {
        let out = self.encode_save(state, players, entities, true);
        write_atomic(std::path::Path::new(path), &out.0)
    }

    /// A save in format 15; a world folder keeps its edits in other files.
    pub(super) fn encode_save(&self, state: &SaveState, players: &[(String, SaveState)], entities: &[NetEntity], with_edits: bool) -> W {
        let mut out = W(Vec::with_capacity(512 + self.edits.len() * 6));
        out.0.extend_from_slice(MAGIC_V16);
        put_section(&mut out, section::WORLD, |w| w.u64(self.seed));
        put_section(&mut out, section::GENERATOR, |w| w.u32(self.gen_version));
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
        if !self.maps.charts.is_empty() {
            put_section(&mut out, section::MAPS, |w| self.maps.write(w));
        }
        if let Some(ref weather) = self.saved_weather {
            put_section(&mut out, section::WEATHER, |w| weather.write(w));
        }
        put_section(&mut out, section::LOOKS, |w| {
            w.u32(state.look);
            w.u32(players.len() as u32);
            for (name, st) in players {
                w.str(name);
                w.u32(st.look);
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
            m if m == MAGIC_V16 || m == MAGIC_V15 || m == MAGIC_V14 || m == MAGIC_V13 || m == MAGIC_V12 || m == MAGIC_V11 || m == MAGIC_V10 || m == MAGIC_V9 => parse_v3(body, Vitals::read),
            m if m == MAGIC_V3 || m == MAGIC_V4 || m == MAGIC_V5 || m == MAGIC_V6 || m == MAGIC_V7 || m == MAGIC_V8 => parse_v3(body, if m == MAGIC_V6 || m == MAGIC_V7 || m == MAGIC_V8 { Vitals::with_xp } else { Vitals::legacy }),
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

fn parse_v3(data: &[u8], read: fn(&mut R) -> Result<Vitals, String>) -> Option<SaveFile> {
    let mut r = R::new(data);
    let (mut seed, mut state) = (None, None);
    let mut gen_version: u32 = 1;
    let (mut edits, mut players, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    let mut entities = Vec::new();
    let mut saved_slots: Option<(Slots, Vec<(String, Slots)>)> = None;
    let mut vitals=HashMap::new();
    let mut spawns: Vec<(String, [f32; 4])> = Vec::new();
    let mut maps = maps::MapBook::default();
    let mut weather_bytes: Option<Vec<u8>> = None;
    let mut saved_looks: HashMap<String, u32> = HashMap::new();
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
                vitals.insert(String::new(),read(&mut b).ok()?);
                for _ in 0..b.count(10).ok()? {
                    let name=b.str().ok()?;
                    if name.is_empty() || vitals.insert(name,read(&mut b).ok()?).is_some(){return None;}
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
            section::MAPS => {
                maps = maps::MapBook::read(&mut b).ok()?;
                if !b.done() {
                    return None;
                }
            }
            section::WEATHER => {
                weather_bytes = Some(body);
            }
            section::LOOKS => {
                let mine = b.u32().ok()?;
                saved_looks.insert(String::new(), mine);
                let n = b.count(6).ok()?;
                for _ in 0..n {
                    let who = b.str().ok()?;
                    let look = b.u32().ok()?;
                    saved_looks.insert(who, look);
                }
                if !b.done() {
                    return None;
                }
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
    if let Some(l) = saved_looks.remove("") { state.look = l; }
    for (name, st) in &mut players {
        if let Some(l) = saved_looks.remove(name) {
            st.look = l;
        }
    }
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
    let seed = seed?;
    let weather = match weather_bytes {
        Some(bytes) => {
            let mut wb = R::new(&bytes);
            let w = weather::Weather::read(&mut wb, seed).ok()?;
            if !wb.done() {
                return None;
            }
            Some(w)
        }
        None => None,
    };
    Some(SaveFile { seed, gen_version, state, edits, players, maps, weather, kept, entities })
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
