use super::*;
impl Mobs {
    /// Triangles (as quads) for all mobs, written into `out`.
    pub fn mesh_into(&self, time: f32, out: &mut Vec<Vertex>) {
        out.clear();
        for m in &self.list {
            let up = m.body.dir;
            let fwd = m.state.heading;
            let right = fwd.cross(up).normalize();
            let s = planet::radius(m.body.y + 1.0) - planet::radius(m.body.y);
            let base = m.body.feet_world();
            let flash = m.state.hurt_flash > 0.0;
            let walk = (time * 9.0).sin() * m.body.vel.length().min(3.0) * 0.04;
            let mut bx = |c: [f32; 3], h: [f32; 3], id: u8| {
                let col = if flash && id != EMBER && id != EYE { FLASH } else { id };
                let center = base + (right * c[0] + up * c[1] + fwd * c[2]) * s;
                let axes = [right * h[0] * s, up * h[1] * s, fwd * h[2] * s];
                push_box(out, center, axes, col);
            };
            for part in m.state.kind.def().model {
                for sign in [1., -1.].into_iter().take(if part.pair { 2 } else { 1 }) {
                    let mut c = part.center;
                    c[0] *= sign;
                    c[2] += sign * walk * part.stride;
                    bx(c, part.half, part.look);
                }
            }
        }
    }
}

/// A LAN player as others see them: a stocky figure with a blue tunic,
/// brown trousers, a tan head with a dark visor band and a coloured cap.
/// `feet` is the feet position, `walk` the swing phase input, `pitch` tilts
/// the head. `cap` picks one of four cap colours so players differ.
pub fn mesh_player_into(out: &mut Vec<Vertex>, feet: Vec3, up: Vec3, heading: Vec3, pitch: f32, walk: f32, cap: u8, hurt: bool) {
    let fwd = (heading - up * heading.dot(up)).normalize_or(tangent_frame(up).0);
    let right = fwd.cross(up).normalize();
    let y = planet::layer_of_radius(feet.length());
    let s = planet::radius(y + 1.0) - planet::radius(y);
    let swing = walk.sin() * 0.35;
    let cap_id = CAP + (cap % 4);
    let mut bx = |c: [f32; 3], h: [f32; 3], id: u8, rot: Option<(f32, f32)>| {
        let id = if hurt { FLASH } else { id };
        // optional rotation about the right axis around pivot height
        let (mut u, mut f) = (up, fwd);
        let mut center = feet + (right * c[0] + up * c[1] + fwd * c[2]) * s;
        if let Some((ang, pivot)) = rot {
            let q = Quat::from_axis_angle(right, ang);
            u = q * up;
            f = q * fwd;
            let p0 = feet + up * pivot * s + right * c[0] * s;
            let off = (up * (c[1] - pivot) + fwd * c[2]) * s;
            center = p0 + q * off;
        }
        push_box(out, center, [right * h[0] * s, u * h[1] * s, f * h[2] * s], id);
    };
    // legs swing about the hips, arms about the shoulders
    bx([0.11, 0.4, 0.0], [0.1, 0.4, 0.11], TROUSERS, Some((swing, 0.8)));
    bx([-0.11, 0.4, 0.0], [0.1, 0.4, 0.11], TROUSERS, Some((-swing, 0.8)));
    bx([0.0, 1.12, 0.0], [0.24, 0.32, 0.14], SHIRT, None);
    bx([0.33, 1.1, 0.0], [0.08, 0.32, 0.09], SHIRT, Some((-swing, 1.38)));
    bx([-0.33, 1.1, 0.0], [0.08, 0.32, 0.09], SHIRT, Some((swing, 1.38)));
    let tilt = Some((-pitch.clamp(-0.8, 0.8) * 0.6, 1.44));
    bx([0.0, 1.62, 0.0], [0.18, 0.18, 0.18], SKIN, tilt);
    bx([0.0, 1.66, 0.13], [0.15, 0.04, 0.06], VISOR, tilt);
    bx([0.0, 1.83, -0.01], [0.2, 0.04, 0.2], cap_id, tilt);
}

/// Ray test against a standing figure at `feet` (for player-versus-player hits).
pub fn ray_hits_figure(origin: Vec3, dir: Vec3, max: f32, feet: Vec3, up: Vec3) -> Option<f32> {
    let y = planet::layer_of_radius(feet.length());
    let s = planet::radius(y + 1.0) - planet::radius(y);
    let c = feet + up * 0.9 * s;
    let t = (c - origin).dot(dir);
    if t < 0.0 || t > max {
        return None;
    }
    let d = origin + dir * t - c;
    let along = d.dot(up);
    let side = (d - up * along).length();
    if side < 0.45 * s && along.abs() < 0.95 * s {
        Some(t)
    } else {
        None
    }
}

/// An oriented box from a centre and three half-axis vectors.
fn push_box(out: &mut Vec<Vertex>, c: Vec3, a: [Vec3; 3], id: u8) {
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let n = a[axis] * sign;
            let u = a[(axis + 1) % 3];
            let v = a[(axis + 2) % 3];
            let fc = c + n;
            let kind = if axis == 1 {
                if sign > 0.0 {
                    0
                } else {
                    1
                }
            } else {
                2
            };
            let q = [
                vert(fc - u - v, [0.0, 0.0], id, kind, 3),
                vert(fc + u - v, [1.0, 0.0], id, kind, 3),
                vert(fc + u + v, [1.0, 1.0], id, kind, 3),
                vert(fc - u + v, [0.0, 1.0], id, kind, 3),
            ];
            emit_quad(out, q, n);
        }
    }
}
