use super::{Grid, Palette, Sprite, drawn};

const PAL: &Palette = &[
    ('g', 0x268765), ('G', 0x7ed95c), ('y', 0xffea69), ('b', 0x4d9db1),
    ('B', 0x235471), ('s', 0xa58065), ('S', 0xe3c9a1), ('v', 0x7954aa), ('V', 0xb7dffa),
];

const ROOF_FANG_GRID: Grid = [
    "................",
    "....kSSSSssk....",
    "....kSSSsssk....",
    ".....kSSssk.....",
    ".....kSSssk.....",
    "......kSSsk.....",
    "......kSssk.....",
    ".......kSsk.....",
    ".......kSsk.....",
    ".......kSk......",
    ".......ksk......",
    "........k.......",
    "................",
    "......b.........",
    ".....bwb........",
    "......b.........",
];
pub const ROOF_FANG: Sprite = drawn(&ROOF_FANG_GRID, PAL);

const FLOOR_FANG_GRID: Grid = [
    "................",
    "................",
    "......k.........",
    "......ksk.......",
    "......kSk.......",
    "......kSsk......",
    "......kSsk......",
    "......kSssk.....",
    "......kSSsk.....",
    ".....kSSssk.....",
    ".....kSSSsk.....",
    ".....kSSSssk....",
    "....kSSSSssk....",
    "....kSSSSsssk...",
    "....kkkkkkkkk...",
    "................",
];
pub const FLOOR_FANG: Sprite = drawn(&FLOOR_FANG_GRID, PAL);

const LANTERN_VINE_GRID: Grid = [
    "....gggggggg....",
    "....gg...gg.....",
    "....gGG..g......",
    "....gg...gGG....",
    "....g...ggGG....",
    "....gyy..g......",
    "....ywwy.g......",
    "....yyyy.g......",
    "....gyy.gg......",
    "........gyy.....",
    "....gGG.ywwy....",
    "....gg..yyyy....",
    "....g....yy.....",
    "....g...........",
    "....GG..........",
    "................",
];
pub const LANTERN_VINE: Sprite = drawn(&LANTERN_VINE_GRID, PAL);

/// A cluster of singing crystals on a rock, with a note above them.
const CHOIR_CRYSTAL_GRID: Grid = [
    "............y...",
    ".......k....yy..",
    "......kwk...y.y.",
    ".....kwVVk..y...",
    ".....kwVvkyyy...",
    ".....kwVvkyy....",
    ".....kwVvk......",
    "..k..kwbVvk.....",
    ".kwk.kwbVvk.k...",
    ".kwVkkwbVvkkVk..",
    ".kwVvkwbVvkwVvk.",
    ".kwbvkwbVvkwbvk.",
    "..kbvkwbVvkwbvk.",
    ".kssSSSssSSSssk.",
    "..kkkkkkkkkkkk..",
    "................",
];
pub const CHOIR_CRYSTAL: Sprite = drawn(&CHOIR_CRYSTAL_GRID, PAL);

const HUSH_FROND_GRID: Grid = [
    "................",
    "....b......b....",
    "....b..b...b....",
    "....bb.b..bb....",
    ".....b.b.bb.....",
    ".....bbb.b......",
    "......bbbb......",
    ".......b...b....",
    "....b..b..bb....",
    "....bb.b.bb.....",
    ".....bbb.b......",
    "......bbbb......",
    ".......bb.......",
    ".......BB.......",
    "......BBBB......",
    "................",
];
pub const HUSH_FROND: Sprite = drawn(&HUSH_FROND_GRID, PAL);

const PAIL_GRID: Grid = [
    "................",
    ".....kkkkkk.....",
    "....kgGggGgk....",
    "...kgkyggykgk...",
    "...kGGGGGGGGk...",
    "..kkggkkkkggkk..",
    "..kHjjjjjjjjHk..",
    "..kHhhhhhhhhHk..",
    "..kHjwwjjjjjHk..",
    "...kHjwjjjjHk...",
    "...kHjjjjjjHk...",
    "...kHjjjjjjHk...",
    "...kHjjjjjjHk...",
    "....kHHHHHHk....",
    ".....kkkkkk.....",
    "................",
];
pub const PAIL: Sprite = drawn(&PAIL_GRID, PAL);
