use super::*;

/// A wild hive in a tree. Its state is how much honey it holds, up to
/// `creatures::HONEY_FULL`; `game::bees` lets its bees out and fills it.
pub(super) const ROW_WILD_HIVE: BlockDef = BlockDef {
    name: "Wild hive",
    drop: Some(items::HONEYCOMB),
    hardness: 0.8,
    tool: ToolClass::Axe,
    look: Look::speckle([0.72, 0.52, 0.24], 0.85, 0.25).with(Pattern::Bricks, [0.36, 0.22, 0.10], [0.0; 3]),
    colour: [0.72, 0.52, 0.24],
    sound: Sound::Wood,
    spawn_on: false,
    ..SOLID
};

/// A wooden box bees live in like a wild hive. Its state is its honey.
pub(super) const ROW_HIVE_BOX: BlockDef = BlockDef {
    name: "Hive box",
    drop: Some(items::HIVE_BOX),
    hardness: 1.2,
    tool: ToolClass::Axe,
    look: Look::speckle([0.84, 0.70, 0.48], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.84, 0.70, 0.48],
    sound: Sound::Wood,
    spawn_on: false,
    ..SOLID
};

/// A block of set honey. When a pusher moves it sideways, the blocks
/// stacked on it go along (`game::signal::push`).
pub(super) const ROW_HONEY_BLOCK: BlockDef = BlockDef {
    name: "Honey block",
    drop: Some(items::HONEY_BLOCK),
    hardness: 0.5,
    look: Look::speckle([0.96, 0.64, 0.10], 0.85, 0.2),
    colour: [0.96, 0.64, 0.10],
    sound: Sound::Soft,
    spawn_on: false,
    ..SOLID
};
