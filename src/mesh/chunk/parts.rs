//! Signal parts: wire, switches, torches and repeaters drawn as small
//! boxes on the floor of their cell, and the faces that show which way a
//! pusher or dropper points. States are described in `game/signal/parts.rs`.
use super::*;
use crate::defs::blocks::{Signal, SIGNAL_RANGE};
use crate::world::{self as w, PUSH_ARM};

const UP: u8 = 6;
const DOWN: u8 = 7;
const OUT: u8 = 8;

/// The material of an indicator that is on or off.
fn lamp(on: bool) -> Material {
    if on { w::WIRE_LIT.material() } else { w::SIGNAL_TORCH_OFF.material() }
}

fn is_wire(b: Block) -> bool {
    b.def().signal == Some(Signal::Wire)
}

/// From the middle of the cell to the middle of its side `i`, or to its
/// top or bottom, in world units.
fn half(c: &CellMeshCtx<'_>, up: Vec3, facing: u8) -> Vec3 {
    let s = c.rt - c.rb;
    match facing {
        UP => up * s * 0.5,
        DOWN => -up * s * 0.5,
        i => c.nb[..c.n].get(i as usize).map_or(Vec3::ZERO, |&n| (c.world.grid.center(n) - up) * c.rb * 0.5),
    }
}

/// Two axes across `along`, each `size` long.
fn across(up: Vec3, along: Vec3, size: f32) -> [Vec3; 2] {
    let (x, z) = planet::tangent_frame(up);
    let a = along.normalize_or_zero();
    let side = if a.dot(up).abs() > 0.9 { x } else { a.cross(up).normalize_or_zero() };
    let other = a.cross(side).normalize_or_zero();
    if side == Vec3::ZERO { [x * size, z * size] } else { [side * size, other * size] }
}

pub(super) fn emit_part(c: &CellMeshCtx<'_>, sig: Signal, state: u8, fluid_top: Option<f32>, out: &mut Vec<Vertex>) {
    if c.b.is_solid() && c.b != PUSH_ARM && sig != Signal::Funnel && sig != Signal::Bell {
        emit_prism(c, fluid_top, out);
    }
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let base = up * c.rb;
    let flat = |out: &mut Vec<Vertex>, w: f32, h: f32, m: Material| push_cube(out, base + up * s * h, [x * s * w, up * s * h, z * s * w], m);
    match sig {
        Signal::Wire => emit_wire(c, up, out),
        Signal::Lever => {
            flat(out, 0.14, 0.04, c.m);
            let lean = if state & 1 == 1 { 0.55 } else { -0.55 };
            let dir = (up + x * lean).normalize();
            let foot = base + up * s * 0.08;
            push_cube(out, foot + dir * s * 0.2, [dir.cross(z).normalize() * s * 0.035, dir * s * 0.2, z * s * 0.035], w::PLANKS.material());
            push_cube(out, foot + dir * s * 0.42, [x * s * 0.06, up * s * 0.06, z * s * 0.06], lamp(state & 1 == 1));
        }
        Signal::Button | Signal::Plate => {
            let down = state & 1 != 0;
            let (width, height) = if sig == Signal::Button { (0.17, 0.115) } else { (0.38, 0.07) };
            flat(out, width, if down { 0.021 } else { height }, if down { lamp(true) } else { c.m });
        }
        Signal::Torch { .. } => {
            let foot = base + half(c, up, state) * 0.55;
            push_cube(out, foot + up * s * 0.025, [x * s * 0.1, up * s * 0.025, z * s * 0.1], w::STONE.material());
            push_cube(out, foot + up * s * 0.27, [x * s * 0.045, up * s * 0.24, z * s * 0.045], w::WIRE.material());
            push_cube(out, foot + up * s * 0.58, [x * s * 0.085, up * s * 0.08, z * s * 0.085], c.m);
        }
        Signal::Repeater => {
            let on = state & 32 != 0;
            let f = half(c, up, state & 7);
            let [side, _] = across(up, f, s * 0.24);
            push_cube(out, base + up * s * 0.05, [f * 0.72, up * s * 0.05, side], c.m);
            // The two wings meet at the output edge.
            for sign in [-1., 1.] {
                let wing = side * sign * 0.72 - f * 0.39;
                let mid = base + up * s * 0.116 + f * 0.68 + wing * 0.5;
                let edge = wing.cross(up).normalize_or_zero() * s * 0.035;
                push_cube(out, mid, [wing * 0.5, up * s * 0.016, edge], w::SUN_TILE.material());
            }
            let back = 0.1 + 0.12 * (state >> 3 & 3) as f32;
            for (at, tall) in [(0.45, 0.16), (-back, 0.1)] {
                push_cube(out, base + f * at + up * s * (0.1 + tall), [x * s * 0.05, up * s * tall, z * s * 0.05], lamp(on));
            }
        }
        Signal::Arm => {
            let back = half(c, up, state);
            let mid = up * (c.rb + s * 0.5);
            let [a, b] = across(up, back, s * 0.42);
            push_cube(out, mid - back * 0.88, [back * 0.12, a, b], c.m);
            let [ra, rb] = across(up, back, s * 0.08);
            push_cube(out, mid + back * 0.12, [back * 0.88, ra, rb], w::STONE.material());
        }
        Signal::Pusher { .. } if state & OUT == 0 => face(c, up, half(c, up, state & 7), PUSH_ARM.material(), out),
        Signal::Dropper => face(c, up, half(c, up, state & 7), w::BEDROCK.material(), out),
        Signal::MusicBox => {
            let lights = crate::defs::blocks::TUNE_LIGHTS;
            let m = if state & 8 != 0 { lights[(state & 7) as usize % lights.len()].material() } else { lamp(false) };
            push_cube(out, base + up * s * 1.02, [x * s * 0.24, up * s * 0.03, z * s * 0.24], m);
        }
        Signal::ReelBox => {
            let lights = crate::defs::blocks::TUNE_LIGHTS;
            let rim = w::COPPER_BLOCK.material();
            push_cube(out, base + up * s * 1.015, [x * s * 0.34, up * s * 0.02, z * s * 0.34], rim);
            if state > 0 {
                let m = lights[((state - 1) as usize) % lights.len()].material();
                push_cube(out, base + up * s * 1.05, [x * s * 0.22, up * s * 0.03, z * s * 0.22], m);
            }
        }
        Signal::Rod { lit } => {
            let rod_m = w::LIGHTNING_ROD.material();
            let tip_m = if lit { w::LIGHTNING_ROD_LIT.material() } else { rod_m };
            flat(out, 0.22, 0.06, rod_m);
            push_cube(out, base + up * s * 0.44, [x * s * 0.065, up * s * 0.38, z * s * 0.065], rod_m);
            push_cube(out, base + up * s * 0.88, [x * s * 0.125, up * s * 0.11, z * s * 0.125], tip_m);
        }
        Signal::Rail(kind) => super::rail::emit_track(c, kind, state, out),
        Signal::Funnel => {
            // Wide top mouth tapering to a directional spout.
            push_cube(out, base + up * s * 0.80, [x * s * 0.44, up * s * 0.18, z * s * 0.44], c.m);
            push_cube(out, base + up * s * 0.50, [x * s * 0.28, up * s * 0.14, z * s * 0.28], c.m);
            let f = half(c, up, state & 7);
            if state & 7 == DOWN {
                push_cube(out, base + up * s * 0.18, [x * s * 0.14, up * s * 0.18, z * s * 0.14], w::COFFER.material());
            } else {
                let [side, _] = across(up, f, s * 0.12);
                push_cube(out, base + up * s * 0.34 + f * 0.55, [f * 0.42, up * s * 0.12, side], w::COFFER.material());
            }
        }
        Signal::Reader { high } => {
            let side = crate::defs::blocks::reader_side(state);
            let strength = crate::defs::blocks::reader_strength(high, state);
            let f = half(c, up, side);
            let [across_v, _] = across(up, f, s * 0.28);
            push_cube(out, base + up * s * 0.05, [f * 0.72, up * s * 0.05, across_v], c.m);
            // Front output pin and two back sensing pins.
            let front_m = lamp(strength > 0);
            let back_m = if high { w::SUN_TILE.material() } else { lamp(strength > 0) };
            push_cube(out, base + f * 0.48 + up * s * 0.20, [x * s * 0.05, up * s * 0.15, z * s * 0.05], front_m);
            for sign in [-1.0, 1.0] {
                push_cube(out, base - f * 0.32 + across_v * sign * 0.52 + up * s * 0.18, [x * s * 0.045, up * s * 0.13, z * s * 0.045], back_m);
            }
        }
        Signal::Watcher { lit } => {
            let f = half(c, up, state & 7);
            face(c, up, f, w::VEILGLASS.material(), out);
            face(c, up, -f, lamp(lit), out);
        }
        Signal::Bell => {
            // Wooden arch frame with a hanging brass bell.
            let wood = w::PLANKS.material();
            for sign in [-1.0f32, 1.0] {
                push_cube(out, base + x * s * sign * 0.34 + up * s * 0.45, [x * s * 0.06, up * s * 0.45, z * s * 0.06], wood);
            }
            push_cube(out, base + up * s * 0.88, [x * s * 0.40, up * s * 0.06, z * s * 0.07], wood);
            let tilt = if state & 1 != 0 { 0.08 } else { 0.0 };
            let bx = base + x * s * tilt;
            push_cube(out, bx + up * s * 0.56, [x * s * 0.16, up * s * 0.16, z * s * 0.16], c.m);
            push_cube(out, bx + up * s * 0.36, [x * s * 0.22, up * s * 0.07, z * s * 0.22], c.m);
            push_cube(out, bx + up * s * 0.26, [x * s * 0.05, up * s * 0.06, z * s * 0.05], w::COFFER.material());
        }
        _ => {}
    }
    let light = c.own_light();
    for v in &mut out[first..] {
        v.light = light;
    }
}

/// A thin plate on the face of a solid block toward `f`.
fn face(c: &CellMeshCtx<'_>, up: Vec3, f: Vec3, m: Material, out: &mut Vec<Vertex>) {
    let s = c.rt - c.rb;
    let [a, b] = across(up, f, s * 0.36);
    push_cube(out, up * (c.rb + s * 0.5) + f * 1.03, [f * 0.03, a, b], m);
}

/// A dot in the middle and a strip to each side with wire or a signal
/// part, climbing the wall where the wire beside is a layer higher.
fn emit_wire(c: &CellMeshCtx<'_>, up: Vec3, out: &mut Vec<Vertex>) {
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let base = up * c.rb;
    let h = up * s * 0.025;
    let m = c.m;
    let strength = c.world.voxel(c.t, c.k).state().min(SIGNAL_RANGE);
    let w = s * (0.06 + 0.004 * strength as f32);
    push_cube(out, base + h, [x * w * 1.3, h, z * w * 1.3], m);
    let open_above = !c.get_fast(c.t, c.k + 1).is_solid();
    for i in 0..c.n {
        let n = c.nb[i];
        let level = c.get_fast(n, c.k).def().signal.is_some();
        let climb = open_above && is_wire(c.get_fast(n, c.k + 1));
        let drop = !c.get_fast(n, c.k).is_solid() && is_wire(c.get_fast(n, c.k - 1));
        if !(level || climb || drop) {
            continue;
        }
        let f = half(c, up, i as u8);
        let [side, _] = across(up, f, w);
        push_cube(out, base + f * 0.5 + h, [f * 0.5, h, side], m);
        if climb {
            push_cube(out, base + f * 0.96 + up * s * 0.5, [f * 0.03, up * s * 0.5, side], m);
        }
    }
}
