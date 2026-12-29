//! How the Quakeback looks: a low six-legged beast with a broad head, two
//! ivory tusks and a back of grey stone plates. At the second stage glowing
//! seams show between its plates; at the third most plates are gone and
//! its back is bare and molten. Its warnings show on the beast and on the
//! ground: before a charge it lowers its head and scrapes with a front
//! foot while red marks run out along its path; before a stomp it rears
//! up on its back legs inside a red ring; before a hurl it lifts a boulder
//! over its head while a red ring marks where it will land. Winded, it
//! slumps with its tusks in the ground and its eyes dim. While the cairn
//! rouses it, light rises from the six bricks one by one and the ground
//! cracks where it will come up. Its health shows as a bar at the top of
//! the screen in a fight.

use super::*;
use crate::defs::looks::{Material, QUAKE_CORE, QUAKE_HIDE, QUAKE_IVORY, QUAKE_MARK, QUAKE_SEAM, QUAKE_SHELL};
use crate::game::boss::draw::{draw_boss_tell, ring, BossTell};
use mesh::push_box;
use std::f32::consts::TAU;

/// Layers it sinks below the ground while it climbs out or burrows.
const SINK: f32 = 4.0;
/// Seconds after the cairn is lit at which each brick's light rises.
const BRICK_EVERY: f32 = 0.4;

/// Blocks from the camera inside which a part of it is not drawn, so a
/// player close by or below it on a slope still sees past it.
const CAMERA_CLEAR: f32 = 1.0;

/// Its body frame for one frame: where its feet are, which way is ahead,
/// up and to its right, the size of a block there, and the camera.
struct Frame {
    origin: Vec3,
    f: Vec3,
    u: Vec3,
    r: Vec3,
    s: f32,
    eye: Vec3,
}

impl Frame {
    /// The point `fwd` blocks ahead, `up` blocks up and `side` to the right.
    fn at(&self, fwd: f32, up: f32, side: f32) -> Vec3 {
        self.origin + (self.f * fwd + self.u * up + self.r * side) * self.s
    }

    /// A box at `(fwd, up, side)` with half sizes along the same axes.
    fn part(&self, out: &mut Vec<mesh::Vertex>, p: (f32, f32, f32), half: [f32; 3], look: Material) {
        let c = self.at(p.0, p.1, p.2);
        if self.near_camera(c, half) {
            return;
        }
        push_box(out, c, [self.f * half[0] * self.s, self.u * half[1] * self.s, self.r * half[2] * self.s], look, true);
    }

    /// Whether the box centred on `c` with `half` sizes along the frame's
    /// axes comes within `CAMERA_CLEAR` blocks of the camera.
    fn near_camera(&self, c: Vec3, half: [f32; 3]) -> bool {
        let d = (self.eye - c) / self.s;
        let local = Vec3::new(d.dot(self.f), d.dot(self.u), d.dot(self.r)).abs();
        (local - Vec3::from(half)).max(Vec3::ZERO).length() < CAMERA_CLEAR
    }

    /// The frame tipped up by `pitch` radians about a point `pivot`
    /// blocks behind its middle, as it rears.
    fn reared(&self, pitch: f32, pivot: f32) -> Frame {
        let (c, sn) = (pitch.cos(), pitch.sin());
        let f = self.f * c + self.u * sn;
        let u = self.u * c - self.f * sn;
        let hinge = self.at(-pivot, 0.4, 0.0);
        let origin = hinge - (f * -pivot + u * 0.4) * self.s;
        Frame { origin, f, u, ..*self }
    }
}

/// How far into its warning or move it is, 0 to 1.
fn progress(q: &Quakeback) -> f32 {
    (q.k.t / machine::length(q.k.phase, q.k.stage())).clamp(0.0, 1.0)
}

/// Its pose for this frame: tipped up by a pitch, lowered by a crouch,
/// the head's drop, and how hard the legs move.
fn pose(q: &Quakeback) -> (f32, f32, f32, f32) {
    let p = progress(q);
    match q.k.phase {
        Phase::Tell(Attack::Stomp) => (0.55 * (p * 2.5).min(1.0), 0.0, -0.3, 0.0),
        Phase::Strike(Attack::Stomp) => (0.55 * (1.0 - p), 0.0, 0.0, 0.0),
        Phase::Tell(Attack::Charge) => (-0.12, 0.35, 0.55, 0.0),
        Phase::Strike(Attack::Charge) => (-0.08, 0.15, 0.35, 3.0),
        Phase::Tell(Attack::Hurl) => (0.12, 0.0, -0.25, 0.0),
        Phase::Winded => (-0.18, 0.45, 0.9, 0.0),
        Phase::Dying => (-0.1, 0.9 * p, 0.9, 0.0),
        Phase::Walk => (0.0, 0.0, 0.0, 1.0),
        _ => (0.0, 0.0, 0.0, 0.0),
    }
}

/// The plates of its back at `stage`: a 3 by 3 dome, then lifted apart
/// with seams of light between them, then only the front and back rows
/// round a bare molten middle.
fn back(out: &mut Vec<mesh::Vertex>, b: &Frame, stage: u8, crack: Option<f32>) {
    let lift = if stage >= 1 { 0.12 } else { 0.0 };
    for row in -1..=1 {
        for col in -1..=1 {
            if stage >= 2 && row == 0 {
                continue;
            }
            let (fwd, side) = (row as f32 * 1.25, col as f32 * 0.95);
            let up = 2.25 - 0.25 * (col as f32).abs() - 0.15 * (row as f32).abs() + lift;
            b.part(out, (fwd, up, side * (1.0 + lift)), [0.6, 0.24, 0.46], QUAKE_SHELL);
        }
    }
    if stage >= 1 {
        for side in [-0.5, 0.5] {
            b.part(out, (0.0, 2.12, side), [1.7, 0.1, 0.05], QUAKE_SEAM);
        }
        for fwd in [-0.62, 0.62] {
            b.part(out, (fwd, 2.12, 0.0), [0.05, 0.1, 1.3], QUAKE_SEAM);
        }
    }
    if stage >= 2 {
        b.part(out, (0.0, 2.0, 0.0), [0.75, 0.32, 1.25], QUAKE_CORE);
        for side in [-0.6, 0.0, 0.6] {
            b.part(out, (0.0, 2.55, side), [0.12, 0.3, 0.12], QUAKE_SEAM);
        }
    }
    // the plates it sheds fly off as it cracks
    if let Some(t) = crack {
        for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let up = 2.4 + t * 3.0 - t * t * 2.0;
            b.part(out, (0.6 - i as f32 * 1.2, up, side * (1.2 + t * 2.5)), [0.6, 0.24, 0.46], QUAKE_SHELL);
        }
    }
}

/// A line of red marks on the ground from `from` to `to`, running out
/// from it as share `p` of the warning passes.
fn path_marks(out: &mut Vec<mesh::Vertex>, spec: &PlanetSpec, from: Vec3, to: Vec3, y: f32, p: f32) {
    let len = spec.blocks_between(from, to);
    let n = (len / 1.3) as usize;
    let s = spec.radius(y + 1.0) - spec.radius(y);
    for i in 1..=n {
        let share = i as f32 / n.max(1) as f32;
        if share > p * 1.4 && share * len > 5.5 {
            break;
        }
        let d = from.slerp(to, share).normalize();
        let run = flat(d, to - from, planet::tangent_frame(d).0);
        let side = d.cross(run);
        push_box(out, d * spec.radius(y + 0.06), [run * 0.42 * s, d * 0.06 * s, side * 1.6 * s], QUAKE_MARK, false);
    }
}

impl Game {
    /// The Quakeback's geometry for this frame, when one is here.
    pub(in crate::game) fn mesh_quake(&mut self) {
        let eye = self.camera_pose().0;
        let Some(q) = self.realm.quake.as_ref() else { return };
        let spec = self.realm.world.spec().clone();
        let out = &mut self.mob_buf;
        if q.k.phase == Phase::Rousing {
            rousing(out, &spec, &self.realm.world, q);
            return;
        }
        let p = progress(q);
        let sink = match q.k.phase {
            Phase::Emerging => -SINK * (1.0 - p),
            Phase::Burrow => -SINK * p,
            _ => 0.0,
        };
        let s = spec.radius(q.y + 1.0) - spec.radius(q.y);
        let (pitch, crouch, head_drop, stride) = pose(q);
        let shake = if q.k.phase == Phase::Crack { (self.time * 40.0).sin() * 0.12 } else { 0.0 };
        let u = q.at;
        let f = q.heading;
        let r = f.cross(u);
        let ground = Frame { origin: q.at * spec.radius(q.y + sink), f, u, r, s, eye };
        let body = Frame { origin: ground.at(0.0, -crouch, shake), ..ground }.reared(pitch, 1.6);
        let stage = q.k.stage();
        // six legs; the back pair stays planted while it rears
        let swing = (self.time * 7.0 * stride.max(0.01)).sin() * 0.35 * stride.min(1.0);
        for (i, fwd) in [1.4f32, 0.0, -1.4].into_iter().enumerate() {
            for (j, side) in [-1.35f32, 1.35].into_iter().enumerate() {
                let tripod = if (i + j) % 2 == 0 { swing } else { -swing };
                let legs = if i == 2 { &ground } else { &body };
                let scrape = if q.k.phase == Phase::Tell(Attack::Charge) && i == 0 && j == 1 { (self.time * 14.0).sin() * 0.4 } else { 0.0 };
                legs.part(out, (fwd + tripod + scrape, 0.62, side), [0.3, 0.62, 0.3], QUAKE_HIDE);
            }
        }
        body.part(out, (0.0, 1.35, 0.0), [2.0, 0.62, 1.3], QUAKE_HIDE);
        let crack = (q.k.phase == Phase::Crack).then_some(q.k.t);
        back(out, &body, stage, crack);
        // the head, with two eyes and two tusks
        let head = (2.45, 1.25 - head_drop, 0.0);
        body.part(out, head, [0.62, 0.5, 0.72], QUAKE_HIDE);
        let eyes = if matches!(q.k.phase, Phase::Winded | Phase::Dying) { QUAKE_HIDE } else { QUAKE_SEAM };
        for side in [-0.38, 0.38] {
            body.part(out, (head.0 + 0.6, head.1 + 0.18, side), [0.06, 0.1, 0.12], eyes);
            body.part(out, (head.0 + 0.85, head.1 - 0.32, side * 1.45), [0.5, 0.09, 0.09], QUAKE_IVORY);
            body.part(out, (head.0 + 1.3, head.1 - 0.12, side * 1.45), [0.12, 0.22, 0.08], QUAKE_IVORY);
        }
        match q.k.phase {
            Phase::Tell(Attack::Charge) => path_marks(out, &spec, q.at, q.mark, q.y, p),
            Phase::Tell(Attack::Stomp) | Phase::Strike(Attack::Stomp) => {
                ring(out, &spec, (q.at, 3.2 + p), q.y, 24, 0.24, QUAKE_MARK);
                let reach = STOMP_REACH[stage as usize];
                ring(out, &spec, (q.at, reach), q.y, (reach * 6.0) as usize, 0.14, QUAKE_MARK);
            }
            Phase::Tell(Attack::Hurl) => {
                ring(out, &spec, (q.mark, HURL_REACH), q.y, 14, 0.14, QUAKE_MARK);
                for i in 0..6 {
                    let d = spec.along(q.at, i as f32 * TAU / 6., 3.6);
                    ring(out, &spec, (d, 0.45), q.y, 8, 0.22, QUAKE_MARK);
                }
                let size = 0.3 + 0.5 * p;
                body.part(out, (1.2, 2.6 + 1.2 * p, 0.0), [size, size, size], world::STONE.material());
            }
            Phase::Strike(Attack::Hurl) => {
                ring(out, &spec, (q.mark, HURL_REACH), q.y, 14, 0.14, QUAKE_MARK);
                let from = body.at(1.2, 3.8, 0.0);
                let to = q.mark * spec.radius(q.y + 0.6);
                let arc = from.lerp(to, p) + q.at * (4.0 * p * (1.0 - p) * 4.0 * s);
                let size = 0.8 * s;
                push_box(out, arc, [f * size, u * size, r * size], world::STONE.material(), true);
            }
            Phase::Emerging => {
                for i in 0..8 {
                    let a = i as f32 / 8.0 * TAU + 0.3;
                    let d = spec.along(q.at, a, 2.6);
                    let rubble = 0.35 * s;
                    push_box(out, d * spec.radius(q.y + 0.3 + p), [f * rubble, u * rubble, r * rubble], world::DIRT.material(), true);
                }
            }
            _ => {}
        }
    }

    /// The Quakeback's health across the top of the screen while it fights.
    pub(in crate::game) fn draw_quake_bar(&self, hud: &mut Hud) {
        let Some(q) = self.realm.quake.as_ref() else { return };
        let near = self.realm.world.spec().blocks_between(self.player.body.dir, q.at) < 64.0;
        if !q.k.fighting() || !near || self.travel.is_some() {
            return;
        }
        let s = hud.scale;
        let half = (hud.w * 0.3).min(260.0 * s);
        let (cx, top) = (hud.w * 0.5, travel::wayglass_top(hud.w, s) + 34.0 * s);
        let h = 7.0 * s;
        hud.rect(cx - half - 2.0 * s, top - 2.0 * s, cx + half + 2.0 * s, top + h + 2.0 * s, [0.08, 0.04, 0.03, 0.8]);
        let f = (q.k.health / q.k.max_health.max(1.0)).clamp(0.0, 1.0);
        let col = if q.k.phase == Phase::Winded { [1.0, 0.88, 0.40, 0.95] } else { [0.96, 0.46, 0.16, 0.95] };
        hud.rect(cx - half, top, cx - half + 2.0 * half * f, top + h, col);
        for third in [1.0 / 3.0, 2.0 / 3.0] {
            let x = cx - half + 2.0 * half * third;
            hud.rect(x - 1.0 * s, top - 2.0 * s, x + 1.0 * s, top + h + 2.0 * s, [0.08, 0.04, 0.03, 0.9]);
        }
        if let Phase::Tell(a) = q.k.phase {
            let rem = (1.0 - q.k.t / machine::tell(a, q.k.stage()).max(0.01)).clamp(0.0, 1.0);
            let cue = match a {
                Attack::Charge => BossTell::Charge,
                Attack::Stomp => BossTell::Stomp,
                Attack::Hurl => BossTell::Hurl,
            };
            draw_boss_tell(hud, cx, top, cue, rem);
        }
    }
}

/// The cairn rousing: light rising from each brick in turn, and the
/// ground cracking in a widening ring where the Quakeback will come up.
fn rousing(out: &mut Vec<mesh::Vertex>, spec: &PlanetSpec, w: &World, q: &Quakeback) {
    let (t, k) = q.altar;
    if !w.grid.is_tile(t) {
        return;
    }
    let s = spec.radius(k as f32 + 1.0) - spec.radius(k as f32);
    for (i, c) in w.grid.neighbors(t).into_iter().enumerate() {
        let rise = ((q.k.t - i as f32 * BRICK_EVERY) * 2.5).clamp(0.0, 2.5);
        if rise <= 0.0 {
            continue;
        }
        let d = w.grid.center(c);
        let (e1, e2) = planet::tangent_frame(d);
        push_box(out, d * spec.radius(k as f32 + 1.0 + rise * 0.5), [e1 * 0.14 * s, d * rise * 0.5 * s, e2 * 0.14 * s], QUAKE_SEAM, false);
    }
    let p = (q.k.t / machine::ROUSE_SECS).clamp(0.0, 1.0);
    ring(out, spec, (q.at, 0.6 + 2.2 * p), q.y, 12, 0.1, QUAKE_MARK);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_near_the_camera_are_not_drawn() {
        let frame = |eye: Vec3| Frame { origin: Vec3::ZERO, f: Vec3::X, u: Vec3::Y, r: Vec3::Z, s: 1.0, eye };
        let head = (2.4, 1.3, 0.0);
        let half = [0.6, 0.5, 0.6];
        let mut out = Vec::new();
        frame(Vec3::new(2.4, 1.3, 0.0)).part(&mut out, head, half, QUAKE_HIDE);
        assert!(out.is_empty(), "the camera inside the head");
        frame(Vec3::new(3.0 + CAMERA_CLEAR * 0.9, 1.3, 0.0)).part(&mut out, head, half, QUAKE_HIDE);
        assert!(out.is_empty(), "the camera just in front of the head");
        frame(Vec3::new(3.0 + CAMERA_CLEAR * 1.1, 1.3, 0.0)).part(&mut out, head, half, QUAKE_HIDE);
        assert!(!out.is_empty(), "the camera clear of the head");
    }
}
