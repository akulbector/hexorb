//! A row supplies the names, tint and ingredient for six forms of a tonic.
//! Keep row order stable. Each row owns six consecutive saved item IDs.
use super::*;
use crate::defs::sprites::Grid;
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
    tint: [f32; 3],
}

macro_rules! brew {
    ($kind:ident, $name:literal, $base:expr, $ingredient:ident, $tint:expr) => {
        Brew { kind: $kind, name: $name, base: $base, ingredient: $ingredient, tint: $tint, names: [
            concat!($name, " tonic"), concat!("Strong ", $name), concat!("Long ", $name),
            concat!($name, " burst"), concat!("Strong ", $name, " burst"), concat!("Long ", $name, " burst"),
        ] }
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
    brew!(Pace, "Stride", WATER_FLASK, SKYBELL, [0.18, 0.89, 0.91]),
    brew!(Spring, "Leap", WATER_FLASK, POD, [0.45, 0.96, 0.25]),
    brew!(Mend, "Renewal", WATER_FLASK, ROOT, [1., 0.25, 0.43]),
    brew!(Cool, "Coolskin", WATER_FLASK, SHARD_STALK, [1., 0.48, 0.06]),
    brew!(Gills, "Gills", WATER_FLASK, FIN, [0.09, 0.58, 1.]),
    brew!(Sight, "Dusk sight", WATER_FLASK, GLIMMER, [0.91, 0.95, 0.22]),
    brew!(Drift, "Drift", WATER_FLASK, FEATHER, [0.89, 0.78, 1.]),
    brew!(Might, "Force", WATER_FLASK, CINDER, [0.86, 0.08, 0.06]),
    brew!(Guard, "Shell", WATER_FLASK, SHARD, [0.74, 0.48, 0.95]),
    brew!(Poison, "Venom", plain(Mend), ASH, [0.34, 0.58, 0.04]),
    brew!(Drag, "Drag", plain(Pace), ASH, [0.26, 0.32, 0.45]),
    brew!(Frail, "Frailty", plain(Might), ASH, [0.63, 0.35, 0.29]),
];

const FLASK: Grid = [
    "......kkkk......", "......kjHk......", ".....kwwwwk.....", "......k..k......",
    "......k..k......", ".....kw..wk.....", "....kw....wk....", "...kw444433wk...",
    "...kw4333332k...", "...kw3333332k...", "...k43333322k...", "...k33333222k...",
    "....k222221k....", ".....k1111k.....", "......kkkk......", "................",
];

const BURST: Grid = [
    ".........kk.....", "........kjHk....", ".......kwwHk....", "......kw.wk.....",
    "....kkw..k......", "...kw..44wk.....", "..kw444433wk....", ".kw43333332k....",
    ".kw33333332k....", ".k433333322k....", ".k333333222k....", "..k3322221k.....",
    "...k22111k......", "....kkkkk.......", "................", "................",
];

const fn bottle(burst: bool, rank: usize) -> Grid {
    let mut grid = if burst { BURST } else { FLASK };
    if rank == 1 { grid[9] = if burst { ".k4wwwwwww2k...." } else { "...kwwwwwww2k..." }; }
    if rank == 2 { grid[9] = if burst { ".k4jjjjjjj2k...." } else { "...kwjjjjjj2k..." }; }
    grid
}

const GRIDS: [Grid; 6] = [FLASK, bottle(false, 1), bottle(false, 2), BURST, bottle(true, 1), bottle(true, 2)];

pub const fn flask(name: &'static str, tint: [f32; 3], form: usize, tonic: Option<Tonic>) -> ItemDef {
    ItemDef {
        draw: if form >= 3 { 0.45 } else { 0. },
        cast: if form >= 3 { Some(Shot::Flask) } else { None },
        name, tonic, max_stack: 1, model: Model::Gem(tint), group: Some(Group::Food),
        sprite: Some(sp::tinted(&GRIDS[form], tint)),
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
        out[i] = flask(brew.names[form], brew.tint, form, Some(tonic));
        i += 1;
    }
    while i < N {
        out[i] = base[i - count];
        i += 1;
    }
    out
}
