//! A kinchest (`defs::blocks::handy`): the chest with its three dye marks
//! drawn as small setstone tiles in a row on top.
use super::*;
use crate::defs::blocks::kin_marks;
use crate::world::{BLACK_SETSTONE, EMBER_SETSTONE, GOLD_SETSTONE, MINT_SETSTONE, ROSE_SETSTONE, SKY_SETSTONE};

/// The tile colour of each dyed mark value, 1 to 6.
const MARKS: [Block; 6] = [GOLD_SETSTONE, SKY_SETSTONE, ROSE_SETSTONE, MINT_SETSTONE, EMBER_SETSTONE, BLACK_SETSTONE];
/// Half the width of a tile and the gap between tile centres, as shares
/// of the distance from the centre of the top to a corner.
const HALF: f32 = 0.13;
const GAP: f32 = 0.34;
/// Half the height of a tile, as a share of the cell's height.
const THIN: f32 = 0.03;

pub(super) fn emit(c: &CellMeshCtx<'_>, b: Block, state: u8, fluid_top: Option<f32>, out: &mut Vec<Vertex>) {
    emit_prism(c, fluid_top, out);
    let (above, open) = c.seen(c.t, c.k + 1);
    let Some(marks) = kin_marks(b, state).filter(|_| open) else { return };
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let reach = (c.cs[0] - up).length() * c.rt;
    let across = (c.cs[0] - c.cs[c.n / 2]).reject_from_normalized(up).normalize_or_zero();
    let side = up.cross(across);
    let thin = THIN * (c.rt - c.rb);
    for (i, &m) in marks.iter().enumerate() {
        let Some(&tile) = MARKS.get(usize::from(m).wrapping_sub(1)) else { continue };
        let at = up * (c.rt + thin) + across * (GAP * reach * (i as f32 - 1.0));
        push_cube(out, at, [across * HALF * reach, up * thin, side * HALF * reach], tile.material());
    }
    // the tiles sit on top, so they take the light of the cell above
    let light = vl::flat(above);
    for v in &mut out[start..] { v.light = light; }
}
