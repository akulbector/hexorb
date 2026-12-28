//! Hives, honey and the tools for them. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const HONEY_PAL: &Palette = &[('g', 0xd8e8ec), ('G', 0x9ab4bc), ('y', 0xf2a516), ('Y', 0xffd25a), ('o', 0xb0660a), ('c', 0xc8a070)];
pub const COMB_PAL: &Palette = &[('y', 0xf0b02a), ('Y', 0xffdc70), ('o', 0xa86210), ('d', 0x6a3a08)];
pub const HIVE_PAL: &Palette = &[('a', 0xb8863a), ('b', 0x8a5a22), ('c', 0xd8aa5a), ('d', 0x3a2210), ('y', 0xf2b42a)];
pub const SMOKE_POT_PAL: &Palette = &[('c', 0xd07a3a), ('C', 0xf0a060), ('d', 0x8a4a20), ('s', 0xb8b8c0), ('S', 0xe0e0e6), ('f', 0xff8a1c)];
pub const HIVE_BOX_PAL: &Palette = &[('y', 0xf2b42a), ('d', 0x2a1a0c)];

/// A glass jar of honey with a cloth lid.
pub const HONEY_JAR: Grid = [
    "................",
    "................",
    ".....kkkkkk.....",
    "....kcccccck....",
    "....kkkkkkkk....",
    ".....kggggk.....",
    "....kgYYYYgk....",
    "...kgYyyyyYGk...",
    "...kgyyyyyyGk...",
    "...kgyyyyyyGk...",
    "...kgyyyyyoGk...",
    "...kgyyyyooGk...",
    "...kgoooooogk...",
    "....kGGGGGGk....",
    ".....kkkkkk.....",
    "................",
];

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

/// A clay pot with embers glowing through its side and grey smoke
/// rising from its mouth.
pub const SMOKE_POT: Grid = [
    "......SSS.......",
    "....SSsSSS.SS...",
    "...SsSSssSSsSS..",
    "....SSsSSsSSS...",
    ".....SSssSS.....",
    "......sssS......",
    "....kkkkkkkk....",
    "...kddddddddk...",
    "...kCCCCCCCCk...",
    "..kCcccccccccdk.",
    "..kccfcfcfcccdk.",
    "..kcffffffcccdk.",
    "..kcccccccccddk.",
    "...kccccccccdk..",
    "....kkkkkkkkk...",
    "................",
];

/// A wooden box with a honey-gold slot for a door.
pub const HIVE_BOX: Grid = [
    "................",
    "..kkkkkkkkkkkk..",
    ".kjjjjjjjjjjjjk.",
    ".khhhhhhhhhhhhk.",
    "..kHHHHHHHHHHk..",
    "..kjjjjjjjjjjk..",
    "..kHHHHHHHHHHk..",
    "..khhhhhhhhhhk..",
    "..kjjjjjjjjjjk..",
    "..kHHHHHHHHHHk..",
    "..kjjjddddjjjk..",
    "..kHHdyyyydHHk..",
    "..khhddddddhhk..",
    "..kjjjjjjjjjjk..",
    "..kkkkkkkkkkkk..",
    "................",
];
