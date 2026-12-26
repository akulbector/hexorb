//! Terrain of the core realm, Cinderdeep. A region's cells depend only on
//! the seed and the region's tiles.

use super::regiongen::GenCtx;
use super::*;
use crate::planet::RegionGeo;

/// Surface layer of every column of the core.
fn height(ctx: &GenCtx) -> i32 {
    ctx.spec.sea_level + 2
}

/// Region `geo` of the core realm.
pub fn generate(ctx: &GenCtx, geo: &RegionGeo) -> Region {
    let lay = ctx.spec.layers as usize;
    let mut region = Region::blank(lay);
    let h = height(ctx);
    for &t in &geo.tiles {
        let s = slot(t);
        for k in 0..=h {
            region.cells[s * lay + k as usize] = STONE.into();
        }
        region.heights[s] = h as u8;
        region.min_nbr_height[s] = h as u8;
    }
    region.group_min_surface = [h as u8; GROUPS_PER_REGION];
    region
}
