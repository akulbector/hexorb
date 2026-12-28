//! The farglass, daywheel, homeneedle, carrysack, haul crate and
//! kinchest. The daywheel and homeneedle also have a bare face that the
//! hotbar draws its live reading on (`game::dials`).
use super::{Grid, Palette};

pub const FARGLASS_PAL: &Palette = &[('c', 0xe8c060), ('b', 0x9a6a20), ('g', 0x8fd8ee), ('l', 0x6a3a1a)];
pub const DAYWHEEL_PAL: &Palette = &[('c', 0xf0c860), ('b', 0xa07828), ('s', 0x8cc8f0), ('n', 0x3a5a30), ('y', 0xffe040), ('m', 0xe8e8f0)];
pub const HOMENEEDLE_PAL: &Palette = &[('i', 0xc8ccd4), ('I', 0x7c8088), ('f', 0xf0ead8), ('r', 0xe03030), ('d', 0x30343c)];
pub const SACK_PAL: &Palette = &[('l', 0xb27840), ('L', 0x7e4e24), ('t', 0xe0c890), ('d', 0x5e3418)];
pub const HAUL_PAL: &Palette = &[('L', 0x4e2a12), ('g', 0xe0b040)];
pub const KIN_PAL: &Palette = &[('t', 0x6a9ca0), ('T', 0x3e6a70), ('d', 0x24403f), ('y', 0xfac72e), ('s', 0x52adfa), ('r', 0xf03d6b), ('g', 0xe0b040)];

pub const FARGLASS: Grid = [
    "................",
    "............kkk.",
    "...........kgwgk",
    "..........kbggbk",
    ".........kccbbk.",
    "........kcccbk..",
    ".......kcccbk...",
    "......kllcbk....",
    ".....kcllbk.....",
    "....kcccbk......",
    "...kccbbk.......",
    "..kccbk.........",
    ".kcbbk..........",
    "kccbk...........",
    "kbbk............",
    ".kk.............",
];

/// The daywheel's face with no sun or moon on it.
pub const DAYWHEEL_FACE: Grid = [
    "................",
    ".....kkkkkk.....",
    "...kkcccccckk...",
    "..kkcssssssckk..",
    "..kcssssssssbk..",
    ".kcssssssssssbk.",
    ".kcssssssssssbk.",
    ".kcssssssssssbk.",
    ".kcnnnnnnnnnnbk.",
    ".kcnnnnnnnnnnbk.",
    ".kcnnnnnnnnnnbk.",
    "..kcnnnnnnnnbk..",
    "..kkbnnnnnnbkk..",
    "...kkbbbbbbkk...",
    ".....kkkkkk.....",
    "................",
];

/// The daywheel at noon: the sun at the top of the sky half, the moon
/// at the bottom of the ground half.
pub const DAYWHEEL: Grid = [
    "................",
    ".....kkkkkk.....",
    "...kkcccccckk...",
    "..kkcssyyssckk..",
    "..kcsssyysssbk..",
    ".kcssssssssssbk.",
    ".kcssssssssssbk.",
    ".kcssssssssssbk.",
    ".kcnnnnnnnnnnbk.",
    ".kcnnnnnnnnnnbk.",
    ".kcnnnnnnnnnnbk.",
    "..kcnnnmmnnnbk..",
    "..kkbnnmmnnbkk..",
    "...kkbbbbbbkk...",
    ".....kkkkkk.....",
    "................",
];

/// The homeneedle's case and face with no needle.
pub const HOMENEEDLE_FACE: Grid = [
    "................",
    "....kkkkkkkk....",
    "...kiiiiiiiik...",
    "..kkiffffffikk..",
    "..kiffffffffik..",
    ".kiiffffffffiik.",
    ".kiffffffffffik.",
    "kiffffffffffffik",
    "kIffffffffffffIk",
    ".kIffffffffffIk.",
    ".kIIffffffffIIk.",
    "..kIffffffffIk..",
    "..kkIffffffIkk..",
    "...kIIIIIIIIk...",
    "....kkkkkkkk....",
    "................",
];

/// The homeneedle with its red tip pointing straight ahead.
pub const HOMENEEDLE: Grid = [
    "................",
    "....kkkkkkkk....",
    "...kiiiiiiiik...",
    "..kkiffrrffikk..",
    "..kifffrrfffik..",
    ".kiifffrrfffiik.",
    ".kiffffrrffffik.",
    "kifffffrrfffffik",
    "kIfffffddfffffIk",
    ".kIffffddffffIk.",
    ".kIIfffddfffIIk.",
    "..kIfffddfffIk..",
    "..kkIffddffIkk..",
    "...kIIIIIIIIk...",
    "....kkkkkkkk....",
    "................",
];

pub const CARRYSACK: Grid = [
    "................",
    "......kkkk......",
    ".....kLllLk.....",
    "......kttk......",
    ".....kllllk.....",
    "....klllllLk....",
    "...kllllllLLk...",
    "..kllllllllLLk..",
    "..klllldlllLLk..",
    ".klllllllllLLLk.",
    ".kllllldllllLLk.",
    ".kllllllllllLLk.",
    ".kLlllllllllLLk.",
    "..kLLlllllLLLk..",
    "...kkLLLLLLkk...",
    ".....kkkkkk.....",
];

pub const HAUL_CRATE: Grid = [
    "................",
    "......kkkk......",
    ".....kk..kk.....",
    ".kkkkkkkkkkkkkk.",
    ".kjjjLLjjjjLLjk.",
    ".kHHHLLHHHHLLHk.",
    ".khhhLLhhhhLLhk.",
    ".kkkkLLkkkkLLkk.",
    ".kjjjggjjjjggjk.",
    ".kHHHLLHHHHLLHk.",
    ".khhhLLhhhhLLhk.",
    ".kkkkLLkkkkLLkk.",
    ".kjjjLLjjjjLLjk.",
    ".kHHHLLHHHHLLHk.",
    ".kkkkkkkkkkkkkk.",
    "................",
];

pub const KINCHEST: Grid = [
    "................",
    "................",
    ".kkkkkkkkkkkkkk.",
    ".kttttttttttttk.",
    ".kTTTTTTTTTTTTk.",
    ".kTTTTTTTTTTTTk.",
    ".kkkkkkkkkkkkkk.",
    ".kTyyTTssTTrrTk.",
    ".kTyyTTssTTrrTk.",
    ".kTTTTTTTTTTTTk.",
    ".kTTTTTggTTTTTk.",
    ".kddddddddddddk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "..kk........kk..",
    "................",
];
