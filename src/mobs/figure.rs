use super::*;

// Collision can hold a body on the lip of the next hex before its centre
// crosses the edge. Shift the stance towards that supporting tile only
// while standing at a layer boundary, never during jumps or falls.
pub fn stance(world: &World, feet: Vec3, tile: u32, y: f32) -> Vec3 {
    let k = y.round() as i32;
    if (y - k as f32).abs() > 0.015 {
        return feet;
    }
    let up = feet.normalize();
    let level = |t| world.get(t, k - 1).is_solid() && !world.get(t, k).is_solid();
    if level(tile) && world.grid.neighbors(tile).iter().all(|&t| level(t)) {
        return feet;
    }
    let Some(support) = world
        .grid
        .neighbors(tile)
        .iter()
        .copied()
        .chain(std::iter::once(tile))
        .filter(|&t| level(t))
        .map(|t| world.grid.centers[t as usize])
        .max_by(|a, b| a.dot(up).total_cmp(&b.dot(up)))
    else {
        return feet;
    };
    let d = (support - up).length() * R_SEA;
    if !(0.09..=1.05).contains(&d) {
        return feet;
    }
    up.lerp(support, (1. - 0.09 / d).clamp(0., 1.)).normalize() * feet.length()
}

impl Mobs {
    /// Triangles (as quads) for all mobs, written into `out`.
    pub fn mesh_into(&self, world: &World, time: f32, out: &mut Vec<Vertex>) {
        out.clear();
        for m in &self.list {
            let up = m.body.dir;
            let heading = m.state.heading;
            let fwd = (heading - up * heading.dot(up)).normalize_or(tangent_frame(up).0);
            let right = fwd.cross(up).normalize();
            let s = planet::radius(m.body.y + 1.0) - planet::radius(m.body.y);
            let base = stance(world, m.body.feet_world(), m.body.tile, m.body.y);
            let flash = m.state.hurt_flash > 0.0;
            let walk = (time * 9.0).sin() * m.body.vel.length().min(3.0) * 0.115;
            let rig = Rig {
                base,
                right,
                up,
                fwd,
                s,
                flash,
            };
            let charge = m.state.charge;
            for part in m.state.kind.def().model {
                let grow = 1. + part.swell * charge;
                let half = part.half.map(|h| h * grow);
                for sign in [1., -1.].into_iter().take(if part.pair { 2 } else { 1 }) {
                    let mut c = part.center;
                    c[0] *= sign;
                    rig.draw(out, c, half, part.look, sign * walk * part.stride + charge * part.raise, half[1]);
                }
            }
        }
    }
}

struct Rig {
    base: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    s: f32,
    flash: bool,
}

impl Rig {
    // Pivot offsets are relative to the part centre, so rear legs rotate
    // around the rear hip rather than orbiting the middle of the torso.
    fn draw(&self, out: &mut Vec<Vertex>, c: [f32; 3], mut h: [f32; 3], look: u8, angle: f32, pivot: f32) {
        let Self {
            base,
            right,
            up,
            fwd,
            s,
            flash,
        } = *self;
        let q = Quat::from_axis_angle(right, angle);
        let (u, f) = (q * up, q * fwd);
        let joint = base + (right * c[0] + up * (c[1] + pivot) + fwd * c[2]) * s;
        let mut center = joint - u * pivot * s;
        if (c[1] - h[1]).abs() < 0.001 {
            // Keep the lowest corner on the tangent plane without moving
            // the hip. This also accounts for the thickness of the foot.
            h[1] = (c[1] + pivot - h[2] * angle.sin().abs()) / (2. * angle.cos());
            center = joint - u * h[1] * s;
        }
        let id = if flash && look != EYE && look != EMBER { FLASH } else { look };
        push_box(out, center, [right * h[0] * s, u * h[1] * s, f * h[2] * s], id);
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
    let rig = Rig {
        base: feet,
        right,
        up,
        fwd,
        s,
        flash: hurt,
    };
    for sign in [-1., 1.] {
        rig.draw(out, [sign * 0.115, 0.40, 0.], [0.103, 0.40, 0.115], TROUSERS, sign * swing, 0.40);
        rig.draw(out, [sign * 0.304, 1.12, 0.], [0.084, 0.305, 0.105], SHIRT, -sign * swing, 0.25);
    }
    rig.draw(out, [0., 1.106, 0.], [0.23, 0.325, 0.145], SHIRT, 0., 0.);
    rig.draw(out, [0., 1.45, 0.], [0.12, 0.09, 0.105], SKIN, 0., 0.);
    // Positive pitch looks up. Rotate the whole head about one neck joint.
    let q = Quat::from_axis_angle(right, pitch.clamp(-0.9, 0.9) * 0.75);
    let head = Rig {
        base: feet + up * 1.46 * s,
        up: q * up,
        fwd: q * fwd,
        ..rig
    };
    head.draw(out, [0., 0.155, 0.], [0.18, 0.18, 0.18], SKIN, 0., 0.);
    head.draw(out, [0., 0.187, 0.17], [0.161, 0.045, 0.025], VISOR, 0., 0.);
    head.draw(out, [0., 0.36, 0.], [0.195, 0.04, 0.19], cap_id, 0., 0.);
    head.draw(out, [0., 0.338, 0.213], [0.19, 0.017, 0.045], cap_id, 0., 0.);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stance_on_a_step_finds_the_supporting_hex() {
        let mut world = World::flat(planet::Grid::new(), 50);
        let t = 500;
        let n = world.grid.neighbors(t)[0];
        world.set_edit(n, 51, world::STONE);
        let dir = world.grid.centers[t as usize].lerp(world.grid.centers[n as usize], 0.42).normalize();
        let feet = dir * planet::radius(52.);
        let anchor = stance(&world, feet, t, 52.);
        assert_eq!(world.grid.locate(anchor.normalize()), n);
        assert!((anchor.length() - feet.length()).abs() < 0.001);
        assert_eq!(stance(&world, feet, t, 52.4), feet);
    }

    #[test]
    fn moving_figures_stand_on_the_local_tangent_and_flash() {
        let w = World::flat(planet::Grid::new(), 50);
        let mut models = Mobs::new(1);
        let mut v = vec![];
        for up in [Vec3::Y, Vec3::new(0.4, -0.7, 0.3).normalize()] {
            let feet = up * planet::radius(51.);
            for &kind in Kind::ALL {
                models.list.clear();
                models.spawn(&w, kind, up, 51.);
                let m = &mut models.list[0];
                m.body.vel = m.state.heading * 3.;
                m.state.hurt_flash = 0.2;
                models.mesh_into(&w, 0.17, &mut v);
                assert!(v.iter().any(|p| p.data & 255 == FLASH as u32));
                let low = v.iter().map(|p| (Vec3::from(p.pos) - feet).dot(up)).fold(f32::INFINITY, f32::min);
                assert!(low.abs() < 0.001, "{kind:?} {low}");
            }
        }
    }
}
