//! The compost bin (`game::compost`). Plant matter put in raises its fill,
//! which is the block's state. A full bin turns ready after a short wait
//! and gives leaf compost.
use super::*;

/// The state of a full bin. An empty bin is 0.
pub const BIN_FULL: u8 = 16;
/// The state of a full bin whose compost is ready to take out.
pub const BIN_READY: u8 = BIN_FULL + 1;
/// Leaf compost a ready bin gives.
pub const BIN_GIVES: u16 = 2;
/// Simulation steps from full to ready: fifteen seconds.
const BIN_WAIT: u32 = 900;

/// How much each kind of plant matter adds to a bin's fill. Leaves,
/// grass, flowers, kelp and soft fruit add the most; reeds, thorns, grain
/// and bulbs less; seeds and saplings least.
const SOFT: u8 = 4;
const STALK: u8 = 3;
const HARD: u8 = 2;
pub const BIN_MATTER: &[(Item, u8)] = &[
    (items::LEAVES, SOFT),
    (items::PLACE_PINE_NEEDLES, SOFT),
    (items::PLACE_SCRUB_LEAVES, SOFT),
    (items::PLACE_FEN_LEAVES, SOFT),
    (items::PLACE_TALL_GRASS, SOFT),
    (items::PLACE_FROST_TUFT, SOFT),
    (items::PLACE_SEA_GRASS, SOFT),
    (items::KELP, SOFT),
    (items::SUNPETAL, SOFT),
    (items::SKYBELL, SOFT),
    (items::MELON, SOFT),
    (items::POD, SOFT),
    (items::REEDS, STALK),
    (items::PLACE_THORNBUSH, STALK),
    (items::GRAIN, STALK),
    (items::ROOT, STALK),
    (items::SEEDS, HARD),
    (items::ROOT_SEED, HARD),
    (items::POD_SEED, HARD),
    (items::PEAR_SEED, HARD),
    (items::BROAD_SAPLING, HARD),
    (items::PINE_SAPLING, HARD),
    (items::SCRUB_SAPLING, HARD),
    (items::FEN_SAPLING, HARD),
    (items::PRISM_SAPLING, HARD),
];

/// What `item` adds to a bin's fill, if it is plant matter.
pub fn bin_matter(item: Item) -> Option<u8> {
    BIN_MATTER.iter().find(|&&(i, _)| i == item).map(|&(_, n)| n)
}

pub(super) const ROW_COMPOST_BIN: BlockDef = BlockDef {
    tick: Some((BIN_WAIT, 0, Tick::Compost)),
    name: "Compost bin",
    drop: Some(items::COMPOST_BIN),
    hardness: 1.0,
    tool: ToolClass::Axe,
    opaque: false,
    dim: 0,
    spawn_on: false,
    look: Look::speckle([0.62, 0.46, 0.28], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.62, 0.46, 0.28],
    sound: Sound::Wood,
    ..SOLID
};
