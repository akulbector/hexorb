//! Builder's blocks in the dye colours, combwicks and hangchains. The dyed
//! grids use the shade characters, so one grid serves every dye.
use super::{Grid, Palette};

pub const COMBWICK_PAL: &Palette = &[('o', 0xff9a30), ('y', 0xffe070), ('c', 0xf4dc90), ('b', 0xc8a860), ('p', 0x2a1c12), ('m', 0xb87040), ('M', 0x7a4420)];
pub const CHAIN_PAL: &Palette = &[('a', 0x5a5a64), ('b', 0x9a9aa4)];

pub const TINTGLASS: Grid = [
    ".kkkkkkkkkkkkkk.",
    "k22222222222222k",
    "k23333333333332k",
    "k23443333333332k",
    "k23433333334332k",
    "k23333333334332k",
    "k23333333343332k",
    "k23333333433332k",
    "k23333333333332k",
    "k23343333333332k",
    "k23433333333432k",
    "k24333333333432k",
    "k23333333334332k",
    "k23333333333332k",
    "k22222222222222k",
    ".kkkkkkkkkkkkkk.",
];

pub const SHEERPANE: Grid = [
    "....kkkkkkkk....",
    "....k222222kk...",
    "....k233332k1k..",
    "....k234332k1k..",
    "....k243332k1k..",
    "....k233432k1k..",
    "....k233342k1k..",
    "....k233332k1k..",
    "....k234332k1k..",
    "....k243332k1k..",
    "....k233432k1k..",
    "....k233342k1k..",
    "....k233332k1k..",
    "....k222222k1k..",
    "....kkkkkkkk1k..",
    ".....kkkkkkkkk..",
];

pub const SILTMIX: Grid = [
    "................",
    "................",
    "................",
    "......3.........",
    ".........4.2....",
    "....4...3.......",
    "......k43k......",
    ".....k4342kk....",
    "....k3443332k...",
    "...k433234232k..",
    ".k34332433322kk.",
    "433324232322321.",
    "2323232322222121",
    "112121111121121.",
    "....2..3.....1..",
    "................",
];

pub const FLOORWEAVE: Grid = [
    "................",
    "................",
    "................",
    "................",
    "..kkkkkkkkkkkk..",
    "wwk4444444444kww",
    "..k4222222224k..",
    "wwk4233333324kww",
    "..k4231111324k..",
    "wwk4233333324kww",
    "..k4222222224k..",
    "wwk4444444444kww",
    "..kkkkkkkkkkkk..",
    "................",
    "................",
    "................",
];

pub const DYED_BED: Grid = [
    "................",
    "................",
    "................",
    ".k..............",
    "khk.............",
    "khkkkkkkkkkkkkk.",
    "khwwww333333333k",
    "khwwww333333333k",
    "kh2222222222222k",
    "khjjjjjjjjjjjjjk",
    "khhkkkkkkkkkkhk.",
    "khk.........khk.",
    ".k...........k..",
    "................",
    "................",
    "................",
];

pub const COMBWICK: Grid = [
    "................",
    ".......k........",
    "......kok.......",
    ".....koyok......",
    ".....kywyk......",
    "......kyk.......",
    ".......p........",
    ".....kkpkkk.....",
    ".....kwcccbk....",
    ".....kccccbk....",
    ".....kccccbk....",
    ".....kccccbk....",
    ".....kccccbk....",
    "..kkkkkkkkkkkk..",
    "..kmmmmmmmmmMk..",
    "...kkkkkkkkkk...",
];

pub const HANGCHAIN: Grid = [
    "......kkkk......",
    ".....kkbbkk.....",
    "....kbaaaabk....",
    "....kak..kak....",
    "....kak..kak....",
    "....kbaaaabk....",
    ".....kkbbkk.....",
    "......kbak......",
    "......kbak......",
    ".....kkbbkk.....",
    "....kbaaaabk....",
    "....kak..kak....",
    "....kak..kak....",
    "....kbaaaabk....",
    ".....kkbbkk.....",
    "......kkkk......",
];
