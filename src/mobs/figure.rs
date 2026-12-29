use super::*;
use crate::craft::Item;
use std::f32::consts::FRAC_PI_2;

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

/// Where figure boxes go: into a mesh, or into a ray test (see `pick`).
pub(super) trait Sink {
    /// One box with centre `c`, half axes `a` and material `look`.
    fn add(&mut self, c: Vec3, a: [Vec3; 3], look: Material);
}

impl Sink for Vec<Vertex> {
    fn add(&mut self, c: Vec3, a: [Vec3; 3], look: Material) {
        crate::mesh::push_box(self, c, a, look, true);
    }
}

impl Mobs {
    /// Triangles (as quads) for all mobs, written into `out`.
    pub fn mesh_into(&self, world: &World, time: f32, out: &mut Vec<Vertex>) {
        out.clear();
        for m in &self.list {
            if self.hide_hook && m.state.kind==super::Kind::Veilhook { continue; }
            mob_boxes(world, time, m, out);
        }
    }
}

/// The boxes of creature `m` at game time `time`, in the pose it is drawn in.
pub(super) fn mob_boxes(world: &World, time: f32, m: &Mob, out: &mut impl Sink) {
    let up = m.body.dir;
    let heading = m.state.heading;
    let fwd = (heading - up * heading.dot(up)).normalize_or(tangent_frame(up).0);
    let right = fwd.cross(up).normalize();
    let feet = m.body.feet_world(world.spec());
    let s = feet.length() * (world.spec().q - 1.0) * m.state.herd.scale();
    let base = stance(world, feet, m.body.tile, m.body.y);
    let flash = m.state.hurt_flash > 0.0;
    let walk = (time * 9.0).sin() * m.body.vel.length().min(3.0) * 0.115;
    let bond = m.state.bond;
    let (base,up,fwd)=if m.asleep() {
        (base+up*s*0.31-fwd*s*0.74,fwd,-up)
    } else if bond.sitting {
        // sitting: the hind end lowered, so the body tips back a little
        let tip = Quat::from_axis_angle(right, -0.35);
        (base - up * s * 0.08, tip * up, tip * fwd)
    }else{(base,up,fwd)};
    let rig = Rig {
        base,
        right,
        up,
        fwd,
        s,
        flash,
        carved: false,
    };
    let charge = m.state.charge;
    for part in m.state.kind.def().model {
        let clipped=part.look==FLEECE && m.state.herd.graze>0.;
        let grow = if clipped {0.81} else {1. + part.swell * charge};
        let half = part.half.map(|h| h * grow);
        for sign in [1., -1.].into_iter().take(if part.pair { 2 } else { 1 }) {
            let mut c = part.center;
            c[0] *= sign;
            let look = if clipped {
                SLATE
            } else if m.state.kind == Kind::Driftling && bond.collar == 1 && part.look == HARE_FUR {
                BEAK
            } else {
                part.look
            };
            rig.draw(out, c, half, look, sign * walk * part.stride + charge * part.raise, half[1]);
        }
    }
    if bond.pack {
        for side in [-1., 1.] {
            rig.draw(out, [side * 0.32, 1., -0.44], [0.12, 0.21, 0.23], LEATHER_WORN, 0., 0.);
            rig.draw(out, [side * 0.45, 1.04, -0.44], [0.02, 0.045, 0.05], GOLD, 0., 0.);
        }
    }
    if let (true, Some(mount)) = (bond.saddle, &m.state.kind.def().mount) {
        let (c, half) = mount.saddle;
        rig.draw(out, c, half, LEATHER_WORN, 0., half[1]);
    }
    if let (Some(_), Some(t)) = (bond.owner, &m.state.kind.def().tame) {
        rig.draw(out, t.collar.0, t.collar.1, COLLAR + bond.collar.min(5) as Material, 0., t.collar.1[1]);
    }
}

struct Rig {
    base: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    s: f32,
    flash: bool,
    /// drawn in wood where a player shows skin and clothes, as on a gear stand
    carved: bool,
}

impl Rig {
    // Pivot offsets are relative to the part centre, so rear legs rotate
    // around the rear hip rather than orbiting the middle of the torso.
    fn draw(&self, out: &mut impl Sink, c: [f32; 3], mut h: [f32; 3], look: Material, angle: f32, pivot: f32) {
        let Self {
            base,
            right,
            up,
            fwd,
            s,
            flash,
            carved,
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
        let id = if flash && look != EYE && look != EMBER {
            FLASH
        } else if carved && matches!(look, EYE | GOLD) {
            crate::world::LOG.material()
        } else if carved && (matches!(look, SKIN | SHIRT | TROUSERS | BOOT_HIDE | PATCH) || (TUNIC..TUNIC + 4).contains(&look) || (LOOK_SKIN_BASE..LOOK_PANTS_BASE + 6).contains(&look)) {
            crate::world::PLANKS.material()
        } else {
            look
        };
        out.add(center, [right * h[0] * s, u * h[1] * s, f * h[2] * s], id);
    }
}

impl Rig {
    // Child joints inherit the rotation of their parent. The centres of
    // hands and shoes then follow the forearm and shin through the stride.
    fn joint(&self, x: f32, y: f32, angle: f32) -> Rig {
        let turn = Quat::from_axis_angle(self.right, angle);
        Rig {
            base: self.base + (self.right * x + self.up * y) * self.s,
            up: turn * self.up,
            fwd: turn * self.fwd,
            ..*self
        }
    }

    /// Turns the rig about its forward axis, so a positive angle swings
    /// a hanging limb out to the left.
    fn splay(&self, angle: f32) -> Rig {
        let turn = Quat::from_axis_angle(self.fwd, angle);
        Rig { up: turn * self.up, right: turn * self.right, ..*self }
    }

    fn leg(&self, out: &mut Vec<Vertex>, sign: f32, angle: f32, armour: &[Item; 4], pants_mat: Material) {
        let thigh = self.joint(sign * 0.115, 0.80, angle);
        let bend = angle.min(0.) * 0.5;
        let shin = thigh.joint(0., -0.34, bend);
        let pants = armour[2].def().wear.map_or(pants_mat, |w| w.look);
        thigh.draw(out, [0., -0.16, 0.], [0.111, 0.19, 0.124], pants, 0., 0.);
        // Extend the leading shin just enough to plant the sole. The
        // trailing heel can lift as the foot rolls over the toe.
        let length = if angle >= 0. { 0.66 / angle.cos() - 0.34 } else { 0.32 };
        shin.draw(out, [0., -length * 0.5, 0.], [0.109, length * 0.5 + 0.024, 0.12], pants, 0., 0.);
        let ankle = shin.joint(0., -length, -(angle + bend) + angle.min(0.) * 0.65);
        let shoe = armour[3].def().wear.map_or(BOOT_HIDE, |w| w.look);
        ankle.draw(out, [0., -0.07, 0.018], [0.112, 0.07, 0.143], shoe, 0., 0.);
    }

    fn riding_leg(&self, out: &mut Vec<Vertex>, sign: f32, armour: &[Item; 4], pants_mat: Material) {
        let pants = armour[2].def().wear.map_or(pants_mat, |w| w.look);
        let hip = self.joint(sign * 0.19, 0.82, 0.);
        // Turn the thigh out as well as forward to clear the saddle.
        let turn = Quat::from_axis_angle(self.up, -sign * 0.65);
        let thigh = Rig { right: turn * self.right, fwd: turn * self.fwd, ..hip }.joint(0., 0., 1.08);
        thigh.draw(out, [0., -0.18, 0.], [0.115, 0.22, 0.12], pants, 0., 0.);
        let knee = thigh.base - thigh.up * 0.37 * self.s;
        let shin = Rig { base: knee, ..*self }.joint(0., 0., -0.31);
        shin.draw(out, [0., -0.16, 0.], [0.105, 0.19, 0.11], pants, 0., 0.);
        let shoe = armour[3].def().wear.map_or(BOOT_HIDE, |w| w.look);
        shin.joint(0., -0.32, 0.31).draw(out, [0., -0.06, 0.04], [0.11, 0.07, 0.15], shoe, 0., 0.);
    }

    /// `swing` turns the arm forward and `spread` lifts it out to the side.
    fn arm(&self, out: &mut Vec<Vertex>, sign: f32, (swing, spread): (f32, f32), outfit: Outfit, sleeve: Material, skin: Material) {
        let shoulder = self.joint(sign * 0.324, 1.37, swing).splay(-sign * spread);
        let elbow = shoulder.joint(0., -0.23, swing.abs().min(0.22) * 0.55);
        shoulder.draw(out, [0., -0.097, 0.], [0.104, 0.156, 0.126], sleeve, 0., 0.);
        elbow.draw(out, [0., -0.08, 0.], [0.101, 0.105, 0.123], sleeve, 0., 0.);
        if outfit.look.cloak_style == 3 {
            elbow.draw(out, [0., -0.175, 0.], [0.106, 0.025, 0.128], GOLD, 0., 0.);
        }
        elbow.draw(out, [0., -0.255, 0.], [0.098, 0.085, 0.118], skin, 0., 0.);
        if let Some(wear) = outfit.armour[1].def().wear {
            shoulder.draw(out, [0., -0.028, 0.], [0.111, 0.099, 0.136], wear.look, 0., 0.);
        }
        if sign > 0. && outfit.held != crate::craft::NOTHING {
            let hand = elbow.base + (elbow.fwd * 0.16 - elbow.up * 0.255) * self.s;
            let axes = if outfit.held.def().bow { [self.right, self.up, self.fwd] } else { held_basis(&elbow) };
            crate::game::hand::push_item_3d(out, hand, axes, outfit.held, self.s * 1.45, outfit.draw);
        }
        if sign < 0. && outfit.draw == 0. && outfit.off_hand != crate::craft::NOTHING {
            let hand = elbow.base - elbow.up * 0.26 * self.s + self.fwd * 0.12 * self.s;
            let axes = if outfit.guard { [self.right, self.up, self.fwd] } else { [self.fwd, self.up, -self.right] };
            crate::game::hand::push_item_3d(out, hand, axes, outfit.off_hand, self.s * 1.25, 0.);
        }
    }
}

/// Axes for an item held in the right hand of a forearm `elbow`. Item
/// models are flat outlines with the handle along their y axis. The handle
/// points forward and up out of the fist, and the outline is turned
/// outward about it, so a pick, axe or sword reads from the front and from
/// the side.
fn held_basis(elbow: &Rig) -> [Vec3; 3] {
    let (down, fwd) = (-elbow.up, elbow.fwd);
    let handle = (fwd * 0.75 - down * 0.66).normalize();
    let flat = (-down * 0.75 - fwd * 0.66).normalize();
    let across = (flat * 0.6 + elbow.right * 0.8).normalize();
    [across, handle, handle.cross(across)]
}

/// What tells players apart on their figure.
#[derive(Clone, Copy)]
pub struct Outfit {
    /// one of four shirt colours
    pub shirt: u8,
    /// drawn in the hurt colour
    pub hurt: bool,
    /// armour worn, in `ArmourSlot` order
    pub armour: [Item; 4],
    /// both arms held up in front
    pub guard: bool,
    /// item held in the right hand
    pub held: Item,
    pub off_hand: Item,
    pub draw: f32,
    pub look: crate::player::PlayerLook,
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
    /// 0 upright to 1 swimming: the body tips forward, the arms stroke
    /// and the legs kick
    pub swim: f32,
    /// 0 upright to 1 gliding: the body leans forward, the arms spread
    /// and a worn sailwing opens between them and the body
    pub glide: f32,
}

fn face(head: &Rig, out: &mut Vec<Vertex>, helmet: bool, look: crate::player::PlayerLook, shirt: Material) {
    let skin = look.skin_mat();
    let hair = look.hair_mat();
    let mut part = |c, h, mat| head.draw(out, c, h, mat, 0., 0.);
    part([0., 0.155, 0.], [0.18, 0.18, 0.18], skin);
    for sign in [-1., 1.] {
        part([sign * 0.082, 0.15, 0.181], [0.023, 0.031, 0.005], EYE);
        if !helmet {
            part([sign * 0.18, 0.124, 0.025], [0.018, 0.038, 0.035], skin);
        }
    }
    part([0., 0.052, 0.181], [0.042, 0.009, 0.004], hair);
    if !helmet {
        match look.hair_style {
            0 => {
                for sign in [-1., 1.] {
                    part([sign * 0.18, 0.208, -0.04], [0.012, 0.094, 0.155], hair);
                }
                part([0., 0.32, 0.], [0.196, 0.047, 0.196], hair);
                part([0., 0.16, -0.17], [0.19, 0.127, 0.025], hair);
                part([-0.108, 0.26, 0.177], [0.074, 0.033, 0.015], hair);
            }
            1 => {
                // Long drape past the neck.
                part([0., 0.32, 0.], [0.20, 0.05, 0.20], hair);
                part([0., 0.04, -0.175], [0.20, 0.26, 0.035], hair);
                for sign in [-1., 1.] {
                    part([sign * 0.19, 0.11, -0.03], [0.025, 0.20, 0.16], hair);
                }
            }
            2 => {
                // Tall central crest.
                part([0., 0.39, 0.], [0.07, 0.09, 0.20], hair);
                part([0., 0.32, -0.02], [0.17, 0.04, 0.19], hair);
            }
            _ => {
                // Twin side tufts.
                part([0., 0.32, 0.], [0.195, 0.045, 0.195], hair);
                for sign in [-1., 1.] {
                    part([sign * 0.23, 0.25, -0.02], [0.06, 0.075, 0.08], hair);
                }
            }
        }
        match look.head_style {
            1 => {
                // Brow headband.
                part([0., 0.245, 0.], [0.195, 0.032, 0.195], shirt);
            }
            2 => {
                // Wide brim hat.
                part([0., 0.34, 0.], [0.31, 0.025, 0.31], shirt);
                part([0., 0.41, 0.], [0.18, 0.065, 0.18], shirt);
                part([0., 0.37, 0.], [0.188, 0.02, 0.188], GOLD);
            }
            3 => {
                // Hooded cowl framing the face.
                part([0., 0.34, -0.01], [0.215, 0.055, 0.215], shirt);
                part([0., 0.16, -0.19], [0.21, 0.17, 0.035], shirt);
                for sign in [-1., 1.] {
                    part([sign * 0.20, 0.17, -0.02], [0.025, 0.16, 0.19], shirt);
                }
            }
            _ => {}
        }
    }
}

/// How far a swimming body tips forward from upright, in radians.
const SWIM_TILT: f32 = 1.3;
/// How far a gliding body leans forward from upright, in radians.
const GLIDE_TILT: f32 = 1.15;
/// How far a glider's arms lift out to the side, in radians.
const GLIDE_SPREAD: f32 = 1.5;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn mesh_player_into(spec: &PlanetSpec, out: &mut Vec<Vertex>, at: Posture, outfit: Outfit) {
    player_pose(spec, out, at, outfit, false, false);
}

pub fn mesh_rider_into(spec: &PlanetSpec, out: &mut Vec<Vertex>, at: Posture, outfit: Outfit) {
    player_pose(spec, out, at, outfit, true, false);
}

/// A gear stand: a wooden player figure wearing `armour` and holding
/// `held`, drawn with the same parts as a player.
pub fn mesh_stand_into(spec: &PlanetSpec, out: &mut Vec<Vertex>, at: Posture, armour: [Item; 4], held: Item) {
    let outfit = Outfit { shirt: 0, hurt: false, armour, guard: false, held, off_hand: crate::craft::NOTHING, draw: 0., look: crate::player::PlayerLook::DEFAULT };
    player_pose(spec, out, at, outfit, false, true);
}

/// Where the figure of the gear stand in cell (t, k) stands: on its base,
/// facing edge `facing` of its tile.
pub fn stand_posture(world: &World, t: u32, k: i32, facing: u8) -> Posture {
    let geo = world.grid.tile(t);
    let (up, n) = (geo.center, geo.sides as usize);
    let i = facing as usize % n;
    let heading = (geo.corners[i] + geo.corners[(i + 1) % n]) * 0.5 - up;
    let (rb, rt) = (world.spec().layer_radius(k), world.spec().layer_radius(k + 1));
    Posture { feet: up * (rb + STAND_BASE * (rt - rb)), up, heading, pitch: 0., walk: 0., swim: 0., glide: 0. }
}

/// Height of a gear stand's base, as a share of a block.
pub const STAND_BASE: f32 = 0.08;

fn player_pose(spec: &PlanetSpec, out: &mut Vec<Vertex>, at: Posture, outfit: Outfit, riding: bool, carved: bool) {
    let Posture { feet, up, heading, pitch, walk, swim, glide } = at;
    let Outfit { shirt, hurt, armour, guard, .. } = outfit;
    let fwd = (heading - up * heading.dot(up)).normalize_or(tangent_frame(up).0);
    let right = fwd.cross(up).normalize();
    let s = feet.length().max(1e-3) * (spec.q - 1.0);
    let swim = swim.clamp(0., 1.);
    let glide = glide.clamp(0., 1.);
    let swing = walk.sin() * 0.18;
    let stroke = |sign: f32| FRAC_PI_2 + FRAC_PI_2 * (walk * 0.8 + sign * FRAC_PI_2).sin();
    let arm = |sign: f32| {
        if guard { return 1.25; }
        if outfit.draw > 0. && outfit.held.def().bow {
            return if sign > 0. { 1.52 } else { 1.4 - 0.7 * outfit.draw };
        }
        lerp(lerp(-sign * swing * 1.25, stroke(sign), swim), 0., glide)
    };
    // A glider's legs trail together behind the body.
    let kick = |sign: f32| lerp(lerp(sign * swing, sign * (walk * 2.4).sin() * 0.3, swim), -0.08, glide);
    let colour = if outfit.look == crate::player::PlayerLook::DEFAULT && shirt != 0 {
        TUNIC + (shirt % 4) as Material
    } else {
        outfit.look.shirt_mat()
    };
    let skin_mat = outfit.look.skin_mat();
    let pants_mat = outfit.look.pants_mat();
    // Tip the body forward about the hips so a swimmer lies in the water
    // and a glider leans into the air.
    let lean = SWIM_TILT * swim + GLIDE_TILT * glide;
    let tilt = Quat::from_axis_angle(right, -lean);
    let hips = feet + up * 0.8 * s;
    let (up, fwd) = (tilt * up, tilt * fwd);
    let feet = hips - up * 0.8 * s;
    let rig = Rig {
        base: feet,
        right,
        up,
        fwd,
        s,
        flash: hurt,
        carved,
    };
    for sign in [-1., 1.] {
        if riding {
            rig.riding_leg(out, sign, &armour, pants_mat);
            rig.arm(out, sign, (0.92, 0.), outfit, colour, skin_mat);
        } else {
            rig.leg(out, sign, kick(sign), &armour, pants_mat);
            rig.arm(out, sign, (arm(sign), GLIDE_SPREAD * glide), outfit, colour, skin_mat);
        }
    }
    rig.draw(out, [0., 1.12, 0.], [0.224, 0.31, 0.16], colour, 0., 0.);
    if glide > 0. && armour[1].def().glides {
        sail(&rig, out, glide, armour[1].def().wear.map_or(colour, |w| w.look));
    }
    if !carved {
        match outfit.look.cloak_style {
            1 => {
                // Back shoulder cape.
                rig.draw(out, [0., 0.94, -0.19], [0.26, 0.44, 0.025], colour, 0., 0.);
                rig.draw(out, [0., 1.38, 0.0], [0.24, 0.04, 0.17], GOLD, 0., 0.);
            }
            2 => {
                // Bright woven waist sash.
                rig.draw(out, [0., 0.85, 0.], [0.235, 0.065, 0.17], GOLD, 0., 0.);
            }
            3 => {
                // High folded collar.
                rig.draw(out, [0., 1.42, -0.02], [0.18, 0.055, 0.15], GOLD, 0., 0.);
            }
            _ => {}
        }
    }
    rig.draw(out, [0., 0.816, 0.], [0.226, 0.045, 0.162], BOOT_HIDE, 0., 0.);
    rig.draw(out, [0., 0.816, 0.163], [0.055, 0.032, 0.006], GOLD, 0., 0.);
    rig.draw(out, [0., 1.43, 0.], [0.12, 0.06, 0.105], skin_mat, 0., 0.);
    // Positive pitch looks up. Rotate the whole head about one neck joint;
    // a swimmer or glider lifts it to look ahead.
    let q = Quat::from_axis_angle(right, pitch.clamp(-0.9, 0.9) * 0.75 + lean * 0.7);
    let head = Rig {
        base: feet + up * 1.46 * s,
        up: q * up,
        fwd: q * fwd,
        ..rig
    };
    face(&head, out, armour[0] != crate::craft::NOTHING || carved, outfit.look, colour);
    if let Some(wear) = armour[0].def().wear {
        head.draw(out, [0., 0.3, 0.], [0.2, 0.07, 0.2], wear.look, 0., 0.);
        for sign in [-1., 1.] {
            head.draw(out, [sign * 0.2, 0.17, -0.01], [0.022, 0.12, 0.185], wear.look, 0., 0.);
        }
        head.draw(out, [0., 0.17, -0.2], [0.19, 0.12, 0.022], wear.look, 0., 0.);
    }
    if let Some(wear) = armour[1].def().wear {
        rig.draw(out, [0., 1.13, 0.], [0.245, 0.29, 0.17], wear.look, 0., 0.);
    }
    if let Some(wear) = armour[2].def().wear {
        rig.draw(out, [0., 0.82, 0.], [0.24, 0.06, 0.165], wear.look, 0., 0.);
    }
}

/// The open sailwing: a sheet on each side from the body out to the
/// spread arm, from the shoulder down to the hips. `open` scales how far
/// it reaches out.
fn sail(rig: &Rig, out: &mut Vec<Vertex>, open: f32, cloth: Material) {
    let half = 0.38 * open;
    for sign in [-1., 1.] {
        rig.draw(out, [sign * (0.2 + half), 1.11, -0.03], [half, 0.27, 0.012], cloth, 0., 0.);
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
    fn eyes_and_shirt_follow_the_player_pose() {
        let spec = PlanetSpec::default_size();
        let mut v = Vec::new();
        for shirt in 0..4 {
            v.clear();
            let pose = Posture { feet: Vec3::Y * spec.r_sea, up: Vec3::Y, heading: -Vec3::Z, pitch: 0., walk: 0., swim: 0., glide: 0. };
            let outfit = Outfit { shirt, guard: false, off_hand: crate::craft::NOTHING, draw: 0., held: crate::craft::NOTHING, armour: [crate::craft::NOTHING; 4], hurt: false, look: crate::player::PlayerLook::DEFAULT };
            mesh_player_into(&spec, &mut v, pose, outfit);
            let want_shirt = if shirt == 0 { outfit.look.shirt_mat() } else { TUNIC + shirt as Material };
            assert!(v.iter().any(|p| unpack_material(p.data) == want_shirt));
            for side in [-1., 1.] {
                assert!(v.iter().any(|p| unpack_material(p.data) == EYE && p.pos[0] * side > 0.));
            }
        }
    }

    #[test]
    fn hands_reach_forward_to_guard_and_the_leading_shoe_stays_level() {
        let rig = Rig { base: Vec3::ZERO, right: Vec3::X, up: Vec3::Y, fwd: -Vec3::Z, s: 1., flash: false, carved: false };
        let mut v = Vec::new();
        let outfit = Outfit { shirt: 0, guard: true, off_hand: crate::craft::NOTHING, draw: 0., held: crate::craft::NOTHING, armour: [crate::craft::NOTHING; 4], hurt: false, look: crate::player::PlayerLook::DEFAULT };
        rig.arm(&mut v, 1., (1.25, 0.), outfit, outfit.look.shirt_mat(), outfit.look.skin_mat());
        let mut hands = v.iter().filter(|p| unpack_material(p.data) == outfit.look.skin_mat()).peekable();
        assert!(hands.peek().is_some() && hands.all(|p| p.pos[2] < -0.3 && p.pos[0] > 0.));
        v.clear();
        rig.leg(&mut v, 1., 0.2, &outfit.armour, outfit.look.pants_mat());
        let mut sole = v.iter().filter(|p| unpack_material(p.data) == BOOT_HIDE && p.pos[1] < 0.05);
        let y = sole.next().unwrap().pos[1];
        assert!(y.abs() < 1e-5 && sole.all(|p| (p.pos[1] - y).abs() < 1e-5));
    }

    #[test]
    fn a_held_tool_shows_its_outline_from_the_front_and_the_side() {
        let rig = Rig { base: Vec3::ZERO, right: Vec3::X, up: Vec3::Y, fwd: -Vec3::Z, s: 1., flash: false, carved: false };
        let elbow = rig.joint(0.324, 1.37, 0.).joint(0., -0.23, 0.);
        for item in [crate::craft::WOOD_PICK, crate::craft::STONE_AXE, crate::craft::IRON_SWORD] {
            let mut v = Vec::new();
            crate::game::hand::push_item_3d(&mut v, Vec3::ZERO, held_basis(&elbow), item, 1., 0.);
            let extent = |axis: Vec3| {
                let d = v.iter().map(|p| Vec3::from(p.pos).dot(axis));
                d.clone().fold(f32::MIN, f32::max) - d.fold(f32::MAX, f32::min)
            };
            // Seen from the front the outline spans right and up; from the side, forward and up.
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!(extent(axis) > 0.12, "{} spans only {} along {axis}", item.name(), extent(axis));
            }
        }
    }

    #[test]
    fn a_stand_is_wooden_and_wears_the_armour_it_holds() {
        let spec = PlanetSpec::default_size();
        let pose = Posture { feet: Vec3::Y * spec.r_sea, up: Vec3::Y, heading: -Vec3::Z, pitch: 0., walk: 0., swim: 0., glide: 0. };
        let mut v = Vec::new();
        mesh_stand_into(&spec, &mut v, pose, [crate::craft::NOTHING; 4], crate::craft::NOTHING);
        let bare = |m| v.iter().any(|p| unpack_material(p.data) == m);
        assert!(bare(crate::world::PLANKS.material()) && !bare(SKIN) && !bare(TUNIC) && !bare(EYE));
        v.clear();
        let iron = [crate::craft::IRON_HELM, crate::craft::IRON_CUIRASS, crate::craft::IRON_GREAVES, crate::craft::IRON_BOOTS];
        mesh_stand_into(&spec, &mut v, pose, iron, crate::craft::IRON_PICK);
        assert!(v.iter().any(|p| unpack_material(p.data) == IRON_WORN));
    }

    #[test]
    fn a_swimmer_lies_forward_with_the_head_up() {
        let spec = PlanetSpec::default_size();
        let feet = Vec3::Y * spec.r_sea;
        let s = feet.length() * (spec.q - 1.0);
        let outfit = Outfit { shirt: 0, guard: false, off_hand: crate::craft::NOTHING, draw: 0., held: crate::craft::NOTHING, armour: [crate::craft::NOTHING; 4], hurt: false, look: crate::player::PlayerLook::DEFAULT };
        let eyes = |swim: f32| {
            let mut v = Vec::new();
            mesh_player_into(&spec, &mut v, Posture { feet, up: Vec3::Y, heading: -Vec3::Z, pitch: 0., walk: 1., swim, glide: 0. }, outfit);
            let eye = v.iter().find(|p| unpack_material(p.data) == EYE).map(|p| (Vec3::from(p.pos) - feet) / s).unwrap();
            let top = v.iter().map(|p| (Vec3::from(p.pos) - feet).y / s).fold(f32::MIN, f32::max);
            (eye, top)
        };
        let (standing, tall) = eyes(0.);
        let (swimming, low) = eyes(1.);
        assert!(standing.y > 1.5 && tall > 1.7);
        assert!(low < 1.45, "a swimmer is no taller than {low}");
        assert!(-swimming.z > 0.8 && swimming.y > 0.6, "eyes ahead at {swimming}");
    }

    #[test]
    fn a_glider_leans_forward_with_arms_and_sailwing_spread() {
        let spec = PlanetSpec::default_size();
        let feet = Vec3::Y * spec.r_sea;
        let s = feet.length() * (spec.q - 1.0);
        let mut armour = [crate::craft::NOTHING; 4];
        armour[1] = crate::defs::items::SAILWING;
        let outfit = Outfit { shirt: 0, guard: false, off_hand: crate::craft::NOTHING, draw: 0., held: crate::craft::NOTHING, armour, hurt: false, look: crate::player::PlayerLook::DEFAULT };
        let sail = crate::defs::looks::SAIL_WORN;
        let figure = |glide: f32| {
            let mut v = Vec::new();
            mesh_player_into(&spec, &mut v, Posture { feet, up: Vec3::Y, heading: -Vec3::Z, pitch: 0., walk: 1., swim: 0., glide }, outfit);
            let at = |m: Material| -> Vec<Vec3> { v.iter().filter(|p| unpack_material(p.data) == m).map(|p| (Vec3::from(p.pos) - feet) / s).collect() };
            // the shorter of the reaches out to each side
            let reach = |m: Material| {
                let side = |sign: f32| at(m).iter().map(|p| p.x * sign).fold(0., f32::max);
                side(1.).min(side(-1.))
            };
            let eye = at(EYE)[0];
            let top = v.iter().map(|p| (Vec3::from(p.pos) - feet).y / s).fold(f32::MIN, f32::max);
            (reach(outfit.look.skin_mat()), reach(sail), eye, top)
        };
        let (hands, cloth, _, tall) = figure(0.);
        assert!(hands < 0.5 && cloth < 0.5 && tall > 1.7, "standing: hands {hands}, sail {cloth}, top {tall}");
        let (hands, cloth, eye, top) = figure(1.);
        assert!(hands > 0.75, "a glider's hands reach out to {hands}");
        assert!(cloth > 0.9, "the open sailwing reaches out to {cloth}");
        assert!(top < 1.5 && -eye.z > 0.6, "a glider leans forward: top {top}, eyes at {eye}");
    }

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
                assert!(v.iter().any(|p| unpack_material(p.data) == FLASH));
                let low = v.iter().map(|p| (Vec3::from(p.pos) - feet).dot(up)).fold(f32::INFINITY, f32::min);
                assert!(low.abs() < 0.001, "{kind:?} {low}");
            }
        }
    }
}
