use super::*;

impl Game {
    fn camera(&self, aspect: f32) -> (Mat4, Vec3, f32) {
        let (eye, dir, up) = if self.orbit {
            let up = self.player.up();
            let eye = up * self.world.spec().orbit_distance();
            (eye, -up, self.player.heading)
        } else {
            (self.player.eye_world(self.world.spec()), self.player.look_dir(), self.player.up())
        };
        let view = glam::camera::rh::view::look_to_mat4(eye, dir, up);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(70f32.to_radians(), aspect, 0.05);
        let top = self.world.spec().radius(self.world.spec().layers as f32);
        let alt = ((eye.length() - top) / (self.world.spec().r_sea * 1.2)).clamp(0.0, 1.0);
        (proj * view, eye, alt)
    }

    /// Mob and player-figure geometry for this frame.
    pub(super) fn mesh_figures(&mut self) {
        self.mobs.mesh_into(&self.world, self.time, &mut self.mob_buf);
        self.drops.mesh(self.world.spec(), self.time, &mut self.mob_buf);
        self.shots.mesh(self.world.spec(), &mut self.mob_buf);
        let eye = self.player.eye_world(self.world.spec());
        for r in &self.remotes {
            // A figure standing where the camera is would fill the view with its inside.
            if !self.orbit && (r.feet + r.up * 0.9).distance(eye) < 0.9 {
                continue;
            }
            let feet = mobs::stance(&self.world, r.feet, r.tile, r.y);
            let outfit = mobs::Outfit { cap: (r.id % 4) as u8, hurt: r.hurt, armour: r.armour, guard: r.guarding };
            if r.sleeping {
                // lying on the bed: the figure's up runs along the heading, face to the sky
                let along = (r.heading - r.up * r.heading.dot(r.up)).normalize_or(planet::tangent_frame(r.up).0);
                let s = self.world.spec().radius(r.y + 1.0) - self.world.spec().radius(r.y);
                let feet = feet + (r.up * 0.12 - along * 0.9) * s;
                mobs::mesh_player_into(self.world.spec(), &mut self.mob_buf, mobs::Posture { feet, up: along, heading: r.up, pitch: 0.0, walk: 0.0 }, outfit);
            } else {
                mobs::mesh_player_into(self.world.spec(), &mut self.mob_buf, mobs::Posture { feet, up: r.up, heading: r.heading, pitch: r.pitch, walk: r.walk }, outfit);
            }
        }
        for q in &self.particles {
            let up = q.pos.normalize();
            let (e1, e2) = planet::tangent_frame(up);
            let s = 0.07 * (q.life / 0.4).min(1.0);
            mesh::push_cube(&mut self.mob_buf, q.pos, [e1 * s, up * s, e2 * s], q.look);
        }
    }

    pub(super) fn frame_data(&mut self, aspect: f32) -> (Uniforms, Mat4, Vec3) {
        let (vp, eye, alt) = self.camera(aspect);
        let sun = self.sun_dir();
        // tint only while the eye itself is below a water or lava surface
        self.eye_fluid = if self.orbit {
            None
        } else {
            let t = self.world.grid.locate_from(eye.normalize(), self.player.body.tile);
            world::eye_fluid(&self.world, t, self.world.spec().layer_of_radius(eye.length()), self.eye_fluid)
        };
        let under = match self.eye_fluid {
            None => 0.0,
            Some(false) => 1.0,
            Some(true) => 2.0,
        };
        let target_tint = if self.orbit {
            Vec3::ONE
        } else {
            Vec3::from(self.world.biome(self.player.body.tile).def().sky_tint)
        };
        self.sky_tint = self.sky_tint.lerp(target_tint, 0.08);
        let tint = if self.orbit { Vec3::ONE } else { self.sky_tint };
        let u = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [sun.x, sun.y, sun.z, 0.0],
            params: [alt, under, self.world.spec().r_sea, 0.0],
            fog_tint: [tint.x, tint.y, tint.z, 1.0],
        };
        match (self.target, self.target_mob) {
            (Some(((t, k), _)), None) => mesh::cell_outline_into(&self.world, t, k, &mut self.outline_buf),
            _ => self.outline_buf.clear(),
        }
        match self.dig {
            Some(((t, k), p)) if !self.orbit => mesh::cell_crack_into(&self.world, t, k, mesh::dig_stage(p), &mut self.crack_buf),
            _ => self.crack_buf.clear(),
        }
        (u, vp, eye)
    }
}
