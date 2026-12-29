//! Pictures of the things of Hollowheart and its gates.

use super::{Grid, Palette};

/// A thin crystal feather, in its tint.
pub const QUILL: Grid = [
    "..............k.",
    ".............k4k",
    "............k44k",
    "...........k443k",
    "..........k4w3k.",
    ".........k4w32k.",
    "........k4w32k..",
    ".......k4w32k...",
    "......k4w32k....",
    ".....k4w32k.....",
    "....k4432k......",
    "...k4332k.......",
    "..k3322k........",
    ".k322kk.........",
    ".k2kk...........",
    "k1k.............",
];

/// A glowing coal with a lick of flame.
pub const HEARTH_EMBER: Grid = [
    "................",
    ".......y........",
    "......yoy.......",
    "......ooy.......",
    ".....yoo........",
    "....kyoyk.......",
    "...krooyyk......",
    "..krroyyyok.....",
    "..kroyywyok.....",
    ".krroyywyyok....",
    ".krrooyyyook....",
    ".kdrrooooork....",
    "..kdrrrrrrk.....",
    "...kddddddk.....",
    "....kkkkkk......",
    "................",
];

pub const HEARTH_EMBER_PAL: &Palette = &[('d', 0x4a0f08), ('r', 0x9c2410), ('o', 0xf06a1c), ('y', 0xffd26a)];

/// A key whose bow is a hexagon round a gem.
pub const KEY: Grid = [
    "....kkkkk.......",
    "...k34443k......",
    "..k3kkkk43k.....",
    "..k4kppk.4k.....",
    "..k4kpqpk4k.....",
    "..k4kppk.4k.....",
    "..k3kkkk43k.....",
    "...k32223k......",
    "....kk3kk.......",
    ".....k3k........",
    ".....k3kkk......",
    ".....k3443k.....",
    ".....k3kkk......",
    ".....k3443k.....",
    ".....k2kkk......",
    "......k.........",
];

pub const KEY_PAL: &Palette = &[('p', 0x8a46c8), ('q', 0xf0d8ff)];

/// A round lens in a gold rim with a bright needle across it.
pub const SEEKER: Grid = [
    "................",
    ".....kkkkkk.....",
    "....k344443k....",
    "...k3bbbbbb3k...",
    "..k3bbbbbbyb3k..",
    "..k4bbbbbyybbk..",
    "..k4bbbbyybb4k..",
    "..k4bbbwybbb4k..",
    "..k4bbbywbbb4k..",
    "..k4bbyybbbb4k..",
    "..k4byybbbbb4k..",
    "..k3bybbbbbb3k..",
    "...k3bbbbbb3k...",
    "....k322223k....",
    ".....kkkkkk.....",
    "................",
];

pub const SEEKER_PAL: &Palette = &[('b', 0x3a2c6e), ('y', 0xffe28a)];

/// Two pale wings spread from a strap.
pub const SAILWING: Grid = [
    "................",
    "................",
    "kk............kk",
    "k4kk........kk4k",
    "k44wkk....kkw44k",
    ".k443wkkkkw344k.",
    ".k4433whhw3344k.",
    "..k4433hh3344k..",
    "..k443322334k...",
    "...k432..234k...",
    "...k32k..k23k...",
    "....kk....kk....",
    "................",
    "................",
    "................",
    "................",
];

/// A spool wound with pale thread.
pub const SPOOL: Grid = [
    "................",
    "....hhhhhhhh....",
    "....HjjjjjjH....",
    ".....k4444k.....",
    ".....k4w44k.....",
    ".....k3443k.....",
    ".....k4w44k.....",
    ".....k3443k.....",
    ".....k4w44k.....",
    ".....k3443k.....",
    ".....k3333k.....",
    "....HjjjjjjH....",
    "....hhhhhhhh....",
    "......k2........",
    ".......k22......",
    "................",
];

/// A crown of six gold points round a lilac band.
pub const CROWN: Grid = [
    "................",
    "................",
    "..k...k..k...k..",
    ".k4k.k4kk4k.k4k.",
    ".k43kk43k43kk3k.",
    ".k43k443k443k3k.",
    ".k4434433443343k",
    ".k4444444444443k",
    ".kppqppqppqppppk",
    ".kppppppppppppk.",
    ".k3333333333333k",
    ".k2222222222222k",
    "..kkkkkkkkkkkkk.",
    "................",
    "................",
    "................",
];

pub const CROWN_PAL: &Palette = &[('p', 0x9a6ad8), ('q', 0xf4ecff)];

/// A glowing bulb on a curled stem.
pub const GLOWBULB: Grid = [
    "................",
    "......kkkk......",
    ".....kyyyyk.....",
    "....kyywyyyk....",
    "....kyywwyyk....",
    "....kyyyyyok....",
    ".....kyyook.....",
    "......kkkk......",
    ".......gk.......",
    "......kg........",
    "......gk...gg...",
    ".......g..g.....",
    ".......gggk.....",
    "..gg...g........",
    "....ggggk.......",
    "................",
];

pub const GLOWBULB_PAL: &Palette = &[('y', 0xffe9a0), ('o', 0xf0b850), ('g', 0x3f8a7c)];

/// A glowing crystal spire on a stepped gold plinth with a vertical light beam.
pub const HEARTSPIRE: Grid = [
    "......cwwc......",
    "......cwwc......",
    "......cwwc......",
    ".....kcwwck.....",
    "....kccwwcck....",
    "...kccwwwwcck...",
    "...kcwwyywwck...",
    "...kccwwwwcck...",
    "...kcccyyccck...",
    "....kcccccck....",
    "...kkggggggkk...",
    "..kggyyyyyyggk..",
    ".kggggggggggggk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "................",
];

pub const HEARTSPIRE_PAL: &Palette = &[
    ('c', 0x62d6f8),
    ('y', 0xffe68a),
    ('g', 0xd8a83c),
    ('d', 0x805a1e),
];

/// A forged solid metal block with beveled rim and corner rivets, in its tint.
pub const METAL_BLOCK: Grid = [
    "................",
    ".kkkkkkkkkkkkkk.",
    ".k444444444443k.",
    ".k414444444413k.",
    ".k443333333323k.",
    ".k443w44433323k.",
    ".k443444333323k.",
    ".k443443333223k.",
    ".k443333332223k.",
    ".k443333322223k.",
    ".k443333222223k.",
    ".k442222222223k.",
    ".k412222222212k.",
    ".k322222222222k.",
    ".kkkkkkkkkkkkkk.",
    "................",
];

/// Stone colours of the realm light pictures, which draw their glow in their tint.
pub const LIGHT_PAL: &Palette = &[('g', 0x9aa0aa), ('G', 0x5c616b)];

/// Well light: an arrow of light pointing down into a glowing well.
pub const WELL_LIGHT: Grid = [
    "......kkkk......",
    "......k43k......",
    "......k43k......",
    "......k43k......",
    "...kkkk43kkkk...",
    "....k444333k....",
    ".....k4433k.....",
    "......k43k......",
    ".......kk.......",
    "..kkkkkkkkkkkk..",
    ".kggggggggggggk.",
    ".kgk22333322kgk.",
    ".kgk23344332kgk.",
    ".kGGGGGGGGGGGGk.",
    "..kGgGgGgGgGgk..",
    "...kkkkkkkkkk...",
];

/// Gate light: a stone arch filled with light.
pub const GATE_LIGHT: Grid = [
    "................",
    ".....kkkkkk.....",
    "...kkggggggkk...",
    "..kggk3333kggk..",
    "..kgk344443kgk..",
    ".kgk34444443kgk.",
    ".kgk3444w443kgk.",
    ".kgk344www43kgk.",
    ".kgk3444w443kgk.",
    ".kgk33444433kgk.",
    ".kgk23333332kgk.",
    ".kgk22333322kgk.",
    ".kgk22222222kgk.",
    "kGGGGGGGGGGGGGGk",
    "kkkkkkkkkkkkkkkk",
    "................",
];
