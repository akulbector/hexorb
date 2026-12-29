//! Pictures of the goods that small wild creatures drop.
use super::{Grid, Palette, Sprite, drawn};

const JELLY_PAL: &Palette = &[
    ('g', 0x8ef070), ('G', 0x52bc3e), ('d', 0x2c7a2c), ('e', 0x163a1a),
];

/// A wobbly green blob of frog jelly with dark eggs in it.
const REED_JELLY_GRID: Grid = [
    "................",
    "................",
    "................",
    "................",
    "......kkkkk..g..",
    ".g..kkgggggkk..g",
    "g..kgwwggggggk.g",
    "g.kgwwgggegggGk.",
    "..kgwggegggggGk.",
    ".kgggggggggeGGGk",
    ".kggegggGGGGGGdk",
    ".kGGGGGGGeGGGddk",
    "..kdddGGGGGdddk.",
    "...kkkdddddkkk..",
    "......kkkkk.....",
    "................",
];
pub const REED_JELLY: Sprite = drawn(&REED_JELLY_GRID, JELLY_PAL);

const WICK_PAL: &Palette = &[
    ('y', 0xffe36a), ('Y', 0xf0a020), ('o', 0xc86410), ('l', 0xfff8d0), ('t', 0xe8dcc0),
];

/// A glowing yellow drop hanging from a pale wick.
const WICK_DROP_GRID: Grid = [
    ".......tt.......",
    "........t.......",
    ".......t........",
    "..Y....t....Y...",
    ".......t........",
    ".......kk.......",
    "......kyyk......",
    "Y....kyllyk....Y",
    "....kyllwlyk....",
    "....kylllyYk....",
    "...kyylllyYok...",
    "...kyyyyyYYok...",
    "....kYYYYYok....",
    "..Y..kooook..Y..",
    "......kkkk......",
    "................",
];
pub const WICK_DROP: Sprite = drawn(&WICK_DROP_GRID, WICK_PAL);

const PETAL_PAL: &Palette = &[
    ('p', 0xfc5cab), ('P', 0xc43a80), ('q', 0xffb0d8), ('d', 0x7a1f50), ('g', 0x52bc3e),
];

/// A small heap of pink dust with petals falling on it.
const PETAL_DUST_GRID: Grid = [
    "................",
    "..kk............",
    ".kqpk.....kk....",
    ".kqppk...kqqk...",
    "..kppk..kqqpk...",
    "...kk...kpppk...",
    "........kkpk....",
    ".....kk...k.....",
    "....kqpk...w....",
    "....kkkkkkk.....",
    "...kqqqppPPk....",
    "..kqqwpppPPPk...",
    ".kqqpppwpPPPdk..",
    "kqppppppPPPPddk.",
    "kkkkkkkkkkkkkkk.",
    "................",
];
pub const PETAL_DUST: Sprite = drawn(&PETAL_DUST_GRID, PETAL_PAL);

const PLUME_PAL: &Palette = &[
    ('v', 0xa57aff), ('V', 0x6a42c8), ('n', 0x3a2474), ('s', 0xfff2a8),
];

/// An upright violet feather with star specks, from a veilhook.
const NIGHT_PLUME_GRID: Grid = [
    ".........kk.....",
    "........kvvk....",
    ".......kvvVk....",
    "......kvvwVVk...",
    ".....kvvvwVVnk..",
    "....kvsvwVVVnk..",
    "...kvvvvwVVsnk..",
    "..kvvvvkwVVVnk..",
    "..kvvvk.wVVnnk..",
    "...kvvvvwVVnk...",
    "....kvvvwVnnk...",
    "...kvvkkwkVnk...",
    "..kvk..kwk.kk...",
    "........w.......",
    ".......kwk......",
    "........k.......",
];
pub const NIGHT_PLUME: Sprite = drawn(&NIGHT_PLUME_GRID, PLUME_PAL);
