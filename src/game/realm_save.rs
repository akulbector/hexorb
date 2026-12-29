//! Saving the realms. The surface is saved in the world folder as before.
//! Every other realm a player has been to keeps its edits and entities in
//! its own folder (`RealmDef::folder`), and the `realms` section of
//! `players.bin` says which realm each player is in:
//! u8 version (1), u32 count, then per player a name ("" for the player
//! of this computer) and a u8 realm. A player's saved position is in the
//! realm they are in. Worlds saved before realms have no section, and
//! everybody in them is on the surface. The wells and their partners are
//! in the `wells` section (wells.rs), and whether the ember hearth is
//! kindled in the `hearth` section (hearth.rs). Each realm's signal jobs
//! are in `signals.bin` beside its `storage.bin` (signal/save.rs).

use super::*;
use crate::defs::realms::RealmId;
use crate::net::{R, W};

pub(super) const SECTION: &str = "realms";
pub(super) const SIGNALS_FILE: &str = "signals.bin";
/// Longest player name kept in the section.
const NAME_MAX: usize = 64;

/// The `realms` section for these players and their realms.
pub(super) fn encode(players: &[(String, RealmId)]) -> Vec<u8> {
    let mut w = W::default();
    w.u8(1);
    w.u32(players.len() as u32);
    for (name, realm) in players {
        w.str(name);
        w.u8(realm.0);
    }
    w.0
}

/// Each player's realm from a `realms` section, by lower-case name. A
/// realm this version does not have counts as the surface.
pub(super) fn decode(data: &[u8]) -> Result<HashMap<String, RealmId>, String> {
    let mut r = R::new(data);
    if r.u8()? != 1 {
        return Err("Unknown realms format".into());
    }
    let mut out = HashMap::new();
    for _ in 0..r.count(3)? {
        let name = r.str()?;
        let realm = r.u8()?;
        if name.len() > NAME_MAX {
            return Err("Name too long".into());
        }
        out.insert(name.to_lowercase(), RealmId::known(realm).unwrap_or(RealmId::SURFACE));
    }
    Ok(out)
}

impl realm::Realm {
    /// The entities to save: those walking about and those set aside.
    pub(super) fn saved_entities(&self) -> Vec<crate::net::NetEntity> {
        let mut entities = self.entities(true);
        entities.extend(self.parked_entities.values().flatten().cloned());
        entities
    }
}

impl Game {
    /// The realm of every player to save: this computer's, then each guest
    /// here now or seen before, by name.
    pub(super) fn player_realms(&self) -> Vec<(String, RealmId)> {
        let mut m = self.saved_realms.clone();
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                m.insert(c.name.to_lowercase(), c.realm);
            }
        }
        let mut v: Vec<(String, RealmId)> = m.into_iter().collect();
        v.sort();
        v.insert(0, (String::new(), self.realm.id));
        v
    }

    /// Write the world folder at `dir`: the surface and every realm opened.
    pub(super) fn save_realms(&mut self, dir: &std::path::Path, about: &world::About) -> std::io::Result<()> {
        let players = self.all_player_saves();
        let state = self.save_state();
        let section = encode(&self.player_realms());
        let wells = self.wells.encode();
        let hearth = hearth::encode(self.kindled);
        let ending = boss::reward::encode(&self.seen_ending);
        let goals = self.encode_goals();
        let guide = self.encode_tutorial();
        let stats=self.stats.encode();
        let rules = self.rules.bits(self.pvp) | ((self.spectator as u16) << 10);
        let surface = self.in_realm(RealmId::SURFACE, |g| {
            g.save_courts();
            let kept = &mut g.realm.world.kept_sections;
            kept.retain(|(n, _)| n != SECTION && n != wells::SECTION && n != hearth::SECTION && n != boss::reward::SECTION && n != goals::SECTION && n != tutorial::SECTION && n != "rules" && n != "stats");
            kept.push(("stats".into(),stats));
            kept.push(("rules".into(), rules.to_le_bytes().to_vec()));
            kept.push((SECTION.to_string(), section));
            kept.push((wells::SECTION.to_string(), wells));
            kept.push((hearth::SECTION.to_string(), hearth));
            kept.push((boss::reward::SECTION.to_string(), ending));
            kept.push((goals::SECTION.to_string(), goals));
            kept.push((tutorial::SECTION.to_string(), guide));
            let entities = g.realm.saved_entities();
            g.realm.world.save_folder(dir, about, &state, &players, &entities)?;
            g.realm.world.save_signs(dir)?;
            g.realm.signals.write_file(&dir.join(SIGNALS_FILE), &g.realm.world)?;
            g.realm.beacons.write_file(&dir.join(beacon::BEACON_FILE))?;
            g.realm.storage.write_file(&dir.join("storage.bin"))
        });
        surface.unwrap_or(Ok(()))?;
        for r in std::iter::once(&mut self.realm).chain(self.away.iter_mut()).filter(|r| r.id != RealmId::SURFACE) {
            let entities = r.saved_entities();
            let rdir = dir.join(r.id.def().folder);
            r.world.save_realm_folder(&rdir, &entities)?;
            r.world.save_signs(&rdir)?;
            r.storage.write_file(&rdir.join("storage.bin"))?;
            r.signals.write_file(&rdir.join(SIGNALS_FILE), &r.world)?;
            r.beacons.write_file(&rdir.join(beacon::BEACON_FILE))?;
        }
        Ok(())
    }

    /// Read back what realm `r` saved in the world folder at `dir`.
    pub(super) fn load_realm(r: &mut realm::Realm, dir: &std::path::Path) {
        let rdir = dir.join(r.id.def().folder);
        let (entities, edits) = World::read_realm_folder(&rdir, r.world.spec());
        r.world.apply_cell_edits(&edits);
        r.world.load_signs(&rdir);
        r.storage = storage::Storage::read_file(&rdir.join("storage.bin"), &r.world.grid);
        r.signals = super::signal::Signals::read_file(&rdir.join(SIGNALS_FILE), &r.world);
        r.beacons = super::beacon::Beacons::read_file(&rdir.join(beacon::BEACON_FILE));
        r.restore_entities(&entities);
        r.park_unloaded_entities();
    }

    /// After loading the surface: put the player in the realm they were
    /// saved in, with the regions around them loaded.
    pub(super) fn return_to_saved_realm(&mut self) {
        self.load_wells();
        self.load_hearth();
        self.load_ending();
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| decode(b));
        self.saved_realms = match saved {
            Some(Ok(m)) => m,
            Some(Err(e)) => {
                eprintln!("Skipped damaged realms: {e}");
                HashMap::new()
            }
            None => HashMap::new(),
        };
        let realm = self.saved_realms.remove("").unwrap_or(RealmId::SURFACE);
        if realm == RealmId::SURFACE {
            return;
        }
        let (dir, y) = (self.player.body.dir, self.player.body.y);
        self.enter_realm(realm, dir, y);
        self.load_land_round_player();
    }

    /// Load the land round the player in the realm they are in now.
    pub(super) fn load_land_round_player(&mut self) {
        let dir = self.player.body.dir;
        for r in self.realm.load_round(dir, THREADS) {
            self.queue_region_meshes(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_realms_section_reads_back_and_refuses_bad_input() {
        let bytes = encode(&[(String::new(), RealmId::CORE), ("Ana".into(), RealmId::SURFACE)]);
        let back = decode(&bytes).unwrap();
        assert_eq!(back.get(""), Some(&RealmId::CORE));
        assert_eq!(back.get("ana"), Some(&RealmId::SURFACE));
        for cut in 0..bytes.len() {
            assert!(decode(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut huge = vec![1u8];
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&huge).is_err(), "a count larger than the data");
        assert!(decode(&[2, 0, 0, 0, 0]).is_err(), "unknown version");
        let unknown = encode(&[(String::new(), RealmId(200))]);
        assert_eq!(decode(&unknown).unwrap().get(""), Some(&RealmId::SURFACE));
        let long = "x".repeat(NAME_MAX + 1);
        assert!(decode(&encode(&[(long, RealmId::CORE)])).is_err());
    }

    fn game() -> Game {
        Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true })
    }

    #[test]
    fn a_player_saved_in_the_core_comes_back_there_with_both_realms_edits() {
        let dir = std::env::temp_dir().join(format!("hexorb-realms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Realms", 40, g.world_seed), old_file: None });
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 60, world::BRICK);
        let up = g.player.up();
        g.enter_realm(RealmId::CORE, up, 80.0);
        let map = world::stream::RegionMap::new(&g.realm.world.grid);
        g.realm.world.load_near(&map, &[up], 20.0, 2);
        g.realm.world.set_edit(t, 70, world::LAMP);
        g.wells.link((RealmId::SURFACE, t, 51), (RealmId::CORE, t, 99));
        g.kindled = true;
        g.write_place().unwrap();
        assert!(dir.join("realms/cinderdeep/regions").is_dir());
        let mut back = game();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(back.realm.id, RealmId::CORE);
        assert!((back.player.body.y - 80.0).abs() < 1e-3);
        assert_eq!(back.realm.world.get(t, 70), world::LAMP);
        let surface = back.in_realm(RealmId::SURFACE, |g| g.realm.world.get(t, 60));
        assert_eq!(surface, Some(world::BRICK));
        assert_eq!(back.wells, g.wells, "the wells and their partners come back");
        assert!(back.kindled, "the kindled hearth stays kindled");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dying_after_loading_a_save_made_in_the_core_wakes_on_loaded_ground() {
        let dir = std::env::temp_dir().join(format!("hexorb-core-death-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Deep", 40, g.world_seed), old_file: None });
        let up = g.player.up();
        g.enter_realm(RealmId::CORE, up, 80.0);
        g.write_place().unwrap();
        let mut back = game();
        let regions = back.realm.world.loaded_count();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(back.realm.id, RealmId::CORE);
        for _ in 0..50 {
            back.stream_away();
        }
        back.player.health = 0.0;
        back.update(crate::game::STEP);
        assert_eq!(back.realm.id, RealmId::SURFACE);
        assert_eq!(back.realm.world.loaded_count(), regions, "the whole surface is all there");
        let r = Grid::region_of(back.player.body.tile);
        assert!(back.region_meshed[r] || back.region_pending.contains_key(&r), "and its chunks are queued for drawing");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A world folder written by the game before realms (commit 92e0314):
    /// a brick at 5/60 and seven planks.
    #[test]
    fn a_world_folder_from_before_realms_loads_and_gains_the_core_on_first_entry() {
        let dir = std::env::temp_dir().join(format!("hexorb-before-realms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("regions")).unwrap();
        let files: [(&str, &[u8]); 4] = [
            ("world.bin", include_bytes!("fixtures/before_realms/world.bin")),
            ("players.bin", include_bytes!("fixtures/before_realms/players.bin")),
            ("entities.bin", include_bytes!("fixtures/before_realms/entities.bin")),
            ("regions/0.bin", include_bytes!("fixtures/before_realms/regions/0.bin")),
        ];
        for (name, bytes) in files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let mut g = game();
        g.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert!(g.away.is_empty() && g.wells.list.is_empty());
        assert_eq!(g.realm.world.get(5, 60), world::BRICK);
        assert_eq!(g.inv.count(craft::PLANKS), 7);
        let up = g.player.up();
        g.enter_realm(RealmId::CORE, up, 80.0);
        g.write_place().unwrap();
        assert!(dir.join("realms/cinderdeep/regions").is_dir(), "the core gets its folder on first entry");
        let mut back = game();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(back.realm.id, RealmId::CORE);
        assert_eq!(back.in_realm(RealmId::SURFACE, |g| g.realm.world.get(5, 60)), Some(world::BRICK));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A world folder written at commit 093cd13 (protocol 26, generator 9),
    /// before the gates: the player in Cinderdeep with a lamp at 20525/70
    /// there, a brick at 20525/60 on the surface and the hearth kindled.
    #[test]
    fn a_world_from_before_the_gates_loads_and_its_cinderdeep_gains_them() {
        let dir = std::env::temp_dir().join(format!("hexorb-before-gates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files: [(&str, &[u8]); 8] = [
            ("world.bin", include_bytes!("fixtures/before_gates/world.bin")),
            ("players.bin", include_bytes!("fixtures/before_gates/players.bin")),
            ("entities.bin", include_bytes!("fixtures/before_gates/entities.bin")),
            ("signs.bin", include_bytes!("fixtures/before_gates/signs.bin")),
            ("regions/0.bin", include_bytes!("fixtures/before_gates/regions/0.bin")),
            ("realms/cinderdeep/entities.bin", include_bytes!("fixtures/before_gates/realms/cinderdeep/entities.bin")),
            ("realms/cinderdeep/signs.bin", include_bytes!("fixtures/before_gates/realms/cinderdeep/signs.bin")),
            ("realms/cinderdeep/regions/0.bin", include_bytes!("fixtures/before_gates/realms/cinderdeep/regions/0.bin")),
        ];
        for (name, bytes) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let mut g = game();
        g.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(g.realm.id, RealmId::CORE);
        assert!(g.kindled && g.seen_ending.is_empty());
        assert_eq!(g.realm.world.get(20525, 70), world::LAMP);
        assert_eq!(g.in_realm(RealmId::SURFACE, |g| g.realm.world.get(20525, 60)), Some(world::BRICK));
        let w = &mut g.realm.world;
        let gate = &world::heart::gate_plans(&w.grid.lat, w.seed)[0];
        let map = world::stream::RegionMap::new(&w.grid);
        let at = w.grid.center(gate.centre);
        w.load_near(&map, &[at], 10.0, 2);
        assert!((0..w.spec().layers).any(|k| w.get(gate.sockets[0], k) == crate::defs::blocks::GATE_SOCKET), "a sealed gate stands in the old Cinderdeep");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_world_saved_before_realms_starts_on_the_surface() {
        let mut g = game();
        g.realm.world.kept_sections.clear();
        g.return_to_saved_realm();
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert!(g.away.is_empty(), "the core opens on first entry");
    }
}
