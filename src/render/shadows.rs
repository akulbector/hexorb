//! Cascaded shadow map fitting, texel snapping, and GPU resources.

use crate::settings::ShadowQuality;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

pub const SHADOW_CASCADES: usize = 2;
pub const CASCADE_SPLITS: [f32; SHADOW_CASCADES] = [28.0, 92.0];
const LOW_CASCADE_SPLITS: [f32; SHADOW_CASCADES] = [28.0, 68.0];
const CASCADE_NEAR: [f32; SHADOW_CASCADES] = [0.1, 24.0];

pub fn cascade_splits(quality: ShadowQuality) -> [f32; SHADOW_CASCADES] {
    match quality {
        ShadowQuality::Low => LOW_CASCADE_SPLITS,
        _ => CASCADE_SPLITS,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ShadowUniforms {
    pub vp: [[[f32; 4]; 4]; SHADOW_CASCADES],
    /// x: cascade 0 far, y: cascade 1 far, z: shadow strength (0..1), w: mode (0 off, 1 low, 2 high)
    pub params: [f32; 4],
    /// x: c0 world texel size, y: c1 world texel size, z: inv map res, w: unused
    pub texel: [f32; 4],
    /// xyz: active caster direction (sun by day, moon by night), w: unused
    pub light_dir: [f32; 4],
}

impl Default for ShadowUniforms {
    fn default() -> Self {
        Self {
            vp: [Mat4::IDENTITY.to_cols_array_2d(); SHADOW_CASCADES],
            params: [CASCADE_SPLITS[0], CASCADE_SPLITS[1], 0.0, 0.0],
            texel: [0.05, 0.15, 1.0 / 1024.0, 0.0],
            light_dir: [0.0, 1.0, 0.0, 0.0],
        }
    }
}

/// Parameters needed from the camera to fit shadow cascades.
#[derive(Clone, Copy)]
pub struct ShadowView {
    pub eye: Vec3,
    pub forward: Vec3,
    pub fov_y: f32,
    pub aspect: f32,
    pub sun: Vec3,
    pub moon: Vec3,
    pub quality: ShadowQuality,
    pub active: bool,
}

impl Default for ShadowView {
    fn default() -> Self {
        Self {
            eye: Vec3::Y * 100.0,
            forward: Vec3::Z,
            fov_y: 70f32.to_radians(),
            aspect: 16.0 / 9.0,
            sun: Vec3::Y,
            moon: -Vec3::Y,
            quality: ShadowQuality::Off,
            active: false,
        }
    }
}

/// Fitted cascade data for one frame.
pub struct CascadeFit {
    pub uniforms: ShadowUniforms,
    pub matrices: [Mat4; SHADOW_CASCADES],
    pub centers: [Vec3; SHADOW_CASCADES],
    pub radii: [f32; SHADOW_CASCADES],
    pub splits: [f32; SHADOW_CASCADES],
    pub enabled: bool,
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rotation-invariant bounding sphere `(z_center, radius)` for a symmetric perspective
/// frustum slice `[near, far]`.
pub fn slice_bounding_sphere(near: f32, far: f32, fov_y: f32, aspect: f32) -> (f32, f32) {
    let tan_y = (fov_y * 0.5).tan();
    let k = (1.0 + aspect * aspect).sqrt() * tan_y;
    let (z_c, r) = if k * k >= (far - near) / (far + near) {
        (far, far * k)
    } else {
        let zc = 0.5 * (far + near) * (1.0 + k * k);
        let dz = far - zc;
        (zc, (dz * dz + (far * k) * (far * k)).sqrt())
    };
    // Quantize radius slightly so tiny floating jitter never shifts texel scale.
    (z_c, (r * 4.0).ceil() * 0.25)
}

/// Pick the active shadow caster (sun by day, dimmer moon by night) and strength
/// on a spherical planet where local up is `cam_up`.
pub fn pick_shadow_light(cam_up: Vec3, sun: Vec3, moon: Vec3) -> (Vec3, f32) {
    let sun_up = cam_up.dot(sun);
    if sun_up > 0.02 {
        return (sun.normalize(), smoothstep(0.02, 0.16, sun_up));
    }
    let moon_up = cam_up.dot(moon);
    if moon_up > 0.06 {
        return (moon.normalize(), 0.52 * smoothstep(0.06, 0.24, moon_up));
    }
    (sun.normalize(), 0.0)
}

/// Build an orthographic projection matrix mapping right-handed view space
/// (`z` in `[-far, -near]`) to wgpu clip space (`z` in `[0, 1]`).
fn ortho_rh_zo(half: f32, near: f32, far: f32) -> Mat4 {
    let inv_h = 1.0 / half;
    let inv_d = 1.0 / (far - near);
    Mat4::from_cols(
        Vec4::new(inv_h, 0.0, 0.0, 0.0),
        Vec4::new(0.0, inv_h, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -inv_d, 0.0),
        Vec4::new(0.0, 0.0, -near * inv_d, 1.0),
    )
}

/// Fit one shadow cascade around the camera's slice `[near, far]` with exact
/// light-space texel snapping so shadows stay rock-solid as the camera moves.
pub fn fit_one_cascade(
    eye: Vec3,
    forward: Vec3,
    fov_y: f32,
    aspect: f32,
    slice: [f32; 2],
    light_dir: Vec3,
    map_res: u32,
) -> (Mat4, Vec3, f32, f32) {
    let (z_c, r) = slice_bounding_sphere(slice[0], slice[1], fov_y, aspect);
    let center = eye + forward * z_c;
    let l_z = light_dir.normalize();
    let ref_up = if l_z.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
    let l_x = ref_up.cross(l_z).normalize();
    let l_y = l_z.cross(l_x);

    let texel = (2.0 * r) / map_res.max(1) as f32;
    let cx = (center.dot(l_x) / texel).round() * texel;
    let cy = (center.dot(l_y) / texel).round() * texel;
    let cz = center.dot(l_z);
    let snapped = l_x * cx + l_y * cy + l_z * cz;

    let pullback = (r * 2.5).max(115.0);
    let light_eye = snapped + l_z * pullback;
    let view = glam::camera::rh::view::look_to_mat4(light_eye, -l_z, l_y);
    let proj = ortho_rh_zo(r, 0.5, pullback + r * 1.6);
    (proj * view, snapped, r, texel)
}

/// Compute all cascade matrices and shader uniforms for this frame.
pub fn fit_cascades(view: &ShadowView) -> CascadeFit {
    let res = view.quality.resolution();
    let splits = cascade_splits(view.quality);
    if !view.active || res == 0 {
        return CascadeFit {
            uniforms: ShadowUniforms::default(),
            matrices: [Mat4::IDENTITY; SHADOW_CASCADES],
            centers: [Vec3::ZERO; SHADOW_CASCADES],
            radii: [0.0; SHADOW_CASCADES],
            splits,
            enabled: false,
        };
    }
    let cam_up = view.eye.normalize_or(Vec3::Y);
    let (light_dir, strength) = pick_shadow_light(cam_up, view.sun, view.moon);
    if strength <= 0.001 {
        return CascadeFit {
            uniforms: ShadowUniforms::default(),
            matrices: [Mat4::IDENTITY; SHADOW_CASCADES],
            centers: [Vec3::ZERO; SHADOW_CASCADES],
            radii: [0.0; SHADOW_CASCADES],
            splits,
            enabled: false,
        };
    }

    let mut matrices = [Mat4::IDENTITY; SHADOW_CASCADES];
    let mut centers = [Vec3::ZERO; SHADOW_CASCADES];
    let mut radii = [0.0; SHADOW_CASCADES];
    let mut texels = [0.0; SHADOW_CASCADES];
    for c in 0..SHADOW_CASCADES {
        let (vp, ctr, rad, tex) = fit_one_cascade(
            view.eye,
            view.forward.normalize_or(Vec3::Z),
            view.fov_y,
            view.aspect,
            [CASCADE_NEAR[c], splits[c]],
            light_dir,
            res,
        );
        matrices[c] = vp;
        centers[c] = ctr;
        radii[c] = rad;
        texels[c] = tex;
    }

    let mode = match view.quality {
        ShadowQuality::Off => 0.0,
        ShadowQuality::Low => 1.0,
        ShadowQuality::High => 2.0,
    };
    let uniforms = ShadowUniforms {
        vp: [matrices[0].to_cols_array_2d(), matrices[1].to_cols_array_2d()],
        params: [splits[0], splits[1], strength, mode],
        texel: [texels[0], texels[1], 1.0 / res as f32, 0.0],
        light_dir: [light_dir.x, light_dir.y, light_dir.z, 0.0],
    };
    CascadeFit { uniforms, matrices, centers, radii, splits, enabled: true }
}

/// Extract 5 culling planes (left, right, bottom, top, far — near left open so
/// casters behind the light camera still cast shadows into the slice).
pub fn cascade_planes(vp: Mat4) -> [Vec4; 5] {
    let (r0, r1, r2, r3) = (vp.row(0), vp.row(1), vp.row(2), vp.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 - r2].map(|p| p / p.truncate().length().max(1e-6))
}

/// Maximum distance along `-light` that a shadow caster above nearby ground can
/// shade something in view, in blocks. A 32-block hill or tree casts a short
/// shadow near noon and a long shadow when the sun sits near the horizon.
pub fn caster_reach(cam_up: Vec3, light: Vec3) -> f32 {
    let sin_elev = cam_up.dot(light).clamp(0.28, 1.0);
    (32.0 / sin_elev).clamp(36.0, 115.0)
}

/// The planes, facing inward, of the part of the camera's view that
/// cascade `c` shades: the camera's lateral planes from `view` and the
/// cascade's near and far distances along `forward`. The near plane is pulled
/// back by `cos(corner_angle)` because the shader switches cascades on
/// Euclidean distance from the eye, which is larger than planar depth at the
/// screen corners.
#[cfg(test)]
pub fn cascade_slice_planes(view: &[Vec4; 5], eye: Vec3, forward: Vec3, fov_y: f32, aspect: f32, c: usize) -> [Vec4; 6] {
    cascade_slice_planes_far(view, eye, forward, fov_y, aspect, c, CASCADE_SPLITS[c])
}

pub fn cascade_slice_planes_far(view: &[Vec4; 5], eye: Vec3, forward: Vec3, fov_y: f32, aspect: f32, c: usize, far_split: f32) -> [Vec4; 6] {
    let f = forward.normalize_or(Vec3::Z);
    let d = f.dot(eye);
    let tan_y = (fov_y * 0.5).tan();
    let cos_corner = (1.0 + tan_y * tan_y * (1.0 + aspect * aspect)).sqrt().recip();
    let near_z = CASCADE_NEAR[c] * cos_corner;
    let near = f.extend(-(d + near_z));
    let far = (-f).extend(d + far_split);
    [view[0], view[1], view[2], view[3], near, far]
}

/// Whether a chunk bounded by sphere `(ctr, rad)` can shade anything in
/// the slice of the view bounded by `slice`: some point of it, moved up to
/// `reach` away from the light along `-light`, lies inside every plane.
pub fn caster_can_shade_view(slice: &[Vec4; 6], light: Vec3, reach: f32, ctr: Vec3, rad: f32) -> bool {
    slice.iter().all(|p| {
        let n = p.truncate();
        n.dot(ctr) + p.w + reach * (-n.dot(light)).max(0.0) > -rad
    })
}

/// GPU depth-array texture and per-layer render views for cascaded shadows.
pub struct ShadowResources {
    pub quality: ShadowQuality,
    pub texture: wgpu::Texture,
    pub array_view: wgpu::TextureView,
    pub layer_views: [wgpu::TextureView; SHADOW_CASCADES],
    pub bytes: u64,
}

impl ShadowResources {
    pub fn new(device: &wgpu::Device, quality: ShadowQuality) -> Self {
        let res = quality.resolution().max(1);
        let bytes = if quality == ShadowQuality::Off {
            0
        } else {
            res as u64 * res as u64 * SHADOW_CASCADES as u64 * 4
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_map"),
            size: wgpu::Extent3d {
                width: res,
                height: res,
                depth_or_array_layers: SHADOW_CASCADES as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("shadow_array"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let layer_views = std::array::from_fn(|i| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("shadow_layer"),
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        Self { quality, texture, array_view, layer_views, bytes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascade_radius_is_invariant_to_camera_rotation() {
        let fov = 70f32.to_radians();
        let aspect = 16.0 / 9.0;
        let light = Vec3::new(0.4, 0.8, 0.3).normalize();
        let (_, _, r0, t0) = fit_one_cascade(Vec3::Y * 130.0, Vec3::Z, fov, aspect, [0.1, 28.0], light, 1024);
        let (_, _, r1, t1) = fit_one_cascade(Vec3::Y * 130.0, Vec3::new(0.6, -0.5, -0.62).normalize(), fov, aspect, [0.1, 28.0], light, 1024);
        assert_eq!(r0, r1, "bounding radius must not change when camera rotates");
        assert_eq!(t0, t1, "texel size must not change when camera rotates");
    }

    #[test]
    fn texel_snapping_keeps_world_origin_aligned_across_subtexel_moves() {
        let fov = 70f32.to_radians();
        let aspect = 16.0 / 9.0;
        let light = Vec3::new(0.3, 0.9, 0.25).normalize();
        let res = 1024u32;
        let eye_a = Vec3::new(10.0, 130.0, 5.0);
        let (vp_a, _, _, texel) = fit_one_cascade(eye_a, Vec3::Z, fov, aspect, [0.1, 28.0], light, res);
        // Move by tiny sub-texel increments and check projected world origin stays on integer texel steps.
        let half_res = res as f32 * 0.5;
        let proj = |vp: Mat4, p: Vec3| {
            let c = vp * p.extend(1.0);
            (c.x * half_res, c.y * half_res)
        };
        let p_test = Vec3::new(12.0, 130.0, 15.0);
        let (ax, ay) = proj(vp_a, p_test);
        for step in 1..=10 {
            let delta = Vec3::new(step as f32 * texel * 0.13, 0.0, step as f32 * texel * 0.17);
            let (vp_b, _, _, _) = fit_one_cascade(eye_a + delta, Vec3::Z, fov, aspect, [0.1, 28.0], light, res);
            let (bx, by) = proj(vp_b, p_test);
            let dx = (bx - ax) - (bx - ax).round();
            let dy = (by - ay) - (by - ay).round();
            assert!(dx.abs() < 1e-3 && dy.abs() < 1e-3, "sub-texel drift: dx={dx}, dy={dy}");
        }
    }

    #[test]
    fn cascades_cover_surface_anywhere_on_the_sphere() {
        let sun = Vec3::new(0.8, 0.4, 0.2).normalize();
        let moon = -sun;
        for dir in [Vec3::Y, Vec3::X, -Vec3::Y, Vec3::new(0.5, 0.5, 0.7).normalize()] {
            let (fwd, _) = crate::planet::tangent_frame(dir);
            let eye = dir * 135.0;
            let fit = fit_cascades(&ShadowView {
                eye,
                forward: fwd,
                fov_y: 70f32.to_radians(),
                aspect: 16.0 / 9.0,
                sun,
                moon,
                quality: ShadowQuality::Low,
                active: true,
            });
            // On the sun side or moon side, cascades must be enabled and project a point 10 blocks ahead inside NDC [-1,1]x[-1,1]x[0,1].
            if dir.dot(sun) > 0.18 || dir.dot(moon) > 0.25 {
                assert!(fit.enabled);
                let sample = eye + fwd * 10.0;
                let clip = fit.matrices[0] * sample.extend(1.0);
                assert!(clip.x.abs() <= 1.0 && clip.y.abs() <= 1.0 && (0.0..=1.0).contains(&clip.z), "bad clip {clip:?}");
            }
        }
    }

    #[test]
    fn casters_count_only_if_their_shadow_can_reach_the_view() {
        let eye = Vec3::new(0.0, 100.0, 0.0);
        let fov = 70f32.to_radians();
        let aspect = 16.0 / 9.0;
        let view = glam::camera::rh::view::look_to_mat4(eye, Vec3::Z, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(fov, aspect, 0.05);
        let m = proj * view;
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let view: [Vec4; 5] = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 - r2].map(|p| p / p.truncate().length());
        let planes = cascade_slice_planes(&view, eye, Vec3::Z, fov, aspect, 1);
        let sun = Vec3::new(1.0, 0.3, 0.0).normalize();
        let reach = caster_reach(Vec3::Y, sun);
        // in front of the camera: drawn
        assert!(caster_can_shade_view(&planes, sun, reach, eye + Vec3::Z * 40.0, 4.0));
        // behind the camera: never shades what it sees
        assert!(!caster_can_shade_view(&planes, sun, reach, eye - Vec3::Z * 40.0, 4.0));
        // off to the sun side, outside the view, its shadow falls back into it
        let beside = eye + Vec3::Z * 40.0 + Vec3::X * 70.0;
        assert!(caster_can_shade_view(&planes, sun, reach, beside, 4.0));
        // the same distance on the side away from the sun shades nothing in view
        assert!(!caster_can_shade_view(&planes, sun, reach, eye + Vec3::Z * 40.0 - Vec3::X * 70.0, 4.0));
        // nearer or farther than the cascade's slice: left to the other cascade or unshaded
        assert!(!caster_can_shade_view(&planes, sun, reach, eye + Vec3::Z * 8.0, 4.0));
        assert!(!caster_can_shade_view(&planes, sun, reach, eye + Vec3::Z * 160.0, 4.0));
        let c0_planes = cascade_slice_planes(&view, eye, Vec3::Z, fov, aspect, 0);
        assert!(caster_can_shade_view(&c0_planes, sun, reach, eye + Vec3::Z * 8.0, 4.0));
        // screen-edge chunk at Euclidean distance ~28 (z = 18) shaded by cascade 1 under overhead sun
        let noon = Vec3::Y;
        let noon_reach = caster_reach(Vec3::Y, noon);
        assert!(caster_can_shade_view(&planes, noon, noon_reach, eye + Vec3::new(22.0, 0.0, 18.0), 4.0));
        // off-screen hill at low sun whose long shadow still reaches the view
        let low_sun = Vec3::new(0.98, 0.18, 0.0).normalize();
        let low_reach = caster_reach(Vec3::Y, low_sun);
        assert!(low_reach > 100.0);
        assert!(caster_can_shade_view(&planes, low_sun, low_reach, eye + Vec3::Z * 40.0 + Vec3::X * 120.0, 4.0));
    }

    #[test]
    fn shadow_off_or_inactive_skips_cascades() {
        let fit = fit_cascades(&ShadowView { quality: ShadowQuality::Off, active: true, ..Default::default() });
        assert!(!fit.enabled && fit.uniforms.params[2] == 0.0);
        let fit2 = fit_cascades(&ShadowView { quality: ShadowQuality::High, active: false, ..Default::default() });
        assert!(!fit2.enabled);
    }

    #[test]
    fn low_shadow_quality_uses_tighter_far_cascade() {
        let low = cascade_splits(ShadowQuality::Low);
        let high = cascade_splits(ShadowQuality::High);
        assert_eq!(low[0], high[0]);
        assert!(low[1] < high[1]);
    }
}
