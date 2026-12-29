//! Rows of the item table for the builder's blocks in `defs::blocks::decor`.
use super::*;

pub(super) const SHEERPANE: ItemDef = block_item("Sheerpane", "icons/blocks/sheerpane.png", blocks::SHEERPANE);
/// Placed lit; an empty hand puts the flames out.
pub(super) const COMBWICK: ItemDef = block_item("Combwick", "icons/blocks/combwick.png", blocks::COMBWICK_LIT);
pub(super) const HANGCHAIN: ItemDef = block_item("Hangchain", "icons/blocks/hangchain.png", blocks::HANGCHAIN);
