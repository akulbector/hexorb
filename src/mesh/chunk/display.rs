//! Display blocks (`defs::blocks::display`). The chunk holds the frame
//! itself; the game draws what it holds each frame (`game::display`).
use super::*;
use crate::defs::blocks::{frame_side, DRESSED};

/// Where a frame hangs: the middle of its board and the board's axes,
/// each one block long, with `front` pointing away from the wall.
pub struct Board {
    pub mid: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub front: Vec3,
}

/// The board of a frame in cell (t, k) on the wall `side` (1 to 6).
pub fn frame_board(world: &World, t: u32, k: i32, side: u8) -> Board {
    let geo = world.grid.tile(t);
    let (up, n) = (geo.center, geo.sides as usize);
    let i = (side as usize).saturating_sub(1) % n;
    let edge = (geo.corners[i] + geo.corners[(i + 1) % n]).normalize();
    let front = -(edge - up).reject_from_normalized(up).normalize_or_zero();
    let (rb, rt) = (world.spec().layer_radius(k), world.spec().layer_radius(k + 1));
    let s = rt - rb;
    Board { mid: up * (rb + 0.5 * s) + (edge - up) * rb * 0.92, right: up.cross(front) * s, up: up * s, front: front * s }
}

/// A hexagon of six bars round a dark back, flat on the wall.
pub(super) fn emit_frame(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    let start = out.len();
    let b = frame_board(c.world, c.t, c.k, frame_side(state));
    push_cube(out, b.mid, [b.right * 0.33, b.up * 0.33, b.front * 0.015], crate::world::CINDER_BRICK.material());
    for j in 0..6 {
        let (sin, cos) = (std::f32::consts::TAU * (j as f32 + 0.5) / 6.).sin_cos();
        let out_dir = b.right * cos + b.up * sin;
        let along = b.up * cos - b.right * sin;
        push_cube(out, b.mid + out_dir * 0.37 + b.front * 0.01, [along * 0.23, out_dir * 0.05, b.front * 0.035], c.m);
    }
    let light = c.own_light();
    for v in &mut out[start..] { v.light = light; }
}

/// The base of a gear stand, and its bare wooden figure unless it is
/// dressed, when the game draws the figure with its gear.
pub(super) fn emit_stand(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let h = crate::mobs::STAND_BASE * 0.5 * s;
    push_cube(out, up * (c.rb + h), [x * 0.32 * s, up * h, z * 0.32 * s], crate::world::STONE_SLAB.material());
    if state & DRESSED == 0 {
        let at = crate::mobs::stand_posture(c.world, c.t, c.k, state & 7);
        crate::mobs::mesh_stand_into(c.world.spec(), out, at, [crate::craft::NOTHING; 4], crate::craft::NOTHING);
    }
    let light = c.own_light();
    for v in &mut out[start..] { v.light = light; }
}
