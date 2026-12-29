//! Rows of the item table for bees, hives and honey (`game::bees`).
use super::*;

const HONEY_COLOUR: [f32; 3] = [0.95, 0.65, 0.09];

pub(super) const HONEYCOMB: ItemDef = ItemDef {
    name: "Honeycomb",
    model: Model::Chunk([0.94, 0.69, 0.16]),
    icon: Some("icons/items/honeycomb.png"),
    ..PLAIN
};
pub(super) const PLACE_WILD_HIVE: ItemDef = builder(Group::Blocks, block_item("Wild hive", "icons/blocks/wild_hive.png", blocks::WILD_HIVE));
pub(super) const CALL_BEE: ItemDef = call("Bee callstone", Kind::Bee);
pub(super) const HONEY: ItemDef = ItemDef {
    name: "Honey",
    nutrition: 20,
    model: Model::Chunk(HONEY_COLOUR),
    icon: Some("icons/items/honey.png"),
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
    icon: Some("icons/items/smoke_pot.png"),
    ..PLAIN
};
pub(super) const HIVE_BOX: ItemDef = block_item("Hive box", "icons/blocks/hive_box.png", blocks::HIVE_BOX);
pub(super) const HONEY_BLOCK: ItemDef = block_item("Honey block", "icons/blocks/honey_block.png", blocks::HONEY_BLOCK);
