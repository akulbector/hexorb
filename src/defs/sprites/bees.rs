//! Hives, honey and the tools for them. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const HONEY_PAL: &Palette = &[('g', 0xd8e8ec), ('G', 0x9ab4bc), ('y', 0xf2a516), ('Y', 0xffd25a), ('o', 0xb0660a), ('c', 0xc8a070)];
pub const COMB_PAL: &Palette = &[('y', 0xf0b02a), ('Y', 0xffdc70), ('o', 0xa86210), ('d', 0x6a3a08)];
pub const HIVE_PAL: &Palette = &[('a', 0xb8863a), ('b', 0x8a5a22), ('c', 0xd8aa5a), ('d', 0x3a2210), ('y', 0xf2b42a)];
pub const SMOKE_POT_PAL: &Palette = &[('c', 0xd07a3a), ('C', 0xf0a060), ('d', 0x8a4a20), ('s', 0xb8b8c0), ('S', 0xe0e0e6), ('f', 0xff8a1c)];
pub const HIVE_BOX_PAL: &Palette = &[('y', 0xf2b42a), ('Y', 0xffe26a), ('o', 0xb86c0c), ('d', 0x26160a), ('b', 0x1a1410)];
pub const HONEY_BLOCK_PAL: &Palette = &[
    ('a', 0xd87c0a), // deep amber edge
    ('y', 0xf2a516), // translucent amber body
    ('Y', 0xffd24c), // bright glowing core
    ('g', 0xfff0a0), // glossy highlight
    ('o', 0x9c4c06), // dark amber outline/shadow
];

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

/// A wooden apiary hive box with pitched lid, dripping honey slot and a tiny bee.
pub const HIVE_BOX: Grid = [
    "................",
    "...kkkkkkkk.....",
    ".kkjjjjjjjjkk...",
    "kjjjjjjjjjjjjk..",
    "khhhhhhhhhhhhk..",
    ".kHHHHHHHHHHk...",
    ".kjjjjjjjjjjk.w.",
    ".kHkddddddkHkYbk",
    ".kHdyYYYYydHkkbk",
    ".kHkdyyyydkHk...",
    ".kjjjjyojjjjk...",
    ".kHHHHyHHHHHk...",
    ".khhhhoohhhhk...",
    ".kkkkkkkkkkkk...",
    "................",
    "................",
];

/// A translucent amber honey block with a bright inner cube and a hanging drip.
pub const HONEY_BLOCK: Grid = [
    "................",
    "..oooooooooooo..",
    ".oyYYYYYYYYYYyo.",
    ".oyggYYYYYYYYao.",
    ".oygYaYYYYYaYao.",
    ".oyYaaYYYYaaYao.",
    ".oyYaaYYYYaaYao.",
    ".oyYaaYYYYaaYao.",
    ".oyYaaaaaaaaYao.",
    ".oyYYYYYYYYYYao.",
    ".oayyYYYYyyaaao.",
    ".oaaaoooayyaaao.",
    "..ooo...oyyooo..",
    "........oYo.....",
    ".........o......",
    "................",
];
