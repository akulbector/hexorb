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
