//! 16x16 icons for the Reel box and the 8 collectible music reels.
//! Each reel has its own silhouette and centre emblem so pieces stay
//! recognizable without relying on colour alone.

use super::{drawn, Grid, Palette, Sprite};

const BOX_PAL: &Palette = &[
    ('w', 0x5c3720), // dark walnut
    ('W', 0x7d4c2c), // mid walnut
    ('l', 0xa26b42), // light trim
    ('b', 0xd6a648), // brass
    ('B', 0xf0cc74), // bright brass
    ('d', 0x1e181a), // reel slot
    ('g', 0x4ee6c0), // glowing reel accent
];

pub const REEL_BOX: Grid = [
    "....kkkkkkkk....",
    "...kbbbbbbbbk...",
    "..kbBddddddBbk..",
    "..kbddggggddbk..",
    ".kbbbbbbbbbbbbk.",
    ".kllllllllllllk.",
    ".klWWWWWWWWWWlk.",
    ".klWkkddddkkWlk.",
    ".klWkddbbddkWlk.",
    ".klWkdbBBbdkWlk.",
    ".klWkddbbddkWlk.",
    ".klWkkddddkkWlk.",
    ".klWWWWWWWWWWlk.",
    ".kwwwwwwwwwwwwk.",
    "..kkbbbbbbbbkk..",
    "....kkkkkkkk....",
];

// 0: Horizon (round brass reel with sun rays above a horizon bar)
const HORIZON_PAL: &Palette = &[
    ('r', 0xc89238), ('R', 0xf0c864), ('d', 0x42301e), ('s', 0xffe488), ('b', 0x5c90c8),
];
const REEL_HORIZON_GRID: Grid = [
    "....kkkkkkkk....",
    "..kkRRRRRRRRkk..",
    ".kRRddddddddRRk.",
    ".kRdddsddsdddRk.",
    "kRddddsddsddddRk",
    "kRddsdssssdsddRk",
    "kRdddssssssdddRk",
    "kRddssssssssddRk",
    "kRrrrrrrrrrrrrRk",
    "kRddbbbbbbbbddRk",
    "kRddddbbbbddddRk",
    "kRddddddddddddRk",
    ".kRddddddddddRk.",
    ".krrddddddddrrk.",
    "..kkrrrrrrrrkk..",
    "....kkkkkkkk....",
];

// 1: Sunlit Plains (octagonal wooden reel with curved twin leaves)
const PLAINS_PAL: &Palette = &[
    ('r', 0x6c4c2a), ('R', 0x9c7244), ('d', 0x263222), ('g', 0x4ea846), ('G', 0x8ce068),
];
const REEL_PLAINS_GRID: Grid = [
    "...kkkkkkkkkk...",
    "..kRRRRRRRRRRk..",
    ".kRRddddddddRRk.",
    "kRRddddGddGddRRk",
    "kRddddGGddGGddRk",
    "kRdddGGGddGGGdRk",
    "kRdddGGgddgGGdRk",
    "kRddddggddggddRk",
    "kRdddddggggdddRk",
    "kRddddddggddddRk",
    "kRdddddgddgdddRk",
    "kRddddgdddddddRk",
    "krrddddddddddrrk",
    ".krrddddddddrrk.",
    "..krrrrrrrrrrk..",
    "...kkkkkkkkkk...",
];

// 2: Starlight Drift (notched midnight-blue reel with crescent moon + star)
const STARLIGHT_PAL: &Palette = &[
    ('r', 0x2a3b68), ('R', 0x4d68a8), ('d', 0x11172a), ('m', 0xe8eefc), ('y', 0xffdf72),
];
const REEL_STARLIGHT_GRID: Grid = [
    "....kk.kk.kk....",
    "..kkRRRRRRRRkk..",
    ".kRRddddddddRRk.",
    ".kRddddmmmddddRk",
    "kRdddmmmdddyddRk",
    "kRdddmmmdddyyyRk",
    "kRdddmmddddyddRk",
    "kRdddmmmddddddRk",
    "kRdddmmmmdddddRk",
    "kRddddmmmmddddRk",
    "kRdddddmmmddddRk",
    "kRddddddddddddRk",
    ".kRddddddddddRk.",
    ".krrddddddddrrk.",
    "..kkrrrrrrrrkk..",
    "....kk.kk.kk....",
];

// 3: Hollow Stone (hexagonal slate reel with cave arch and hanging fang)
const HOLLOW_PAL: &Palette = &[
    ('r', 0x525864), ('R', 0x848c9c), ('d', 0x1a1e26), ('c', 0x62c6d4), ('C', 0xa8f0f8),
];
const REEL_HOLLOW_GRID: Grid = [
    ".....kkkkkk.....",
    "...kkRRRRRRkk...",
    ".kkRRddddddRRkk.",
    "kRRddddddddddRRk",
    "kRddRRRRRRRRddRk",
    "kRddRRdCCdRRddRk",
    "kRddRRdCCdRRddRk",
    "kRddRRddcddRRdRk",
    "kRddRRddcddRRdRk",
    "kRddRRddddRRddRk",
    "kRddRRddddRRddRk",
    "kRddRRddddRRddRk",
    "krrddddddddddrrk",
    ".kkrrddddddrrkk.",
    "...kkrrrrrrkk...",
    ".....kkkkkk.....",
];

// 4: Ember Vault (spiked iron reel with tall 3-tongue flame)
const EMBER_PAL: &Palette = &[
    ('r', 0x463034), ('R', 0x745058), ('d', 0x1e1214), ('f', 0xe04c18), ('F', 0xff9e2c), ('y', 0xfff088),
];
const REEL_EMBER_GRID: Grid = [
    "......kkkk......",
    "...kkkRRRRkkk...",
    "..kRRddddddRRk..",
    ".kRdddddfdddddRk",
    ".kRddddfffddddRk",
    "kRdddfdffFdfddRk",
    "kRdddffFFFffddRk",
    "kRdddffFyFffddRk",
    "kRdddffyyyffddRk",
    "kRddddfyyyfdddRk",
    "kRddddfFFFfdddRk",
    ".kRddddfffddddRk",
    ".kRddddddddddRk.",
    "..krrddddddrrk..",
    "...kkkrrrrkkk...",
    "......kkkk......",
];

// 5: Lantern Court (beveled gold reel with hanging lantern)
const COURT_PAL: &Palette = &[
    ('r', 0x9c6e26), ('R', 0xdcb04c), ('d', 0x261d14), ('g', 0xffe484), ('G', 0xfff8cc), ('i', 0x4c4850),
];
const REEL_COURT_GRID: Grid = [
    "......kkkk......",
    "....kkRRRRkk....",
    "..kkRRddddRRkk..",
    ".kRRdddiiiddRRk.",
    "kRRddddiiddddRRk",
    "kRddddiiiiiiddRk",
    "kRddddigGGgiddRk",
    "kRddddigGGgiddRk",
    "kRddddiggggiddRk",
    "kRddddiiiiiiddRk",
    "kRdddddiidddddRk",
    "krrddddddddddrrk",
    ".krrddddddddrrk.",
    "..kkrrddddrrkk..",
    "....kkrrrrkk....",
    "......kkkk......",
];

// 6: Heartlight (crystal-rimmed rose reel with 4-point radiant diamond)
const HEARTLIGHT_PAL: &Palette = &[
    ('r', 0x8e3a6e), ('R', 0xd874b2), ('d', 0x241428), ('p', 0xff9ce0), ('P', 0xfff0fa),
];
const REEL_HEARTLIGHT_GRID: Grid = [
    "....kkkkkkkk....",
    "..kkRRRRRRRRkk..",
    ".kRRddddddddRRk.",
    ".kRdddddpdddddRk",
    "kRdddddpPpddddRk",
    "kRddddpPPPpdddRk",
    "kRdddpPPPPPpddRk",
    "kRddpPPPdPPPpdRk",
    "kRdddpPPPPPpddRk",
    "kRddddpPPPpdddRk",
    "kRdddddpPpddddRk",
    "kRddddddpdddddRk",
    ".kRddddddddddRk.",
    ".krrddddddddrrk.",
    "..kkrrrrrrrrkk..",
    "....kkkkkkkk....",
];

// 7: Keeper's Round (horned obsidian reel with crossed bars and crimson core)
const KEEPER_PAL: &Palette = &[
    ('r', 0x2c2032), ('R', 0x523e5e), ('d', 0x100c14), ('c', 0xc42838), ('C', 0xff5a5a), ('b', 0xc8c0d4),
];
const REEL_KEEPER_GRID: Grid = [
    ".kk..........kk.",
    ".kRk.kkkkkk.kRk.",
    "..kRkRRRRRRkRk..",
    "..kRRddddddRRk..",
    ".kRddbdddbddddRk",
    ".kRdddbdbdddddRk",
    "kRddddbCbdddddRk",
    "kRdddcCCCcddddRk",
    "kRddddbCbdddddRk",
    ".kRdddbdbdddddRk",
    ".kRddbdddbddddRk",
    "..kRddddddddRk..",
    "..krrddddddrrk..",
    "...kkrrrrrrkk...",
    ".....kkkkkk.....",
    "................",
];

pub const BOX_ICON: Sprite = drawn(&REEL_BOX, BOX_PAL);
pub const REEL_ICONS: [Sprite; 8] = [
    drawn(&REEL_HORIZON_GRID, HORIZON_PAL),
    drawn(&REEL_PLAINS_GRID, PLAINS_PAL),
    drawn(&REEL_STARLIGHT_GRID, STARLIGHT_PAL),
    drawn(&REEL_HOLLOW_GRID, HOLLOW_PAL),
    drawn(&REEL_EMBER_GRID, EMBER_PAL),
    drawn(&REEL_COURT_GRID, COURT_PAL),
    drawn(&REEL_HEARTLIGHT_GRID, HEARTLIGHT_PAL),
    drawn(&REEL_KEEPER_GRID, KEEPER_PAL),
];
