//! Things used on creatures: name tags, leads and saddles. See `mod.rs` for how the grids are read.
use super::{Grid, Palette};
pub const TACK_PAL: &Palette = &[
    ('a', 0xa88a58), ('b', 0xdcc290), ('c', 0xf0e2bc), // card
    ('r', 0xb0563a), ('s', 0x7a3622), // cord
    ('g', 0xc87a3c), // copper eyelet
    ('l', 0x5c3418), ('m', 0x8e5428), ('n', 0xb87a44), // leather
    ('i', 0x8a8a92), ('j', 0xd0d0d8), // iron
];

pub const NAME_TAG: Grid = [
    "................",
    ".r..............",
    "..r.............",
    "..r.............",
    "...r..kkkk......",
    "...r.kbbcck.....",
    "....rkbgggbk....",
    "....kbg..gcbk...",
    "...kbbbgggbcbk..",
    "..kbbaaabbbbcbk.",
    "..kbbbbbbbbbbbk.",
    "..kbaaaaaaabbbk.",
    "..kbbbbbbbbbbbk.",
    "..kbaaaaabbbbbk.",
    "..kabbbbbbbbbak.",
    "...kkkkkkkkkkk..",
];

pub const LEAD: Grid = [
    "................",
    "......kkkk......",
    ".....krrrrk.....",
    "....krsk.ksr....",
    "....krk...kr....",
    "....krk...krk...",
    ".....krk.krsk...",
    "......krrrsk....",
    ".......krsk.....",
    "......krsk......",
    ".....krsk.......",
    "....krsk........",
    "...kggk.........",
    "..kgwgk.........",
    "..kggk..........",
    "...kk...........",
];

pub const SADDLE: Grid = [
    "................",
    "................",
    "................",
    "..kkk......kkk..",
    ".kmnnk....kmnmk.",
    ".kmnnnkkkknnmmk.",
    "..kmnnnnnnnmmlk.",
    "..kmmnnnnnmmllk.",
    "...kmmmmmmmllk..",
    "...kllmmmmllk...",
    "....kklllllk....",
    "...k..kkkkk.k...",
    "...k.......k....",
    "..kjk.....kjk...",
    "..kik.....kik...",
    "...k.......k....",
];

pub const BAGS: Grid = [
    "................",
    ".....kkkkkk.....",
    "....knnnnnnk....",
    "...kmkkkkkkmk...",
    "...klk....klk...",
    ".kkkkkk..kkkkkk.",
    "knnnnnnkkknnnnnk",
    "knnlnnmkkmnlnnnk",
    "kmmjmmmkkmmjmmmk",
    "kllilllkkllilllk",
    "knmlmmmkknmlmmmk",
    "knmmmmmkknmmmmmk",
    "kmmmmmlkkmmmmmlk",
    ".kllllk..kllllk.",
    "..kkkk....kkkk..",
    "................",
];

pub const SHIELD: Grid = [
    "......kkkk......",
    "...kkkjjjjkkk...",
    ".kkjjjiiiijjjkk.",
    ".kjimnmlmnmlijk.",
    ".kjimnmlmnmlijk.",
    ".kjimnkkkkmlijk.",
    ".kjimkijjiklijk.",
    ".kjimkiggiklijk.",
    ".kiimkiiiiklijk.",
    "..kimnkkkkmlik..",
    "..kjimmlmmlijk..",
    "...kjimlmlijk...",
    "....kjilmlik....",
    ".....kjiiik.....",
    "......kjik......",
    ".......kk.......",
];

pub const BOW: Grid = [
    ".......kk.......",
    "......knck......",
    ".....knkc.......",
    "....knk.c.......",
    "...knmk.c.......",
    "...knk..c.......",
    "..kmmk..c.......",
    "..krsk..c.......",
    "..krsk..c.......",
    "..kmmk..c.......",
    "...knk..c.......",
    "...knmk.c.......",
    "....knk.c.......",
    ".....knkc.......",
    "......knck......",
    ".......kk.......",
];

pub const ARROW: Grid = [
    "............kkkk",
    "..........kk443k",
    ".........k44433k",
    "........k443332k",
    "........kk3322k.",
    ".........knk2k..",
    "........knkmk...",
    ".......knk.k....",
    "......knk.......",
    "..kk.knk........",
    ".kjkknk.........",
    ".kjink..........",
    "kjinkkk.........",
    "kinkjjk.........",
    "knkiik..........",
    "kk.kk...........",
];
