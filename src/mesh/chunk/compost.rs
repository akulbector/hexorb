//! The compost bin (`defs::blocks::compost`): plank walls round the edge
//! of the cell on a plank floor, with the fill drawn at a height that
//! follows the block state.
use super::*;
use crate::defs::blocks::{BIN_FULL, BIN_READY};
use crate::defs::looks::{BIN_FILL, BIN_RIPE};

/// How far out from the centre the walls stand, as a share of the corners.
const WALL: f32 = 0.92;
/// Half the thickness of a wall, as a share of a cell.
const THICK: f32 = 0.04;
/// Heights of the walls, the floor's top and a full bin's fill, as shares
/// of a cell.
const RIM: f32 = 0.85;
const FLOOR: f32 = 0.1;
const TOP: f32 = 0.8;

pub(super) fn emit_bin(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    let mid = c.rb + 0.5 * RIM * s;
    for i in 0..c.n {
        let (a, b) = (c.cs[i], c.cs[(i + 1) % c.n]);
        let edge = (a + b) * 0.5;
        let out_dir = (edge - up).reject_from_normalized(up).normalize_or_zero();
        let along = (b - a).normalize_or_zero() * ((b - a).length() * 0.5 * WALL * mid + THICK * s);
        push_cube(out, up.lerp(edge, WALL).normalize() * mid, [along, up * 0.5 * RIM * s, out_dir * THICK * s], c.m);
    }
    let light = c.own_light();
    for v in &mut out[start..] { v.light = light; }
    let ctr = c.world.grid.center(c.t);
    let inside = c.cs.map(|p| ctr.lerp(p, WALL - THICK).normalize());
    let floor = CellMeshCtx { cs: &inside, rt: c.rb + FLOOR * s, ..*c };
    let a = floor.around();
    emit_cap(&floor, &a, 2, out);
    emit_cap(&floor, &a, 0, out);
    if state == 0 {
        return;
    }
    let (m, fill) = if state >= BIN_READY { (BIN_RIPE, 1.0) } else { (BIN_FILL, state as f32 / BIN_FULL as f32) };
    let heap = CellMeshCtx { m, rt: c.rb + (FLOOR + (TOP - FLOOR) * fill) * s, ..floor };
    emit_cap(&heap, &a, 2, out);
}
