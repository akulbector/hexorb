//! Sheerpanes and the thin decorations of `defs::blocks::decor`:
//! floorweaves, combwicks and hangchains.
use super::*;
use crate::defs::blocks::{candles, Decor};

/// A sheerpane: a thin see-through wall from the middle of edge `state`
/// through the centre to the far edge (the far corner on a pentagon), so
/// panes in a line of tiles meet.
pub(super) fn emit_pane(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    let mid_r = (c.rb + c.rt) * 0.5;
    let f = state as usize % c.n;
    let edge_mid = |i: usize| ((c.cs[i % c.n] + c.cs[(i + 1) % c.n]) * 0.5).normalize();
    let near = edge_mid(f) * mid_r;
    let far = if c.n == 6 { edge_mid(f + 3) } else { c.cs[(f + 3) % c.n].normalize() } * mid_r;
    let along = (near - far) * 0.5;
    let across = up.cross(along).normalize_or_zero() * (s * 0.04);
    push_cube(out, (near + far) * 0.5, [along, up * (s * 0.5), across], c.m);
    light_all(c, &mut out[first..]);
}

/// Every vertex takes the light of the cell itself.
fn light_all(c: &CellMeshCtx<'_>, out: &mut [Vertex]) {
    let light = c.own_light();
    for v in out {
        v.light = light;
    }
}

/// Where the combwicks of a tile of `count` stand, across the tile, and
/// how tall each is, as shares of a cell.
const CANDLE_SPOTS: [&[(f32, f32, f32)]; 4] = [
    &[(0.0, 0.0, 0.32)],
    &[(-0.16, 0.06, 0.32), (0.16, -0.06, 0.24)],
    &[(-0.17, 0.1, 0.32), (0.17, 0.1, 0.25), (0.0, -0.17, 0.38)],
    &[(-0.16, -0.16, 0.32), (0.16, -0.16, 0.25), (-0.16, 0.16, 0.38), (0.16, 0.16, 0.28)],
];

pub(super) fn emit(c: &CellMeshCtx<'_>, decor: Decor, state: u8, spec: &crate::planet::PlanetSpec, out: &mut Vec<Vertex>) {
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    match decor {
        Decor::Rug => {
            // a thin prism over the whole floor of the cell, lit like a slab
            let sub = CellMeshCtx { rt: spec.radius(c.k as f32 + 0.07), ..*c };
            let a = sub.around();
            emit_cap(&sub, &a, 2, out);
            emit_side_faces(&sub, &a, 18u32 << 20, out);
            return;
        }
        Decor::Candle => {
            let base = up * c.rb;
            let lit = c.b.def().light > 0;
            for &(ox, oz, h) in CANDLE_SPOTS[candles(state) as usize - 1] {
                let foot = base + (x * ox + z * oz) * s;
                push_cube(out, foot + up * (s * h * 0.5), [x * (s * 0.055), up * (s * h * 0.5), z * (s * 0.055)], c.m);
                push_cube(out, foot + up * (s * (h + 0.025)), [x * (s * 0.012), up * (s * 0.025), z * (s * 0.012)], crate::world::BASALT.material());
                if lit {
                    push_cube(out, foot + up * (s * (h + 0.09)), [x * (s * 0.03), up * (s * 0.05), z * (s * 0.03)], crate::world::PITCH_TORCH.material());
                }
            }
        }
        Decor::Chain => {
            // four links, each turned a quarter from the one above it
            for i in 0..4 {
                let centre = up * (c.rb + s * (0.125 + 0.25 * i as f32));
                let (wide, thin) = if i % 2 == 0 { (x, z) } else { (z, x) };
                push_cube(out, centre, [wide * (s * 0.07), up * (s * 0.14), thin * (s * 0.02)], c.m);
            }
        }
    }
    light_all(c, &mut out[first..]);
}
