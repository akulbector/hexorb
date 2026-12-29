//! Rows of the item table for the farglass, daywheel, homeneedle,
//! carrysack (`craft::packed`), haul crate and kinchest
//! (`defs::blocks::handy`).
use super::*;

/// Held with the right button down, it narrows the view (`game::spyglass`).
pub(super) const FARGLASS: ItemDef = ItemDef { name: "Farglass", max_stack: 1, model: Model::Ingot([0.91, 0.75, 0.38]), icon: Some("icons/items/farglass.png"), ..PLAIN };
/// Its hotbar picture shows where the sun and moon are (`game::dials`).
pub(super) const DAYWHEEL: ItemDef = ItemDef { name: "Daywheel", max_stack: 1, model: Model::Gem([0.94, 0.78, 0.38]), icon: Some("icons/items/daywheel.png"), ..PLAIN };
/// Its hotbar picture points toward the holder's spawn point (`game::dials`).
pub(super) const HOMENEEDLE: ItemDef = ItemDef { name: "Homeneedle", max_stack: 1, model: Model::Gem([0.78, 0.80, 0.83]), icon: Some("icons/items/homeneedle.png"), ..PLAIN };
pub(super) const CARRYSACK: ItemDef = ItemDef { name: "Carrysack", max_stack: 1, model: Model::Chunk([0.70, 0.47, 0.25]), icon: Some("icons/items/carrysack.png"), ..PLAIN };
/// One to a slot, so a crate's contents never join another's.
pub(super) const HAUL_CRATE: ItemDef = ItemDef { max_stack: 1, ..block_item("Haul crate", "icons/blocks/haul_crate.png", blocks::HAUL_CRATE) };
pub(super) const KINCHEST: ItemDef = block_item("Kinchest", "icons/blocks/kinchest.png", blocks::KINCHEST);
