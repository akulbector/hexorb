//! Which world is played and where it is saved: a folder under `worlds/`,
//! or the single save file of earlier versions, which becomes a folder the
//! first time it is saved.

use super::*;
use crate::planet::PlanetSize;
use std::path::{Path, PathBuf};
use world::About;

/// Name given to the world of an old single save file.
pub const OLD_SAVE_NAME: &str = "First planet";
/// Added to the old single save file's name once it has become a folder.
const CONVERTED: &str = ".converted";

/// A world that can be played.
#[derive(Clone, Debug)]
pub struct Place {
    pub dir: PathBuf,
    pub about: About,
    /// the old single save file this world is read from until its first save
    pub old_file: Option<PathBuf>,
}

impl Place {
    /// A new world, not yet on disk.
    pub fn create(name: &str, size: PlanetSize, seed: u64) -> Place {
        let name = world::clean_world_name(name);
        Place { dir: world::world_dir(&name), about: About::new(&name, size.freq, seed), old_file: None }
    }

    pub fn with_mode(mut self, creative: bool) -> Self {
        self.about.mode = u8::from(creative);
        self
    }

    /// The saved world called `name`, if there is one.
    pub fn open(name: &str) -> Option<Place> {
        Place::at(world::world_dir(name))
    }

    /// The world saved in folder `dir`, if there is one.
    pub fn at(dir: PathBuf) -> Option<Place> {
        let about = world::read_about(&dir)?;
        Some(Place { dir, about, old_file: None })
    }

    /// The world in an old single save file at `file`, to be saved in
    /// folder `dir`. Old saves hold a Standard planet.
    pub fn old_save(file: &Path, dir: PathBuf) -> Option<Place> {
        let meta = std::fs::metadata(file).ok()?;
        let f = World::parse_save(&std::fs::read(file).ok()?)?;
        let secs = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let about = About { last_played: secs, generator: f.gen_version, ..About::new(OLD_SAVE_NAME, PlanetSize::STANDARD.freq, f.seed) };
        Some(Place { dir, about, old_file: Some(file.to_path_buf()) })
    }

    /// Where the player stood at the last save, so a big planet can load
    /// the land there before play starts.
    pub fn start_dir(&self) -> Option<Vec3> {
        let data = std::fs::read(self.old_file.clone().unwrap_or_else(|| self.dir.join("players.bin"))).ok()?;
        let p = World::parse_save(&data)?.state.player;
        let pos = Vec3::new(p[0], p[1], p[2]);
        (pos.is_finite() && pos.length() > 1.0).then(|| pos.normalize())
    }
}

/// Give a saved world a new name, moving its folder to match.
pub fn rename_place(place: &Place, name: &str) -> std::io::Result<()> {
    let name = world::clean_world_name(name);
    let to = place.dir.parent().map_or_else(|| PathBuf::from(&name), |p| p.join(&name));
    if to != place.dir && to.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "a world folder has that name"));
    }
    std::fs::rename(&place.dir, &to)?;
    world::write_about(&to, &About { name, ..place.about.clone() })
}

/// Delete a saved world: its folder, or the old single save file. A
/// folder without a world description is left alone.
pub fn delete_place(place: &Place) -> std::io::Result<()> {
    if let Some(file) = &place.old_file {
        return std::fs::remove_file(file);
    }
    if world::read_about(&place.dir).is_none() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "not a world folder"));
    }
    std::fs::remove_dir_all(&place.dir)
}

/// Every saved world, most recently played first. The old single save
/// file is listed unless a world folder already has its name.
pub fn list_worlds() -> Vec<Place> {
    let mut out: Vec<Place> = std::fs::read_dir(world::WORLDS_DIR)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let about = world::read_about(&e.path())?;
            Some(Place { dir: e.path(), about, old_file: None })
        })
        .collect();
    if let Some(old) = Place::old_save(Path::new(SAVE_PATH), world::world_dir(OLD_SAVE_NAME)).filter(|o| !out.iter().any(|p| p.about.name == o.about.name)) {
        out.push(old);
    }
    out.sort_by(|a, b| b.about.last_played.cmp(&a.about.last_played).then(a.about.name.cmp(&b.about.name)));
    out
}

impl Game {
    /// Load the saved state of `place` into this game, whose world was
    /// generated for it, and save there from now on.
    pub(super) fn open_place(&mut self, place: Place) {
        if let Some(file) = &place.old_file {
            if let Some(f) = std::fs::read(file).ok().and_then(|d| World::parse_save(&d)) {
                self.load_save_file(f);
            }
        } else if let Some(saved) = World::read_folder(&place.dir, self.realm.world.spec()) {
            let current = saved.about.generator >= world::OLDEST_KEPT_GENERATOR;
            if let Some(f) = saved.file {
                self.load_save_file(f);
            }
            if current {
                self.realm.world.apply_cell_edits(&saved.edits);
                self.realm.world.load_signs(&place.dir);
                self.realm.storage = storage::Storage::read_file(&place.dir.join("storage.bin"), &self.realm.world.grid);
                self.realm.signals = signal::Signals::read_file(&place.dir.join(realm_save::SIGNALS_FILE), &self.realm.world);
                self.realm.beacons = beacon::Beacons::read_file(&place.dir.join(beacon::BEACON_FILE));
                self.realm.restore_entities(&saved.entities);
                self.realm.park_unloaded_entities();
            }
        }
        // the surface's sections, read before the player goes to their saved realm
        self.load_tutorial();
        self.realm.world.changed.clear();
        let old_file = place.old_file.is_some();
        self.creative = place.about.mode == world::CREATIVE;
        self.place = Some(place);
        if !old_file {
            self.return_to_saved_realm();
        }
    }

    /// Write the world to its folder. An old single save file becomes a
    /// folder and is renamed so it is not listed twice.
    pub(super) fn write_place(&mut self) -> Result<(), String> {
        let Some(place) = self.place.clone() else { return Ok(()) };
        self.realm.world.saved_weather = Some(self.realm.weather);
        let about = About { mode: u8::from(self.creative), generator: self.realm.world.gen_version, ..place.about.clone() };
        self.save_realms(&place.dir, &about).map_err(|e| e.to_string())?;
        if let Some(file) = &place.old_file {
            let mut done = file.as_os_str().to_owned();
            done.push(CONVERTED);
            std::fs::rename(file, done).map_err(|e| e.to_string())?;
        }
        self.place = Some(Place { about, old_file: None, ..place });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hexorb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn game() -> Game {
        Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true })
    }

    #[test]
    fn an_old_save_file_becomes_a_world_folder_on_first_save() {
        let base = temp("convert");
        let (file, dir) = (base.join("planet_save.bin"), base.join("worlds").join(OLD_SAVE_NAME));
        let mut old = game();
        old.realm.world.set_edit(5, 41, world::BRICK);
        old.inv.add(craft::PLANKS, 7);
        old.realm.world.save(file.to_str().unwrap(), &old.save_state(), &[], &old.realm.entities(true)).unwrap();
        let mut g = game();
        g.open_place(Place::old_save(&file, dir.clone()).unwrap());
        assert_eq!(g.realm.world.get(5, 41), world::BRICK);
        g.write_place().unwrap();
        assert!(!file.exists() && base.join("planet_save.bin.converted").exists());
        let mut back = game();
        back.open_place(Place::at(dir).unwrap());
        assert_eq!(back.realm.world.get(5, 41), world::BRICK);
        assert!(!back.creative);
        assert_eq!(back.inv.count(craft::PLANKS), 7);
        assert_eq!(back.place.as_ref().unwrap().about.name, OLD_SAVE_NAME);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn creatures_in_unloaded_regions_are_saved_and_come_back() {
        let base = temp("parked");
        let mut g = game();
        let up = g.player.up();
        g.realm.mobs.spawn(&g.realm.world, Kind::Cow, up, 41.01);
        let r = Grid::region_of(g.player.body.tile);
        let parked = g.realm.take_entities_in(r);
        g.realm.parked_entities.insert(r, parked);
        g.place = Some(Place { dir: base.clone(), about: About::new("Parked", 160, 1), old_file: None });
        g.creative = true;
        g.set_rules(128 | 3<<8);
        g.stats.add("Ada",7,4);
        g.write_place().unwrap();
        let mut back = game();
        back.open_place(Place::at(base.clone()).unwrap());
        assert!(back.creative);
        assert!(back.pvp && !back.rules.on(0) && back.rules.damage()>1.);
        assert_eq!(back.stats.for_name("Ada")[7],4);
        assert_eq!(back.realm.mobs.list.len(), 1);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
