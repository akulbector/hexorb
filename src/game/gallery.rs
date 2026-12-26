//! Offscreen figure checks after the normal smoke route. A raised platform
//! keeps the same sight lines even if the terrain generator changes.
use super::*;

impl Game {
    pub(super) fn gallery(&self, renderer: &mut Renderer) {
        let up = self.sun_dir();
        let (side, _) = planet::tangent_frame(up);
        let forward = up.cross(side);
        let y = 136.;
        let base = up * planet::radius(y);
        let s = planet::radius(y + 1.) - planet::radius(y);
        let eye = base + (up * 1.45 - forward * 5.) * s;
        let view = glam::camera::rh::view::look_to_mat4(eye, (base + up * s * 0.88 - eye).normalize(), up);
        let vp = glam::camera::rh::proj::directx::perspective_infinite_reverse(40f32.to_radians(), 16. / 9., 0.05) * view;
        let light = (up - forward * 0.85 - side * 0.55).normalize();
        let uniforms = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [light.x, light.y, light.z, 0.],
            params: [0., 0., R_SEA, 0.],
        };
        for kind in std::iter::once(None).chain(Kind::ALL.iter().copied().map(Some)) {
            let mut models = Mobs::new(1);
            let mut vertices = vec![];
            for (x, angle) in [(-2., 0.), (0., std::f32::consts::FRAC_PI_2), (2., 0.78)] {
                let dir = (base + side * x * s).normalize();
                let feet = dir * planet::radius(y);
                let heading = glam::Quat::from_axis_angle(dir, angle) * (eye - feet - up * 1.45 * s).normalize();
                if let Some(k) = kind {
                    let i = models.spawn(&self.world, k, dir, y);
                    models.list[i].state.heading = heading;
                    if x > 0. {
                        models.list[i].body.vel = heading * 3.;
                    }
                } else {
                    mobs::mesh_player_into(&mut vertices, feet, dir, heading, 0.25, if x > 0. { 1.5 } else { 0. }, 0, false);
                }
            }
            if kind.is_some() {
                models.mesh_into(&self.world, 0.17, &mut vertices);
            }
            mesh::push_cube(
                &mut vertices,
                base - up * 0.25 * s,
                [side * 4. * s, up * 0.23 * s, forward * 1.5 * s],
                world::GRASS.material(),
            );
            let frame = Frame {
                uniforms,
                view_proj: vp,
                cam: eye,
                outline: &[],
                mobs: &vertices,
                crack: &[],
                hud: &[],
            };
            let name = format!("smoke_{}.png", kind.map_or("Player", Kind::name));
            renderer.screenshot(&frame, 1280, 720, &name).expect("figure screenshot");
        }
    }
}
