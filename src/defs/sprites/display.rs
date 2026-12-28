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
