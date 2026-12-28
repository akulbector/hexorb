//! Pictures of the Quakeback's tusk and the pick made from it.

use super::{Grid, Palette};

/// A curved ivory tusk rising from a glowing root.
pub const TUSK: Grid = [
    "................",
    "............kk..",
    "...........kwik.",
    "..........kwiIk.",
    "..........kiIk..",
    ".........kwiIk..",
    ".........kiIdk..",
    "........kwiIk...",
    "........kiIdk...",
    ".......kwiIdk...",
    "......kwiiIk....",
    ".....kwiiIdk....",
    "....kroyyork....",
    "...kroyyoork....",
    "...krrooork.....",
    "....kkkkkk......",
];

/// A pick whose head is a tusk, bound to a dark stone handle with
/// glowing seams.
pub const QUAKEPICK: Grid = [
    ".....kkkk.......",
    "....kiiiwk......",
    "...kiwwwwikk....",
    "..kiIkkkiwwik...",
    "..kIk...kyoiik..",
    "...k....koBiwik.",
    ".......kBbkkiwik",
    "......kBbk..kiwk",
    ".....kBok...kiik",
    "....kBbk....kIik",
    "...kBbk......kIk",
    "..kBok........k.",
    ".kBbk...........",
    "kBbk............",
    ".kk.............",
    "................",
];

pub const QUAKE_PAL: &Palette = &[
    ('i', 0xeadfc4),
    ('I', 0xbcaa86),
    ('d', 0x7e6d52),
    ('o', 0xf07422),
    ('y', 0xffd25a),
    ('r', 0x8a2c12),
    ('b', 0x34292a),
    ('B', 0x5c4a46),
];
pub const LIT_STONE: Grid = [
    ".......y........",
    ".....o...o......",
    "....kkkykkk.....",
    "..kkBByyyBBkk...",
    ".kkBBoywyyoBBkk.",
    "kBBBooyyyooBBBk.",
    "kbBBBooyoBBBbbk.",
    "kbbbBBByBBbbbrk.",
    "kBrbbbbybbbrrbk.",
    "kBBrobbybborbbk.",
    "kBBBroyyyorbbbk.",
    "kBBBBbyyybbbbbk.",
    "kBBBBbbybbbbbbk.",
    ".kkBBbbybbbbkk..",
    "...kkbbybbkk....",
    ".....kkkkk......",
];
