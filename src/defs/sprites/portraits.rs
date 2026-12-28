//! Face markings drawn at inventory scale for familiar animals.
use super::{Grid, Palette, Sprite, drawn};
use crate::defs::creatures::Kind;

const FUR: &Palette = &[
    ('p', 0xf49491), ('P', 0x984443), ('c', 0xe1c99b), ('g', 0x73727e),
    ('G', 0x393543), ('a', 0xf6b445), ('r', 0xe6463c), ('b', 0x98deee),
];

const COW: Grid = [
    "................",
    "...c........c...",
    "...cc......cc...",
    "...HcccHHHccH...",
    "..HHHHwwwwHHHH..",
    "..HHHHwwwHHHHH..",
    "....HwwwwHHH....",
    "....HkwHHwkH....",
    "....HkwHHwkH....",
    "....HHwwwwHH....",
    "....pppppppp....",
    "....pPppppPp....",
    "....pPppppPp....",
    ".....PPPPPP.....",
    "................",
    "................",
];

const SHEEP: Grid = [
    "................",
    "................",
    "....www.www.....",
    "...wwwwwwwww....",
    "..wwwwwwwwwww...",
    "..wwgggggggww...",
    "..GGgggggggGG...",
    "..GggwgggwggG...",
    "...wgkgggkgw....",
    "...wgggggggw....",
    "..wwggpppggww...",
    "...wwggpggww....",
    "....wwgkgww.....",
    ".....wwwww......",
    "................",
    "................",
];

const PIG: Grid = [
    "................",
    "..ppp......ppp..",
    "..pPPppppppPPp..",
    "..pPppppppppPp..",
    "...pppppppppp...",
    "...ppkppppkpp...",
    "...pwkppppkwp...",
    "...pppppppppp...",
    "...ppPPPPPPpp...",
    "...pPppppppPp...",
    "...pPpPppPpPp...",
    "...pPpPppPpPp...",
    "....pPPPPPPp....",
    ".....pppppp.....",
    "................",
    "................",
];

const DOG: Grid = [
    "................",
    "...HHH....HHH...",
    "..HHHjjjjjjHHH..",
    "..HHjjjjjjjjHH..",
    "..HHjjjjjjjjHH..",
    "..HHjkkjjkkjHH..",
    "..HHjkkjjkkjHH..",
    "...HjccccccjH...",
    "....ccckkkcc....",
    "....ccckkkcc....",
    ".....ccckcc.....",
    ".....cckkkc.....",
    "......cppc......",
    ".......pp.......",
    "................",
    "................",
];

const CAT: Grid = [
    "................",
    "...G........G...",
    "...GG......GG...",
    "...GpG....GpG...",
    "...GppggggppG...",
    "...ggggGGgggg...",
    "...gggggggggg...",
    "...gakggggkag...",
    "...gakggggkag...",
    "....gggppggg....",
    "..wwwggppggwww..",
    "....ggGggGgg....",
    "..ww.gggggg.ww..",
    "......gggg......",
    "................",
    "................",
];

const HORSE: Grid = [
    "................",
    "...HH......HH...",
    "...HjH....HjH...",
    "...HjHkkkHHjH...",
    "....HjkkkjHH....",
    "....HjjwjjHH....",
    "....HkjwjkHH....",
    "....HkjwjkHH....",
    ".....jjwjjH.....",
    ".....jjwjjH.....",
    ".....jjwjjH.....",
    "....cccccccc....",
    "....cHccccHc....",
    "....cHccccHc....",
    ".....HHHHHH.....",
    "................",
];

const BEE: Grid = [
    "................",
    "................",
    ".....k....k.....",
    "......k..k......",
    "...bb.kkkk.bb...",
    "..bbbbaaaabbbb..",
    "..bbbkaaaakbbb..",
    "...bbkaaaakbb...",
    "....kaaaaaak....",
    "....kbkaakbk....",
    "....kkkaakkk....",
    "....kaaaaaak....",
    ".....kaaaak.....",
    "......kkkk......",
    "................",
    "................",
];

const FROSTHARE: Grid = [
    "................",
    "................",
    "...www....www...",
    "...wpw....wpw...",
    "...wpw....wpw...",
    "...wpw....wpw...",
    "...wpw....wpw...",
    "....wwwwwwww....",
    "...wwwwwwwwww...",
    "...wwkwwwwkww...",
    "...wwkwwwwkww...",
    "...wwwwppwwww...",
    "....wwwggwww....",
    ".....wwwwww.....",
    "................",
    "................",
];

const CHICKEN: Grid = [
    "................",
    "................",
    ".....rr.rr......",
    ".....rrrrr......",
    "....wwwwwwww....",
    "....wwwwwwww....",
    "....wkkwwkkw....",
    "....wkkwwkkw....",
    "....wwaaaaww....",
    "....waaaaaaw....",
    "....wwHHHHww....",
    ".....wwrrww.....",
    "......rrr.......",
    "......rr........",
    "................",
    "................",
];

pub fn portrait(kind: Kind) -> Option<Sprite> {
    let grid = match kind {
        Kind::Cow => &COW,
        Kind::Sheep => &SHEEP,
        Kind::Pig => &PIG,
        Kind::Dog => &DOG,
        Kind::Cat => &CAT,
        Kind::Horse => &HORSE,
        Kind::Bee => &BEE,
        Kind::Frosthare => &FROSTHARE,
        Kind::Chicken => &CHICKEN,
        _ => return super::folk_portraits::portrait(kind),
    };
    Some(drawn(grid, FUR))
}
