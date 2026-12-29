//! 16x16 callstone portraits loaded from `assets/portraits/*.png` for familiar
//! animals, Hexfolk traders, the Wayfarer, raiders and constructs.

use super::assets;
use super::creatures::Kind;
use super::icons::{Pixels, SIZE};
use std::sync::LazyLock;

/// Creature kinds that have a hand-drawn portrait PNG.
pub const PORTRAITS: &[(Kind, &str)] = &[
    (Kind::Cow, "portraits/cow.png"),
    (Kind::Sheep, "portraits/sheep.png"),
    (Kind::Pig, "portraits/pig.png"),
    (Kind::Chicken, "portraits/chicken.png"),
    (Kind::Frosthare, "portraits/frosthare.png"),
    (Kind::CordSpinner, "portraits/cord_spinner.png"),
    (Kind::SeedPresser, "portraits/seed_presser.png"),
    (Kind::SkyFocuser, "portraits/sky_focuser.png"),
    (Kind::MistCurer, "portraits/mist_curer.png"),
    (Kind::BloomDyer, "portraits/bloom_dyer.png"),
    (Kind::HearthBinder, "portraits/hearth_binder.png"),
    (Kind::Dog, "portraits/dog.png"),
    (Kind::Cat, "portraits/cat.png"),
    (Kind::Horse, "portraits/horse.png"),
    (Kind::Bee, "portraits/bee.png"),
    (Kind::FlaskSteeper, "portraits/flask_steeper.png"),
    (Kind::Hexreaver, "portraits/hexreaver.png"),
    (Kind::Slingraider, "portraits/slingraider.png"),
    (Kind::RaidCaptain, "portraits/raid_captain.png"),
    (Kind::Wayfarer, "portraits/wayfarer.png"),
    (Kind::IronWarden, "portraits/iron_warden.png"),
    (Kind::Driftling, "portraits/driftling.png"),
];

static LOADED: LazyLock<Vec<(Kind, Pixels)>> = LazyLock::new(|| {
    PORTRAITS
        .iter()
        .map(|&(kind, path)| {
            let px = assets::load_grid::<SIZE>(path)
                .unwrap_or_else(|e| panic!("failed to load portrait {path}: {e}"));
            (kind, px)
        })
        .collect()
});

/// The 16x16 portrait of creature `kind`, if it has one.
pub fn portrait(kind: Kind) -> Option<&'static Pixels> {
    LOADED.iter().find(|(k, _)| *k == kind).map(|(_, p)| p)
}

/// Checks that every portrait PNG exists, decodes cleanly and is non-empty.
pub fn check() -> Result<(), String> {
    for &(kind, path) in PORTRAITS {
        ensure!(assets::embedded(path).is_some(), "missing embedded portrait {path}");
        let px = portrait(kind).ok_or_else(|| format!("missing portrait for {kind:?}"))?;
        ensure!(px.iter().flatten().any(Option::is_some), "{path}: portrait is empty");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trader_and_raider_portraits_have_distinct_silhouettes() {
        check().unwrap();
        let kinds = [
            Kind::CordSpinner, Kind::SeedPresser, Kind::SkyFocuser, Kind::MistCurer,
            Kind::BloomDyer, Kind::HearthBinder, Kind::FlaskSteeper, Kind::Wayfarer,
            Kind::Hexreaver, Kind::Slingraider, Kind::RaidCaptain,
            Kind::IronWarden, Kind::Driftling,
        ];
        let mut shapes: Vec<[u16; SIZE]> = Vec::new();
        for kind in kinds {
            let p = portrait(kind).expect("portrait exists");
            let mut mask = [0u16; SIZE];
            for (y, row) in mask.iter_mut().enumerate() {
                for (x, px) in p[y].iter().enumerate() {
                    if px.is_some() {
                        *row |= 1 << x;
                    }
                }
            }
            assert!(!shapes.contains(&mask), "{kind:?} shares an identical silhouette with another portrait");
            shapes.push(mask);
        }
    }
}
