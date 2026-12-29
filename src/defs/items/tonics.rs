//! A row supplies the names, tint and ingredient for six forms of a tonic.
//! Keep row order stable. Each row owns six consecutive saved item IDs.
use super::*;
use crate::effects::Effect::{self, *};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tonic {
    pub kind: Effect,
    pub rank: u8,
    pub thrown: bool,
}

impl Tonic {
    pub const fn item(self) -> Item {
        Item(FIRST + self.kind as u16 * 6 + self.rank as u16 + if self.thrown { 3 } else { 0 })
    }

    pub fn give(self, effects: &mut crate::effects::Effects) {
        effects.apply(self.kind, if self.rank == 1 { 2 } else { 1 }, self.rank == 2);
    }
}

pub struct Brew {
    pub kind: Effect,
    pub base: Item,
    pub ingredient: Item,
    /// the effect's name, as the plain tonic shows it
    pub name: &'static str,
    names: [&'static str; 6],
    icons: [&'static str; 6],
    tint: [f32; 3],
}

macro_rules! brew {
    ($kind:ident, $name:literal, $slug:literal, $base:expr, $ingredient:ident, $tint:expr) => {
        Brew {
            kind: $kind,
            name: $name,
            base: $base,
            ingredient: $ingredient,
            tint: $tint,
            names: [
                concat!($name, " tonic"), concat!("Strong ", $name), concat!("Long ", $name),
                concat!($name, " burst"), concat!("Strong ", $name, " burst"), concat!("Long ", $name, " burst"),
            ],
            icons: [
                concat!("icons/tonics/", $slug, "_tonic.png"),
                concat!("icons/tonics/strong_", $slug, ".png"),
                concat!("icons/tonics/long_", $slug, ".png"),
                concat!("icons/tonics/", $slug, "_burst.png"),
                concat!("icons/tonics/strong_", $slug, "_burst.png"),
                concat!("icons/tonics/long_", $slug, "_burst.png"),
            ],
        }
    };
}

/// The name of an effect, as its tonic shows it.
pub fn effect_name(kind: Effect) -> &'static str {
    BREWS.iter().find(|b| b.kind == kind).map_or("", |b| b.name)
}

pub const FIRST: u16 = 290;
pub const fn plain(kind: Effect) -> Item {
    Tonic { kind, rank: 0, thrown: false }.item()
}

pub const BREWS: &[Brew] = &[
    brew!(Pace, "Stride", "stride", WATER_FLASK, SKYBELL, [0.18, 0.89, 0.91]),
    brew!(Spring, "Leap", "leap", WATER_FLASK, POD, [0.45, 0.96, 0.25]),
    brew!(Mend, "Renewal", "renewal", WATER_FLASK, ROOT, [1., 0.25, 0.43]),
    brew!(Cool, "Coolskin", "coolskin", WATER_FLASK, SHARD_STALK, [1., 0.48, 0.06]),
    brew!(Gills, "Gills", "gills", WATER_FLASK, FIN, [0.09, 0.58, 1.]),
    brew!(Sight, "Dusk sight", "dusk_sight", WATER_FLASK, GLIMMER, [0.91, 0.95, 0.22]),
    brew!(Drift, "Drift", "drift", WATER_FLASK, FEATHER, [0.89, 0.78, 1.]),
    brew!(Might, "Force", "force", WATER_FLASK, CINDER, [0.86, 0.08, 0.06]),
    brew!(Guard, "Shell", "shell", WATER_FLASK, SHARD, [0.74, 0.48, 0.95]),
    brew!(Poison, "Venom", "venom", plain(Mend), ASH, [0.34, 0.58, 0.04]),
    brew!(Drag, "Drag", "drag", plain(Pace), ASH, [0.26, 0.32, 0.45]),
    brew!(Frail, "Frailty", "frailty", plain(Might), ASH, [0.63, 0.35, 0.29]),
];

pub const fn flask(name: &'static str, icon: &'static str, tint: [f32; 3], form: usize, tonic: Option<Tonic>) -> ItemDef {
    ItemDef {
        draw: if form >= 3 { 0.45 } else { 0. },
        cast: if form >= 3 { Some(Shot::Flask) } else { None },
        name, tonic, max_stack: 1, model: Model::Gem(tint), group: Some(Group::Food),
        icon: Some(icon),
        returns: if tonic.is_some() && form < 3 { Some(FLASK_EMPTY) } else { None },
        ..PLAIN
    }
}

pub const fn extend<const N: usize>(base: &[ItemDef]) -> [ItemDef; N] {
    let first = FIRST as usize;
    let mut out = [PLAIN; N];
    let mut i = 0;
    while i < first {
        out[i] = base[i];
        i += 1;
    }
    let count = BREWS.len() * 6;
    while i < first + count {
        let brew = &BREWS[(i - first) / 6];
        let form = (i - first) % 6;
        let tonic = Tonic { kind: brew.kind, rank: (form % 3) as u8, thrown: form >= 3 };
        assert!(tonic.item().0 as usize == i);
        out[i] = flask(brew.names[form], brew.icons[form], brew.tint, form, Some(tonic));
        i += 1;
    }
    while i < N {
        out[i] = base[i - count];
        i += 1;
    }
    out
}
