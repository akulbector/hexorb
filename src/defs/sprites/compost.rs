//! The compost bin. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};

pub const COMPOST_BIN_PAL: &Palette = &[('g', 0x3c7a2a), ('G', 0x74b84a), ('y', 0xd8c040), ('d', 0x4a3220), ('c', 0x6a4a2c)];

/// A wooden bin of upright slats heaped with leaves and soil.
pub const COMPOST_BIN: Grid = [
    "................",
    "......kkk.......",
    "....kkGGgkk.....",
    "...kGGgGydGk....",
    "..kgGcgGGgcGk...",
    ".kkkkkkkkkkkkkk.",
    ".kjjjjjjjjjjjjk.",
    ".kHkjHkjHkjHkHk.",
    ".kHkjHkjHkjHkHk.",
    ".kHkjHkjHkjHkHk.",
    ".khhhhhhhhhhhhk.",
    ".kHkjHkjHkjHkHk.",
    ".kHkjHkjHkjHkHk.",
    ".khkHhkHhkHhkhk.",
    ".kkkkkkkkkkkkkk.",
    "................",
];
