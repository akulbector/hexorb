//! Saving the realms. The surface is saved in the world folder as before.
//! Every other realm a player has been to keeps its edits and entities in
//! its own folder (`RealmDef::folder`), and the `realms` section of
//! `players.bin` says which realm each player is in:
//! u8 version (1), u32 count, then per player a name ("" for the player
//! of this computer) and a u8 realm. A player's saved position is in the
//! realm they are in. Worlds saved before realms have no section, and
//! everybody in them is on the surface. The wells and their partners are
//! in the `wells` section (wells.rs).

use super::*;
use crate::defs::realms::RealmId;
use crate::net::{R, W};

pub(super) const SECTION: &str = "realms";
/// Longest player name kept in the section.
const NAME_MAX: usize = 64;

/// The `realms` section for these players and their realms.
pub(super) fn encode(players: &[(&str, RealmId)]) -> Vec<u8> {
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
    /// Write the world folder at `dir`: the surface and every realm opened.
    pub(super) fn save_realms(&mut self, dir: &std::path::Path, about: &world::About) -> std::io::Result<()> {
        let players = self.all_player_saves();
        let state = self.save_state();
        let section = encode(&[("", self.realm.id)]);
        let wells = self.wells.encode();
        let surface = self.in_realm(RealmId::SURFACE, |g| {
            g.save_courts();
            let kept = &mut g.realm.world.kept_sections;
            kept.retain(|(n, _)| n != SECTION && n != wells::SECTION);
            kept.push((SECTION.to_string(), section));
            kept.push((wells::SECTION.to_string(), wells));
            let entities = g.realm.saved_entities();
            g.realm.world.save_folder(dir, about, &state, &players, &entities)
        });
        surface.unwrap_or(Ok(()))?;
        for r in std::iter::once(&mut self.realm).chain(self.away.iter_mut()).filter(|r| r.id != RealmId::SURFACE) {
            let entities = r.saved_entities();
            r.world.save_realm_folder(&dir.join(r.id.def().folder), &entities)?;
        }
        Ok(())
    }

    /// Read back what realm `r` saved in the world folder at `dir`.
    pub(super) fn load_realm(r: &mut realm::Realm, dir: &std::path::Path) {
        let (entities, edits) = World::read_realm_folder(&dir.join(r.id.def().folder), r.world.spec());
        r.world.apply_cell_edits(&edits);
        r.restore_entities(&entities);
        r.park_unloaded_entities();
    }

    /// After loading the surface: put the player in the realm they were
    /// saved in, with the regions around them loaded.
    pub(super) fn return_to_saved_realm(&mut self) {
        self.load_wells();
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| decode(b));
        let realm = match saved {
            Some(Ok(m)) => m.get("").copied().unwrap_or(RealmId::SURFACE),
            Some(Err(e)) => {
                eprintln!("Skipped damaged realms: {e}");
                RealmId::SURFACE
            }
            None => RealmId::SURFACE,
        };
        if realm == RealmId::SURFACE {
            return;
        }
        let (dir, y) = (self.player.body.dir, self.player.body.y);
        self.enter_realm(realm, dir, y);
        let r = &mut self.realm;
        if let Some(s) = &r.stream {
            r.world.load_near(&s.map, &[dir], world::stream::LOAD_BLOCKS, THREADS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_realms_section_reads_back_and_refuses_bad_input() {
        let bytes = encode(&[("", RealmId::CORE), ("Ana", RealmId::SURFACE)]);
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
        let unknown = encode(&[("", RealmId(200))]);
        assert_eq!(decode(&unknown).unwrap().get(""), Some(&RealmId::SURFACE));
        let long = "x".repeat(NAME_MAX + 1);
        assert!(decode(&encode(&[(&long, RealmId::CORE)])).is_err());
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
