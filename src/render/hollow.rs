//! Drawing a realm from the inside. A realm with a hollow sky is stored
//! and simulated like any other sphere, with its ground facing out, but it
//! is drawn turned inside out: every point p is moved to p * c / |p|^2
//! (inversion in the sphere of radius sqrt(c)). The map keeps angles, so
//! blocks stay the shape they are, and it swaps near and far from the
//! centre: the ground becomes a shell that curves up all round the
//! player, and the sky above every column meets at the centre.
//!
//! Only positions change, in the vertex shaders (`to_clip` in
//! common.wgsl), so lighting, physics and the game see the realm as it is
//! stored. The camera is moved by the same map. The map mirrors the scene,
//! so the camera's picture is mirrored back by flipping x in clip space,
//! which also keeps the triangles' winding as the culling expects.

use glam::{Mat4, Vec3};

/// Inversion of point `p` with constant `c`.
pub fn invert(p: Vec3, c: f32) -> Vec3 {
    p * (c / p.length_squared().max(1e-6))
}

/// Direction `d` at point `p` after the inversion: the map reflects every
/// direction in the plane at right angles to `p`.
pub fn invert_dir(p: Vec3, d: Vec3) -> Vec3 {
    let n = p.normalize_or(Vec3::Y);
    d - n * 2.0 * n.dot(d)
}

/// The sphere that the bounding sphere (`centre`, `radius`) becomes, or
/// None when it holds the centre of the realm, whose image has no bound.
pub fn invert_sphere(centre: Vec3, radius: f32, c: f32) -> Option<(Vec3, f32)> {
    let gap = centre.length_squared() - radius * radius;
    (gap > 1e-6).then(|| (centre * (c / gap), radius * (c / gap)))
}

/// The view and projection of a camera at `eye` looking along `dir` with
/// `up` overhead, in the inverted picture.
pub fn view_proj(eye: Vec3, dir: Vec3, up: Vec3, proj: Mat4, c: f32) -> (Mat4, Vec3) {
    let at = invert(eye, c);
    let view = glam::camera::rh::view::look_to_mat4(at, invert_dir(eye, dir), invert_dir(eye, up));
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    (mirror * proj * view, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec4};

    /// Clip position of world point `p` in the inverted picture, as the
    /// shaders work it out.
    fn clip(vp: Mat4, p: Vec3, c: f32) -> Vec4 {
        vp * invert(p, c).extend(1.0)
    }

    const C: f32 = 40.0 * 40.0;

    fn camera() -> (Mat4, Vec3, Vec3, Vec3) {
        let eye = Vec3::new(0.0, 41.6, 0.0);
        let (dir, up) = (Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.2, 1.5, 0.05);
        (view_proj(eye, dir, up, proj, C).0, eye, dir, up)
    }

    fn ndc(v: Vec4) -> Vec3 {
        v.truncate() / v.w
    }

    #[test]
    fn inverting_twice_gives_the_point_back_and_keeps_the_ground_radius() {
        let p = Vec3::new(3.0, -20.0, 31.0);
        assert!(invert(invert(p, C), C).distance(p) < 1e-3);
        assert!((invert(Vec3::new(0.0, 40.0, 0.0), C).length() - 40.0).abs() < 1e-4);
        let d = Vec3::new(0.3, 0.8, -0.2).normalize();
        assert!(invert_dir(p, invert_dir(p, d)).distance(d) < 1e-5);
    }

    #[test]
    fn what_is_ahead_stays_ahead_and_left_stays_left() {
        let (vp, eye, dir, up) = camera();
        let right = dir.cross(up);
        // a straight line is drawn bent, so only a near point stays dead ahead
        let ahead = ndc(clip(vp, eye + dir * 0.3, C));
        assert!(ahead.x.abs() < 1e-3 && ahead.y.abs() < 0.02 && ahead.z > 0.0, "{ahead}");
        let r = ndc(clip(vp, eye + dir * 3.0 + right, C));
        assert!(r.x > 0.1, "a point to the right is drawn on the right: {r}");
        let above = ndc(clip(vp, eye + dir * 3.0 + up * 0.8, C));
        assert!(above.y > 0.1, "a point above is drawn above: {above}");
    }

    #[test]
    fn the_far_ground_rises_overhead_instead_of_dropping_below_the_horizon() {
        let (vp, eye, dir, up) = camera();
        // ground 30 blocks ahead on a sphere of radius 40 curves down out of sight
        let far = Quat::from_axis_angle(dir.cross(up), -30.0 / 40.0) * Vec3::new(0.0, 40.0, 0.0);
        assert!(ndc(clip(vp, far, C)).y > 0.0, "it is drawn above the middle of the picture");
        let plain = glam::camera::rh::view::look_to_mat4(eye, dir, up);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.2, 1.5, 0.05);
        assert!(ndc(proj * plain * far.extend(1.0)).y < 0.0, "seen from outside it is below");
    }


    #[test]
    fn triangles_keep_their_winding() {
        let (vp, eye, dir, up) = camera();
        let right = dir.cross(up);
        let a = eye + dir * 4.0;
        let wind = |m: &dyn Fn(Vec3) -> Vec3| {
            let (p, q, r) = (m(a).truncate(), m(a + right).truncate(), m(a + up).truncate());
            (q - p).perp_dot(r - p)
        };
        let plain = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.2, 1.5, 0.05) * glam::camera::rh::view::look_to_mat4(eye, dir, up);
        let flat = |p: Vec3| ndc(plain * p.extend(1.0));
        let inside = |p: Vec3| ndc(clip(vp, p, C));
        assert!(wind(&flat).signum() == wind(&inside).signum());
    }

    #[test]
    fn a_bounding_sphere_maps_to_one_holding_the_images_of_its_points() {
        let (centre, radius) = (Vec3::new(10.0, 35.0, -4.0), 3.0);
        let (c2, r2) = invert_sphere(centre, radius, C).unwrap();
        for d in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
            let p = invert(centre + d * radius, C);
            assert!(p.distance(c2) <= r2 + 1e-3);
        }
        assert!(invert_sphere(Vec3::ONE, 5.0, C).is_none());
    }
}
