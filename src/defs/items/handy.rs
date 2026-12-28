//! Rows of the item table for the farglass, daywheel, homeneedle,
//! carrysack (`craft::packed`), haul crate and kinchest
//! (`defs::blocks::handy`).
use super::*;

/// Held with the right button down, it narrows the view (`game::spyglass`).
pub(super) const FARGLASS: ItemDef = ItemDef { name: "Farglass", max_stack: 1, model: Model::Ingot([0.91, 0.75, 0.38]), sprite: Some(sp::drawn(&sp::FARGLASS, sp::FARGLASS_PAL)), ..PLAIN };
/// Its hotbar picture shows where the sun and moon are (`game::dials`).
pub(super) const DAYWHEEL: ItemDef = ItemDef { name: "Daywheel", max_stack: 1, model: Model::Gem([0.94, 0.78, 0.38]), sprite: Some(sp::drawn(&sp::DAYWHEEL, sp::DAYWHEEL_PAL)), ..PLAIN };
/// Its hotbar picture points toward the holder's spawn point (`game::dials`).
pub(super) const HOMENEEDLE: ItemDef = ItemDef { name: "Homeneedle", max_stack: 1, model: Model::Gem([0.78, 0.80, 0.83]), sprite: Some(sp::drawn(&sp::HOMENEEDLE, sp::HOMENEEDLE_PAL)), ..PLAIN };
pub(super) const CARRYSACK: ItemDef = ItemDef { name: "Carrysack", max_stack: 1, model: Model::Chunk([0.70, 0.47, 0.25]), sprite: Some(sp::drawn(&sp::CARRYSACK, sp::SACK_PAL)), ..PLAIN };
/// One to a slot, so a crate's contents never join another's.
pub(super) const HAUL_CRATE: ItemDef = ItemDef { max_stack: 1, ..pictured(block_item("Haul crate", blocks::HAUL_CRATE), sp::drawn(&sp::HAUL_CRATE, sp::HAUL_PAL)) };
pub(super) const KINCHEST: ItemDef = pictured(block_item("Kinchest", blocks::KINCHEST), sp::drawn(&sp::KINCHEST, sp::KIN_PAL));
