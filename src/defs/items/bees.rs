//! Rows of the item table for bees, hives and honey (`game::bees`).
use super::*;

pub(super) const HONEYCOMB: ItemDef = ItemDef {
    name: "Honeycomb",
    model: Model::Chunk([0.94, 0.69, 0.16]),
    sprite: Some(sp::drawn(&sp::HONEYCOMB, sp::COMB_PAL)),
    ..PLAIN
};
pub(super) const PLACE_WILD_HIVE: ItemDef = pictured(builder(Group::Blocks, block_item("Wild hive", blocks::WILD_HIVE)), sp::drawn(&sp::HANGING_HIVE, sp::HIVE_PAL));
pub(super) const CALL_BEE: ItemDef = call("Bee callstone", Kind::Bee);
