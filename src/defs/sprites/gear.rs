//! Tools, weapons, armour, buckets and other things made to be used. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const SWORD_PAL: &Palette = &[('g', 0x3d3a40)];
pub const PETAL_PAL: &Palette = &[('a', 0xb03060), ('b', 0xe0608a), ('c', 0xffa0c0), ('g', 0x4a9a30)];
pub const BUCKET_PAL: &Palette = &[('a', 0x4e2a14), ('b', 0x8a4e26), ('c', 0xc88050), ('g', 0x5a5a60)];
pub const ROD_PAL: &Palette = &[('l', 0xc8d0d8)];
pub const SLING_PAL: &Palette = &[('l', 0xd8ccae)];
pub const RAFT_PAL: &Palette = &[('o', 0xd8b078), ('q', 0x2a5aa0), ('Q', 0x6aa0e0)];
pub const WAYGLASS_PAL: &Palette = &[('c', 0xe0b050), ('b', 0x8a6020), ('g', 0x7ee8d8), ('n', 0xe03030)];
pub const BELL_PAL: &Palette = &[('c', 0xdcb050), ('b', 0xa07828), ('a', 0x6a4a18), ('d', 0x504030)];

pub const PICK: Grid = [
    ".....kkkk.......",
    "....k3334k......",
    "...k344443kk....",
    "..k32kkk3443k...",
    "..k2k...kj343k..",
    "...k....kjH343k.",
    ".......kjHkk343k",
    "......kjHk..k34k",
    ".....kjHk...k33k",
    "....kjHk....k23k",
    "...kjHk......k2k",
    "..kjHk........k.",
    ".kjHk...........",
    "kjHk............",
    ".kk.............",
    "................",
];

pub const SHOVEL: Grid = [
    "...........kkk..",
    "..........k333k.",
    ".........k34443k",
    "........k344443k",
    ".......k3444443k",
    ".......k3444443k",
    ".......k244443k.",
    "........k2442k..",
    ".......kjH2kk...",
    "......kjHkk.....",
    ".....kjHk.......",
    "....kjHk........",
    "...kjHk.........",
    "..kjHk..........",
    ".khjk...........",
    "..kk............",
];

pub const AXE: Grid = [
    "...kk...........",
    "..k33k..........",
    ".k3443k.....kk..",
    ".k34443kkkkkjHk.",
    ".k344443333jHk..",
    ".k34444322jHk...",
    ".k3444432jHk....",
    ".k244432jHk.....",
    "..k2232jHk......",
    "...kkkjHk.......",
    "....kjHk........",
    "...kjHk.........",
    "..kjHk..........",
    ".kjHk...........",
    "kjHk............",
    ".kk.............",
];

pub const SWORD: Grid = [
    ".............kk.",
    "............k43k",
    "...........k432k",
    "..........k432k.",
    ".........k432k..",
    "........k432k...",
    "....k..k432k....",
    "...kgkk432k.....",
    "....kg432k......",
    ".....kgkk.......",
    "....kHkgk.......",
    "...kHk.kgk......",
    "..kHk...k.......",
    ".kgk............",
    "..k.............",
    "................",
];

pub const HOE: Grid = [
    ".....kkkkkkk....",
    "....k4444443k...",
    "...k443333332k..",
    "...k32kkkk3jHk..",
    "....kk...kjHk...",
    "........kjHk....",
    ".......kjHk.....",
    "......kjHk......",
    ".....kjHk.......",
    "....kjHk........",
    "...kjHk.........",
    "..kjHk..........",
    ".kjHk...........",
    "kjHk............",
    ".kk.............",
    "................",
];

pub const STICK: Grid = [
    "................",
    "................",
    "............k...",
    "...........kjk..",
    "..........kjHk..",
    ".........kjHk...",
    "........kjHk....",
    ".......kjHk.....",
    "......kjHk......",
    ".....kjHk.......",
    "....kjHk........",
    "...kjHk.........",
    "..kjHk..........",
    "..kHk...........",
    "...k............",
    "................",
];

pub const HELMET: Grid = [
    "................",
    ".....kkkkkk.....",
    "...kk334443kk...",
    "..k3344444333k..",
    ".k334444443332k.",
    ".k344444333332k.",
    ".k333333333322k.",
    ".k33kkk22kkk22k.",
    ".k33kkk22kkk22k.",
    ".k32kkk22kkk22k.",
    ".k22kkk22kkk21k.",
    "..kk...kk...kk..",
    "................",
    "................",
    "................",
    "................",
];

pub const CHESTPLATE: Grid = [
    "................",
    "...kkk....kkk...",
    "..k333k..k333k..",
    ".k34443kk34443k.",
    ".k344443344443k.",
    ".k334443344433k.",
    "..k3444224443k..",
    "...k34422443k...",
    "...k34422443k...",
    "...k34422443k...",
    "...k33333333k...",
    "...k22222222k...",
    "....kkkkkkkk....",
    "................",
    "................",
    "................",
];

pub const LEGGINGS: Grid = [
    "................",
    "...kkkkkkkkkk...",
    "..k2222222222k..",
    "..k3343333433k..",
    "..k3444444443k..",
    "..k3444kk4443k..",
    "..k344k..k443k..",
    "..k344k..k443k..",
    ".k3443k..k3443k.",
    ".k3443k..k3443k.",
    ".k3443k..k3443k.",
    ".k3443k..k3443k.",
    ".k2222k..k2222k.",
    "..kkkk....kkkk..",
    "................",
    "................",
];

pub const BOOTS: Grid = [
    "................",
    "................",
    "................",
    "...kkk....kkk...",
    "..k333k..k333k..",
    "..k343k..k343k..",
    "..k343k..k343k..",
    "..k343k..k343k..",
    "..k343k..k343k..",
    ".k3443k.k3443k..",
    "k34443kk34443k..",
    "k33333kk33333k..",
    "k22222kk22222k..",
    ".kkkkk..kkkkk...",
    "................",
    "................",
];

pub const PETAL_CAP: Grid = [
    "................",
    "........k.......",
    ".......kgk......",
    "......kggk......",
    "....kkaaaakk....",
    "...kaabbbbaak...",
    "..kabbbccbbbak..",
    ".kabbbccccbbbak.",
    ".kabbbbccbbbbak.",
    ".kaaakaaaakaaak.",
    "..kkk.kkkk.kkk..",
    "................",
    "................",
    "................",
    "................",
    "................",
];

pub const BUCKET: Grid = [
    "....kkkkkkkk....",
    "...kggggggggk...",
    "..kgkkkkkkkkgk..",
    ".kgkkkkkkkkkkgk.",
    ".kc4443344443ck.",
    ".kcb33322333bck.",
    "..kabcbbbbbbak..",
    "..kabcbbbbbbak..",
    "..kabcbbbbbbak..",
    "..kabcbbbbbbak..",
    "...kacbbbbbak...",
    "...kacbbbbbak...",
    "...kaaaaaaaak...",
    "....kkkkkkkk....",
    "................",
    "................",
];

pub const ROD: Grid = [
    ".............k..",
    "............kjl.",
    "...........kjkl.",
    "..........kjk.l.",
    ".........kjk..l.",
    "........kjk...l.",
    ".......kHk....l.",
    "......kHk.....l.",
    ".....kHk.....k3k",
    "....kHk......k2k",
    "...k3Hk.......k.",
    "..khHk..........",
    ".khhk...........",
    "khhk............",
    ".kk.............",
    "................",
];

pub const SLING: Grid = [
    "..kk......kk....",
    ".kjHk....kjHk...",
    ".kjHk....kjHk...",
    "..ljHk..kjHl....",
    "..lkjHkkjHkl....",
    "...lkjHjHkl.....",
    "....lkjHkl......",
    ".....l3H3k......",
    "....k3332k......",
    ".....kjHk.......",
    ".....kjHk.......",
    ".....kjHk.......",
    ".....kjHk.......",
    ".....khjk.......",
    "......kk........",
    "................",
];

pub const RAFT: Grid = [
    "............kk..",
    "...........kHhk.",
    "..kkkkkkkkkHhk..",
    ".ko3444444Hh3ok.",
    ".ko2333333Hh2ok.",
    "ko3444444Hh43ok.",
    "ko233333Hh332ok.",
    "o3444444Hh443ok.",
    "o2333333hj332ok.",
    "kkkkkkkkkkkkkkk.",
    "kqQqqkqQqqkqQqqk",
    ".kqqQqkqqQqkqqQk",
    "..kkkk.kkkk.kkk.",
    "................",
    "................",
    "................",
];

pub const WAYGLASS: Grid = [
    "................",
    ".....kkkkkk.....",
    "....kcccccck....",
    "...kcbbbbbbck...",
    "..kcbgggggwbck..",
    ".kcbgggggnggbck.",
    ".kcbggggngggbck.",
    ".kcbgggwggggbck.",
    ".kcbggwgggggbck.",
    "..kcbggggggbck..",
    "...kcbbbbbbck...",
    "....kcccccck....",
    ".....kkkkkk.....",
    "................",
    "................",
    "................",
];

pub const BELL: Grid = [
    ".......kk.......",
    "......kddk......",
    ".....kdkkdk.....",
    ".....kcccck.....",
    "....kcwcccbk....",
    "....kcwcccbk....",
    "...kcwccccbbk...",
    "...kcwccccbbk...",
    "..kccwcccccbbk..",
    ".kcccccccccbbbk.",
    ".kaaaaaaaaaaaak.",
    "..kkkkkddkkkkk..",
    ".......kk.......",
    "................",
    "................",
    "................",
];

pub const CRANK_PAL: &Palette = &[
    ('s', 0x5c6470), // steel dark
    ('S', 0x9aa4b4), // steel mid
    ('L', 0xdce4ee), // steel shine
    ('c', 0xc87a38), // copper crank
    ('C', 0xf0aa5a), // bright copper
    ('r', 0xd8cdb8), // bowstring
];

pub const CRANK_BOW: Grid = [
    ".........kk.....",
    "........kSLk....",
    ".......kSskrk...",
    "......kSsk..rk..",
    ".....kSsk....rk.",
    "....kHkk...k..rk",
    "..kkHHjkkk.kk.k.",
    ".kHHjjjHHHkCck..",
    "kHHjjjjjjHkcCk..",
    "khhHHHHHHkkcck..",
    ".kkhhkkSsk.kk...",
    "...kk.kSsk......",
    ".......kSsk.....",
    "........kSLk....",
    ".........kk.....",
    "................",
];

pub const SPEAR_PAL: &Palette = &[
    ('t', 0x1e6e78), // deep teal
    ('T', 0x3ec2cc), // tide crystal
    ('W', 0xa6f4fa), // bright glint
    ('i', 0x626c78), // iron collar
    ('I', 0x9aa6b4), // iron shine
];

pub const TIDE_SPEAR: Grid = [
    "...........k..k.",
    "..........kWkTWk",
    ".........kTWkTWk",
    "........kTTTkTTk",
    ".........kTkTTk.",
    ".........kiITk..",
    "........kIiTk...",
    ".......kHjk.....",
    "......kHjk......",
    ".....kHjk.......",
    "....kHjk........",
    "...kHjk.........",
    "..kHjk..........",
    ".khHk...........",
    "khhk............",
    ".kk.............",
];
