//! First-person arm and held item pose + 3D geometry (blocks, fixtures, and
//! extruded 3D item icons), also shared by remote player figures.

use crate::craft::{Model, Item, NOTHING};
use crate::defs::items::ArmourSlot;
use crate::defs::looks::{self, Material};
use crate::mesh::{self, Vertex};
use crate::world::{World, AIR};
use glam::{Quat, Vec3};

/// Inputs driving the first-person hand pose for one frame.
#[derive(Clone, Copy, Debug)]
pub struct HandState {
    pub marked: bool,
    pub item: Item,
    pub off_hand: Item,
    /// 0 at rest, > 0 during dig/attack/place swing (0..=1).
    pub swing: f32,
    /// Holding right mouse with a sword.
    pub guarding: bool,
    /// Eating progress in 0..=1 (> 0 while chewing food).
    pub eat_phase: f32,
    /// Launcher draw fraction in 0..=1 (> 0 while drawing sling or fishing line).
    pub draw_frac: f32,
    pub bob_phase: f32,
    pub bob_amp: f32,
    pub view_bob: bool,
    pub time: f32,
    /// the two readings of a held daywheel or homeneedle (`game::dials`)
    pub dial: Option<[f32; 2]>,
}

impl Default for HandState {
    fn default() -> Self {
        Self {
            marked: false,
            item: NOTHING,
            off_hand: NOTHING,
            swing: 0.0,
            guarding: false,
            eat_phase: 0.0,
            draw_frac: 0.0,
            bob_phase: 0.0,
            bob_amp: 0.0,
            view_bob: true,
            time: 0.0,
            dial: None,
        }
    }
}

/// Camera-local offset `(right, up, forward)` and Euler rotation `(pitch, yaw, roll)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandPose {
    pub offset: Vec3,
    pub rot: Vec3,
}

/// Compute the camera-local pose for the held item and arm from `st`.
pub fn hand_pose(st: &HandState) -> HandPose {
    let is_block = st.item.def().places.is_some();
    let base_off = if st.item == NOTHING {
        Vec3::new(0.40, -0.34, 0.52)
    } else if is_block {
        Vec3::new(0.36, -0.30, 0.58)
    } else {
        Vec3::new(0.36, -0.28, 0.56)
    };
    let base_rot = if is_block {
        Vec3::new(0.14, 0.62, -0.10)
    } else {
        Vec3::new(0.08, -0.22, -0.10)
    };

    // Subtle idle breathing + walk bob.
    let mut off = base_off + Vec3::new(0.0, (st.time * 1.8).sin() * 0.006, 0.0);
    let mut rot = base_rot;
    if st.view_bob && st.bob_amp > 1e-4 {
        let bx = st.bob_phase.cos() * 0.026 * st.bob_amp;
        let by = -(st.bob_phase * 2.0).sin().abs() * 0.022 * st.bob_amp;
        off += Vec3::new(bx, by, 0.0);
    }

    if st.guarding {
        off = Vec3::new(0.15, -0.11, 0.48);
        rot = Vec3::new(0.36, -0.92, 0.88);
    } else if st.eat_phase > 0.0 {
        let chew = (st.eat_phase * std::f32::consts::TAU * 3.0).sin();
        off = Vec3::new(0.12, -0.12 + chew * 0.032, 0.40 + chew * 0.015);
        rot = Vec3::new(0.28 + chew * 0.14, 0.40, -0.24);
    } else if st.draw_frac > 0.0 {
        let f = st.draw_frac.clamp(0.0, 1.0);
        let tremor = if f > 0.72 { (st.time * 42.0).sin() * 0.005 * (f - 0.72) } else { 0.0 };
        off = Vec3::new(0.32 + 0.05 * f + tremor, -0.22 + 0.09 * f, 0.56 - 0.16 * f);
        rot = Vec3::new(0.45 * f, -0.28 - 0.18 * f, -0.12 + 0.15 * f);
    }

    if st.item.def().bow {
        let f = st.draw_frac;
        off = Vec3::new(0.36 - 0.16 * f, -0.24 + 0.18 * f, 0.61 + 0.17 * f);
        rot = Vec3::new(0.02, 0.16, -0.32 + 0.13 * f);
    }

    if st.swing > 0.0 {
        let s = (st.swing.clamp(0.0, 1.0) * std::f32::consts::PI).sin();
        let s2 = s * s;
        off += Vec3::new(-0.19 * s, -0.14 * s2, 0.14 * s);
        rot += Vec3::new(-1.12 * s, -0.35 * s, 0.42 * s);
    }

    HandPose { offset: off, rot }
}

struct ItemBoxer<'a> {
    out: &'a mut Vec<Vertex>,
    origin: Vec3,
    rx: Vec3,
    ry: Vec3,
    rz: Vec3,
}

impl ItemBoxer<'_> {
    fn push(&mut self, c: [f32; 3], h: [f32; 3], mat: Material, shade: bool) {
        let center = self.origin + self.rx * c[0] + self.ry * c[1] + self.rz * c[2];
        mesh::push_box(self.out, center, [self.rx * h[0], self.ry * h[1], self.rz * h[2]], mat, shade);
    }

    fn bow(&mut self, draw: f32) {
        let x = self.rx;
        let y = self.ry;
        let z = self.rz;
        let grip = self.origin;
        let mut segment = |a: Vec3, b: Vec3, width: f32, mat| {
            let d = (b - a) * 0.5;
            let edge = d.cross(x).normalize_or_zero() * x.length() * width;
            mesh::push_box(self.out, (a + b) * 0.5, [x * width, d * 1.04, edge], mat, false);
        };
        let nock = grip - z * (0.14 + 0.31 * draw);
        for side in [-1., 1.] {
            let mid = grip + y * side * 0.18 - z * 0.035;
            let tip = grip + y * side * (0.36 - 0.055 * draw) - z * (0.14 + 0.08 * draw);
            segment(grip, mid, 0.021, looks::LEATHER_WORN);
            segment(mid, tip, 0.016, looks::GOLD);
            segment(tip, nock, 0.003, looks::CREAM);
        }
        if draw > 0. {
            let tip = nock + z * 0.63;
            segment(nock, tip, 0.008, looks::HOOF);
            segment(tip, tip + z * 0.045, 0.017, looks::IRON_WORN);
            segment(nock, nock + z * 0.075, 0.014, looks::CREAM);
        }
    }

    fn handle(&mut self, x0: f32, slope: f32, y0: f32, half: [f32; 3]) {
        for i in 0..5 {
            let t = (i as f32 - 2.0) * 0.048;
            self.push([x0 + t * slope, t + y0, 0.0], half, looks::HOOF, false);
        }
    }
}

fn push_model(b: &mut ItemBoxer<'_>, model: Model, mat: Material, draw_frac: f32) {
    let wood = looks::HOOF;
    let thick = 0.024;
    match model {
        Model::Block => b.push([0.0, 0.0, 0.0], [0.12, 0.12, 0.12], mat, false),
        Model::Stick => b.handle(0.0, 0.55, 0.0, [0.024, 0.036, thick]),
        Model::Pick(_) => {
            // Angled handle + curved 3-part pickaxe head with thickness.
            b.handle(-0.03, 0.4, -0.02, [0.022, 0.035, thick]);
            b.push([0.04, 0.12, 0.0], [0.095, 0.026, thick * 1.15], mat, false);
            b.push([-0.07, 0.085, 0.0], [0.032, 0.032, thick * 1.05], mat, false);
            b.push([0.135, 0.065, 0.0], [0.028, 0.052, thick * 1.05], mat, false);
        }
        Model::Axe(_) => {
            b.handle(-0.02, 0.3, -0.02, [0.022, 0.035, thick]);
            b.push([0.07, 0.09, 0.0], [0.075, 0.058, thick * 1.2], mat, false);
            b.push([0.11, 0.03, 0.0], [0.042, 0.036, thick], mat, false);
        }
        Model::Shovel(_) => {
            b.handle(0.0, 0.0, -0.04, [0.022, 0.035, thick]);
            b.push([0.0, 0.12, 0.0], [0.068, 0.075, thick * 0.9], mat, false);
        }
        Model::Sword(_) => {
            // Pommel, grip, crossguard, and thick tapered blade.
            b.push([0.0, -0.15, 0.0], [0.030, 0.026, thick * 1.1], looks::SLATE, false);
            b.push([0.0, -0.10, 0.0], [0.022, 0.052, thick], wood, false);
            b.push([0.0, -0.04, 0.0], [0.088, 0.022, thick * 1.2], wood, false);
            b.push([0.0, 0.095, 0.0], [0.034, 0.125, thick * 0.85], mat, false);
            b.push([0.0, 0.235, 0.0], [0.020, 0.032, thick * 0.7], mat, false);
        }
        Model::Sling(_) => {
            let pull = draw_frac.clamp(0.0, 1.0);
            b.push([-0.065, 0.06, -0.02 * pull], [0.016, 0.095, 0.016], looks::CREAM, false);
            b.push([0.065, 0.06, -0.02 * pull], [0.016, 0.095, 0.016], looks::CREAM, false);
            b.push([0.0, -0.04 - 0.04 * pull, -0.07 * pull], [0.062, 0.038, 0.032], mat, false);
            if pull > 0.08 {
                b.push([0.0, -0.02 - 0.04 * pull, -0.06 * pull], [0.036, 0.036, 0.036], looks::PEBBLE, false);
            }
        }
        Model::Gem(_) => {
            b.push([0.0, 0.0, 0.0], [0.055, 0.105, 0.045], mat, false);
            b.push([0.0, 0.0, 0.0], [0.095, 0.055, 0.045], mat, false);
        }
        Model::Chunk(_) => {
            b.push([0.0, 0.0, 0.0], [0.095, 0.078, 0.062], mat, false);
            b.push([0.045, 0.035, 0.012], [0.055, 0.048, 0.048], mat, false);
        }
        Model::Ingot(_) => {
            b.push([0.0, -0.01, 0.0], [0.11, 0.046, 0.062], mat, false);
            b.push([0.0, 0.035, 0.0], [0.085, 0.018, 0.048], mat, false);
        }
        Model::Seed(_) => {
            for (dx, dy, dz) in [(-0.045, -0.02, 0.01), (0.015, 0.035, -0.01), (0.055, -0.03, 0.015)] {
                b.push([dx, dy, dz], [0.032, 0.042, 0.022], mat, false);
            }
        }
        Model::Armour(slot, _) => {
            let rects: &[[f32; 4]] = match slot {
                ArmourSlot::Head => &[[-0.08, 0.04, 0.08, 0.09], [-0.08, -0.06, -0.04, 0.04], [0.04, -0.06, 0.08, 0.04]],
                ArmourSlot::Body => &[[-0.11, 0.03, 0.11, 0.09], [-0.07, -0.09, 0.07, 0.03]],
                ArmourSlot::Legs => &[[-0.08, 0.04, 0.08, 0.09], [-0.08, -0.09, -0.02, 0.04], [0.02, -0.09, 0.08, 0.04]],
                ArmourSlot::Feet => &[[-0.09, -0.07, -0.02, 0.02], [0.02, -0.07, 0.09, 0.02]],
            };
            for &[x0, y0, x1, y1] in rects {
                b.push([(x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.0], [(x1 - x0) * 0.5, (y1 - y0) * 0.5, 0.032], mat, false);
            }
        }
        Model::Raft(_) => {
            b.push([0.0, -0.02, 0.0], [0.13, 0.025, 0.09], mat, false);
            b.push([0.0, 0.01, 0.0], [0.10, 0.015, 0.022], looks::HOOF, false);
        }
    }
}

/// The rim and face of a held dial, and the looks of its two marks.
fn dial_looks(item: Item) -> Option<(Material, Material)> {
    match item {
        crate::craft::DAYWHEEL => Some((looks::GOLD, looks::SLATE)),
        crate::craft::HOMENEEDLE => Some((looks::IRON_WORN, looks::CREAM)),
        _ => None,
    }
}

/// The live reading on a held dial: the sun and moon of a daywheel, or a
/// homeneedle's needle, at `turns` clockwise from the top of the face.
fn push_dial_marks(out: &mut Vec<Vertex>, at: Vec3, [bx, by, bz]: [Vec3; 3], item: Item, turns: [f32; 2]) {
    let dir = |t: f32| {
        let a = t * std::f32::consts::TAU;
        bx * a.sin() + by * a.cos()
    };
    let front = at - bz * 0.019;
    if item == crate::craft::DAYWHEEL {
        for (t, look) in [(turns[1], looks::CREAM), (turns[0], looks::GOLD)] {
            mesh::push_box(out, front + dir(t) * 0.055, [bx * 0.02, by * 0.02, bz * 0.005], look, false);
        }
    } else {
        for (t, look) in [(turns[0], looks::ROSE), (turns[1], looks::SLATE)] {
            let d = dir(t);
            mesh::push_box(out, front + d * 0.038, [d * 0.038, d.cross(bz) * 0.011, bz * 0.005], look, false);
        }
    }
}

/// Push a 3D item (small block, fixture, or extruded 3D icon with thickness)
/// centered at `origin` with orthonormal right/up/forward basis scaled by `scale`.
pub fn push_item_3d(out: &mut Vec<Vertex>, origin: Vec3, basis: [Vec3; 3], item: Item, scale: f32, draw_frac: f32) {
    let [rx, ry, rz] = basis.map(|v| v * scale);
    let mut b = ItemBoxer { out, origin, rx, ry, rz };
    let def = item.def();
    if def.bow { b.bow(draw_frac); return; }
    if let Some(shot) = def.ammo.filter(|s| s.def().arrow.is_some()) {
        b.push([0., 0., 0.], [0.012, 0.22, 0.012], looks::LEATHER_WORN, false);
        b.push([0., 0.21, 0.], [0.03, 0.04, 0.03], shot.def().look, false);
        b.push([0., -0.18, 0.], [0.035, 0.04, 0.012], looks::CREAM, false);
        return;
    }
    if let Some((rim, face)) = dial_looks(item) {
        b.push([0.0, 0.0, 0.0], [0.11, 0.11, 0.014], rim, false);
        b.push([0.0, 0.0, -0.008], [0.088, 0.088, 0.008], face, false);
        return;
    }
    if def.map_scale.is_some() {
        b.push([0.0, 0.0, 0.0], [0.15, 0.17, 0.012], looks::CREAM, false);
        b.push([0.0, 0.0, 0.008], [0.125, 0.145, 0.006], looks::LEATHER_WORN, false);
        return;
    }
    if def.shield {
        b.push([0., 0., 0.], [0.205, 0.24, 0.028], looks::IRON_WORN, false);
        b.push([0., -0.24, 0.], [0.135, 0.05, 0.027], looks::IRON_WORN, false);
        for i in -2..=2 {
            b.push([i as f32 * 0.07, 0., 0.], [0.032, 0.21, 0.033], looks::LEATHER_WORN, false);
        }
        b.push([0., 0., 0.], [0.062, 0.062, 0.053], looks::GOLD, false);
        return;
    }
    if let Some(block) = def.places {
        if let Some(fix) = &block.def().fixture {
            let ((sw, sh), (hw, hh)) = (fix.stem, fix.head);
            let k = 0.42;
            b.push([0.0, -0.10 + sh * k, 0.0], [sw * k, sh * k, sw * k], fix.stem_look.material(), false);
            b.push([0.0, -0.10 + (2.0 * sh + hh) * k, 0.0], [hw * k, hh * k, hw * k], block.material(), false);
            return;
        }
        if block.is_plant() {
            b.push([0.0, 0.0, 0.0], [0.13, 0.16, 0.025], block.material(), false);
            return;
        }
        b.push([0.0, 0.0, 0.0], [0.14, 0.14, 0.14], block.material(), true);
        return;
    }
    if let Some(kind) = def.summons {
        b.push([0., 0., 0.], [0.09, 0.10, 0.055], kind.def().model[0].look, false);
        for side in [-1., 1.] {
            b.push([0.10 * side, 0.035, 0.], [0.026, 0.12, 0.04], looks::GOLD, false);
            b.push([0.04 * side, 0.02, 0.], [0.017, 0.025, 0.06], looks::SEAM_GLOW, false);
        }
        return;
    }
    let mat = looks::drop_material(item);
    if def.bucket.is_some() || def.returns.is_some() {
        b.push([0.0, -0.02, 0.0], [0.105, 0.095, 0.085], looks::LEATHER_WORN, false);
        b.push([0.0, 0.07, 0.0], [0.115, 0.02, 0.095], looks::GOLD, false);
        let fill_mat = if def.bucket == Some(AIR) { looks::SLATE } else { mat };
        b.push([0.0, 0.04, 0.0], [0.088, 0.035, 0.068], fill_mat, false);
        return;
    }
    push_model(&mut b, def.model, mat, draw_frac);
}

/// Build the first-person arm and held item into `out` in world space around
/// the camera, lit by the world light at the player's position.
pub fn mesh_first_person(
    world: &World,
    eye: Vec3,
    look_dir: Vec3,
    up: Vec3,
    tile: u32,
    st: &HandState,
    out: &mut Vec<Vertex>,
) {
    out.clear();
    let fwd = look_dir.normalize_or(Vec3::Z);
    let right = fwd.cross(up).normalize_or(crate::planet::tangent_frame(fwd).0);
    let cam_up = right.cross(fwd).normalize();
    let pose = hand_pose(st);

    let anchor = eye + right * pose.offset.x + cam_up * pose.offset.y + fwd * pose.offset.z;
    let q = Quat::from_axis_angle(cam_up, pose.rot.y)
        * Quat::from_axis_angle(right, pose.rot.x)
        * Quat::from_axis_angle(fwd, pose.rot.z);
    let bx = q * right;
    let by = q * cam_up;
    let bz = q * fwd;

    if st.item == NOTHING {
        // Bare forearm: blue tunic sleeve near the bottom-right edge, tan hand reaching forward.
        let arm_q = Quat::from_axis_angle(right, 0.28) * Quat::from_axis_angle(cam_up, -0.32);
        let ax = arm_q * bx;
        let ay = arm_q * by;
        let az = arm_q * bz;
        let hand_anchor = anchor + right * 0.08 - cam_up * 0.02;
        mesh::push_box(out, hand_anchor - az * 0.15 - ay * 0.04, [ax * 0.064, ay * 0.064, az * 0.14], looks::SHIRT, false);
        mesh::push_box(out, hand_anchor + az * 0.04 + ay * 0.01, [ax * 0.058, ay * 0.058, az * 0.09], looks::SKIN, false);
    } else if st.item.def().map_scale.is_some() {
        let (mc, mx, my, mz) = held_map_frame(eye, right, cam_up, fwd, st, true);
        // Wooden backing frame + hands gripping both sides of the raised chart.
        mesh::push_box(out, mc + mz * 0.012, [mx * 0.215, my * 0.215, mz * 0.008], looks::LEATHER_WORN, false);
        for side in [-1.0f32, 1.0] {
            mesh::push_box(out, mc + mx * (side * 0.23) - my * 0.09 + mz * 0.01, [mx * 0.036, my * 0.08, mz * 0.036], looks::SKIN, false);
            mesh::push_box(out, mc + mx * (side * 0.27) - my * 0.20 + mz * 0.03, [mx * 0.045, my * 0.09, mz * 0.045], looks::SHIRT, false);
        }
    } else {
        // Forearm gripping the base of the held item.
        mesh::push_box(
            out,
            anchor + bx * 0.07 - by * 0.16 - bz * 0.09,
            [bx * 0.048, by * 0.11, bz * 0.052],
            looks::SKIN,
            false,
        );
        mesh::push_box(
            out,
            anchor + bx * 0.10 - by * 0.28 - bz * 0.15,
            [bx * 0.056, by * 0.10, bz * 0.062],
            looks::SHIRT,
            false,
        );
        let first = out.len();
        push_item_3d(out, anchor, [bx, by, bz], st.item, 1.0, st.draw_frac);
        if let Some(turns) = st.dial {
            push_dial_marks(out, anchor, [bx, by, bz], st.item, turns);
        }
        if st.marked {
            for v in &mut out[first..] { v.data |= 1 << 28; }
        }
    }

    if st.off_hand != NOTHING && !(st.item.def().bow && st.draw_frac > 0.) {
        if st.off_hand.def().map_scale.is_some() && st.item.def().map_scale.is_none() {
            let (mc, mx, my, mz) = held_map_frame(eye, right, cam_up, fwd, st, false);
            mesh::push_box(out, mc + mz * 0.012, [mx * 0.19, my * 0.19, mz * 0.008], looks::LEATHER_WORN, false);
            mesh::push_box(out, mc - mx * 0.205 - my * 0.08 + mz * 0.01, [mx * 0.034, my * 0.075, mz * 0.034], looks::SKIN, false);
            mesh::push_box(out, mc - mx * 0.24 - my * 0.18 + mz * 0.03, [mx * 0.042, my * 0.085, mz * 0.042], looks::SHIRT, false);
        } else if st.off_hand.def().map_scale.is_none() {
            let (x, y) = if st.guarding { (-0.24, -0.15) } else { (-0.42, -0.34) };
            let center = eye + right * x + cam_up * y + fwd * 0.6;
            push_item_3d(out, center, [right, cam_up, fwd], st.off_hand, 0.9, 0.);
        }
    }

    // Light by the brighter of the player's eye cell and the cell just in front,
    // plus any light given off by a held torch/lamp/lantern.
    let k = world.spec().layer_of_radius(eye.length()).floor() as i32;
    let lv = crate::world::light::brighter(world.light(tile, k), world.light(tile, k + 1));
    let held_l = [st.item, st.off_hand].into_iter().filter_map(|i| i.def().places).map(|b| b.def().light).max().unwrap_or(0);
    let sky = crate::world::light::sky(lv);
    let blk = crate::world::light::block(lv).max(held_l);
    let packed = mesh::light::flat(crate::world::light::pack(sky, blk));
    for v in out.iter_mut() {
        v.light = packed;
    }
}

/// World-space center and basis `(right, up, forward)` of the held map face.
fn held_map_frame(eye: Vec3, right: Vec3, cam_up: Vec3, fwd: Vec3, st: &HandState, in_main: bool) -> (Vec3, Vec3, Vec3, Vec3) {
    let bob_x = if st.view_bob && st.bob_amp > 1e-4 { st.bob_phase.cos() * 0.014 * st.bob_amp } else { 0.0 };
    let bob_y = if st.view_bob && st.bob_amp > 1e-4 { -(st.bob_phase * 2.0).sin().abs() * 0.012 * st.bob_amp } else { 0.0 };
    let breath = (st.time * 1.6).sin() * 0.004;
    let (ox, oy, oz, yaw, pitch) = if in_main {
        (0.24 + bob_x, -0.075 + bob_y + breath, 0.54, -0.16, -0.10)
    } else {
        (-0.30 + bob_x, -0.10 + bob_y + breath, 0.58, 0.22, -0.08)
    };
    let center = eye + right * ox + cam_up * oy + fwd * oz;
    let q = Quat::from_axis_angle(cam_up, yaw) * Quat::from_axis_angle(right, pitch);
    (center, q * right, q * cam_up, q * fwd)
}

/// Build the 4 world-space textured quad vertices for a held map in main or off hand.
pub fn held_map_quad(
    world: &World,
    eye: Vec3,
    look_dir: Vec3,
    up: Vec3,
    tile: u32,
    st: &HandState,
    in_main: bool,
) -> [crate::render::MapVertex; 4] {
    let fwd = look_dir.normalize_or(Vec3::Z);
    let right = fwd.cross(up).normalize_or(crate::planet::tangent_frame(fwd).0);
    let cam_up = right.cross(fwd).normalize();
    let (center, mx, my, _mz) = held_map_frame(eye, right, cam_up, fwd, st, in_main);
    let half = if in_main { 0.20 } else { 0.176 };
    let k = world.spec().layer_of_radius(eye.length()).floor() as i32;
    let lv = crate::world::light::brighter(world.light(tile, k), world.light(tile, k + 1));
    let sky = crate::world::light::sky(lv) as f32 / 15.0;
    let blk = crate::world::light::block(lv) as f32 / 15.0;
    // Keep the chart legible even in dim caves or night while still responding to light.
    let shade = 0.42 + 0.58 * sky.max(blk);
    let mk = |sx: f32, sy: f32, u: f32, v: f32| crate::render::MapVertex {
        pos: (center + mx * (sx * half) + my * (sy * half)).to_array(),
        uv: [u, v],
        shade,
    };
    [
        mk(-1.0, 1.0, 0.0, 0.0),
        mk(1.0, 1.0, 1.0, 0.0),
        mk(1.0, -1.0, 1.0, 1.0),
        mk(-1.0, -1.0, 0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft;
    use crate::planet::{Grid, PlanetSpec};

    #[test]
    fn hand_pose_varies_distinctly_for_each_action() {
        let idle = hand_pose(&HandState { item: craft::IRON_SWORD, ..Default::default() });
        let walk = hand_pose(&HandState { item: craft::IRON_SWORD, bob_phase: 0.9, bob_amp: 1.0, view_bob: true, ..Default::default() });
        let swing = hand_pose(&HandState { item: craft::IRON_SWORD, swing: 0.5, ..Default::default() });
        let guard = hand_pose(&HandState { item: craft::IRON_SWORD, guarding: true, ..Default::default() });
        let eat = hand_pose(&HandState { item: craft::ROAST, eat_phase: 0.4, ..Default::default() });
        let draw = hand_pose(&HandState { item: craft::SLING, draw_frac: 0.9, ..Default::default() });

        assert!(walk.offset.distance(idle.offset) > 0.01, "walking should bob the hand");
        assert!(swing.rot.x < idle.rot.x - 0.8, "swing should pitch forward sharply");
        assert!(guard.offset.x < idle.offset.x - 0.15 && guard.rot.z > 0.5, "guard should raise sword across front");
        assert!(eat.offset.y > idle.offset.y + 0.1 && eat.offset.z < idle.offset.z - 0.1, "eating should bring food near mouth");
        assert!(draw.offset.z < idle.offset.z - 0.1 && draw.rot.x > idle.rot.x + 0.3, "drawing sling should pull back");

        // Disabling view bob suppresses walk bobbing.
        let no_bob = hand_pose(&HandState { item: craft::IRON_SWORD, bob_phase: 0.9, bob_amp: 1.0, view_bob: false, ..Default::default() });
        assert_eq!(no_bob, idle);
    }

    #[test]
    fn every_item_icon_builds_valid_3d_held_geometry() {
        let world = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        let eye = Vec3::Y * world.spec().radius(52.6);
        let tile = world.grid.locate(Vec3::Y);
        let samples = [
            NOTHING,
            craft::STONE,
            craft::PITCH_TORCH,
            craft::WINDOW,
            craft::LOG,
            craft::STICK,
            craft::IRON_PICK,
            craft::IRON_AXE,
            craft::IRON_SHOVEL,
            craft::IRON_SWORD,
            craft::SLING,
            craft::GLIMMER,
            craft::ROAST,
            craft::IRON_BAR,
            craft::WATER_PAIL,
            craft::SEEDS,
            craft::IRON_CUIRASS,
        ];
        let mut verts = Vec::new();
        for item in samples {
            let st = HandState { item, draw_frac: if item == craft::SLING { 0.8 } else { 0.0 }, ..Default::default() };
            mesh_first_person(&world, eye, Vec3::Z, Vec3::Y, tile, &st, &mut verts);
            assert!(!verts.is_empty() && verts.len() % 4 == 0, "item {} produced invalid mesh", item.name());
            assert!(verts.iter().all(|v| Vec3::from(v.pos).is_finite()));
        }
    }
}
