//! Food, seeds and saplings. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const LOAF_PAL: &Palette = &[('c', 0xd08a3a), ('d', 0xf0c070), ('b', 0xa86228), ('a', 0x6a3a18)];
pub const RAW_MEAT_PAL: &Palette = &[('f', 0xf8dcdc), ('r', 0xe04050), ('R', 0xff8a8a), ('d', 0xa02838), ('b', 0xf0ece0), ('B', 0xc8c0b0)];
pub const WHEAT_PAL: &Palette = &[('a', 0xf0b828), ('A', 0xffe070), ('b', 0xb07818), ('s', 0xc89838), ('t', 0x8a5a20), ('g', 0x4a8a2a), ('G', 0x78b848)];
pub const SEED_PAL: &Palette = &[('a', 0xd8c8a0), ('b', 0x7a6440)];
pub const LEAF_PAL: &Palette = &[('g', 0x3a8a30), ('G', 0x6ac050)];
pub const POD_PAL: &Palette = &[('g', 0x2e7a2a), ('G', 0x5cb048)];
pub const CRISP_PAL: &Palette = &[('c', 0xd8a050), ('f', 0xf07020), ('b', 0xb07830), ('a', 0x7a4a18)];
pub const SALAD_PAL: &Palette = &[('g', 0x3a8a30), ('G', 0x7ad050), ('r', 0xd04030), ('a', 0x7a5028), ('b', 0xb07a40)];
pub const WRAP_PAL: &Palette = &[('c', 0xead49a), ('d', 0xb89a5a), ('f', 0xf0d040), ('g', 0x4aa040), ('r', 0xd04030)];
pub const CAKE_PAL: &Palette = &[('w', 0xfff4d8), ('c', 0xf0b030), ('y', 0xffe080), ('b', 0xb07818), ('o', 0xff8020)];
pub const ROLL_PAL: &Palette = &[('c', 0x8ae8c8), ('b', 0x3a9a80)];
pub const SEARED_PAL: &Palette = &[('f', 0xe8b070), ('R', 0xc07838), ('r', 0x8a4a20), ('d', 0x4a2410)];
pub const ROAST_PAL: &Palette = &[('f', 0xd09050), ('r', 0x8a3a18), ('R', 0xc0602a), ('d', 0x5a2210), ('b', 0xf4f0e6), ('B', 0xc8c0b0)];

pub const LOAF: Grid = [
    "................",
    "................",
    "................",
    ".....kkkkkk.....",
    "...kkcccccckk...",
    "..kccdccdccdck..",
    ".kcccdccdccdcck.",
    ".kbccccccccccbk.",
    ".kbbccccccccbbk.",
    ".kabbbbbbbbbbak.",
    "..kaaaaaaaaaak..",
    "...kkkkkkkkkk...",
    "................",
    "................",
    "................",
    "................",
];

pub const CHOP: Grid = [
    "................",
    "....kkkkkk......",
    "..kkffffffkk....",
    ".kffrrrrrrffk...",
    "kfrrRRrrrrrrfk..",
    "kfrRRrrrrdrrrfk.",
    "kfrRrrrrrrddrfk.",
    "kfrrrrrrrrrdrfk.",
    ".kfrrrdrrrrrfk..",
    "..kffrrrrrdffk..",
    "...kkffffffbbk..",
    ".....kkkkkkbBbkk",
    "...........kbBBb",
    "..........kbBBbk",
    "...........kbbk.",
    "............kk..",
];

pub const FISH: Grid = [
    "................",
    "................",
    "................",
    ".......kk.......",
    ".....kk22kk..kk.",
    "...kk333332kk22k",
    "..k3344444332223",
    ".k3k44444443323k",
    ".k344444443332kk",
    "..k2333333322223",
    "...kk222222kk22k",
    ".....k22kkk..kk.",
    "......kk........",
    "................",
    "................",
    "................",
];

pub const SEARED_FISH: Grid = [
    "................",
    "................",
    "................",
    ".......kk.......",
    ".....kkrrkk..kk.",
    "...kkRRRRRrkkrrk",
    "..kRRfdfffdRrrrR",
    ".kRkfdfffdfRRrRk",
    ".kRfdfffdfRRRrkk",
    "..krRRRdRRRrrrrR",
    "...kkrrrrrrkkrrk",
    ".....krrkkk..kk.",
    "......kk........",
    "................",
    "................",
    "................",
];

pub const SHEAF: Grid = [
    "....k.k.k.k.....",
    "...kAkAkAkAk....",
    "..kAaAaAaAaAk...",
    "..kaAaAaAaAak...",
    ".kAaAaAaAaAaAk..",
    ".kaAaAaAaAaAak..",
    "..kaAaAaAaAak...",
    "...ksAsAsAsk....",
    "....ksssssk.....",
    "....ktttttk.....",
    "....ksssssk.....",
    "...ksssssssk....",
    "..ksskssskssk...",
    ".ksskkskskkssk..",
    "..kk..k.k..kk...",
    "................",
];

pub const SEEDS: Grid = [
    "................",
    "....k...........",
    "...k3k.....k....",
    "..k342k...k3k...",
    "..k3a2k..k342k..",
    "...k2k...k3a2k..",
    "....k..k..k2k...",
    "......k3k..k....",
    ".....k342k......",
    "..k..k3a2k..k...",
    ".k3k..k2k..k3k..",
    "k342k..k..k342k.",
    "k3a2k.....k3a2k.",
    ".k2k.......k2k..",
    "..k.........k...",
    "................",
];

pub const SAPLING: Grid = [
    "................",
    "......kkk.......",
    "....kk344kk.....",
    "...k3344433k....",
    "..k334443333k...",
    ".k33443343343k..",
    "..k3333hH333k...",
    "...k22khHk22k...",
    "....kkkhHkkk....",
    "......khHk......",
    ".....khhHHk.....",
    "....khkhHkhk....",
    ".....k.kk.k.....",
    "................",
    "................",
    "................",
];

pub const PINE_SAPLING: Grid = [
    ".......k........",
    "......k3k.......",
    ".....k343k......",
    "....k34443k.....",
    ".....k343k......",
    "....k34443k.....",
    "...k3444443k....",
    "....k34443k.....",
    "...k3444443k....",
    "..k344444443k...",
    "...kkkkhHkkk....",
    "......khHk......",
    ".....khhHHk.....",
    "......kkkk......",
    "................",
    "................",
];

pub const BULB: Grid = [
    ".....k...k......",
    "....kgk.kgk.....",
    "...kgGgkgGgk....",
    "....kgGgGgk.....",
    ".....kgGgk......",
    ".....k343k......",
    "....k34433k.....",
    "...k3433332k....",
    "...k3333332k....",
    "...k3333322k....",
    "....k33322k.....",
    ".....k322k......",
    "......k2k.......",
    "......k2k.......",
    ".......k........",
    "................",
];

pub const POD: Grid = [
    "................",
    "..........kk....",
    ".........kggk...",
    ".......kkGGgk...",
    ".....kkGGg43k...",
    "....kGGg4w32k...",
    "...kGg4w32gGk...",
    "..kGg3432gGGk...",
    ".kGg4w32gGGk....",
    ".kg3432gGGk.....",
    ".kgg22gGGk......",
    "..kgGGGGk.......",
    "..kggggk........",
    "...kkkk.........",
    "................",
    "................",
];

pub const PEAR: Grid = [
    "........k.......",
    ".......khkk.....",
    ".......khggk....",
    "......k343k.....",
    ".....k34443k....",
    ".....k34433k....",
    "....k3443333k...",
    "...k344433332k..",
    "..k34443333332k.",
    "..k34433333322k.",
    "..k33333333222k.",
    "...k23333222kk..",
    "....k222222k....",
    ".....kkkkkk.....",
    "................",
    "................",
];

pub const PIE: Grid = [
    "................",
    "................",
    "................",
    "....kkkkkkkk....",
    "..kkcbcbcbcbkk..",
    ".kccffcffcffcck.",
    "kcfcffcffcffcfck",
    "kcccccccccccccck",
    "kcffcffcffcffcck",
    ".kcccccccccccck.",
    "kbbbbbbbbbbbbbbk",
    ".kbbbbbbbbbbbbk.",
    "..kaaaaaaaaaak..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

pub const SALAD: Grid = [
    "................",
    "................",
    "................",
    ".....k..k.k.....",
    "....kGkkGkGk....",
    "...kgGgGgGgGk...",
    "..kgGgrgGgGggk..",
    ".kbbgGgGgGgGbbk.",
    ".kabbbbbbbbbbak.",
    "..kabbbbbbbbak..",
    "...kaabbbbaak...",
    "....kaaaaaak....",
    ".....kkkkkk.....",
    "................",
    "................",
    "................",
];

pub const WRAP: Grid = [
    "................",
    "................",
    "................",
    "...kkkkkkkkkk...",
    "..kccccccccgrk..",
    ".kcdccccccgfrgk.",
    "kcccdcccccrfgfrk",
    "kccccdccccgrfgrk",
    "kcccccdcccfgrfgk",
    ".kccccccccgfrgk.",
    "..kddddddddrgk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
    "................",
    "................",
];

pub const CAKE: Grid = [
    "................",
    "................",
    "...k...k...k....",
    "..kokkkokkkokk..",
    ".kwwwwwwwwwwwwk.",
    ".kwwwwwwwwwwwwk.",
    ".kcwcwcwcwcwcck.",
    ".kcccccccccccck.",
    ".kyyyyyyyyyyyyk.",
    ".kcccccccccccck.",
    ".kbbbbbbbbbbbbk.",
    "..kkkkkkkkkkkk..",
    "................",
    "................",
    "................",
    "................",
];

pub const SWIRL: Grid = [
    "................",
    "................",
    ".....kkkkkk.....",
    "....kcccccck....",
    "...kcbbbbbbck...",
    "..kcbccccccbck..",
    "..kcbcbbbbcbck..",
    "..kcbcbccbcbck..",
    "..kcbcbcbbcbck..",
    "..kcbcbccccbck..",
    "..kcbcbbbbbbck..",
    "...kcccccccck...",
    "....kkkkkkkk....",
    "................",
    "................",
    "................",
];
