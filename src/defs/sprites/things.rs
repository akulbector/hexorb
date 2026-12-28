//! Raw materials: ores, bars, gems, hides and the like. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const RAW_PAL: &Palette = &[('a', 0x4a4a50), ('b', 0x75757c), ('c', 0xa0a0a8)];
pub const COAL_PAL: &Palette = &[('a', 0x1c1c22), ('b', 0x34343c), ('c', 0x55555f), ('d', 0x9a9aa8)];
pub const CINDER_PAL: &Palette = &[('a', 0x2a1410), ('b', 0x6a2a12), ('c', 0xe0601c), ('d', 0xffc040)];
pub const STONE_PAL: &Palette = &[('a', 0x55555c), ('b', 0x85858c), ('c', 0xb0b0b6)];
pub const PEARL_PAL: &Palette = &[('a', 0x9a8a90), ('b', 0xd0c0c0), ('c', 0xf0e8e0)];
pub const PEAT_PAL: &Palette = &[('a', 0x24180e), ('b', 0x3e2a18), ('c', 0x5a4028), ('f', 0x7a6040)];
pub const LEATHER_PAL: &Palette = &[('b', 0x5c3418), ('c', 0x8e5428), ('d', 0xa86a38)];
pub const WOOL_PAL: &Palette = &[('c', 0xf6f4ee), ('b', 0x8a909c), ('l', 0xdcdce2)];
pub const FEATHER_PAL: &Palette = &[('c', 0xd8e4ee), ('b', 0x9fb0c0), ('q', 0xe8e0d0)];
pub const BOWL_PAL: &Palette = &[('a', 0x5a3a20), ('b', 0x8a5a30)];
pub const COMPOST_PAL: &Palette = &[('d', 0x4a3220), ('c', 0x6a4a2c), ('b', 0x2e2014), ('g', 0x5a8a30), ('l', 0xa08030)];
pub const PAPER_PAL: &Palette = &[('p', 0xe4d7b4), ('q', 0xc9b88e), ('s', 0x9b8964)];
pub const CHART_PAL: &Palette = &[('p', 0xe2d2a8), ('q', 0xc4b080), ('g', 0x4c8a48), ('u', 0x3872b0), ('r', 0xd63c32)];

pub const INGOT: Grid = [
    "................",
    "................",
    ".....kkkkkkk....",
    "....k4444443k...",
    "...k4w444432k...",
    "..k233333322k...",
    "..k22222222kkkkk",
    ".k44444434444443",
    "k4w444324w444432",
    "233333322333333k",
    "22222222222222k.",
    "kkkkkkkkkkkkkk..",
    "................",
    "................",
    "................",
    "................",
];

pub const RAW: Grid = [
    "................",
    "................",
    "......kkkk......",
    "....kkbbbckk....",
    "...kbbb34bcck...",
    "..kbab4433bcbk..",
    ".kbabbb32abbcbk.",
    ".kbab3abbbab4bk.",
    ".kaab43abb343bk.",
    ".kabbb2bab32bbk.",
    "..kaabbaaabbbak.",
    "...kaaaakaaaak..",
    "....kkkk.kkkk...",
    "................",
    "................",
    "................",
];

pub const COAL: Grid = [
    "................",
    "................",
    "......kkk.......",
    ".....kcdck......",
    "....kcdcbbk.....",
    "...kcdcbbbak....",
    "..kcccbbbaabk...",
    "..kcbbbaaabbck..",
    "..kbbaaabbbcak..",
    "...kbaabbcaak...",
    "....kaabbaak....",
    ".....kaaaak.....",
    "......kkkk......",
    "................",
    "................",
    "................",
];

pub const GEM: Grid = [
    "................",
    "................",
    ".....kkkkkk.....",
    "....k344443k....",
    "...k34w44443k...",
    "..k3444444443k..",
    ".k233333333332k.",
    "..k2343333432k..",
    "...k23333332k...",
    "....k233332k....",
    ".....k2332k.....",
    "......k22k......",
    ".......kk.......",
    "................",
    "................",
    "................",
];

pub const ORB: Grid = [
    "................",
    "................",
    "......kkkk......",
    "....kk3333kk....",
    "...k33444433k...",
    "..k3444ww4443k..",
    "..k3444w44443k..",
    "..k3444444443k..",
    "..k2344444432k..",
    "..k2233333322k..",
    "...k22333322k...",
    "....kk2222kk....",
    "......kkkk......",
    "................",
    "................",
    "................",
];

pub const HEART: Grid = [
    "................",
    "...kkk....kkk...",
    "..k333k..k333k..",
    ".k34443kk34443k.",
    "k34w44433444443k",
    "k34444444444443k",
    "k23444444444432k",
    ".k234444444432k.",
    "..k2344444432k..",
    "...k23444432k...",
    "....k234432k....",
    ".....k2332k.....",
    "......k22k......",
    ".......kk.......",
    "................",
    "................",
];

pub const CRYSTALS: Grid = [
    ".......kk.......",
    "......k44k......",
    ".....k4w43k.....",
    "....k4w4432k....",
    "....k4w4432k....",
    ".k..k4w4432k.k..",
    "k4k.k4w4432kk4k.",
    "k43kk4w4432k43k.",
    "k432k444432k432k",
    ".k32k444332k32k.",
    ".k22k333322k22k.",
    "..k2k333222k2k..",
    "...kk222222kk...",
    "....k221122k....",
    ".....kkkkkk.....",
    "................",
];

pub const SHARD: Grid = [
    "................",
    "..........k.....",
    ".........k4k....",
    "........k443k...",
    ".......k4443k...",
    "......k44w433k..",
    ".....k444w433k..",
    "....k4444w433k..",
    "...k34444w4332k.",
    "...k3344444332k.",
    "...k2334443322k.",
    "....k223332k2k..",
    ".....k2k22k.k...",
    "......k.kk......",
    "................",
    "................",
];

// Overlapping scalloped scale plate (distinct from faceted SHARD).
pub const SCALE: Grid = [
    "................",
    "................",
    "....kkkkkkkk....",
    "...k44444433k...",
    "..k44ww444332k..",
    "..k4444443322k..",
    "..k3444433221k..",
    "..k3344332211k..",
    "...k23332211k...",
    "...k22322111k...",
    "....k122111k....",
    ".....k1111k.....",
    "......kkkk......",
    "................",
    "................",
    "................",
];

// Curved pointed fang/tooth with wide root (distinct from SHARD and SCALE).
pub const TOOTH: Grid = [
    "................",
    "....kkkkk.......",
    "...k44433k......",
    "...k4w4432k.....",
    "...k444432k.....",
    "....k44432k.....",
    "....k344322k....",
    ".....k34332k....",
    ".....k233322k...",
    "......k23322k...",
    ".......k2322k...",
    "........k222k...",
    ".........k21k...",
    "..........k1k...",
    "...........k....",
    "................",
];

// Glowing wax/nectar bead with a bright tip (distinct from GLOW and DUST_HEAP).
pub const BEAD_GLOW: Grid = [
    "................",
    ".......kk.......",
    "......kwwk......",
    ".....kw44wk.....",
    ".....k4443k.....",
    "....k44w433k....",
    "....k4w4433k....",
    "....k444332k....",
    "....k343322k....",
    ".....k3322k.....",
    "......k22k......",
    ".......kk.......",
    "....k......k....",
    "...kwk....kwk...",
    "....k......k....",
    "................",
];

// Wide mound of shimmering powder grains (distinct from GLOW and BEAD_GLOW).
pub const DUST_HEAP: Grid = [
    "................",
    "................",
    "....4......4....",
    ".....w..4.......",
    "........w...4...",
    "......kkkk......",
    ".....k4ww4k.....",
    "....k444433k....",
    "...k44w43322k...",
    "..k3444332211k..",
    ".k334332211121k.",
    ".k233221112211k.",
    "..kkkkkkkkkkkk..",
    "................",
    "................",
    "................",
];

pub const EMBER: Grid = [
    "................",
    "................",
    "................",
    "......kkkk......",
    "....kkabbak.....",
    "...kabccbbak....",
    "..kabcddcbbak...",
    "..kbcdddccbak...",
    "..kacddcbcbak...",
    "..kabccbbcbak...",
    "...kabbbbbak....",
    "....kaaaakk.....",
    ".....kkkk.......",
    "................",
    "................",
    "................",
];

pub const FIREBALL: Grid = [
    "................",
    "................",
    "................",
    "................",
    "........kkkk....",
    "..k....kbccbk...",
    ".kbk..kbcddcbk..",
    "kbckkkbcdddcbk..",
    ".kbccbcddddcbk..",
    "kbckkkbcddccbk..",
    ".kbk..kbccbbk...",
    "..k....kbbbk....",
    "........kkk.....",
    "................",
    "................",
    "................",
];

pub const PEBBLE: Grid = [
    "................",
    "................",
    "................",
    "................",
    "......kkkk......",
    "....kkbbbbk.....",
    "...kbccwcbbk....",
    "..kbccccbbbak...",
    "..kbcccbbbbak...",
    "..kbbbbbbbaak...",
    "...kabbbbaak....",
    "....kaaaaak.....",
    ".....kkkkk......",
    "................",
    "................",
    "................",
];

pub const PEARL: Grid = [
    "................",
    "................",
    "................",
    "................",
    "......kkkk......",
    ".....kcccck.....",
    "....kcwwccbk....",
    "....kcwcccbk....",
    "....kccccbbk....",
    "....kbcbbbak....",
    ".....kbaaak.....",
    "......kkkk......",
    "................",
    "................",
    "................",
    "................",
];

pub const PEAT: Grid = [
    "................",
    "................",
    "................",
    "................",
    "....kkkkkkkkkk..",
    "...kcccccccccck.",
    "..kccccccccccak.",
    "..kbbbbbbbbbaak.",
    "..kbfbbfbbbfaak.",
    "..kbbbfbbfbbaak.",
    "..kbfbbbbbfbak..",
    "..kaaaaaaaaaak..",
    "...kkkkkkkkkk...",
    "................",
    "................",
    "................",
];

pub const HIDE: Grid = [
    "................",
    "...kk......kk...",
    "..kbbkkkkkkbbk..",
    "..kbcbbbbbbcbk..",
    "...kbccccccbk...",
    "...kbcccdccbk...",
    "..kbccdcccccbk..",
    "..kbcccccdccbk..",
    "..kbcdcccccbk...",
    "...kbcccccdbk...",
    "...kbccccccbk...",
    "..kbcbbbbbbcbk..",
    "..kbbkkkkkkbbk..",
    "...kk......kk...",
    "................",
    "................",
];

pub const YARN: Grid = [
    "................",
    "................",
    ".....kk..kk.....",
    "...kkcckkcckk...",
    "..kccbcccbccck..",
    ".kcbccbcbccbcck.",
    "kccbcbccbcbccbck",
    "kcbccbcbccbcbcck",
    "kccbcccbcbccbcbk",
    ".kcbcbccbccbcck.",
    "..kbcbbcbbcbbk..",
    "...kbbkkbbkkk...",
    "....kk..kk......",
    "................",
    "................",
    "................",
];

pub const FEATHER: Grid = [
    "............kk..",
    "..........kkcwk.",
    ".........kccwwbk",
    "........kccwwbbk",
    ".......kccwwbbk.",
    "......kccwwbbk..",
    ".....kccwwbbk...",
    "....kccwwbbk....",
    "...kccwwbbk.....",
    "...kcwwbbk......",
    "..kcqbbkk.......",
    ".kqkkkk.........",
    "kqk.............",
    ".k..............",
    "................",
    "................",
];

pub const DYE: Grid = [
    "................",
    "................",
    "................",
    ".......kk.......",
    "......k44k......",
    ".....k4443k.....",
    "....k444433k....",
    "...k4w444433kk..",
    "..k44444433333k.",
    ".kaaaaaaaaaaaak.",
    "..kbbbbbbbbbbk..",
    "...kbbbbbbbbk...",
    "....kkkkkkkk....",
    "................",
    "................",
    "................",
];

pub const COMPOST: Grid = [
    "................",
    "................",
    "................",
    "................",
    ".......k........",
    "......kglk......",
    ".....kdggdk.....",
    "....kddcdgdk....",
    "...kdcddddgdk...",
    "..kdddcdlddddk..",
    ".kddgdddddcdddk.",
    ".kcdddddgddddck.",
    "..kbbbbbbbbbbk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

pub const PAPER: Grid = [
    "................",
    "....kkkkkkkk....",
    "...kpppppppqk...",
    "..kppppppqppqk..",
    "..kppqqqqqppqk..",
    "..kpppppppppqk..",
    "..kppqqqqpppqk..",
    "..kpppppppppqk..",
    "..kppqqqqqppqk..",
    "..kpppppppppqk..",
    "..kppqqqppppqk..",
    "..kpppppppppqk..",
    "..kqqqqqqqqqsk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

pub const CHART: Grid = [
    "................",
    "..kkkkkkkkkkkk..",
    ".k333333333333k.",
    ".k3pppppppppp2k.",
    ".k3ppggggppuu2k.",
    ".k3pggggggpuu2k.",
    ".k3pggppgguuu2k.",
    ".k3ppprrppuuu2k.",
    ".k3ppprrpppuu2k.",
    ".k3pggggpppuu2k.",
    ".k3pgggpppuuu2k.",
    ".k3qqqqqqqqqq2k.",
    ".k222222222222k.",
    "..kkkkkkkkkkkk..",
    "................",
    "................",
];

// Rolled parchment map with a bold red X marking a buried cache.
pub const TREASURE_MAP: Grid = [
    "................",
    "..kkkkkkkkkkkk..",
    ".kjjjjjjjjjjjjk.",
    ".kjppppppppppqk.",
    ".kjpppprpprppqk.",
    ".kjppppprrpppqk.",
    ".kjpppprpprppqk.",
    ".kjppkpppppppqk.",
    ".kjppppkpppppqk.",
    ".kjppkpppppppqk.",
    ".kjpkppuuuuppqk.",
    ".kjqqquuuuuuqqk.",
    ".khhhhhhhhhhhhk.",
    "..kkkkkkkkkkkk..",
    "................",
    "................",
];

pub const BOOK: Grid = [
    "................", "...kkkkkkkkkkk..", "..k1222222222k..", "..k1333333332k..",
    "..k13jjjjjj32k..", "..k13j4444j32k..", "..k13jjjjjj32k..", "..k1333333332k..",
    "..k1333333332k..", "..k1333333332k..", "..k1222222222k..", "..kkkkkkkkkkkk..",
    "..kwwwwwwwwwhk..", "..khjjjjj22jhk..", "...kkkkkk22kkk..", ".........2k.....",
];

pub const WAKER_PAL: &Palette = &[
    ('b', 0xd69648), ('B', 0x986224), ('d', 0x5c3a14),
    ('g', 0xffdf5e), ('G', 0xe8a428),
];

pub const WAKER_MASK: Grid = [
    "................",
    "....kkkkkkkk....",
    "...kbbbbbbbbk...",
    "..kbBbbbbbbBbk..",
    "..kbbBBBBBBbbk..",
    "..kbbkggggkbbk..",
    "..kbkGgkkGgkBk..",
    "..kbbkggggkbbk..",
    "..kbbBbbbbBbbk..",
    "..kbBBbbbbBBbk..",
    "...kBbkddkbBk...",
    "...kBBkddkBBk...",
    "....kBddddBk....",
    ".....kBBBBk.....",
    "......kkkk......",
    "................",
];

pub const SLAG_PAL: &Palette = &[
    ('d', 0x26202e), ('D', 0x453a50), ('s', 0x6a5c78),
    ('e', 0xff7b24), ('g', 0xffcf54),
];

// Jagged dark metallic scrap with glowing ember veins.
pub const SLAG_SCRAP: Grid = [
    "................",
    "......kkkk......",
    "....kkDDsskk....",
    "...kDDsggeDDk...",
    "..kDDsgeesDDdk..",
    "..kDssdedDDddk..",
    ".kDssdddddeDddk.",
    ".kDsdddeggedddk.",
    ".kDdddeesdddddk.",
    "..kdddedddDDdk..",
    "..kddddDssDDk...",
    "...kdddDDddk....",
    "....kkddddk.....",
    "......kkkk......",
    "................",
    "................",
];
