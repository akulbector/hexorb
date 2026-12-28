//! Rows of the item table for bees, hives and honey (`game::bees`).
use super::*;

const HONEY_COLOUR: [f32; 3] = [0.95, 0.65, 0.09];

pub(super) const HONEYCOMB: ItemDef = ItemDef {
    name: "Honeycomb",
    model: Model::Chunk([0.94, 0.69, 0.16]),
    sprite: Some(sp::drawn(&sp::HONEYCOMB, sp::COMB_PAL)),
    ..PLAIN
};
pub(super) const PLACE_WILD_HIVE: ItemDef = pictured(builder(Group::Blocks, block_item("Wild hive", blocks::WILD_HIVE)), sp::drawn(&sp::HANGING_HIVE, sp::HIVE_PAL));
pub(super) const CALL_BEE: ItemDef = call("Bee callstone", Kind::Bee);
pub(super) const HONEY: ItemDef = ItemDef {
    name: "Honey",
    nutrition: 20,
    model: Model::Chunk(HONEY_COLOUR),
    sprite: Some(sp::drawn(&sp::HONEY_JAR, sp::HONEY_PAL)),
    ..PLAIN
};
/// Held, its smoke keeps the bees calm while a hive is emptied. Each
/// hive emptied wears it by one.
pub(super) const SMOKE_POT: ItemDef = ItemDef {
    name: "Smoke pot",
    calms: true,
    max_stack: 1,
    durability: 24,
    model: Model::Chunk([0.82, 0.48, 0.23]),
    sprite: Some(sp::drawn(&sp::SMOKE_POT, sp::SMOKE_POT_PAL)),
    ..PLAIN
};
pub(super) const HIVE_BOX: ItemDef = pictured(block_item("Hive box", blocks::HIVE_BOX), sp::drawn(&sp::HIVE_BOX, sp::HIVE_BOX_PAL));
pub(super) const HONEY_BLOCK: ItemDef = pictured(block_item("Honey block", blocks::HONEY_BLOCK), sp::drawn(&sp::HONEY_BLOCK, sp::HONEY_BLOCK_PAL));
