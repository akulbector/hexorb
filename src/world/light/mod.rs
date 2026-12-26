//! Stored light: sky light and block light, 0 to 15 each, for every cell of
//! the loaded regions.
//!
//! Light moves between a cell and its 5 or 6 side neighbours and the cells
//! above and below, losing one level per step plus the `dim` of the block
//! it enters. Sky light enters at the top layer at 15 and falls straight
//! down through blocks with `dim` 0 without losing any. Block light starts
//! at a block's `light`. A cell's light is the most any path brings it, so
//! the result does not depend on the order of edits or of region loads.
//!
//! A region is lit on the thread that generates it, as if it had no
//! neighbours (`region::light_region`). Installing it adds the light that
//! crosses its borders and unloading it takes that light away again
//! (`spread`). Edits change light through two queues, one taking away
//! light that a change removed and one spreading light out, which
//! `World::update_light` works through a bounded number of cells at a time.
//!
//! Light is not saved or sent over the network: it follows from the cells.

use crate::defs::blocks::{BlockDef, BLOCKS_LIGHT};

pub mod region;
mod spread;
pub mod store;
#[cfg(test)]
mod tests;

pub use region::light_region;
pub(super) use spread::Queue;
pub use store::LightStore;

/// Cells whose light `World::update_light` handles per simulation step at
/// most, so a big change spreads over a few frames.
pub const STEP_BUDGET: usize = 24_000;

/// Light a cell holds: sky light in the low 4 bits, block light in the high 4.
pub type Light = u8;

/// What a cell open to the sky holds.
pub const OPEN_SKY: Light = 15;

#[inline]
pub fn sky(v: Light) -> u8 {
    v & 15
}

#[inline]
pub fn block(v: Light) -> u8 {
    v >> 4
}

#[inline]
pub fn pack(sky: u8, block: u8) -> Light {
    sky | block << 4
}

/// Each channel of `a` or `b`, whichever is brighter.
#[inline]
pub fn brighter(a: Light, b: Light) -> Light {
    pack(sky(a).max(sky(b)), block(a).max(block(b)))
}

/// The light a cell of block `d` gets from a neighbour holding `from`;
/// `down` when the neighbour is the cell above.
#[inline]
pub fn spread(from: Light, d: &BlockDef, down: bool) -> Light {
    if d.dim >= BLOCKS_LIGHT || from == 0 {
        return 0;
    }
    let cost = 1 + d.dim;
    let s = sky(from);
    let s = if down && s == 15 && d.dim == 0 { 15 } else { s.saturating_sub(cost) };
    pack(s, block(from).saturating_sub(cost))
}

/// The light a cell of block `d` makes by itself: the block's own light,
/// and sky light if it is in the top layer.
#[inline]
pub fn source(d: &BlockDef, top: bool) -> Light {
    let sky = if top { spread(OPEN_SKY, d, true) } else { 0 };
    brighter(sky, pack(0, d.light))
}

/// True if `from` reaching a cell of block `d` would brighten `cur` there.
#[inline]
pub fn raises(from: Light, d: &BlockDef, down: bool, cur: Light) -> bool {
    brighter(cur, spread(from, d, down)) != cur
}

/// Whether two blocks treat light the same way, so swapping one for the
/// other changes no light.
#[inline]
pub fn same_light(a: &BlockDef, b: &BlockDef) -> bool {
    a.dim == b.dim && a.light == b.light
}
