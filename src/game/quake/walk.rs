//! How the Quakeback crosses the land and which blocks it breaks.
//!
//! It is three layers tall and climbs one-layer steps. A taller wall in
//! front of it it breaks through, but only where every block in the way
//! is soft: soil, sand, snow, plants, leaves, wood and glass. It never
//! breaks a block that needs a pick (stone, ore, bricks, bedrock), a
//! block that holds or shows things, a bed, a signal part, a rail, a
//! travel light, or anything within `COURT_CLEAR` blocks of a Hexfolk
//! court. It breaks only at the height of its body above the step it
//! stands on, so it never digs down, and at most `CRUSH_LIMIT` blocks
//! each time it is called up.

use super::*;
use world::ToolClass;

/// Layers its body fills above its feet.
pub(super) const BODY: i32 = 3;
/// Most blocks it breaks each time it is called up.
pub(super) const CRUSH_LIMIT: u16 = 96;
/// Blocks round the centre of a Hexfolk court where it breaks nothing.
pub(super) const COURT_CLEAR: f32 = 18.0;
/// Layers it looks down for ground before it gives up falling.
const DROP: i32 = 24;

/// Whether the Quakeback may break block `b` that stands in its way.
pub(in crate::game) fn crushable(b: world::Block) -> bool {
    let d = b.def();
    b != AIR
        && d.solid
        && d.breakable()
        && matches!(d.tool, ToolClass::Shovel | ToolClass::Axe | ToolClass::None)
        && d.min_tier == 0
        && d.hardness <= 3.0
        && d.storage == 0
        && d.display.is_none()
        && !d.bed
        && d.signal.is_none()
        && !d.rail
        && d.leads.is_none()
        && d.canvas == 0
        && d.kindle.is_none()
        && d.forge.is_none()
        && !matches!(b, world::SIGN | world::FURNACE | world::STEEPER)
}

/// What lies in column `t` for a body whose feet are at layer `base`.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Way {
    /// it can walk in, with its feet at layer `feet`
    Clear { feet: i32 },
    /// it can walk in once it breaks the blocks at these layers
    Crush { feet: i32, cells: Vec<i32> },
    Blocked,
}

/// The way into column `t` for feet at `base`.
pub(super) fn way(w: &World, t: u32, base: i32) -> Way {
    if !w.is_loaded(t) {
        return Way::Blocked;
    }
    let solid = |k: i32| w.get(t, k).is_solid();
    // a one-layer step it climbs
    let feet = if solid(base) { base + 1 } else { base };
    let cells: Vec<i32> = (feet..feet + BODY).filter(|&k| solid(k)).collect();
    if cells.is_empty() {
        Way::Clear { feet }
    } else if cells.iter().all(|&k| crushable(w.get(t, k))) && !near_court(w, t) {
        Way::Crush { feet, cells }
    } else {
        Way::Blocked
    }
}

/// The layer its feet come to rest at in column `t`, from feet at `base`:
/// up onto a one-layer step, or down onto the first ground below.
pub(super) fn rest(w: &World, t: u32, base: i32) -> i32 {
    if w.get(t, base).is_solid() {
        return base + 1;
    }
    (base - DROP..base).rev().find(|&k| w.get(t, k).is_solid()).map_or(base - DROP, |k| k + 1)
}

/// Whether tile `t` is near a Hexfolk court, where it breaks nothing.
pub(super) fn near_court(w: &World, t: u32) -> bool {
    crate::game::barter::court_site_near(w, t, COURT_CLEAR).is_some()
}

/// The direction `blocks` along the ground from `at` towards `heading`.
pub(super) fn forward(spec: &PlanetSpec, at: Vec3, heading: Vec3, blocks: f32) -> Vec3 {
    let a = spec.angle(blocks);
    (at * a.cos() + heading * a.sin()).normalize_or(at)
}

/// `v` made flat along the ground at `at`, or `or` if it has no flat part.
pub(super) fn flat(at: Vec3, v: Vec3, or: Vec3) -> Vec3 {
    (v - at * v.dot(at)).normalize_or(or)
}
