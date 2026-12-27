//! Inventory sprites for sea items: kelp, dried kelp, brine bulb, diving helm,
//! sea shell, turtle egg and ink sac.
use super::{Grid, Palette};

pub const KELP_PAL: &Palette = &[
    ('d', 0x164a24),
    ('g', 0x267438),
    ('l', 0x489e52),
];

pub const SEA_GRASS_PAL: &Palette = &[
    ('d', 0x125a3c),
    ('g', 0x248c58),
    ('l', 0x52c47e),
];

pub const TURTLE_EGG_PAL: &Palette = &[
    ('s', 0xc8c0a6),
    ('e', 0xede8d4),
    ('p', 0x529258),
];

pub const INK_SAC_PAL: &Palette = &[
    ('d', 0x181024),
    ('m', 0x302048),
    ('l', 0x563c74),
];

pub const DRIED_KELP_PAL: &Palette = &[
    ('d', 0x1d2b18),
    ('g', 0x334828),
    ('l', 0x4e683c),
];

pub const BRINE_BULB_PAL: &Palette = &[
    ('s', 0x1e5658),
    ('c', 0x3ad8c6),
    ('b', 0x8efcf0),
];

pub const DIVING_HELM_PAL: &Palette = &[
    ('c', 0x9c5a28),
    ('C', 0xc97b38),
    ('b', 0xe8a454),
    ('g', 0x52c4d8),
    ('G', 0xa6eef6),
];

pub const KELP: Grid = [
    "........kk......",
    ".......kglk.....",
    "......kdgk......",
    ".....kglk.kk....",
    ".....kdgkkglk...",
    "....kglkkdgk....",
    "....kdgkkglk....",
    "...kglk.kdgk....",
    "...kdgk..kglk...",
    "....kglk.kdgk...",
    "....kdgkkglk....",
    "...kglkkdgk.....",
    "...kdgk.kdgk....",
    "....kdk..kdk....",
    "....kk....kk....",
    "................",
];

pub const DRIED_KELP: Grid = [
    "................",
    "................",
    "....kkkkkkkk....",
    "...kgglgglggk...",
    "..kdgllggllgdk..",
    "..kdggggggggdk..",
    "..kdgllggllgdk..",
    "..kddddddddddk..",
    "..kggllggllggk..",
    "..kdggggggggdk..",
    "..kdgllggllgdk..",
    "..kddddddddddk..",
    "...kggggggggk...",
    "....kkkkkkkk....",
    "................",
    "................",
];

pub const BRINE_BULB: Grid = [
    "................",
    "......kkkk......",
    ".....kcbbck.....",
    "....kcbwwbck....",
    "....kcbwwbck....",
    "....kcbbbbck....",
    ".....kcccck.....",
    "......kssk......",
    ".....ksssk......",
    "......kssk......",
    ".....ksssk......",
    "......kssk......",
    ".....kssssk.....",
    "....kssssssk....",
    ".....kkkkkk.....",
    "................",
];

pub const DIVING_HELM: Grid = [
    "................",
    ".....kkkkkk.....",
    "...kkCCbbCCkk...",
    "..kCCbbbbbbCCk..",
    ".kCCbkkkkkkbCCk.",
    ".kCCkggGGggkCCk.",
    ".kCckgGwwGgkCCk.",
    ".kCckgGwwGgkCCk.",
    ".kCckggGGggkCCk.",
    ".kCcbkkkkkkbCCk.",
    ".kCCccccccccCCk.",
    "..kCCCCCCCCCCk..",
    "..kccCccccCcck..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

pub const TURTLE_EGG: Grid = [
    "................",
    "................",
    "........kkkk....",
    ".......kepeek...",
    "......keweeeek..",
    "......keeeepek..",
    "....kkkkeeesek..",
    "...kepeekeesk...",
    "..keweeeeksk....",
    "..keepeeek......",
    "..keeseeek......",
    "..ksseeesk......",
    "...kssssk.......",
    "....kkkk........",
    "................",
    "................",
];

pub const INK_SAC: Grid = [
    "................",
    "......kkkk......",
    ".....kdmdmk.....",
    "......kddk......",
    ".....kdmmdk.....",
    "....kdmlmmdk....",
    "...kdmllmmdmk...",
    "...kdmllmddmk...",
    "...kdmmmmddmk...",
    "...kdmmddddmk...",
    "...kdddddddmk...",
    "....kddddddk....",
    ".....kddddk.....",
    "......kkkk......",
    "................",
    "................",
];

pub const SEA_GRASS: Grid = [
    "................",
    "........kk......",
    "...kk..klgk.....",
    "..klgk.kdgk..kk.",
    "..kdgk.klgk.klgk",
    "...klgk.kdgkkdgk",
    "...kdgk.klgk.kgk",
    "..klgk.kdgk.klgk",
    "..kdgk.klgk.kdgk",
    "...kgkkdgk..kgk.",
    "...kdgkkgk.kdgk.",
    "..kdgkkdgkkdgk..",
    "..kddkkddkkddk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];
