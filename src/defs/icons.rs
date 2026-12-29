//! 2D picture tables loaded from PNG files under `assets/`: item and block
//! icons (16x16), effect symbols (8x8) and UI icons (16x16). Callstones are
//! pictured in `game/calls.rs` from `defs/portraits.rs` or their 3D model.

use super::assets;
use super::items::{ITEMS, Item};
use crate::effects::Effect;
use std::sync::LazyLock;

pub const SIZE: usize = 16;
pub const EFFECT_SIZE: usize = 8;

/// A 16 by 16 picture, row 0 at the top; None where it is transparent.
pub type Pixels = [[Option<[f32; 3]>; SIZE]; SIZE];

/// Each effect's 8 by 8 symbol PNG under `assets/`.
pub const EFFECT_ICONS: [(Effect, &str); 12] = [
    (Effect::Pace, "icons/effects/stride.png"),
    (Effect::Spring, "icons/effects/leap.png"),
    (Effect::Mend, "icons/effects/renewal.png"),
    (Effect::Cool, "icons/effects/coolskin.png"),
    (Effect::Gills, "icons/effects/gills.png"),
    (Effect::Sight, "icons/effects/dusk_sight.png"),
    (Effect::Drift, "icons/effects/drift.png"),
    (Effect::Might, "icons/effects/force.png"),
    (Effect::Guard, "icons/effects/shell.png"),
    (Effect::Poison, "icons/effects/venom.png"),
    (Effect::Drag, "icons/effects/drag.png"),
    (Effect::Frail, "icons/effects/frailty.png"),
];

pub const DAYWHEEL_FACE: &str = "icons/ui/daywheel_face.png";
pub const HOMENEEDLE_FACE: &str = "icons/ui/homeneedle_face.png";
pub const DEATH_SKULL: &str = "icons/ui/death_skull.png";

pub const UI_ICONS: [&str; 3] = [DAYWHEEL_FACE, HOMENEEDLE_FACE, DEATH_SKULL];

static ICONS: LazyLock<Vec<Option<Pixels>>> = LazyLock::new(|| {
    ITEMS
        .iter()
        .map(|def| {
            def.icon.map(|path| {
                assets::load_grid::<SIZE>(path)
                    .unwrap_or_else(|e| panic!("failed to load item icon {path}: {e}"))
            })
        })
        .collect()
});

static EFFECTS: LazyLock<[Pixels; 12]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let path = EFFECT_ICONS[i].1;
        let small = assets::load_grid::<EFFECT_SIZE>(path)
            .unwrap_or_else(|e| panic!("failed to load effect icon {path}: {e}"));
        let mut big = [[None; SIZE]; SIZE];
        for (y, row) in small.iter().enumerate() {
            for (x, &px) in row.iter().enumerate() {
                big[y * 2][x * 2] = px;
                big[y * 2][x * 2 + 1] = px;
                big[y * 2 + 1][x * 2] = px;
                big[y * 2 + 1][x * 2 + 1] = px;
            }
        }
        big
    })
});

static UI_LOADED: LazyLock<[Pixels; 3]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let path = UI_ICONS[i];
        assets::load_grid::<SIZE>(path)
            .unwrap_or_else(|e| panic!("failed to load UI icon {path}: {e}"))
    })
});

/// The 16 by 16 picture of `item`, or None for empty hand and callstones.
pub fn pixels(item: Item) -> Option<&'static Pixels> {
    ICONS.get(item.0 as usize)?.as_ref()
}

/// The 8 by 8 symbol of `kind`, doubled to 16 by 16 for the HUD and guide.
pub fn effect_pixels(kind: Effect) -> &'static Pixels {
    &EFFECTS[kind as usize]
}

/// The blank face of the daywheel, onto which `game/dials.rs` paints the sun and moon.
pub fn daywheel_face() -> &'static Pixels {
    &UI_LOADED[0]
}

/// The blank face of the homeneedle, onto which `game/dials.rs` paints the needle.
pub fn homeneedle_face() -> &'static Pixels {
    &UI_LOADED[1]
}

/// The skull icon shown beside Deaths on the statistics screen.
pub fn death_skull() -> &'static Pixels {
    &UI_LOADED[2]
}

/// Checks that every item, effect and UI icon exists, decodes cleanly, has its
/// expected size, is non-empty and differs from every other item or effect.
pub fn check() -> Result<(), String> {
    let check_unique = !assets::has_override();
    for (i, def) in ITEMS.iter().enumerate().skip(1) {
        if def.summons.is_some() {
            ensure!(def.icon.is_none(), "{}: callstones use portraits, not item icons", def.name);
            continue;
        }
        let path = def.icon.ok_or_else(|| format!("{}: missing icon path", def.name))?;
        ensure!(assets::embedded(path).is_some(), "{}: missing embedded icon {path}", def.name);
        let p = pixels(Item(i as u16)).ok_or_else(|| format!("{}: icon did not load", def.name))?;
        ensure!(p.iter().flatten().any(Option::is_some), "{}: icon {path} is empty", def.name);
        if check_unique
            && let Some(j) = (1..i).find(|&j| pixels(Item(j as u16)) == Some(p))
        {
            return Err(format!("{} and {} have the same picture", def.name, ITEMS[j].name));
        }
    }
    for (i, &(kind, path)) in EFFECT_ICONS.iter().enumerate() {
        ensure!(kind as usize == i, "effect icon table order mismatch at {i}");
        ensure!(assets::embedded(path).is_some(), "missing embedded effect icon {path}");
        let p = effect_pixels(kind);
        ensure!(p.iter().flatten().any(Option::is_some), "{path}: effect icon is empty");
        if check_unique {
            for &(other, _) in &EFFECT_ICONS[..i] {
                ensure!(effect_pixels(other) != p, "{kind:?} and {other:?} share the same effect picture");
            }
        }
    }
    for (i, path) in UI_ICONS.iter().enumerate() {
        ensure!(assets::embedded(path).is_some(), "missing embedded UI icon {path}");
        ensure!(UI_LOADED[i].iter().flatten().any(Option::is_some), "{path}: UI icon is empty");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{canvas, items, portraits, signs};
    use std::collections::BTreeSet;

    #[test]
    fn every_item_has_a_picture_of_its_own() {
        check().unwrap();
    }

    #[test]
    fn every_named_picture_exists_decodes_and_matches_embedded_assets() {
        let mut named = BTreeSet::new();
        for def in ITEMS.iter().skip(1) {
            if let Some(path) = def.icon {
                assets::check_embedded(path, SIZE as u32, SIZE as u32).unwrap();
                assert!(named.insert(path), "duplicate item icon path: {path}");
            }
        }
        for (_, path) in EFFECT_ICONS {
            assets::check_embedded(path, EFFECT_SIZE as u32, EFFECT_SIZE as u32).unwrap();
            assert!(named.insert(path), "duplicate effect icon path: {path}");
        }
        for path in UI_ICONS {
            assets::check_embedded(path, SIZE as u32, SIZE as u32).unwrap();
            assert!(named.insert(path), "duplicate UI icon path: {path}");
        }
        for (_, path) in signs::ALL {
            assets::check_embedded(path, SIZE as u32, SIZE as u32).unwrap();
            assert!(named.insert(path), "duplicate sign icon path: {path}");
        }
        for &(_, path) in portraits::PORTRAITS {
            assets::check_embedded(path, SIZE as u32, SIZE as u32).unwrap();
            assert!(named.insert(path), "duplicate portrait path: {path}");
        }
        for path in canvas::SHORT_PICTURES {
            assets::check_embedded(path, canvas::WIDTH as u32, canvas::SHORT as u32).unwrap();
            assert!(named.insert(path), "duplicate short painting path: {path}");
        }
        for path in canvas::TALL_PICTURES {
            assets::check_embedded(path, canvas::WIDTH as u32, canvas::TALL as u32).unwrap();
            assert!(named.insert(path), "duplicate tall painting path: {path}");
        }
        let embedded: BTreeSet<&str> = assets::all_embedded().collect();
        assert_eq!(named, embedded, "embedded assets under assets/ must match table entries exactly");
    }

    #[test]
    fn a_furnace_shows_its_fire_and_a_slab_is_lower_than_its_block() {
        let has = |item: Item, colour: [f32; 3]| pixels(item).unwrap().iter().flatten().any(|c| c.is_some_and(|c| c.iter().zip(colour).all(|(a, b)| (a - b).abs() < 0.2)));
        assert!(has(items::FURNACE, [1.0, 0.55, 0.15]));
        assert!(!has(items::STONE, [1.0, 0.55, 0.15]));
        let top = |item: Item| pixels(item).unwrap().iter().position(|row| row.iter().any(Option::is_some));
        assert!(top(items::STONE_SLAB) > top(items::STONE));
        assert!(top(items::STONE_STEP) == top(items::STONE));
    }

    #[test]
    fn small_goods_and_realm_lights_differ_in_shape_as_well_as_colour() {
        let items = [
            items::REED_JELLY, items::WICK_DROP, items::PETAL_DUST, items::WATER, items::SKYQUILL, items::NIGHT_PLUME,
            items::CHOIR_CRYSTAL, items::PLACE_WELL_LIGHT, items::PLACE_GATE_LIGHT, items::PLACE_HOME_LIGHT,
        ];
        let shape = |item: Item| pixels(item).unwrap().map(|row| row.map(|c| c.is_some()));
        for (i, &a) in items.iter().enumerate() {
            for &b in &items[..i] {
                assert_ne!(shape(a), shape(b), "{} and {} have the same shape", a.name(), b.name());
            }
        }
    }
}
