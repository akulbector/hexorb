//! World folders: save format 7.
//!
//! Each world is a folder under `worlds/`:
//! - `world.bin`: `HEXD0007`, then sections as in format 5. `about` holds
//!   the name, planet size (freq, u32), seed (u64), generator version
//!   (u32), when it was last played (u64 seconds since 1970) and the game
//!   mode (u8, 0 for survival, 1 for creative).
//! - `players.bin`: a format-5 save without edits or entities: the
//!   players, the time of day and sections this version does not know.
//! - `entities.bin`: `HEXE0007`, a u32 count, then entities as in format 5,
//!   including those of regions that were not loaded. `HEXE0006` files,
//!   whose ground stacks carry no typed names, still load.
//! - `regions/N.bin`: the edits of regions 16N to 16N+15: `HEXG0006`, u32
//!   N, u32 count, then per edit a u32 cell offset from the group's first
//!   cell and a u16 cell value.
//!
//! - `realms/<name>/`: the `entities.bin` and `regions/` of every realm
//!   other than the surface, made when a player first goes there.
//!
//! A save writes only the region files changed since the last save. Every
//! file is replaced by writing a temporary file and renaming it, so a
//! crash leaves the old file or the new one.

use super::save::write_atomic;
use super::*;
use crate::net::{get_entity, put_entity, NetEntity, R, W};
use crate::planet::{PlanetSize, SIZES, SLOTS};
use std::path::{Path, PathBuf};

/// Folder holding every world, in the folder the game starts from.
pub const WORLDS_DIR: &str = "worlds";
/// Regions whose edits share one file.
pub const GROUP_REGIONS: usize = 16;
pub const SURVIVAL: u8 = 0;
pub const CREATIVE: u8 = 1;
/// Longest world name.
pub const NAME_MAX: usize = 24;
const ABOUT_MAGIC: &[u8; 8] = b"HEXD0007";
const ENTITIES_MAGIC: &[u8; 8] = b"HEXE0007";
const GROUP_MAGIC: &[u8; 8] = b"HEXG0006";
const ABOUT: &str = "about";

/// What a world folder says about its world.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    pub name: String,
    pub freq: usize,
    pub seed: u64,
    pub generator: u32,
    /// seconds since 1970
    pub last_played: u64,
    pub mode: u8,
}

/// Everything read back from a world folder.
pub struct FolderSave {
    pub about: About,
    /// players and game state, if the world has been saved with them
    pub file: Option<SaveFile>,
    pub entities: Vec<NetEntity>,
    pub edits: Vec<(Cell, Voxel)>,
}

/// Seconds since 1970, or 0 if the clock is set before it.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A world name with only letters, digits, spaces, '-' and '_', at most
/// `NAME_MAX` long, without spaces at the ends. Also its folder name.
pub fn clean_world_name(s: &str) -> String {
    let kept: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_')).take(NAME_MAX).collect();
    kept.trim().to_string()
}

pub fn world_dir(name: &str) -> PathBuf {
    Path::new(WORLDS_DIR).join(clean_world_name(name))
}

impl About {
    /// A new survival world made by this version's generator.
    pub fn new(name: &str, freq: usize, seed: u64) -> About {
        About { name: name.to_string(), freq, seed, generator: GENERATOR_VERSION, last_played: 0, mode: SURVIVAL }
    }

    pub fn size(&self) -> PlanetSize {
        SIZES.iter().copied().find(|s| s.freq == self.freq).unwrap_or(PlanetSize::STANDARD)
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = W(ABOUT_MAGIC.to_vec());
        let mut b = W::default();
        b.str(&self.name);
        b.u32(self.freq as u32);
        b.u64(self.seed);
        b.u32(self.generator);
        b.u64(self.last_played);
        b.u8(self.mode);
        out.str(ABOUT);
        out.bytes(&b.0);
        out.0
    }

    /// Read `world.bin`. Sections other than `about` are skipped.
    pub fn parse(data: &[u8]) -> Option<About> {
        let (magic, body) = data.split_at_checked(8)?;
        if magic != ABOUT_MAGIC && magic!=b"HEXD0006" {
            return None;
        }
        let mut r = R::new(body);
        let mut about = None;
        while !r.done() {
            let name = r.str().ok()?;
            let body = r.bytes().ok()?;
            if name == ABOUT {
                about = Some(Self::parse_about(&body)?);
            }
        }
        about
    }

    fn parse_about(body: &[u8]) -> Option<About> {
        let mut b = R::new(body);
        let name = b.str().ok()?;
        let freq = b.u32().ok()? as usize;
        let (seed, generator, last_played, mode) = (b.u64().ok()?, b.u32().ok()?, b.u64().ok()?, b.u8().ok()?);
        let known = SIZES.iter().any(|s| s.freq == freq);
        (mode <= CREATIVE && known && !name.is_empty() && clean_world_name(&name) == name).then_some(About { name, freq, seed, generator, last_played, mode })
    }
}

/// Replace the description in world folder `dir`.
pub fn write_about(dir: &Path, about: &About) -> std::io::Result<()> {
    write_atomic(&dir.join("world.bin"), &about.encode())
}

pub fn read_about(dir: &Path) -> Option<About> {
    About::parse(&std::fs::read(dir.join("world.bin")).ok()?)
}

fn encode_entities(entities: &[NetEntity]) -> Vec<u8> {
    let mut w = W(ENTITIES_MAGIC.to_vec());
    w.u32(entities.len() as u32);
    for e in entities {
        put_entity(&mut w, e);
    }
    w.0
}

fn parse_entities(data: &[u8]) -> Option<Vec<NetEntity>> {
    let (magic, body) = data.split_at_checked(8)?;
    if magic != ENTITIES_MAGIC && magic != b"HEXE0006" {
        return None;
    }
    let mut r = R::new(body);
    let n = r.count(32).ok()?;
    (0..n).map(|_| get_entity(&mut r).ok()).collect()
}

/// The group number and edits (offset from the group's first cell, value)
/// of a region file, with every offset below `span`.
fn parse_group(data: &[u8], span: Cell) -> Option<(usize, Vec<(Cell, Voxel)>)> {
    let (magic, body) = data.split_at_checked(8)?;
    if magic != GROUP_MAGIC {
        return None;
    }
    let mut r = R::new(body);
    let g = r.u32().ok()? as usize;
    let n = r.count(6).ok()?;
    let mut edits = Vec::new();
    for _ in 0..n {
        let (off, v) = (r.u32().ok()? as Cell, Voxel(r.u16().ok()?));
        if off >= span {
            return None;
        }
        edits.push((off, v.known().unwrap_or(AIR.into())));
    }
    Some((g, edits))
}

impl World {
    /// Cells in one region file's group of regions.
    fn group_span(&self) -> Cell {
        (GROUP_REGIONS * SLOTS) as Cell * self.spec().layers as Cell
    }

    /// Group of region files holding cell `i`.
    pub(super) fn group_of_cell(&self, i: Cell) -> usize {
        (i / self.group_span()) as usize
    }

    /// Write the world folder at `dir`: its description, players, entities
    /// and the region files changed since the last save.
    pub fn save_folder(&mut self, dir: &Path, about: &About, state: &SaveState, players: &[(String, SaveState)], entities: &[NetEntity]) -> std::io::Result<()> {
        self.save_realm_folder(dir, entities)?;
        write_atomic(&dir.join("players.bin"), &self.encode_save(state, players, &[], false).0)?;
        write_atomic(&dir.join("world.bin"), &About { last_played: now_secs(), ..about.clone() }.encode())
    }

    /// Write the entities and changed region files of this realm to `dir`.
    /// The surface keeps them in the world folder and every other realm in
    /// its own folder under it (see `defs::realms`).
    pub fn save_realm_folder(&mut self, dir: &Path, entities: &[NetEntity]) -> std::io::Result<()> {
        std::fs::create_dir_all(dir.join("regions"))?;
        write_atomic(&dir.join("entities.bin"), &encode_entities(entities))?;
        let span = self.group_span();
        for g in std::mem::take(&mut self.dirty_groups) {
            let path = dir.join("regions").join(format!("{g}.bin"));
            let start = g as Cell * span;
            let edits: Vec<(Cell, Voxel)> = self.edits.range(start..start + span).map(|(&i, &v)| (i - start, v)).collect();
            if edits.is_empty() {
                match std::fs::remove_file(&path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                    _ => continue,
                }
            }
            let mut w = W(GROUP_MAGIC.to_vec());
            w.u32(g as u32);
            w.u32(edits.len() as u32);
            for (off, v) in edits {
                w.u32(off as u32);
                w.u16(v.0);
            }
            write_atomic(&path, &w.0)?;
        }
        Ok(())
    }

    /// Read a world folder. Region files that are damaged are skipped.
    pub fn read_folder(dir: &Path, spec: &PlanetSpec) -> Option<FolderSave> {
        let about = read_about(dir)?;
        let file = std::fs::read(dir.join("players.bin")).ok().and_then(|d| World::parse_save(&d));
        let (entities, edits) = World::read_realm_folder(dir, spec);
        Some(FolderSave { about, file, entities, edits })
    }

    /// Read the entities and edits a realm saved in `dir`; nothing if the
    /// realm was never saved there.
    pub fn read_realm_folder(dir: &Path, spec: &PlanetSpec) -> (Vec<NetEntity>, Vec<(Cell, Voxel)>) {
        let entities = std::fs::read(dir.join("entities.bin")).ok().and_then(|d| parse_entities(&d)).unwrap_or_default();
        let span = (GROUP_REGIONS * SLOTS) as Cell * spec.layers as Cell;
        let mut edits = Vec::new();
        for entry in std::fs::read_dir(dir.join("regions")).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(g) = name.to_str().and_then(|n| n.strip_suffix(".bin")).and_then(|n| n.parse::<usize>().ok()) else { continue };
            match std::fs::read(entry.path()).ok().and_then(|d| parse_group(&d, span)) {
                Some((found, list)) if found == g => edits.extend(list.into_iter().map(|(off, v)| (g as Cell * span + off, v))),
                _ => eprintln!("Skipped a damaged region file: {}", entry.path().display()),
            }
        }
        (entities, edits)
    }

    /// Apply edits read from a world folder. They are already on disk, so
    /// they do not make their region files need saving.
    pub fn apply_cell_edits(&mut self, edits: &[(Cell, Voxel)]) {
        for &(i, v) in edits {
            self.apply_edit(i, v);
        }
        self.settle_light();
        self.dirty_groups.clear();
    }

    /// Put a saved edit in place. Edits of regions that are not loaded are
    /// kept and applied when the region loads.
    pub(super) fn apply_edit(&mut self, i: Cell, v: Voxel) {
        if !self.is_cell(i) {
            return;
        }
        self.edits.insert(i, v);
        self.edit_rev = self.edit_rev.wrapping_add(1);
        self.dirty_groups.insert(self.group_of_cell(i));
        let (t, k) = self.cell_of(i);
        if v.block() == PLATE {
            self.signal_plates.insert(i);
        } else {
            self.signal_plates.remove(&i);
        }
        if v.block() == NEST {
            self.extra_nests.insert((t, k));
        } else {
            self.extra_nests.remove(&(t, k));
        }
        if v.block().def().marker {
            self.markers.insert((t, k), v.state());
        } else {
            self.markers.remove(&(t, k));
        }
        if v.block() == TUNE_BOX && v.state() & 8 != 0 {
            self.music_boxes.insert((t, k), v.state());
        } else if v.block() == REEL_BOX && v.state() > 0 {
            self.music_boxes.insert((t, k), ((v.state() - 1) & 7) | 16);
        } else {
            self.music_boxes.remove(&(t, k));
        }
        if self.set_raw(t, k, v) {
            self.schedule(i, v);
            if let Some(d) = &mut self.net_dirty {
                d.push(i);
            }
            self.note_edit_visibility(t, k, v.block());
            if is_fluid(v.block()) && !is_source(v) {
                self.wake(t, k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::PlanetSize;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hexorb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn about(freq: usize) -> About {
        About { name: "Test world".into(), freq, seed: 99, generator: GENERATOR_VERSION, last_played: 0, mode: SURVIVAL }
    }

    fn state() -> SaveState {
        SaveState { vitals: Default::default(), player: [1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 55.0, 17.0], slots: [None; crate::craft::SLOTS], spawn: None, pitch: 0.0, hotbar: 2, look: 0 }
    }

    #[test]
    fn a_world_folder_saves_only_changed_region_files_and_reads_back() {
        let dir = temp_dir("folder");
        let mut w = World::flat(Grid::new(PlanetSize::by_name("Small").unwrap().spec()), 40);
        let (a, b) = (5, w.grid.region_geo(GROUP_REGIONS).unwrap().tiles[0]);
        w.set_edit(a, 41, BRICK);
        w.save_folder(&dir, &about(40), &state(), &[], &[]).unwrap();
        assert!(dir.join("regions/0.bin").exists() && !dir.join("regions/1.bin").exists());
        // a second save rewrites only the group that changed
        std::fs::remove_file(dir.join("regions/0.bin")).unwrap();
        w.set_edit(b, 42, LAMP);
        w.save_folder(&dir, &about(40), &state(), &[], &[]).unwrap();
        assert!(!dir.join("regions/0.bin").exists() && dir.join("regions/1.bin").exists());
        let back = World::read_folder(&dir, w.spec()).unwrap();
        assert_eq!(back.about.name, "Test world");
        assert!(back.about.last_played > 0);
        assert_eq!(back.file.unwrap().state, state());
        assert_eq!(back.edits, vec![(w.cell_index(b, 42), LAMP.into())]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edits_of_unloaded_regions_wait_for_their_region() {
        let mut w = World::unloaded(Grid::new(PlanetSize::by_name("Huge").unwrap().spec()), 4);
        let t = (3 * SLOTS + 20 * 41 + 20) as u32;
        let i = w.cell_index(t, 90);
        w.apply_cell_edits(&[(i, BRICK.into())]);
        assert!(w.dirty_groups.is_empty());
        let ctx = super::super::regiongen::GenCtx::new(&w.grid, 4);
        let (region, geo) = super::super::regiongen::generate_region(&ctx, 3);
        w.install_region(3, region, geo);
        assert_eq!(w.get(t, 90), BRICK);
    }

    #[test]
    fn version_six_about_still_loads(){
        let about=About::new("Older",160,7);
        let mut bytes=about.encode();
        bytes[..8].copy_from_slice(b"HEXD0006");
        assert_eq!(About::parse(&bytes),Some(about));
    }
    #[test]
    fn damaged_world_files_are_refused() {
        let good = about(160).encode();
        assert_eq!(About::parse(&good), Some(about(160)));
        for cut in 0..good.len() {
            assert!(About::parse(&good[..cut]).is_none(), "cut at {cut}");
        }
        assert!(About::parse(&about(161).encode()).is_none(), "unknown size");
        let bad_name = About { name: "a/b".into(), ..about(160) };
        assert!(About::parse(&bad_name.encode()).is_none());
        let mut huge_count = ENTITIES_MAGIC.to_vec();
        huge_count.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_entities(&huge_count).is_none());
        let mut older = encode_entities(&[]);
        older[..8].copy_from_slice(b"HEXE0006");
        assert_eq!(parse_entities(&older), Some(Vec::new()), "format 6 still loads");
        let span = 1000;
        let group = |off: u32| {
            let mut w = W(GROUP_MAGIC.to_vec());
            w.u32(2);
            w.u32(1);
            w.u32(off);
            w.u16(BRICK.0);
            w.0
        };
        assert_eq!(parse_group(&group(999), span).map(|g| g.0), Some(2));
        assert!(parse_group(&group(1000), span).is_none(), "offset past the group");
        let g = group(5);
        for cut in 0..g.len() {
            assert!(parse_group(&g[..cut], span).is_none(), "cut at {cut}");
        }
    }
}
