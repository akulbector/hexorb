use super::*;

/// Blocks from the eye inside which a wall-pulled third-person camera
/// would sit in the figure's head, so the view goes to first person.
const FIGURE_CLEAR: f32 = 1.2;

impl Game {
    pub(super) fn update_camera_motion(&mut self, input: &Input, dt: f32) {
        let moving = input.forward != 0.0 || input.strafe != 0.0;
        let sprinting = input.sprint && moving && !self.orbit;
        let target_boost = if sprinting { 1.0 } else { 0.0 };
        let rate = (8.0 * dt).min(1.0);
        self.fov_boost += (target_boost - self.fov_boost) * rate;
        self.update_zoom(dt);

        let walk_bob = self.settings.view_bob
            && !self.orbit
            && !self.player.flying
            && self.player.body.on_ground
            && !self.player.body.in_water;
        let spd = self.player.body.vel.length();
        if walk_bob && spd > 0.25 {
            self.bob_phase = (self.bob_phase + spd * dt * 2.15).rem_euclid(std::f32::consts::TAU);
            let target_amp = (spd / 4.3).clamp(0.0, 1.35);
            self.bob_amp += (target_amp - self.bob_amp) * (10.0 * dt).min(1.0);
        } else {
            self.bob_amp += (0.0 - self.bob_amp) * (10.0 * dt).min(1.0);
        }
    }

    pub(super) fn effective_fov_deg(&self) -> f32 {
        let boost = if self.orbit { 0.0 } else { self.fov_boost * 8.0 };
        (self.settings.fov_deg as f32 + boost) * self.zoom_share()
    }

    pub(super) fn camera_bob_offset(&self) -> Vec3 {
        if !self.settings.view_bob || self.orbit || self.bob_amp < 1e-4 {
            return Vec3::ZERO;
        }
        let up = self.player.up();
        let right = self.player.right();
        let bob_up = (self.bob_phase * 2.0).sin() * 0.042 * self.bob_amp;
        let bob_side = self.bob_phase.cos() * 0.032 * self.bob_amp;
        up * bob_up + right * bob_side
    }

    /// The inversion constant of the realm in place: the square of its sea
    /// radius when it is drawn inside out, so the sea layer keeps its
    /// size, and 0 otherwise.
    pub(super) fn hollow_c(&self) -> f32 {
        if self.realm.id.def().sky == crate::defs::realms::Sky::Hollow {
            self.realm.world.spec().r_sea.powi(2)
        } else {
            0.0
        }
    }

    /// Where the third-person camera sits: the way from the eye and how
    /// far, pulled in front of any wall. None in first person, and when a
    /// wall pulls it in closer than the figure, which is then drawn in
    /// first person.
    fn third_person(&self) -> Option<(Vec3, f32)> {
        if self.camera_view == CameraView::First || self.orbit || self.spectator {
            return None;
        }
        let spec = self.realm.world.spec();
        let base = self.player.eye_world(spec);
        let look = self.player.look_dir();
        let scale = spec.radius(self.player.body.y + 1.0) - spec.radius(self.player.body.y);
        let want = 3.6 * scale;
        let ray = if self.camera_view == CameraView::ThirdBack { -look } else { look };
        let dist = actions::solid_distance(&self.realm.world, base, ray, want, self.player.body.tile).map_or(want, |d| d - 0.35 * scale);
        (dist >= FIGURE_CLEAR * scale).then_some((ray, dist))
    }

    /// The view drawn this frame: the chosen one, or first person while a
    /// wall pulls the third-person camera in too close.
    pub(super) fn view_now(&self) -> CameraView {
        if self.camera_view != CameraView::First && !self.orbit && !self.spectator && self.third_person().is_none() {
            CameraView::First
        } else {
            self.camera_view
        }
    }

    pub(super) fn camera_pose(&self) -> (Vec3, Vec3, Vec3) {
        if self.orbit {
            let up = self.player.up();
            let eye = up * self.realm.world.spec().orbit_distance();
            (eye, -up, self.player.heading)
        } else if let Some((ray, dist)) = self.third_person() {
            let base = self.player.eye_world(self.realm.world.spec());
            (base + ray * dist, -ray, self.player.up())
        } else {
            (self.player.eye_world(self.realm.world.spec()) + self.camera_bob_offset(), self.player.look_dir(), self.player.up())
        }
    }

    /// The view and projection, the camera's position, its height above
    /// the ground as a share of the way to orbit, and the hollow uniform.
    pub(super) fn camera(&self, aspect: f32) -> (Mat4, Vec3, f32, [f32; 4]) {
        let (eye, dir, up) = self.camera_pose();
        let fov = self.effective_fov_deg().to_radians();
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(fov, aspect, 0.05);
        let c = self.hollow_c();
        let (vp, hollow) = if c > 0.0 {
            let (vp, at) = render::hollow::view_proj(eye, dir, up, proj, c);
            (vp, [at.x, at.y, at.z, c])
        } else {
            (proj * glam::camera::rh::view::look_to_mat4(eye, dir, up), [0.0; 4])
        };
        let spec = self.realm.world.spec();
        let alt = if spec.fits_whole() {
            let top = spec.radius(spec.layers as f32);
            ((eye.length() - top) / (spec.r_sea * 1.2)).clamp(0.0, 1.0)
        } else {
            let eye_alt = (eye.length() - spec.layer_radius(spec.sea_level)).max(0.0);
            ((eye_alt - 40.0) / 700.0).clamp(0.0, 1.0)
        };
        (vp, eye, alt, hollow)
    }

    /// Mob and player-figure geometry for this frame.
    pub(super) fn mesh_figures(&mut self) {
        self.realm.mobs.mesh_into(&self.realm.world, self.time, &mut self.mob_buf);
        self.realm.motes.mesh(self.realm.world.spec(), self.time, &mut self.mob_buf);
        self.realm.drops.mesh(self.realm.world.spec(), self.time, &mut self.mob_buf);
        self.mesh_shown();
        self.realm.shots.mesh(self.realm.world.spec(), &mut self.mob_buf);
        self.realm.rafts.mesh(self.realm.world.spec(), &mut self.mob_buf);
        self.realm.carts.mesh(self.realm.world.spec(), &mut self.mob_buf);
        self.storm.mesh_bolts(&mut self.mob_buf);
        self.mesh_beacons();
        self.mesh_keeper();
        self.mesh_quake();
        let eye = self.player.eye_world(self.realm.world.spec());
        self.mesh_name_label(eye);
        self.mesh_leads();
        self.mesh_floats();
        for r in &self.remotes {
            // A figure standing where the camera is would fill the view with its inside.
            if !self.orbit && (r.feet + r.up * 0.9).distance(eye) < 0.9 {
                continue;
            }
            let feet = mobs::stance(&self.realm.world, r.feet, r.tile, r.y);
            let outfit = mobs::Outfit { shirt: (r.id % 4) as u8, hurt: r.hurt, armour: r.armour, guard: r.guarding, held: r.held, off_hand: r.off_hand, draw: r.draw, look: player::PlayerLook::unpack(r.look) };
            if let Some(i) = self.realm.mobs.mount_of(r.id) {
                let m = &self.realm.mobs.list[i];
                let spec = self.realm.world.spec();
                let feet = m.body.world_at(spec, m.state.kind.def().mount.as_ref().map_or(0., |d| d.seat));
                let pose = mobs::Posture { feet, up: m.body.dir, heading: m.state.heading, pitch: r.pitch, walk: 0., swim: 0., glide: 0. };
                mobs::mesh_rider_into(spec, &mut self.mob_buf, pose, outfit);
            } else if let Some(ci) = self.realm.carts.rider_cart(r.id) {
                let c = &self.realm.carts.list[ci];
                let spec = self.realm.world.spec();
                let feet = c.body.world_at(spec, -0.10);
                let pose = mobs::Posture { feet, up: c.body.dir, heading: c.heading, pitch: r.pitch, walk: 0., swim: 0., glide: 0. };
                mobs::mesh_rider_into(spec, &mut self.mob_buf, pose, outfit);
            } else if r.sleeping {
                // lying on the bed: the figure's up runs along the heading, face to the sky
                let along = (r.heading - r.up * r.heading.dot(r.up)).normalize_or(planet::tangent_frame(r.up).0);
                let s = self.realm.world.spec().radius(r.y + 1.0) - self.realm.world.spec().radius(r.y);
                let feet = feet + (r.up * 0.12 - along * 0.9) * s;
                mobs::mesh_player_into(self.realm.world.spec(), &mut self.mob_buf, mobs::Posture { feet, up: along, heading: r.up, pitch: 0.0, walk: 0.0, swim: 0.0, glide: 0.0 }, outfit);
            } else {
                mobs::mesh_player_into(self.realm.world.spec(), &mut self.mob_buf, mobs::Posture { feet, up: r.up, heading: r.heading, pitch: r.pitch, walk: r.walk, swim: r.swim, glide: r.glide }, outfit);
            }
        }
        if self.view_now() != CameraView::First && !self.orbit && !self.spectator {
            let spec = self.realm.world.spec();
            let feet = mobs::stance(&self.realm.world, self.player.feet_world(spec), self.player.body.tile, self.player.body.y);
            let outfit = mobs::Outfit {
                shirt: 0,
                hurt: self.player.hurt_timer > 0.05,
                armour: self.inv.worn(),
                guard: self.guarding(),
                held: self.held(),
                off_hand: self.inv.off_hand(),
                draw: self.draw_fraction(),
                look: self.player_look,
            };
            let swim = if self.player.body.in_water && !self.player.flying { 1.0 } else { 0.0 };
            let glide = f32::from(u8::from(self.player.gliding));
            let walk = self.bob_phase * 1.1;
            let me = self.local_player_id();
            if let Some(i) = self.realm.mobs.mount_of(me) {
                let m = &self.realm.mobs.list[i];
                let mfeet = m.body.world_at(spec, m.state.kind.def().mount.as_ref().map_or(0., |d| d.seat));
                let pose = mobs::Posture { feet: mfeet, up: m.body.dir, heading: m.state.heading, pitch: self.player.pitch, walk: 0., swim: 0., glide: 0. };
                mobs::mesh_rider_into(spec, &mut self.mob_buf, pose, outfit);
            } else if let Some(ci) = self.realm.carts.rider_cart(me) {
                let c = &self.realm.carts.list[ci];
                let cfeet = c.body.world_at(spec, -0.10);
                let pose = mobs::Posture { feet: cfeet, up: c.body.dir, heading: c.heading, pitch: self.player.pitch, walk: 0., swim: 0., glide: 0. };
                mobs::mesh_rider_into(spec, &mut self.mob_buf, pose, outfit);
            } else {
                let pose = mobs::Posture { feet, up: self.player.up(), heading: self.player.heading, pitch: self.player.pitch, walk, swim, glide };
                mobs::mesh_player_into(spec, &mut self.mob_buf, pose, outfit);
            }
        }
        if !self.orbit && self.view_now() == CameraView::First {
            let radius = eye.length() * (self.realm.world.spec().q - 1.0) * 0.48;
            let camera = eye + self.camera_bob_offset();
            clip_figures(&mut self.mob_buf, camera, radius);
        }
        light_figures(&self.realm.world, self.player.body.tile, &mut self.mob_buf);
        self.particles.build_instances(&self.realm.world);
        self.show_companion_signs();
        self.show_chimes();
        self.show_fireworks();
        if self.orbit || self.sleeping || self.view_now() != CameraView::First {
            self.hand_buf.clear();
        } else {
            let eye = self.player.eye_world(self.realm.world.spec()) + self.camera_bob_offset();
            let st = self.hand_state();
            hand::mesh_first_person(&self.realm.world, eye, self.player.look_dir(), self.player.up(), self.player.body.tile, &st, &mut self.hand_buf);
        }
    }

    /// The name of the creature the player looks at, over its head.
    fn mesh_name_label(&mut self, eye: Vec3) {
        let Some(m) = self.target_mob.and_then(|i| self.realm.mobs.list.get(i)) else { return };
        let name = m.state.bond.name;
        if name.is_empty() { return; }
        let spec = self.realm.world.spec();
        let mid = m.body.world_at(spec, m.body.height + 0.55);
        let up = mid.normalize_or(Vec3::Y);
        let front = (eye - mid).reject_from_normalized(up).normalize_or(planet::tangent_frame(up).1);
        let px = 0.035 * (spec.radius(m.body.y + 1.0) - spec.radius(m.body.y));
        mesh::push_label(&mut self.mob_buf, name.as_str(), mid, up.cross(front) * px, up * px, front);
    }

    /// A sagging rope from each creature on a lead to its post, or to the
    /// player nearest it, who is the one holding it but for a crowd.
    fn mesh_leads(&mut self) {
        let spec = self.realm.world.spec();
        let scale = |y: f32| spec.radius(y + 1.0) - spec.radius(y);
        let hands = std::iter::once(self.player.body.world_at(spec, 1.1))
            .chain(self.remotes.iter().map(|r| r.feet + r.up * 1.1 * scale(r.y)));
        for m in &self.realm.mobs.list {
            let end = match m.state.bond.lead {
                mobs::Lead::Loose => continue,
                mobs::Lead::Post(t, k) => self.realm.world.grid.center(t) * spec.radius(k as f32 + 0.8),
                mobs::Lead::Held(_) => {
                    let neck = m.body.world_at(spec, 0.);
                    match hands.clone().min_by(|a, b| a.distance_squared(neck).total_cmp(&b.distance_squared(neck))) {
                        Some(p) => p,
                        None => continue,
                    }
                }
            };
            let start = m.body.world_at(spec, m.body.height * 0.8);
            push_rope(&mut self.mob_buf, start, end, scale(m.body.y), 0.025, crate::world::ROPE.material());
        }
    }

    pub(super) fn frame_data(&mut self, aspect: f32) -> (Uniforms, Mat4, Vec3) {
        let (vp, eye, alt, hollow) = self.camera(aspect);
        let sun = self.sun_dir();
        // tint only while the eye itself is below a water or lava surface
        self.eye_fluid = if self.orbit {
            None
        } else {
            let t = self.realm.world.grid.locate_from(eye.normalize(), self.player.body.tile);
            world::eye_fluid(&self.realm.world, t, self.realm.world.spec().layer_of_radius(eye.length()), self.eye_fluid)
        };
        let under = match self.eye_fluid {
            None => 0.0,
            Some(false) => 1.0,
            Some(true) => 2.0,
        };
        let target_tint = if self.orbit {
            Vec3::ONE
        } else {
            Vec3::from(self.realm.world.biome(self.player.body.tile).def().sky_tint)
        };
        self.sky_tint = self.sky_tint.lerp(target_tint, 0.08);
        let tint = if self.orbit { Vec3::ONE } else { self.sky_tint };
        let spec = self.realm.world.spec();
        let sea_r = spec.layer_radius(spec.sea_level);
        let eye_r = eye.length();
        let eye_alt = (eye_r - sea_r).max(0.0);
        let (fog_density, view_fade_dist, orbit_rim) = if spec.fits_whole() {
            let rim = if self.orbit { 0.85 } else { ((alt - 0.35) / 0.5).clamp(0.0, 1.0) * 0.85 };
            (0.0035 * (1.0 - alt), 0.0, rim)
        } else {
            let atm = (-eye_alt / 400.0).exp();
            let density = if self.orbit { 0.0 } else { 0.00145 * atm * (1.0 - alt * 0.65) };
            let geom_blocks = coarse::horizon_cap_angle(spec, eye_r) * spec.r_sea;
            let fade = match self.settings.view_distance.max_blocks() {
                Some(b) if !self.orbit && eye_alt < 200.0 && b < geom_blocks * 0.95 => b,
                _ => 0.0,
            };
            let rim = if self.orbit { 1.0 } else { ((eye_alt - 260.0) / 700.0).clamp(0.0, 1.0) };
            (density, fade, rim)
        };
        let (moon, moon_phase) = rest::moon_at(self.time);
        let vig = if self.orbit { 0.0 } else { 0.22 + 0.12 * self.fov_boost };
        let dmg = if self.orbit { 0.0 } else { (self.player.hurt_timer / 0.45).clamp(0.0, 1.0) };
        let water_full = if self.settings.water == crate::settings::WaterQuality::Full { 1.0 } else { 0.0 };
        let vault = self.under_vault();
        let sunless = !self.realm.id.def().sky.has_sun();
        let clouds_on = if self.settings.clouds && !sunless { 1.0 } else { 0.0 };
        // the vault's seams, and the light at a hollow's centre, brighten
        // and dim over 75 seconds
        let seams = 0.82 + 0.18 * (self.time * std::f32::consts::TAU / 75.0).sin();
        let fog_density = match (vault, hollow[3] > 0.0) {
            _ if self.orbit => fog_density,
            (true, _) => 0.011,
            (_, true) => 0.006,
            _ => fog_density,
        };
        let star_angle = self.time / DAY_LENGTH * std::f32::consts::TAU;
        let lw = self.local_weather();
        let weather_wet = if self.orbit { self.realm.weather.wet * 0.5 } else { lw.wet };
        let weather_snow = if lw.precip == world::weather::Precip::Snow { 1.0 } else { 0.0 };
        let wind_storm = if self.orbit { 0.0 } else { lw.wind_strength.max(lw.storm) };
        let flash = if self.orbit { 0.0 } else { self.storm.flash };
        let (target_haze, target_haze_col) = self.local_haze(&lw, sun);
        self.haze_density += (target_haze - self.haze_density) * 0.12;
        if target_haze > 0.01 {
            self.haze_tint = self.haze_tint.lerp(target_haze_col, 0.12);
        }
        let atm_full = if self.settings.atmosphere == crate::settings::AtmosphereQuality::Full { 1.0 } else { 0.0 };
        let haze_out = if self.orbit || atm_full < 0.5 { 0.0 } else { self.haze_density };
        let tint_lin = Vec3::new(tint.x.max(0.0).powf(2.2), tint.y.max(0.0).powf(2.2), tint.z.max(0.0).powf(2.2));
        let drift_a0 = self.time * 0.0042 * (145.0 / sea_r.max(36.0));
        let (drift_s0, drift_c0) = drift_a0.sin_cos();
        let uw_depth = if self.eye_fluid == Some(false) {
            (spec.layer_radius(spec.sea_level + 1) - eye_r).max(0.0)
        } else {
            0.0
        };
        let u = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [sun.x, sun.y, sun.z, if self.orbit { 0.0 } else { self.held_light() }],
            moon: [moon.x, moon.y, moon.z, moon_phase],
            params: [alt, under, spec.r_sea, fog_density],
            fog_tint: [tint_lin.x, tint_lin.y, tint_lin.z, view_fade_dist],
            coarse: [coarse::effective_split_threshold(self.settings.view_distance, self.orbit), spec.freq as f32, orbit_rim, sea_r],
            fx: [vig, dmg, self.fov_boost, water_full],
            sky_fx: [clouds_on, weather_wet, weather_snow, star_angle],
            realm: [if vault { 1.0 } else { 0.0 }, seams, drift_c0, drift_s0],
            hollow,
            atm_fx: [uw_depth, wind_storm, flash, haze_out],
            fog_bank: [self.haze_tint.x, self.haze_tint.y, self.haze_tint.z, atm_full],
            lights: self.realm.shots.lights(),
        };
        match (self.target, self.target_mob) {
            (Some(((t, k), _)), None) => mesh::cell_outline_into(&self.realm.world, t, k, &mut self.outline_buf),
            _ => self.outline_buf.clear(),
        }
        match self.dig {
            Some(((t, k), p)) if !self.orbit => mesh::cell_crack_into(&self.realm.world, t, k, mesh::dig_stage(p), &mut self.crack_buf),
            _ => self.crack_buf.clear(),
        }
        (u, vp, eye)
    }

    /// Light given off by the block the player holds, which lights the
    /// player's surroundings a little.
    pub(super) fn held_light(&self) -> f32 {
        let light = |item: Item| item.def().places.map_or(0, |b| b.def().light);
        (light(self.held()).max(light(self.inv.off_hand())) as f32).max(10. * self.needs.vitals.effects.level(crate::effects::Effect::Sight))
    }

    /// Update the coarse distant terrain cache and draw list for `(vp, eye)`.
    pub(super) fn update_coarse(&mut self, renderer: &mut Renderer, vp: Mat4, eye: Vec3) {
        if self.realm.coarse.is_none() {
            return;
        }
        if self.loaded_dirty {
            let meshed = &self.region_meshed;
            self.loaded_ready = coarse::LoadedRegions::from_regions(
                &self.realm.world.grid.lat,
                self.realm.world.loaded_regions().filter(|&r| meshed[r]),
            );
            self.loaded_dirty = false;
        }
        if self.realm.world.edit_rev != self.coarse_edit_rev {
            self.coarse_edit_rev = self.realm.world.edit_rev;
            let edits = std::sync::Arc::new(coarse::CoarseEdits::from_world(&self.realm.world, self.coarse_edit_rev));
            if let Some(c) = &mut self.realm.coarse {
                c.set_edits(edits);
            }
        }
        if let Some(c) = &mut self.realm.coarse {
            c.update(eye, vp, self.settings.view_distance, self.orbit, &self.loaded_ready, |slot, verts| {
                renderer.upload_coarse_patch(slot, verts);
            });
        }
    }

    pub(super) fn coarse_draws(&self) -> &[coarse::CoarseDraw] {
        self.realm.coarse.as_ref().map_or(&[], |c| &c.draw_list)
    }

    pub(super) fn draw_full_chunks(&self, eye: Vec3) -> bool {
        coarse::use_full_detail(self.realm.world.spec(), eye.length(), self.orbit)
    }

    pub(super) fn shadow_view(&self, aspect: f32) -> render::ShadowView {
        let eye = self.player.eye_world(self.realm.world.spec()) + self.camera_bob_offset();
        let (moon, _) = rest::moon_at(self.time);
        render::ShadowView {
            eye,
            forward: self.player.look_dir(),
            fov_y: self.effective_fov_deg().to_radians(),
            aspect,
            sun: self.sun_dir(),
            moon,
            // a vault or a hollow's centre lights everything from above, so
            // nothing casts a shadow
            quality: if !self.realm.id.def().sky.has_sun() {
                crate::settings::ShadowQuality::Off
            } else {
                self.settings.shadows
            },
            active: !self.orbit && self.draw_full_chunks(eye),
        }
    }
}

/// Give every figure vertex the light of the cell it is in, or of the cell
/// above if that is brighter, so feet touching the ground are not dark.
/// Vertices of one figure lie close together, so a cell found for one
/// vertex serves the ones near it.
fn light_figures(world: &World, start: u32, buf: &mut [mesh::Vertex]) {
    let mut tile = start;
    let mut last: Option<(Vec3, u32)> = None;
    for v in buf {
        let p = Vec3::from(v.pos);
        if let Some((q, l)) = last
            && q.distance_squared(p) < 0.5
        {
            v.light = l;
            continue;
        }
        tile = world.grid.locate_from(p.normalize_or(Vec3::Y), tile);
        let k = world.spec().layer_of_radius(p.length()).floor() as i32;
        let l = mesh::light::flat(world::light::brighter(world.light(tile, k), world.light(tile, k + 1)));
        v.light = l;
        last = Some((p, l));
    }
}

/// A rope from `start` to `end` that sags in the middle, `thick` blocks
/// across, where a block is `s` world units.
pub(super) fn push_rope(out: &mut Vec<mesh::Vertex>, start: Vec3, end: Vec3, s: f32, thick: f32, look: crate::defs::looks::Material) {
    let up = start.normalize_or(Vec3::Y);
    let sag = (start.distance(end) * 0.12).min(1.2 * s);
    const PIECES: usize = 14;
    let piece = (end - start) / PIECES as f32;
    let side = piece.cross(up).normalize_or(planet::tangent_frame(up).0) * thick * s;
    for n in 0..PIECES {
        let f = (n as f32 + 0.5) / PIECES as f32;
        let at = start + piece * (n as f32 + 0.5) - up * sag * 4. * f * (1. - f);
        mesh::push_cube(out, at, [piece * 0.55, side, up * thick * s], look);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprint_fov_and_view_bob_respect_settings() {
        let world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let mut g = Game::new(world, GameOpts { smoke: true });
        let base_fov = g.effective_fov_deg();
        let sprint_in = Input { forward: 1.0, sprint: true, ..Input::none() };
        g.player.body.on_ground = true;
        g.player.body.vel = g.player.heading * 5.0;
        for _ in 0..30 {
            g.update_camera_motion(&sprint_in, STEP);
        }
        assert!(g.effective_fov_deg() > base_fov + 6.0, "sprint should widen FOV");
        assert!(g.camera_bob_offset().length() > 0.001, "view bob should offset eye while walking");

        g.settings.view_bob = false;
        assert_eq!(g.camera_bob_offset(), Vec3::ZERO, "disabling view bob must zero camera offset");

        for _ in 0..60 {
            g.update_camera_motion(&Input::none(), STEP);
        }
        assert!((g.effective_fov_deg() - base_fov).abs() < 0.2, "FOV should return to base");
    }

    #[test]
    fn third_person_camera_cycles_pulls_before_walls_and_meshes_player_look() {
        let world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let mut g = Game::new(world, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g.player_look = player::PlayerLook { skin: 3, hair_col: 2, shirt: 4, pants: 5, hair_style: 2, cloak_style: 1, head_style: 2 };
        assert_eq!(g.camera_view, CameraView::First);
        let (eye1, fwd1, _) = g.camera_pose();

        g.camera_view = g.camera_view.next();
        assert_eq!(g.camera_view, CameraView::ThirdBack);
        let (eye_back, fwd_back, _) = g.camera_pose();
        assert!((eye_back - eye1).dot(fwd1) < -2.0, "third-person back places camera behind eye");
        assert!(fwd_back.dot(fwd1) > 0.9, "third-person back looks forward");

        g.camera_view = g.camera_view.next();
        assert_eq!(g.camera_view, CameraView::ThirdFront);
        let (eye_front, fwd_front, _) = g.camera_pose();
        assert!((eye_front - eye1).dot(fwd1) > 2.0, "third-person front places camera ahead of eye");
        assert!(fwd_front.dot(fwd1) < -0.9, "third-person front looks back at player");

        // Local player figure uses chosen look materials in third-person.
        let mut v = Vec::new();
        let outfit = mobs::Outfit {
            shirt: 0, hurt: false, armour: g.inv.worn(), guard: false,
            held: craft::NOTHING, off_hand: craft::NOTHING, draw: 0., look: g.player_look,
        };
        let up = g.player.body.dir;
        let pose = mobs::Posture {
            feet: g.player.body.feet_world(g.realm.world.spec()), up, heading: g.player.heading,
            pitch: g.player.pitch, walk: 0., swim: 0., glide: 0.,
        };
        mobs::mesh_player_into(g.realm.world.spec(), &mut v, pose, outfit);
        assert!(v.iter().any(|p| crate::defs::looks::unpack_material(p.data) == g.player_look.shirt_mat()));
        assert!(v.iter().any(|p| crate::defs::looks::unpack_material(p.data) == g.player_look.skin_mat()));

        // A wall behind the player pulls the third-person camera forward.
        g.camera_view = CameraView::ThirdBack;
        wall_behind(&mut g, eye1, fwd1, 2.0);
        let (eye_pulled, _, _) = g.camera_pose();
        assert!(eye_pulled.distance(eye1) < eye_back.distance(eye1), "wall pulls third-person camera closer");
    }

    /// Builds a stone wall on the tile `blocks` behind the eye and on the
    /// tiles around it, leaving the player's own tile open.
    fn wall_behind(g: &mut Game, eye: Vec3, fwd: Vec3, blocks: f32) {
        let scale = g.realm.world.spec().radius(g.player.body.y + 1.0)
            - g.realm.world.spec().radius(g.player.body.y);
        let tile = g.realm.world.grid.locate((eye - fwd * blocks * scale).normalize());
        let k0 = g.player.body.y.floor() as i32;
        let mut tiles: Vec<u32> = g.realm.world.grid.neighbors(tile).into_iter().collect();
        tiles.push(tile);
        for k in (k0 - 1)..=(k0 + 5) {
            for &t in &tiles {
                if t != g.player.body.tile {
                    g.realm.world.set_edit(t, k, world::STONE);
                }
            }
        }
    }

    #[test]
    fn third_person_switches_to_first_person_with_a_wall_right_behind() {
        let world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let mut g = Game::new(world, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        let (eye1, fwd1, _) = g.camera_pose();
        g.camera_view = CameraView::ThirdBack;

        wall_behind(&mut g, eye1, fwd1, 4.0);
        assert_eq!(g.view_now(), CameraView::ThirdBack, "a wall four blocks back leaves room for the camera");
        let (eye_far, _, _) = g.camera_pose();
        assert!((eye_far - eye1).dot(fwd1) < -1.0, "camera stays behind the player");

        wall_behind(&mut g, eye1, fwd1, 0.9);
        assert_eq!(g.view_now(), CameraView::First, "a wall right behind gives a first-person view");
        assert_eq!(g.camera_view, CameraView::ThirdBack, "the chosen view is kept for when the wall is gone");
        let (eye_near, fwd_near, _) = g.camera_pose();
        assert!(eye_near.distance(eye1) < 1e-4, "camera sits at the eye");
        assert!(fwd_near.dot(fwd1) > 0.999);
    }
}


// Drop faces that touch a small sphere round the eye. Test the face
// interior too, since a broad plate can have all four corners far away.
fn clip_figures(buf: &mut Vec<mesh::Vertex>, eye: Vec3, radius: f32) {
    let mut end = 0;
    for i in (0..buf.len()).step_by(4) {
        let a = Vec3::from(buf[i].pos);
        let mut closest = a;
        for j in [1, 3] {
            let edge = Vec3::from(buf[i + j].pos) - a;
            closest += edge * ((eye - a).dot(edge) / edge.length_squared().max(1e-12)).clamp(0., 1.);
        }
        if closest.distance_squared(eye) >= radius * radius {
            if end != i { buf.copy_within(i..i + 4, end); }
            end += 4;
        }
    }
    buf.truncate(end);
}

#[test]
fn near_face_is_clipped_even_when_its_corners_are_distant() {
    let mut buf = Vec::new();
    mesh::push_cube(&mut buf, Vec3::ZERO, [Vec3::X, Vec3::Y, Vec3::Z], world::STONE.material());
    clip_figures(&mut buf, Vec3::X * 1.1, 0.48);
    assert_eq!(buf.len(), 5 * 4);
}
