//! Rows of the item table for the builder's blocks in `defs::blocks::decor`.
use super::*;

/// A block item pictured by `grid` in the colour of dye `dye`.
pub(super) const fn dyed(name: &'static str, b: Block, grid: &'static sp::Grid, dye: usize) -> ItemDef {
    pictured(block_item(name, b), sp::tinted(grid, blocks::DYES[dye]))
}

pub(super) const SHEERPANE: ItemDef = pictured(block_item("Sheerpane", blocks::SHEERPANE), sp::tinted(&sp::SHEERPANE, [0.80, 0.92, 0.96]));
/// Placed lit; an empty hand puts the flames out.
pub(super) const COMBWICK: ItemDef = pictured(block_item("Combwick", blocks::COMBWICK_LIT), sp::drawn(&sp::COMBWICK, sp::COMBWICK_PAL));
pub(super) const HANGCHAIN: ItemDef = pictured(block_item("Hangchain", blocks::HANGCHAIN), sp::drawn(&sp::HANGCHAIN, sp::CHAIN_PAL));
