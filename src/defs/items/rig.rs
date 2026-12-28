//! Rows of the item table for the blocks in `defs::blocks::rig` and
//! `defs::blocks::canvas`.
use super::*;

pub(super) const RIGPOLE: ItemDef = pictured(block_item("Rigpole", blocks::RIGPOLE), sp::drawn(&sp::RIGPOLE, sp::RIG_PAL));
pub(super) const RIGPLANK: ItemDef = pictured(block_item("Rigplank", blocks::RIGPLANK), sp::drawn(&sp::RIGPLANK, sp::RIG_PAL));
/// Hangs a random picture that fits the wall, one or two cells tall.
pub(super) const HEXCANVAS: ItemDef = pictured(block_item("Hexcanvas", blocks::HEXCANVAS), sp::drawn(&sp::HEXCANVAS, sp::CANVAS_PAL));
pub(super) const FIRERING: ItemDef = pictured(block_item("Firering", blocks::FIRERING), sp::drawn(&sp::FIRERING, sp::FIRERING_PAL));
