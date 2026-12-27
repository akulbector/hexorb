//! Things used on creatures: name tags, leads and saddles. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const TACK_PAL: &Palette = &[
    ('a', 0xa88a58), ('b', 0xdcc290), ('c', 0xf0e2bc), // card
    ('r', 0xb0563a), ('s', 0x7a3622), // cord
    ('g', 0xc87a3c), // copper eyelet
];

pub const NAME_TAG: Grid = [
    "................",
    ".r..............",
    "..r.............",
    "..r.............",
    "...r..kkkk......",
    "...r.kbbcck.....",
    "....rkbgggbk....",
    "....kbg..gcbk...",
    "...kbbbgggbcbk..",
    "..kbbaaabbbbcbk.",
    "..kbbbbbbbbbbbk.",
    "..kbaaaaaaabbbk.",
    "..kbbbbbbbbbbbk.",
    "..kbaaaaabbbbbk.",
    "..kabbbbbbbbbak.",
    "...kkkkkkkkkkk..",
];

pub const LEAD: Grid = [
    "................",
    "......kkkk......",
    ".....krrrrk.....",
    "....krsk.ksr....",
    "....krk...kr....",
    "....krk...krk...",
    ".....krk.krsk...",
    "......krrrsk....",
    ".......krsk.....",
    "......krsk......",
    ".....krsk.......",
    "....krsk........",
    "...kggk.........",
    "..kgwgk.........",
    "..kggk..........",
    "...kk...........",
];
