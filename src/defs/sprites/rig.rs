//! Rigpoles, rigplanks, the hexcanvas and the firering.
use super::{Grid, Palette};

pub const RIG_PAL: &Palette = &[('r', 0xd8c890), ('R', 0x9a8a58)];
pub const CANVAS_PAL: &Palette = &[('c', 0x8cc8f0), ('y', 0xf6d34a), ('g', 0x4f9f3a), ('d', 0x2b5a26), ('b', 0x2f6fb8), ('t', 0xc8a060)];
pub const FIRERING_PAL: &Palette = &[('y', 0xffe070), ('o', 0xff9a30), ('r', 0xe04a1a), ('s', 0x9a9aa0), ('S', 0x5e5e66)];

pub const RIGPOLE: Grid = [
    "......kkkk......",
    "......kjHk......",
    "......kjHk......",
    ".....krrrRk.....",
    "......kjHk......",
    "......kjHk......",
    "......kjHk......",
    "......kjHk......",
    ".....krrrRk.....",
    "......kjHk......",
    "......kjHk......",
    "......kjHk......",
    "......kjHk......",
    ".....krrrRk.....",
    ".....kkjHkk.....",
    "....kkkkkkkk....",
];

pub const RIGPLANK: Grid = [
    "................",
    "..kkk...........",
    "..kjk...........",
    "..kjk...........",
    "..kjk...........",
    "..kjkkkkkkkkkkk.",
    "..kjjjjjjjjjjjjk",
    "..kjHjjjjHjjjjjk",
    "..kjjjjjjjjjHjjk",
    "..kjkkkkkkkkkkkk",
    "..kjHHHHHHHHHHHk",
    "..kjkkkkkkkkkkk.",
    "..kjk...........",
    "..kjk...........",
    "..kjk...........",
    "..kkk...........",
];

pub const HEXCANVAS: Grid = [
    "................",
    ".kkkkkkkkkkkkkk.",
    ".kHHHHHHHHHHHHk.",
    ".kHccccccccyyHk.",
    ".kHcccccccyyyHk.",
    ".kHcccccccccyHk.",
    ".kHccgggcccccHk.",
    ".kHcgggggccbbHk.",
    ".kHgggggggbbbHk.",
    ".kHggdggggbbbHk.",
    ".kHgggggdgbbbHk.",
    ".kHttttttttttHk.",
    ".kHHHHHHHHHHHHk.",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
];

pub const FIRERING: Grid = [
    "................",
    ".......y........",
    "......yoy.......",
    "......ooy...y...",
    ".....yoroy.yo...",
    "....yorrroyoy...",
    "....oorwrroo....",
    "...yorrwwrroy...",
    "....orrwwrro....",
    "..hhHorrrroHhh..",
    "...hHHhooHHhh...",
    ".sSssHHhhHHssSs.",
    "sSsSsssSssSssSsS",
    ".SsSsSSsSsSSsSs.",
    "..SSSSSSSSSSSS..",
    "................",
];
