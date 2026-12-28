//! Frames, stands and pots. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};

pub const FRAME_PAL: &Palette = &[('d', 0x5a3452), ('D', 0x7a4a70), ('g', 0x3aa8d8), ('G', 0xb8f0ff)];

/// A wooden hexagon frame with a felt back and a gem shown in it.
pub const HEX_FRAME: Grid = [
    "................",
    "......kkkk......",
    "....kkjjjjkk....",
    "..kkjHHHHHHjkk..",
    ".kjHHkkkkkkHHjk.",
    ".kjHkDDDDDDkHjk.",
    ".kjHkDdggdDkHjk.",
    ".kjHkdgGGgdkHjk.",
    ".kjHkdgGggdkHjk.",
    ".kjHkddggddkHjk.",
    ".kjHkddddddkHjk.",
    ".khHHkkkkkkHHhk.",
    "..kkhHHHHHHhkk..",
    "....kkhhhhkk....",
    "......kkkk......",
    "................",
];

pub const STAND_PAL: &Palette = &[('i', 0x8a96a4), ('I', 0xd4dce6), ('s', 0x707078), ('S', 0xa8a8b0)];

/// A wooden figure on a stone foot, wearing an iron helm and cuirass.
pub const GEAR_STAND: Grid = [
    "......kkkk......",
    ".....kIIIIk.....",
    ".....kiIIik.....",
    ".....kjHHjk.....",
    "......kjjk......",
    "..kkkkkkkkkkkk..",
    ".kjkiIIIIIIkjk..",
    ".kjkiIiiiIikjk..",
    ".kHkiiiiiiikHk..",
    ".kHkkiiiiikkHk..",
    ".kkk.kjHjk.kkk..",
    "......kHk.......",
    "......kHk.......",
    "....kkkhkkk.....",
    "...kSSSSSSSk....",
    "...kkkkkkkkk....",
];

pub const POT_PAL: &Palette = &[('c', 0x8a3e24), ('C', 0xc0603a), ('L', 0xe8956a), ('g', 0x3c8a34), ('G', 0x7ccc58), ('y', 0xe8b020), ('Y', 0xfff07a)];

/// A clay pot with a yellow flower in it.
pub const BLOOM_POT: Grid = [
    "......kkkk......",
    ".....kYyyYk.....",
    "....kYyYYyYk....",
    ".....kYyyYk.....",
    "......kggk......",
    ".......gg.......",
    "..kkk..gg..kkk..",
    ".kGGgk.gg.kgGGk.",
    "..kgGgkggkgGgk..",
    "...kkggggggkk...",
    ".kkkkkkkkkkkkkk.",
    ".kLLLLLLLLLLLLk.",
    "..kCCCCCCCCCCk..",
    "..kCCCCCCCCCck..",
    "...kcccccccck...",
    "...kkkkkkkkkk...",
];
