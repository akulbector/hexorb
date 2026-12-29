//! Rows of the item table for the blocks in `defs::blocks::rig` and
//! `defs::blocks::canvas`.
use super::*;

pub(super) const RIGPOLE: ItemDef = block_item("Rigpole", "icons/blocks/rigpole.png", blocks::RIGPOLE);
pub(super) const RIGPLANK: ItemDef = block_item("Rigplank", "icons/blocks/rigplank.png", blocks::RIGPLANK);
/// Hangs a random picture that fits the wall, one or two cells tall.
pub(super) const HEXCANVAS: ItemDef = block_item("Hexcanvas", "icons/blocks/hexcanvas.png", blocks::HEXCANVAS);
pub(super) const FIRERING: ItemDef = block_item("Firering", "icons/blocks/firering.png", blocks::FIRERING);
