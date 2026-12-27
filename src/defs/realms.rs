//! The realms a world holds. Each is a sphere with its own planet
//! description, generator, sky and save folder; this table says how each
//! one differs. Every world starts on the surface. Cinderdeep is the
//! planet's core: a smaller sphere hanging in the hollow inside the
//! planet, under the dark underside of the crust. Hollowheart is the
//! hollow at the heart of the core, reached through the heart gates of
//! Cinderdeep: a small world drawn inside out, whose ground curves up all
//! round a light at its centre.
//!
//! To add a realm: add a row at the end of `REALMS` with the next id, a
//! generator (see `world::regiongen::generate_region`) and a sky (see
//! `fs_sky` in sky.wgsl). Saving, streaming, LAN and travel read the
//! table.
//!
//! Realm ids are stored in save files and sent over the network, so never
//! renumber or remove a row.

use crate::planet::PlanetSpec;

/// A realm's number, its row in `REALMS`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub struct RealmId(pub u8);

/// How a realm's terrain is made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Generator {
    /// climate, biomes, caves, ores, trees and settlements of the planet
    Surface,
    /// the core's cinder plains, shard groves, ash dunes and vents
    Core,
    /// Hollowheart's lawns, chime spires, glass flats and the keep
    Hollow,
}

/// What lights a realm and what its sky shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sky {
    /// sun, moon, stars, clouds and the day
    Sun,
    /// the crust's underside overhead, lit by glowing seams that brighten
    /// and dim slowly; no day or night and no shadows
    Vault,
    /// the realm is drawn inside out (render/hollow.rs): its ground curves
    /// up all round and a light hangs at the centre; no day or night and
    /// no shadows
    Hollow,
}

impl Sky {
    /// Whether the realm has a sun, and so day, night and shadows.
    pub fn has_sun(self) -> bool {
        self == Sky::Sun
    }
}

pub struct RealmDef {
    pub name: &'static str,
    /// folder of this realm's edits and entities inside the world folder;
    /// empty for the surface, whose files are the world folder's own
    pub folder: &'static str,
    /// mixed into the world's seed so each realm's terrain differs
    pub seed_salt: u64,
    /// subdivisions of this realm's sphere in a world whose surface has
    /// `freq`; positions pair up by direction from the centre, so a smaller
    /// sphere makes journeys shorter
    pub freq: fn(usize) -> usize,
    pub generator: Generator,
    pub sky: Sky,
    pub weather: bool,
    /// keep only the regions near players loaded, even on a sphere small
    /// enough to hold whole, so the realm leaves memory when it is empty
    pub always_streams: bool,
    /// the realm a well lit here leads to
    pub wells_to: RealmId,
}

fn same_freq(freq: usize) -> usize {
    freq
}

/// The core is half the surface across, at most the size of the Standard
/// planet: walking one block there crosses 2 blocks of a Standard
/// surface, 4 of a Large one and 16 of a Huge one. On the Small planet
/// it is as big as the surface, which is the smallest sphere there is.
fn core_freq(freq: usize) -> usize {
    (freq / 2).clamp(40, 160)
}

/// Hollowheart is the smallest sphere there is at every size, so seen from
/// inside its far side is close overhead.
fn hollow_freq(_: usize) -> usize {
    40
}

pub const REALMS: &[RealmDef] = &[
    RealmDef {
        name: "Surface",
        folder: "",
        seed_salt: 0,
        freq: same_freq,
        generator: Generator::Surface,
        sky: Sky::Sun,
        weather: true,
        always_streams: false,
        wells_to: RealmId(1),
    },
    RealmDef {
        name: "Cinderdeep",
        folder: "realms/cinderdeep",
        seed_salt: 0xC1D3_D33F_0000_0001,
        freq: core_freq,
        generator: Generator::Core,
        sky: Sky::Vault,
        weather: false,
        always_streams: true,
        wells_to: RealmId(0),
    },
    RealmDef {
        name: "Hollowheart",
        folder: "realms/hollowheart",
        seed_salt: 0x4011_0EA7_0000_0002,
        freq: hollow_freq,
        generator: Generator::Hollow,
        sky: Sky::Hollow,
        weather: false,
        always_streams: false,
        wells_to: RealmId(1),
    },
];

impl RealmId {
    /// The planet's surface, where every world starts.
    pub const SURFACE: RealmId = RealmId(0);
    /// The core realm, Cinderdeep.
    pub const CORE: RealmId = RealmId(1);
    /// The hollow at the heart of the core, Hollowheart.
    pub const HOLLOW: RealmId = RealmId(2);

    /// The realm with this stored number, if this version has it.
    pub fn known(n: u8) -> Option<RealmId> {
        ((n as usize) < REALMS.len()).then_some(RealmId(n))
    }

    pub fn def(self) -> &'static RealmDef {
        &REALMS[self.0 as usize]
    }

    /// This realm's sphere in a world whose surface has `surface_freq`.
    pub fn spec(self, surface_freq: usize) -> PlanetSpec {
        PlanetSpec::new((self.def().freq)(surface_freq))
    }

    /// The seed of this realm's terrain in a world with seed `world_seed`.
    pub fn seed(self, world_seed: u64) -> u64 {
        world_seed ^ self.def().seed_salt
    }
}

/// Check the realm table.
pub fn check() -> Result<(), String> {
    ensure!(REALMS[0].generator == Generator::Surface && REALMS[0].folder.is_empty(), "realm 0 must be the surface");
    for (i, r) in REALMS.iter().enumerate() {
        for s in crate::planet::SIZES {
            ensure!(i > 0 || (r.freq)(s.freq) == s.freq, "{}: the surface keeps the world's size", r.name);
            ensure!((r.freq)(s.freq) >= 40, "{}: a sphere smaller than the Small planet has layers too thick", r.name);
        }
        ensure!(!REALMS[..i].iter().any(|o| o.folder == r.folder || o.seed_salt == r.seed_salt), "{}: folder and seed must differ from every other realm", r.name);
        ensure!(RealmId::known(r.wells_to.0).is_some_and(|to| to.0 as usize != i), "{}: wells lead to another realm", r.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_realm_table_is_sound() {
        check().unwrap();
        assert_eq!(RealmId::known(1), Some(RealmId::CORE));
        assert_eq!(RealmId::known(REALMS.len() as u8), None);
    }

    #[test]
    fn the_core_is_smaller_and_shortens_journeys() {
        for (name, ratio) in [("Small", 1.0), ("Standard", 2.0), ("Large", 4.0), ("Huge", 16.0)] {
            let freq = crate::planet::PlanetSize::by_name(name).unwrap().freq;
            let (outer, inner) = (RealmId::SURFACE.spec(freq), RealmId::CORE.spec(freq));
            assert!((outer.r_sea / inner.r_sea - ratio).abs() < 1e-3, "{name}");
        }
        assert_ne!(RealmId::CORE.seed(5), RealmId::SURFACE.seed(5));
    }
}
