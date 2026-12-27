//! Terrain and Cinderdeep item sprites that need clearer silhouettes than a
//! plain column: tilled soil, seam lamp, wellstone, scald vent, ash reeds and
//! frostpine needles. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};

pub const DRY_FURROW_PAL: &Palette = &[
    ('l', 0x7c6248),
    ('m', 0x6b533c),
    ('a', 0x302317),
    ('b', 0x624c37),
    ('c', 0x54402d),
    ('d', 0x453424),
    ('e', 0x38291c),
    ('p', 0x70665c),
];
pub const WET_FURROW_PAL: &Palette = &[
    ('l', 0x563c28),
    ('m', 0x422d1d),
    ('a', 0x1a1009),
    ('b', 0x483120),
    ('c', 0x362417),
    ('d', 0x261910),
    ('e', 0x180f09),
    ('p', 0x58504a),
];
pub const SEAM_LAMP_PAL: &Palette = &[
    ('a', 0x2c2426),
    ('b', 0x524648),
    ('o', 0xff9a28),
    ('y', 0xffd258),
    ('W', 0xfffce0),
];
pub const WELLSTONE_PAL: &Palette = &[
    ('a', 0x2c383c),
    ('b', 0x4c5e64),
    ('c', 0x788e96),
    ('d', 0x090e14),
];
pub const SCALD_VENT_PAL: &Palette = &[
    ('a', 0x2c3036),
    ('b', 0x525862),
    ('c', 0x7a828e),
    ('o', 0xf05818),
    ('y', 0xffd048),
    ('s', 0xd8e2ea),
    ('t', 0x8ea0ae),
];
pub const ASH_REED_PAL: &Palette = &[
    ('d', 0x545e50),
    ('s', 0x7c8a72),
    ('b', 0xa8b29e),
    ('B', 0xd8dcd0),
];
pub const PINE_SPRIG_PAL: &Palette = &[
    ('g', 0x266242),
    ('f', 0xc8e8f4),
];

pub const FURROW: Grid = [
    "................",
    "..kkkkkkkkkkkk..",
    ".kmbclmmlbclmbk.",
    ".kdaaaaaaaaaadk.",
    ".kcbmllmbpblmck.",
    ".klmcbmllmcbmlk.",
    ".kdaaaaaaaaaadk.",
    ".kmbcblmclmbcbk.",
    ".kclmbpmllmcbmk.",
    ".kdaaaaaaaaaadk.",
    ".kmblmcbmllmcbk.",
    ".kcbmllmbcbmlck.",
    ".kdaaaaaaaaaadk.",
    ".kmbclmpblmcbmk.",
    "..kkkkkkkkkkkk..",
    "................",
];

pub const SEAM_LAMP: Grid = [
    "................",
    "....kkkkkkkk....",
    "..kkbbbbbbbbkk..",
    ".kbaaaaaaaaaabk.",
    "..kbyyoooooybk..",
    "..kbyywwwwyybk..",
    "..kbywwWWwwybk..",
    "..kbywwWWwwybk..",
    "..kbyywwwwyybk..",
    "..kbyyoooooybk..",
    ".kbaaaaaaaaaabk.",
    ".kbbbbbbbbbbbbk.",
    "..kkbbbbbbbbkk..",
    "....kkkkkkkk....",
    "................",
    "................",
];

pub const WELLSTONE: Grid = [
    "................",
    "................",
    "....kkkkkkkk....",
    "..kkccbccbcckk..",
    ".kcbbaakkaabbck.",
    "kcbaakddddkaabck",
    "kcbakddddddkabck",
    "kcbaakddddkaabck",
    "kbbbaakkkkaabbbk",
    "kbbccbbccbbccbbk",
    "kbbabbabbabbabbk",
    ".kbaabbbbaabbak.",
    "..kkaaaaaaaakk..",
    "....kkkkkkkk....",
    "................",
    "................",
];

pub const SCALD_VENT: Grid = [
    "....ts....st....",
    "...twst..stwt...",
    "....tswttwst....",
    ".....ttwwtt.....",
    "......twwt..st..",
    "....ts.tt..twt..",
    ".....tt.kk..tt..",
    "....kkkoookkk...",
    "...kcbboyybcck..",
    "..kcbaboyobabck.",
    ".kcbabbboobbbabk",
    "kbbabbbcbbbabbak",
    "kbaabbbabbbbaabk",
    "kaaaaaaaaaaaaaak",
    ".kkkkkkkkkkkkkk.",
    "................",
];

pub const ASH_REED: Grid = [
    ".......k........",
    "......kBk.......",
    "..k...kBk...k...",
    ".kBk..kBk..kBk..",
    ".kBk..ksk..kBk..",
    ".kBk..ksk..kBk..",
    "..ksk.ksk..ksk..",
    "..ksk.ksk.ksk.k.",
    "k.ksk.ksk.kskksk",
    "ksksk.ksk.ksksk.",
    ".kssk.ksk.kssk..",
    "..ksk.ksk.ksk...",
    "..ksk.ksk.ksk...",
    "..ksk.ksk.ksk...",
    "..kdk.kdk.kdk...",
    "...k...k...k....",
];

pub const PINE_SPRIG: Grid = [
    "..........k..k..",
    "........kfk.kfk.",
    ".....k..kgfkkgfk",
    "....kfk.kggkggk.",
    "..k.kgfkkggkggk.",
    ".kfkkgggkggkfk..",
    ".kgfkggHggkggfk.",
    "..kggkHjggkggk..",
    "..kggHjgkkggfk..",
    ".kfkgHjgkgggk...",
    ".kggHjgkkggk....",
    "..kHjgk.kfk.....",
    ".kHjgkk.........",
    ".kHjk...........",
    "..kk............",
    "................",
];
