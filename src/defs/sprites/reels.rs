//! 16x16 icons for the Reel box and the 8 collectible music reels.
//! Each reel has its own rim shape and a large centre picture that fills
//! the disc, so pieces stay recognizable without relying on colour alone.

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

// 0: Horizon (round brass reel: a big sun rising over the sea)
const HORIZON_PAL: &Palette = &[
    ('r', 0xc89238), ('R', 0xf0c864), ('s', 0xffd860), ('o', 0xf08a3c), ('B', 0x2e64a8), ('d', 0x9cd2f2),
];
const REEL_HORIZON_GRID: Grid = [
    "....kkkkkkkk....",
    "..kkRRRRRRRRkk..",
    ".kRRddsddsddRRk.",
    ".kRsddssssddsRk.",
    "kRdddssssssdddRk",
    "kRddssssssssddRk",
    "kRdssssssssssdRk",
    "kRooooooooooooRk",
    "kRrrrrrrrrrrrrRk",
    "kRBwwwBBBBwwBBRk",
    "kRBBBBBwwwBBBBRk",
    "kRBBBBBBBBBBwBRk",
    ".kRBwwBBBBBBBRk.",
    ".krrBBBBBBBBrrk.",
    "..kkrrrrrrrrkk..",
    "....kkkkkkkk....",
];

// 1: Sunlit Plains (octagonal wooden reel: a sprout on green fields under the sun)
const PLAINS_PAL: &Palette = &[
    ('r', 0x6c4c2a), ('R', 0x9c7244), ('d', 0x9cd8f0), ('g', 0x3e8e3a), ('G', 0x8ce068), ('y', 0xffe46a),
];
const REEL_PLAINS_GRID: Grid = [
    "...kkkkkkkkkk...",
    "..kRRRRRRRRRRk..",
    ".kRRddddddyyRRk.",
    "kRRddddddyyyyRRk",
    "kRddddddddyyydRk",
    "kRGGGdddddddddRk",
    "kRGGGGGddGGGddRk",
    "kRdGGGGggGGGGGRk",
    "kRdddGggggGGGdRk",
    "kRdddddggdddddRk",
    "kRdddddggdddddRk",
    "kRgGgGgggGgGgGRk",
    "krrgGgGGgGgGgrrk",
    ".krrggggggggrrk.",
    "..krrrrrrrrrrk..",
    "...kkkkkkkkkk...",
];

// 2: Starlight Drift (notched blue reel: a large crescent moon and stars)
const STARLIGHT_PAL: &Palette = &[
    ('r', 0x2a3b68), ('R', 0x4d68a8), ('d', 0x1c2850), ('M', 0xb8b8a0), ('m', 0xf4f0d8), ('y', 0xffdf72),
];
const REEL_STARLIGHT_GRID: Grid = [
    "....kk.kk.kk....",
    "..kkRRRRRRRRkk..",
    ".kRRdmmmmdddRRk.",
    ".kRdmmmmMddyddRk",
    "kRdmmmmMddyyydRk",
    "kRmmmmMddddyddRk",
    "kRmmmmddddddddRk",
    "kRmmmmdddddyddRk",
    "kRmmmmddddddddRk",
    "kRmmmmmdddydddRk",
    "kRdmmmmmddddddRk",
    "kRddmmmmmmMdydRk",
    ".kRddmmmmMdddRk.",
    ".krrddMMddddrrk.",
    "..kkrrrrrrrrkk..",
    "....kk.kk.kk....",
];

// 3: Hollow Stone (hexagonal slate reel: a cave mouth with a hanging crystal)
const HOLLOW_PAL: &Palette = &[
    ('r', 0x525864), ('R', 0x848c9c), ('d', 0x14181e), ('s', 0x646c7a), ('S', 0x8a92a0), ('c', 0x62c6d4), ('C', 0xa8f0f8),
];
const REEL_HOLLOW_GRID: Grid = [
    ".....kkkkkk.....",
    "...kkRRRRRRkk...",
    ".kkRRssssssRRkk.",
    "kRRssSssssSssRRk",
    "kRsssddddddsssRk",
    "kRssddCCCCddssRk",
    "kRsdddCCCCdddsRk",
    "kRsddddCCddddsRk",
    "kRsddddcCddddsRk",
    "kRsdddddcddddsRk",
    "kRsddddddddddsRk",
    "kRSsSsSsSsSsSsRk",
    "krrssssssssssrrk",
    ".kkrrssssssrrkk.",
    "...kkrrrrrrkk...",
    ".....kkkkkk.....",
];

// 4: Ember Vault (spiked iron reel: a large flame)
const EMBER_PAL: &Palette = &[
    ('r', 0x463034), ('R', 0x745058), ('d', 0x3a1414), ('f', 0xe04c18), ('F', 0xff9e2c), ('y', 0xfff088),
];
const REEL_EMBER_GRID: Grid = [
    "......kkkk......",
    "...kkkRRRRkkk...",
    "..kRRddFdddRRk..",
    ".kRdddFFddFdddRk",
    ".kRddFFfddFFddRk",
    "kRddFFffdFFFddRk",
    "kRddFffFFFfFFdRk",
    "kRdFFffFyFffFdRk",
    "kRdFfffyyyffFdRk",
    "kRdFffyyyyyfFdRk",
    "kRdFffyywyyfFdRk",
    ".kRdFfyyyyyFddRk",
    ".kRddffFFFfddRk.",
    "..krrdffffdrrk..",
    "...kkkrrrrkkk...",
    "......kkkk......",
];

// 5: Lantern Court (beveled gold reel: a glowing lantern at night)
const COURT_PAL: &Palette = &[
    ('r', 0x9c6e26), ('R', 0xdcb04c), ('d', 0x24304a), ('g', 0xffc040), ('G', 0xffe484), ('i', 0x9a7438),
];
const REEL_COURT_GRID: Grid = [
    "......kkkk......",
    "....kkRRRRkk....",
    "..kkRRdiidRRkk..",
    ".kRRddiddiddRRk.",
    "kRRddddiiddddRRk",
    "kRdddiiiiiidddRk",
    "kRddiiiiiiiiddRk",
    "kRGdiGGGGGGidGRk",
    "kRddiGgwwgGiddRk",
    "kRddiGgwwgGiddRk",
    "kRGdiGggggGidGRk",
    "krrdiiiiiiiidrrk",
    ".krrdiiiiiidrrk.",
    "..kkrrddddrrkk..",
    "....kkrrrrkk....",
    "......kkkk......",
];

// 6: Heartlight (rose reel: a bright light with rays)
const HEARTLIGHT_PAL: &Palette = &[
    ('r', 0x8e3a6e), ('R', 0xd874b2), ('d', 0x3a1838), ('p', 0xff9ce0), ('P', 0xffd0f0),
];
const REEL_HEARTLIGHT_GRID: Grid = [
    "....kkkkkkkk....",
    "..kkRRRRRRRRkk..",
    ".kRRdddppdddRRk.",
    ".kRpdddppdddpdRk",
    "kRddpdpPPpdpddRk",
    "kRdddpPPPPpdddRk",
    "kRddpPPwwPPpddRk",
    "kRppPPwwwwPPppRk",
    "kRppPPwwwwPPppRk",
    "kRddpPPwwPPpddRk",
    "kRdddpPPPPpdddRk",
    "kRddpdpPPpdpddRk",
    ".kRpdddppdddpRk.",
    ".krrdddppdddrrk.",
    "..kkrrrrrrrrkk..",
    "....kkkkkkkk....",
];

// 7: Keeper's Round (horned obsidian reel: two crossed swords)
const KEEPER_PAL: &Palette = &[
    ('r', 0x2c2032), ('R', 0x523e5e), ('d', 0x100c14), ('c', 0xc42838), ('C', 0xff5a5a), ('b', 0xa8a0b8), ('h', 0x7a4e32),
];
const REEL_KEEPER_GRID: Grid = [
    ".kk..........kk.",
    ".kRk.kkkkkk.kRk.",
    "..kRkRRRRRRkRk..",
    "..kRRddddddRRk..",
    ".kRbwddddddwbdRk",
    ".kRdbwddddwbddRk",
    "kRdddbwddwbdddRk",
    "kRddddbwwbddddRk",
    "kRddddwbbwddddRk",
    ".kRddwbddbwdddRk",
    ".kRcccddddcccdRk",
    "..kRhcddddchRk..",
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
