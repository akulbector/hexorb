//! Hives, honey and the tools for them. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const COMB_PAL: &Palette = &[('y', 0xf0b02a), ('Y', 0xffdc70), ('o', 0xa86210), ('d', 0x6a3a08)];
pub const HIVE_PAL: &Palette = &[('a', 0xb8863a), ('b', 0x8a5a22), ('c', 0xd8aa5a), ('d', 0x3a2210), ('y', 0xf2b42a)];

/// A slab of comb: hexagonal cells, some full of honey.
pub const HONEYCOMB: Grid = [
    "................",
    "....kkkkkkkk....",
    "...koyoYoyoYk...",
    "...kyoYYyoYYk...",
    "..kyyoyyyoyyyk..",
    "..kyyoyyyoyyyk..",
    ".kooYYyooYyoodk.",
    "kYyoYYyoYYyodddk",
    "kyyoyyyoyyyodddk",
    ".koooyoooyyoodk.",
    "..kYyoYYyoYYyk..",
    "..kYyoYYyoYYyk..",
    "...kyoyyyoyyk...",
    "...koYoyoYoyk...",
    "....kkkkkkkk....",
    "................",
];

/// A wild hive hanging from a branch, with its dark doorway.
pub const HANGING_HIVE: Grid = [
    "................",
    ".hhhhhhhhhhhhhh.",
    "......kHHk......",
    ".....kbaabk.....",
    "....kacccaak....",
    "...kbbbbbbbbk...",
    "...kaccaaccak...",
    "..kbbbbbbbbbbk..",
    "..kaacaaccaaak..",
    "..kbbbbddbbbbk..",
    "..kaccaddaacak..",
    "...kbbbbbbbbk...",
    "...kaacaaccak...",
    "....kbbbbbbk....",
    ".....kkkkkk.....",
    "................",
];
