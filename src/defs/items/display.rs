//! Rows of the item table for the blocks that show things
//! (`game::display`).
use super::*;

pub(super) const HEX_FRAME: ItemDef = pictured(block_item("Hex frame", blocks::HEX_FRAME), sp::drawn(&sp::HEX_FRAME, sp::FRAME_PAL));
pub(super) const GEAR_STAND: ItemDef = pictured(block_item("Gear stand", blocks::GEAR_STAND), sp::drawn(&sp::GEAR_STAND, sp::STAND_PAL));
pub(super) const BLOOM_POT: ItemDef = pictured(block_item("Bloom pot", blocks::BLOOM_POT), sp::drawn(&sp::BLOOM_POT, sp::POT_PAL));
