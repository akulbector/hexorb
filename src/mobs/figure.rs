use super::*;
use crate::craft::Item;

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
        .map(|t| world.grid.center(t))
        .max_by(|a, b| a.dot(up).total_cmp(&b.dot(up)))
    else {
        return feet;
    };
    let d = (support - up).length() * world.spec().r_sea;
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
            let feet = m.body.feet_world(world.spec());
            let s = feet.length() * (world.spec().q - 1.0) * m.state.herd.scale();
            let base = stance(world, feet, m.body.tile, m.body.y);
            let flash = m.state.hurt_flash > 0.0;
            let walk = (time * 9.0).sin() * m.body.vel.length().min(3.0) * 0.115;
            let sleeping=m.state.kind.def().behaviour==Behaviour::Resident && m.state.charge>0.5;
            let (base,up,fwd)=if sleeping {
                (base+up*s*0.31-fwd*s*0.74,fwd,-up)
            }else{(base,up,fwd)};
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
                let clipped=part.look==FLEECE && m.state.herd.graze>0.;
                let grow = if clipped {0.81} else {1. + part.swell * charge};
                let half = part.half.map(|h| h * grow);
                for sign in [1., -1.].into_iter().take(if part.pair { 2 } else { 1 }) {
                    let mut c = part.center;
                    c[0] *= sign;
                    rig.draw(out, c, half, if clipped { SLATE } else { part.look }, sign * walk * part.stride + charge * part.raise, half[1]);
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
        crate::mesh::push_box(out, center, [right * h[0] * s, u * h[1] * s, f * h[2] * s], id, true);
    }
}

/// How an armour plate moves with the figure.
#[derive(Clone, Copy, PartialEq)]
enum Moves {
    Body,
    Head,
    /// one plate per leg, swinging with it
    Legs,
    /// one plate per arm, swinging with it
    Arms,
}

/// A box drawn over the figure: centre, half size and pivot as in
/// `Rig::draw` (x mirrored for legs and arms).
struct Plate(Moves, [f32; 3], [f32; 3], f32);

/// The plates of each armour slot, in `ArmourSlot` order. Each is a little
/// larger than the part it covers so it shows on top.
const PLATES: [&[Plate]; 4] = [
    &[
        Plate(Moves::Head, [0., 0.3, 0.], [0.2, 0.07, 0.2], 0.),
        Plate(Moves::Head, [0.2, 0.17, -0.01], [0.022, 0.12, 0.185], 0.),
        Plate(Moves::Head, [-0.2, 0.17, -0.01], [0.022, 0.12, 0.185], 0.),
        Plate(Moves::Head, [0., 0.17, -0.2], [0.19, 0.12, 0.022], 0.),
    ],
    &[
        Plate(Moves::Body, [0., 1.13, 0.], [0.245, 0.29, 0.162], 0.),
        Plate(Moves::Arms, [0.304, 1.31, 0.], [0.1, 0.09, 0.12], 0.06),
    ],
    &[Plate(Moves::Body, [0., 0.82, 0.], [0.24, 0.06, 0.135], 0.), Plate(Moves::Legs, [0.115, 0.5, 0.], [0.115, 0.27, 0.127], 0.3)],
    &[Plate(Moves::Legs, [0.115, 0.1, 0.01], [0.118, 0.1, 0.135], 0.7)],
];

/// What tells players apart on their figure.
#[derive(Clone, Copy)]
pub struct Outfit {
    /// one of four cap colours
    pub cap: u8,
    /// drawn in the hurt colour
    pub hurt: bool,
    /// armour worn, in `ArmourSlot` order
    pub armour: [Item; 4],
    /// both arms held up in front
    pub guard: bool,
    /// item held in the right hand
    pub held: Item,
}

/// Where a player figure stands and how it is turned.
#[derive(Clone, Copy)]
pub struct Posture {
    /// feet position in world space
    pub feet: Vec3,
    pub up: Vec3,
    pub heading: Vec3,
    /// tilts the head
    pub pitch: f32,
    /// swing phase of arms and legs
    pub walk: f32,
}

/// A LAN player as others see them: a stocky figure with a blue tunic,
/// brown trousers, a tan head with a dark visor band and a coloured cap,
/// and the armour they wear; a helm replaces the cap.
pub fn mesh_player_into(spec: &PlanetSpec, out: &mut Vec<Vertex>, at: Posture, outfit: Outfit) {
    let Posture { feet, up, heading, pitch, walk } = at;
    let Outfit { cap, hurt, armour, guard, held } = outfit;
    let fwd = (heading - up * heading.dot(up)).normalize_or(tangent_frame(up).0);
    let right = fwd.cross(up).normalize();
    let s = feet.length().max(1e-3) * (spec.q - 1.0);
    let swing = walk.sin() * 0.35;
    let arm = |sign: f32| if guard { 1.25 } else { -sign * swing };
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
        rig.draw(out, [sign * 0.304, 1.12, 0.], [0.084, 0.305, 0.105], SHIRT, arm(sign), 0.25);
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
    if armour[0] == crate::craft::NOTHING {
        head.draw(out, [0., 0.36, 0.], [0.195, 0.04, 0.19], cap_id, 0., 0.);
        head.draw(out, [0., 0.338, 0.213], [0.19, 0.017, 0.045], cap_id, 0., 0.);
    }
    for (plates, item) in PLATES.iter().zip(armour) {
        let Some(wear) = item.def().wear else { continue };
        for &Plate(moves, c, h, pivot) in plates.iter() {
            match moves {
                Moves::Body => rig.draw(out, c, h, wear.look, 0., pivot),
                Moves::Head => head.draw(out, c, h, wear.look, 0., pivot),
                Moves::Legs | Moves::Arms => {
                    for sign in [-1., 1.] {
                        let angle = if moves == Moves::Legs { sign * swing } else { arm(sign) };
                        rig.draw(out, [sign * c[0], c[1], c[2]], h, wear.look, angle, pivot);
                    }
                }
            }
        }
    }
    if held != crate::craft::NOTHING {
        let ra = arm(1.0);
        let q = Quat::from_axis_angle(right, ra);
        let (au, af) = (q * up, q * fwd);
        let shoulder = feet + (right * 0.304 + up * 1.37) * s;
        let hand_pos = shoulder - au * 0.56 * s + af * 0.16 * s;
        crate::game::hand::push_item_3d(out, hand_pos, [right, af, -au], held, s * 1.25, 0.0);
    }
}

/// Ray test against a standing figure at `feet` (for player-versus-player hits).
pub fn ray_hits_figure(spec: &PlanetSpec, origin: Vec3, dir: Vec3, max: f32, feet: Vec3, up: Vec3) -> Option<f32> {
    let s = feet.length().max(1e-3) * (spec.q - 1.0);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stance_on_a_step_finds_the_supporting_hex() {
        let mut world = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = 500;
        let n = world.grid.neighbors(t)[0];
        world.set_edit(n, 51, world::STONE);
        let dir = world.grid.center(t).lerp(world.grid.center(n), 0.42).normalize();
        let feet = dir * world.spec().radius(52.);
        let anchor = stance(&world, feet, t, 52.);
        assert_eq!(world.grid.locate(anchor.normalize()), n);
        assert!((anchor.length() - feet.length()).abs() < 0.001);
        assert_eq!(stance(&world, feet, t, 52.4), feet);
    }

    #[test]
    fn moving_figures_stand_on_the_local_tangent_and_flash() {
        let w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let mut models = Mobs::new(1);
        let mut v = vec![];
        for up in [Vec3::Y, Vec3::new(0.4, -0.7, 0.3).normalize()] {
            let feet = up * w.spec().radius(51.);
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
