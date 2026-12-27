//! Hex-column rail meshing: sleepers, twin steel rails, smooth curves,
//! ascending slopes, junction switches, powered booster strips and detector pads.

use super::*;
use crate::defs::blocks::RailKind;
use crate::world::{self as w, rail};

/// World-space midpoint of side edge `e` of cell `c` at radius `r`.
fn edge_point(c: &CellMeshCtx<'_>, e: u8, r: f32) -> Vec3 {
    let i = (e as usize) % c.n;
    let j = (i + 1) % c.n;
    (c.cs[i] + c.cs[j]) * (0.5 * r)
}

/// Emit a flat, curved, or sloped rail piece for `kind` with `state`.
pub(super) fn emit_track(c: &CellMeshCtx<'_>, kind: RailKind, state: u8, out: &mut Vec<Vertex>) {
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    let r_base = c.rb + s * 0.04;
    let (ea, eb, slope) = rail::active_edges(c.world, c.t, c.k, state);
    let ra = if slope == Some(ea) { c.rt + s * 0.04 } else { r_base };
    let rb = if slope == Some(eb) { c.rt + s * 0.04 } else { r_base };
    let pa = edge_point(c, ea, ra);
    let pb = edge_point(c, eb, rb);
    let mid = up * ((ra + rb) * 0.5);

    let tie_m = w::PLANKS.material();
    let rail_m = match kind {
        RailKind::Powered { lit: true } => w::WIRE_LIT.material(),
        RailKind::Powered { lit: false } => w::WIRE.material(),
        RailKind::Detector { lit: true } => w::WIRE_LIT.material(),
        RailKind::Detector { lit: false } => w::IRON_ORE.material(),
        RailKind::Track => w::TRACK_RAIL.material(),
    };
    let accent_m = match kind {
        RailKind::Powered { lit: true } => w::WIRE_LIT.material(),
        RailKind::Powered { lit: false } => w::SIGNAL_TORCH_OFF.material(),
        RailKind::Detector { lit: true } => w::WIRE_LIT.material(),
        RailKind::Detector { lit: false } => w::PLATE.material(),
        RailKind::Track => tie_m,
    };

    const SEGS: usize = 4;
    let eval = |t: f32| {
        let u = 1.0 - t;
        pa * (u * u) + mid * (2.0 * u * t) + pb * (t * t)
    };
    let half_gauge = s * 0.23;
    let rail_w = s * 0.045;
    let rail_h = s * 0.04;
    let tie_w = s * 0.34;
    let tie_l = s * 0.055;
    let tie_h = s * 0.025;

    let mut prev = eval(0.0);
    for i in 1..=SEGS {
        let p = eval(i as f32 / SEGS as f32);
        let seg = p - prev;
        let seg_len = seg.length();
        if seg_len > 1e-4 {
            let fwd = seg / seg_len;
            let side = fwd.cross(up).normalize_or_zero();
            let norm = side.cross(fwd).normalize_or_zero();
            let ctr = (prev + p) * 0.5;
            // Wooden sleeper tie across this segment.
            push_cube(out, ctr - norm * (tie_h * 0.5), [fwd * tie_l, norm * tie_h, side * tie_w], tie_m);
            // Twin parallel rail bars.
            for sign in [-1.0f32, 1.0] {
                push_cube(
                    out,
                    ctr + side * (sign * half_gauge) + norm * (rail_h * 0.7),
                    [seg * 0.54, norm * rail_h, side * rail_w],
                    rail_m,
                );
            }
            // Center booster bar on powered rail.
            if matches!(kind, RailKind::Powered { .. }) {
                push_cube(out, ctr + norm * (tie_h * 0.8), [seg * 0.5, norm * (tie_h * 0.9), side * (s * 0.07)], accent_m);
            }
        }
        prev = p;
    }

    // Raised trigger pad on detector rail.
    if matches!(kind, RailKind::Detector { .. }) {
        let (x, z) = planet::tangent_frame(up);
        push_cube(out, mid + up * (s * 0.045), [x * (s * 0.16), up * (s * 0.045), z * (s * 0.16)], accent_m);
    }

    // Junction stub & switch indicator on plain track where 3+ rails meet.
    if kind == RailKind::Track
        && let Some(alt) = rail::junction_branch(c.world, c.t, c.k, state)
    {
        let switched = state & rail::SWITCHED != 0;
        let stub_e = if switched { rail::base_edges(c.world, c.t, state).1 } else { alt };
        let ps = edge_point(c, stub_e, r_base);
        let seg = ps - mid;
        let seg_len = seg.length();
        if seg_len > 1e-4 {
            let fwd = seg / seg_len;
            let side = fwd.cross(up).normalize_or_zero();
            for sign in [-1.0f32, 1.0] {
                push_cube(
                    out,
                    mid + seg * 0.65 + side * (sign * half_gauge) + up * (rail_h * 0.6),
                    [seg * 0.35, up * (rail_h * 0.85), side * (rail_w * 0.9)],
                    w::STONE.material(),
                );
            }
        }
        // Small glowing switch beacon at the fork center.
        let (x, z) = planet::tangent_frame(up);
        let ind = if switched { w::WIRE_LIT.material() } else { w::SIGNAL_TORCH_OFF.material() };
        push_cube(out, mid + up * (s * 0.055), [x * (s * 0.075), up * (s * 0.055), z * (s * 0.075)], ind);
    }
}
