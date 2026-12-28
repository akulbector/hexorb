//! Which creature the crosshair is on. The ray is tested against the same
//! boxes the renderer draws for each creature, in the same pose, so the
//! creature seen first along the ray is the one picked, even when two
//! bodies overlap and bob through each other. A ray that touches no drawn
//! box falls back to the rounder hit body around each creature, which
//! forgives a click that slips between legs.
use super::figure::{Sink, mob_boxes};
use super::*;

/// The nearest distance along one ray at which it enters any box given to it.
struct RayProbe {
    origin: Vec3,
    dir: Vec3,
    max: f32,
    best: Option<f32>,
}

impl Sink for RayProbe {
    fn add(&mut self, c: Vec3, a: [Vec3; 3], _look: Material) {
        if let Some(t) = ray_box(self.origin, self.dir, c, a).filter(|&t| t <= self.max) {
            self.best = Some(self.best.map_or(t, |b| b.min(t)));
        }
    }
}

/// Distance along the ray from `origin` in unit direction `dir` at which it
/// enters the box with centre `c` and half axes `a`, if it does. A ray that
/// starts inside the box enters it at 0.
fn ray_box(origin: Vec3, dir: Vec3, c: Vec3, a: [Vec3; 3]) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    let p = c - origin;
    for axis in a {
        let e = axis.length();
        if e < 1e-6 {
            return None;
        }
        let u = axis / e;
        let (f, g) = (u.dot(dir), u.dot(p));
        if f.abs() < 1e-7 {
            if g.abs() > e {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((g - e) / f, (g + e) / f);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
        if near > far {
            return None;
        }
    }
    Some(near)
}

impl Mobs {
    /// Index of the creature the ray from `origin` along unit `dir` points at
    /// within `max`, with its distance, for creatures drawn at game time
    /// `time`.
    pub fn ray_hit(&self, world: &World, time: f32, origin: Vec3, dir: Vec3, max: f32) -> Option<(usize, f32)> {
        let spec = world.spec();
        let mut seen: Option<(usize, f32)> = None;
        for (i, m) in self.list.iter().enumerate() {
            if self.hide_hook && m.state.kind==super::Kind::Veilhook { continue; }
            // Skip creatures that cannot be within reach before building their boxes.
            let centre = m.body.world_at(spec, m.body.height * 0.5);
            let scale = spec.radius(m.body.y + 1.0) - spec.radius(m.body.y);
            if (centre - origin).length() > max + (m.body.height + 1.5) * scale {
                continue;
            }
            let mut probe = RayProbe { origin, dir, max, best: None };
            mob_boxes(world, time, m, &mut probe);
            if let Some(t) = probe.best
                && seen.is_none_or(|(_, b)| t < b)
            {
                seen = Some((i, t));
            }
        }
        seen.or_else(|| {
            (0..self.list.len())
                .filter_map(|i| self.ray_measure(spec, i, origin, dir, max).map(|(t, perp, _)| (i, t, perp)))
                .min_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.1.total_cmp(&b.1)))
                .map(|(i, t, _)| (i, t))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    /// Distance along a ray to the nearest face in `quads` (four corners
    /// each, as the mesh stores them), if it hits one.
    fn ray_tris(origin: Vec3, dir: Vec3, quads: &[Vertex]) -> Option<f32> {
        quads
            .chunks_exact(4)
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .filter_map(|t| {
                let [a, b, c] = [t[0].pos, t[1].pos, t[2].pos].map(Vec3::from);
                let (e1, e2) = (b - a, c - a);
                let h = dir.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-9 {
                    return None;
                }
                let s = origin - a;
                let u = s.dot(h) / det;
                let q = s.cross(e1);
                let v = dir.dot(q) / det;
                let d = e2.dot(q) / det;
                (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && d >= 0.0).then_some(d)
            })
            .reduce(f32::min)
    }

    #[test]
    fn the_box_test_matches_a_cube() {
        let a = [Vec3::X, Vec3::Y, Vec3::Z];
        assert_eq!(ray_box(Vec3::new(-5.0, 0.0, 0.0), Vec3::X, Vec3::ZERO, a), Some(4.0));
        assert_eq!(ray_box(Vec3::new(-5.0, 2.0, 0.0), Vec3::X, Vec3::ZERO, a), None);
        assert_eq!(ray_box(Vec3::new(-5.0, 0.0, 0.0), -Vec3::X, Vec3::ZERO, a), None);
        assert_eq!(ray_box(Vec3::ZERO, Vec3::X, Vec3::ZERO, a), Some(0.0));
    }

    #[test]
    fn overlapping_animals_pick_the_body_drawn_nearest_along_the_ray() {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let spec = world.spec();
        let tile = 900;
        let up = world.grid.center(tile);
        let (e1, e2) = tangent_frame(up);
        let mut checked = 0;
        // A cow and a horse in one tile, at several walk phases, headings
        // and offsets, seen from several eyes and aims.
        for pose in 0..6 {
            let mut mobs = Mobs::new(1);
            let off = |x: f32, y: f32| (up + (e1 * x + e2 * y) / spec.r_sea).normalize();
            let cow = mobs.spawn(&world, Kind::Cow, off(-0.15 + 0.05 * pose as f32, 0.1), 51.0);
            let horse = mobs.spawn(&world, Kind::Horse, off(0.12, -0.1 * pose as f32 / 3.0), 51.0);
            for (k, &i) in [cow, horse].iter().enumerate() {
                let turn = glam::Quat::from_axis_angle(up, pose as f32 * 0.9 + k as f32 * 1.7);
                mobs.list[i].state.heading = turn * e1;
                mobs.list[i].body.vel = turn * e1 * 2.5;
            }
            let time = pose as f32 * 0.37;
            let mut tris = [Vec::new(), Vec::new()];
            for (k, &i) in [cow, horse].iter().enumerate() {
                mob_boxes(&world, time, &mobs.list[i], &mut tris[k]);
            }
            for side in 0..8 {
                let a = side as f32 * std::f32::consts::TAU / 8.0;
                let eye = (up + (e1 * a.cos() + e2 * a.sin()) * (3.0 / spec.r_sea)).normalize() * spec.radius(52.6);
                for lift in [0.3f32, 0.8, 1.3] {
                    for spread in [-0.35f32, 0.0, 0.35] {
                        let at = up * spec.radius(51.0 + lift) + (e1 * -a.sin() + e2 * a.cos()) * spread;
                        let dir = (at - eye).normalize();
                        let want = [ray_tris(eye, dir, &tris[0]), ray_tris(eye, dir, &tris[1])];
                        let expect = match want {
                            [Some(c), Some(h)] => Some(if c < h { cow } else { horse }),
                            [Some(_), None] => Some(cow),
                            [None, Some(_)] => Some(horse),
                            [None, None] => continue,
                        };
                        let got = mobs.ray_hit(&world, time, eye, dir, 6.0).map(|(i, _)| i);
                        assert_eq!(got, expect, "pose {pose} side {side} lift {lift} spread {spread} want {want:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 100, "only {checked} rays met a body");
    }
}
