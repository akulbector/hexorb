//! Hexcanvases (`defs::blocks::canvas`) and the firering. A canvas is a
//! wooden board flat on its wall with the picture's pixels on it, one
//! thin box for each run of pixels of one colour in a row. Each cell of a
//! tall canvas draws its own half of the picture.
use super::*;
use crate::defs::blocks::{canvas_picture, canvas_side, canvas_upper};
use crate::defs::looks::paint_material;
use crate::defs::sprites::canvas::{paint, picture, SHORT, WIDTH};

/// Share of the wall face's width that the picture covers.
const COVER: f32 = 0.9;

pub(super) fn emit(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    let start = out.len();
    let side = canvas_side(state);
    let board = display::frame_board(c.world, c.t, c.k, side);
    let s = c.rt - c.rb;
    let (right, up, front) = (board.right / s, board.up / s, board.front / s);
    let i = (side as usize - 1) % c.n;
    let face = (c.cs[i] - c.cs[(i + 1) % c.n]).length() * (c.rb + 0.5 * s);
    let px = face * COVER / WIDTH as f32;
    let height = c.b.def().canvas;
    let rows = picture(height, canvas_picture(state));
    // the rows this cell shows and the height of the top of the first one
    // above the middle of the cell
    let (shown, top) = match (height, canvas_upper(state)) {
        (1, _) => (rows, 0.5 * px * SHORT as f32),
        (_, true) => (&rows[..SHORT], px * SHORT as f32 - 0.5 * s),
        (_, false) => (&rows[SHORT..], 0.5 * s),
    };
    let bottom = top - px * shown.len() as f32;
    let (back_top, back_bottom) = match (height, canvas_upper(state)) {
        (1, _) => (top + px, bottom - px),
        (_, true) => (top + px, bottom),
        (_, false) => (top, bottom - px),
    };
    let back_mid = board.mid + up * (0.5 * (back_top + back_bottom));
    push_cube(out, back_mid, [right * (0.5 * face * COVER + px), up * (0.5 * (back_top - back_bottom)), front * (0.012 * s)], c.m);
    for (y, row) in shown.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        let row_mid = top - px * (y as f32 + 0.5);
        let mut x = 0;
        while x < chars.len() {
            let mut end = x + 1;
            while end < chars.len() && chars[end] == chars[x] {
                end += 1;
            }
            let Some(colour) = paint(chars[x]) else { x = end; continue };
            let across = px * (0.5 * (x + end) as f32 - 0.5 * WIDTH as f32);
            let at = board.mid + right * across + up * row_mid + front * (0.016 * s);
            push_cube(out, at, [right * (0.5 * px * (end - x) as f32), up * (0.5 * px), front * (0.004 * s)], paint_material(colour));
            x = end;
        }
    }
    let light = c.own_light();
    for v in &mut out[start..] {
        v.light = light;
    }
}

/// A ring of stones round crossed logs, with flames on a lit firering
/// and ash on a cold one.
pub(super) fn emit_firering(c: &CellMeshCtx<'_>, out: &mut Vec<Vertex>) {
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let at = |h: f32| up * (c.rb + h * s);
    for j in 0..8 {
        let (sin, cos) = (std::f32::consts::TAU * j as f32 / 8.).sin_cos();
        let dir = x * cos + z * sin;
        let along = z * cos - x * sin;
        push_cube(out, at(0.07) + dir * (0.33 * s), [dir * (0.07 * s), up * (0.07 * s), along * (0.09 * s)], crate::world::STONE.material());
    }
    for j in 0..3 {
        let (sin, cos) = (std::f32::consts::TAU * j as f32 / 6.).sin_cos();
        let dir = x * cos + z * sin;
        let across = z * cos - x * sin;
        push_cube(out, at(0.06 + 0.04 * j as f32), [dir * (0.26 * s), up * (0.035 * s), across * (0.035 * s)], crate::world::LOG.material());
    }
    if c.b == crate::world::FIRERING {
        for (h, w) in [(0.2, 0.13), (0.32, 0.09), (0.44, 0.05)] {
            push_cube(out, at(h), [x * (w * s), up * (0.07 * s), z * (w * s)], c.m);
        }
    } else {
        push_cube(out, at(0.04), [x * (0.2 * s), up * (0.03 * s), z * (0.2 * s)], c.m);
    }
    let light = c.own_light();
    for v in &mut out[start..] {
        v.light = light;
    }
}
