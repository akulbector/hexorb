//! Offscreen figure checks after the normal smoke route. A raised platform
//! keeps the same sight lines even if the terrain generator changes.
use super::*;

/// A player figure with no armour and the first shirt colour.
const PLAIN: mobs::Outfit = mobs::Outfit { shirt: 0, hurt: false, armour: [craft::NOTHING; craft::ARMOUR_SLOTS], guard: false, held: craft::NOTHING, off_hand: craft::NOTHING, draw: 0., look: crate::player::PlayerLook::DEFAULT };

/// The raised platform and camera that figure screenshots share.
pub(super) struct Stage {
    pub up: Vec3,
    pub side: Vec3,
    pub y: f32,
    pub base: Vec3,
    /// one block in world units
    pub s: f32,
    pub eye: Vec3,
    forward: Vec3,
    uniforms: Uniforms,
    vp: Mat4,
    pub spec: PlanetSpec,
}

impl Stage {
    /// Three places on the platform: front, side and three-quarter views,
    /// as (direction, feet, heading, walking).
    pub fn spots(&self) -> [(Vec3, Vec3, Vec3, bool); 3] {
        [(-2., 0.), (0., std::f32::consts::FRAC_PI_2), (2., 0.78)].map(|(x, angle)| {
            let dir = (self.base + self.side * x * self.s).normalize();
            let feet = dir * self.spec.radius(self.y);
            let heading = glam::Quat::from_axis_angle(dir, angle) * (self.eye - feet - self.up * 1.45 * self.s).normalize();
            (dir, feet, heading, x > 0.)
        })
    }

    /// Save `vertices` on the platform as `name`.
    pub fn shoot(&self, renderer: &mut Renderer, mut vertices: Vec<mesh::Vertex>, name: &str) {
        let s = self.s;
        mesh::push_cube(&mut vertices, self.base - self.up * 0.25 * s, [self.side * 4. * s, self.up * 0.23 * s, self.forward * 1.5 * s], world::GRASS.material());
        let frame = Frame { uniforms: self.uniforms, view_proj: self.vp, cam: self.eye, outline: &[], mobs: &vertices, crack: &[], particles: &[], hand: &[], hud: &[], coarse: &[], draw_chunks: true, shadow: render::ShadowView::default() };
        renderer.screenshot(&frame, 1280, 720, name).expect("figure screenshot");
    }
}

impl Game {
    pub(super) fn stage(&self) -> Stage {
        let up = self.sun_dir();
        let (side, _) = planet::tangent_frame(up);
        let forward = up.cross(side);
        let y = 136.;
        let base = up * self.realm.world.spec().radius(y);
        let s = self.realm.world.spec().radius(y + 1.) - self.realm.world.spec().radius(y);
        let eye = base + (up * 1.45 - forward * 5.) * s;
        let view = glam::camera::rh::view::look_to_mat4(eye, (base + up * s * 0.88 - eye).normalize(), up);
        let vp = glam::camera::rh::proj::directx::perspective_infinite_reverse(40f32.to_radians(), 16. / 9., 0.05) * view;
        let light = (up - forward * 0.85 - side * 0.55).normalize();
        let (moon, moon_phase) = rest::moon_at(self.time);
        let uniforms = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [light.x, light.y, light.z, 0.],
            moon: [moon.x, moon.y, moon.z, moon_phase],
            params: [0., 0., self.realm.world.spec().r_sea, 0.0035],
            fog_tint: [1., 1., 1., 0.],
            coarse: [0.2, self.realm.world.spec().freq as f32, 0.0, self.realm.world.spec().layer_radius(self.realm.world.spec().sea_level)],
            fx: [0.0; 4],
            sky_fx: [0.0; 4],
            realm: [0.0, 0.0, 1.0, 0.0],
            hollow: [0.0; 4],
            atm_fx: [0.0; 4],
            fog_bank: [0.0; 4],
            lights: [[0.; 4]; 8],
        };
        Stage { up, side, y, base, s, eye, forward, uniforms, vp, spec: self.realm.world.spec().clone() }
    }

    /// Every creature, and a plain player, from the front, side and three-quarters.
    pub(super) fn gallery(&self, renderer: &mut Renderer) {
        let st = self.stage();
        for &kind in Kind::ALL.iter().filter(|k| !crate::defs::creatures::JOBS.contains(k)) {
            let mut vertices = vec![];
            self.figures(&mut vertices, kind, &st, 0.);
            st.shoot(renderer, vertices, &format!("smoke_{}.png", kind.name()));
        }
        self.player_gallery(renderer, st);
    }

    fn player_gallery(&self, renderer: &mut Renderer, mut stage: Stage) {
        // Step back so perspective does not make the outer figures lean.
        stage.eye = stage.base + (stage.up * 1.50 - stage.forward * 12.) * stage.s;
        let view = glam::camera::rh::view::look_to_mat4(stage.eye, (stage.forward - stage.up * 0.05).normalize(), stage.up);
        stage.vp = glam::camera::rh::proj::directx::perspective_infinite_reverse(17.5f32.to_radians(), 16. / 9., 0.05) * view;
        stage.uniforms.view_proj = stage.vp.to_cols_array_2d();
        stage.uniforms.inv_view_proj = stage.vp.inverse().to_cols_array_2d();
        stage.uniforms.cam[..3].copy_from_slice(&stage.eye.to_array());
        for (walk, name) in [(-1.5, "smoke_stride_Player.png"), (0., "smoke_Player.png")] {
            let mut vertices = vec![];
            for (dir, feet, heading, _) in stage.spots() {
                let pose = mobs::Posture { feet, up: dir, heading, pitch: 0., walk, swim: 0., glide: 0. };
                mobs::mesh_player_into(&stage.spec, &mut vertices, pose, PLAIN);
            }
            stage.shoot(renderer, vertices, name);
        }
    }

    /// A swimmer at three points of the stroke, then a pick, an axe and a
    /// sword held from the front, side and three-quarters, then gliders
    /// with the sailwing fully and half open, the first seen from behind (`smoke_swim_Player.png`,
    /// `smoke_held_Player.png`, `smoke_glide_Player.png`).
    pub(super) fn pose_gallery(&self, renderer: &mut Renderer) {
        let st = self.stage();
        let mut vertices = vec![];
        for (i, (dir, feet, heading, _)) in st.spots().into_iter().enumerate() {
            let pose = mobs::Posture { feet, up: dir, heading, pitch: 0., walk: i as f32 * 1.3, swim: 1., glide: 0. };
            mobs::mesh_player_into(&st.spec, &mut vertices, pose, PLAIN);
        }
        st.shoot(renderer, vertices, "smoke_swim_Player.png");
        let mut vertices = vec![];
        let tools = [craft::IRON_PICK, craft::STONE_AXE, craft::GLIMMER_SWORD];
        for ((dir, feet, heading, _), held) in st.spots().into_iter().zip(tools) {
            let pose = mobs::Posture { feet, up: dir, heading, pitch: 0., walk: 0., swim: 0., glide: 0. };
            mobs::mesh_player_into(&st.spec, &mut vertices, pose, mobs::Outfit { held, ..PLAIN });
        }
        st.shoot(renderer, vertices, "smoke_held_Player.png");
        let mut vertices = vec![];
        let armour = [craft::NOTHING, crate::defs::items::SAILWING, craft::NOTHING, craft::NOTHING];
        // The first glider faces away, as the third-person camera sees it.
        for (i, ((dir, feet, heading, _), glide)) in st.spots().into_iter().zip([1., 0.5, 1.]).enumerate() {
            let heading = if i == 0 { -heading } else { heading };
            let pose = mobs::Posture { feet, up: dir, heading, pitch: 0., walk: 0., swim: 0., glide };
            mobs::mesh_player_into(&st.spec, &mut vertices, pose, mobs::Outfit { armour, ..PLAIN });
        }
        st.shoot(renderer, vertices, "smoke_glide_Player.png");
    }

    /// A rider on a saddled horse, a wild horse and a galloping rider
    /// (`smoke_ride.png`); then a player followed by a tame dog in a rose
    /// collar and a tame cat named Pip on a lead (`smoke_companions.png`).
    pub(super) fn tack_gallery(&self, renderer: &mut Renderer) {
        let st = self.stage();
        let mut models = Mobs::new(1);
        let mut riders = vec![];
        let seat = Kind::Horse.def().mount.as_ref().map_or(1., |m| m.seat);
        for (n, (dir, feet, heading, walking)) in st.spots().into_iter().enumerate() {
            let i = models.spawn(&self.realm.world, Kind::Horse, dir, st.y);
            let m = &mut models.list[i];
            m.state.heading = heading;
            if n != 2 {
                m.state.bond = mobs::Bond { owner: Some(1), saddle: true, ..m.state.bond };
                riders.push(mobs::Posture { feet: feet + dir * seat * st.s, up: dir, heading, pitch: 0., walk: 0., swim: 0., glide: 0. });
            }
            if walking {
                m.body.vel = heading * 6.;
            }
        }
        let mut vertices = vec![];
        models.mesh_into(&self.realm.world, 0.17, &mut vertices);
        for pose in riders {
            mobs::mesh_rider_into(&st.spec, &mut vertices, pose, PLAIN);
        }
        st.shoot(renderer, vertices, "smoke_ride.png");

        let mut models = Mobs::new(1);
        let [(owner, feet, heading, _), (dog, _, _, _), (cat, cat_feet, _, _)] = st.spots();
        for (kind, dir, collar, name) in [(Kind::Dog, dog, 3, ""), (Kind::Cat, cat, 5, "Pip")] {
            let i = models.spawn(&self.realm.world, kind, dir, st.y);
            let m = &mut models.list[i];
            m.state.heading = mobs::toward(dir, feet.normalize());
            m.body.vel = m.state.heading * 3.;
            m.state.bond = mobs::Bond { owner: Some(1), collar, name: mobs::Name::new(name).unwrap_or_default(), ..m.state.bond };
        }
        let mut vertices = vec![];
        models.mesh_into(&self.realm.world, 0.17, &mut vertices);
        mobs::mesh_player_into(&st.spec, &mut vertices, mobs::Posture { feet, up: owner, heading, pitch: 0., walk: 0.6, swim: 0., glide: 0. }, PLAIN);
        let mid = cat_feet + st.up * 1.0 * st.s;
        let front = (st.eye - mid).reject_from_normalized(st.up).normalize();
        let px = 0.035 * st.s;
        mesh::push_label(&mut vertices, "Pip", mid, st.up.cross(front) * px, st.up * px, front);
        st.shoot(renderer, vertices, "smoke_companions.png");
    }

    /// Three of `kind` on the stage's spots, `charge` of the way through a
    /// wind-up; the one on the right walks.
    pub(super) fn figures(&self, out: &mut Vec<mesh::Vertex>, kind: Kind, st: &Stage, charge: f32) {
        let mut models = Mobs::new(1);
        for (dir, _, heading, walking) in st.spots() {
            let i = models.spawn(&self.realm.world, kind, dir, st.y);
            let m = &mut models.list[i];
            m.state.heading = heading;
            m.state.charge = charge;
            if walking {
                m.body.vel = heading * 3.;
            }
        }
        models.mesh_into(&self.realm.world, 0.17, out);
    }
}

impl Game {
    pub(super) fn smoke_drops(&mut self) {
        self.realm.drops.list.clear();
        self.realm.mobs.list.clear();
        self.message.1 = 0.;
        let w = &self.realm.world;
        let t = bfs(w, self.player.body.tile, self.realm.world.spec().tile_count(), |t| {
            let h = w.surface_height(t);
            w.get(t, h) == world::GRASS && w.grid.ring(t, 2).iter().all(|&n| w.surface_height(n) == h && w.get(n, h) == world::GRASS)
        })
        .expect("flat meadow");
        let dir = w.grid.center(t);
        let y = w.surface_height(t) as f32 + 1.01;
        self.player = Player::new(w, dir, y);
        self.time = noon_at(dir);
        self.player.pitch = -0.45;
        for (i, item) in [craft::BRICK, craft::GLIMMER, craft::IRON_PICK, craft::RAW_MEAT, craft::LOG]
            .into_iter()
            .enumerate()
        {
            let pos = self.ahead(2.78, (i as f32 - 2.) * 0.89) * self.realm.world.spec().radius(y + 0.6);
            self.realm.drops.spawn(w, pos, craft::Stack::new(item, 1).unwrap());
        }
    }

    pub(super) fn smoke_crowd(&mut self) {
        assert_eq!(self.realm.drops.list.len(), 5);
        assert!(self.realm.drops.list.iter().all(|d| d.body.on_ground));
        self.realm.drops.list.clear();
        let w = &self.realm.world;
        let mut meadow: Vec<_> = w
            .grid
            .ring(self.player.body.tile, 24)
            .into_iter()
            .filter(|&t| {
                let dir = w.grid.center(t);
                let h = w.surface_height(t);
                let ahead = (dir - self.player.up()).dot(self.player.heading) * self.realm.world.spec().r_sea;
                ahead > 3. && w.get(t, h) == world::GRASS && !w.get(t, h + 1).is_solid()
            })
            .collect();
        meadow.sort_by(|&a, &b| {
            let key = |t: u32| (w.grid.center(t) - self.player.up()).length();
            key(a).total_cmp(&key(b))
        });
        assert!(meadow.len() >= 140);
        for (i, &t) in meadow.iter().take(140).enumerate() {
            let dir = w.grid.center(t);
            let y = w.surface_height(t) as f32 + 1.01;
            if i % 7 < 2 {
                let kind = [Kind::Cow, Kind::Sheep, Kind::Chicken, Kind::Pig][i % 4];
                self.realm.mobs.spawn(w, kind, dir, y);
            } else {
                let stack = craft::Stack::new([craft::BRICK, craft::LOG, craft::STONE, craft::LAMP][i % 4], 64).unwrap();
                self.realm.drops.spawn(w, dir * self.realm.world.spec().radius(y + 0.45), stack);
            }
        }
        self.player.flying = true;
        self.player.body.y += 4.;
        self.player.pitch = -0.56;
    }

    pub(super) fn crowd_results(&self, renderer: &Renderer) {
        let counts = (self.realm.mobs.list.len(), self.realm.drops.list.len());
        assert_eq!(counts, (40, 100));
        let mut ms = self.smoke_state.frame_times[660..].to_vec();
        ms.sort_by(f32::total_cmp);
        let avg = ms.iter().sum::<f32>() / ms.len() as f32;
        let p95 = ms[ms.len() * 95 / 100];
        println!(
            "40 creatures + 100 items: {} frames avg {avg:.2} ms p95 {p95:.2} ms, {} calls, {} drawn quads ({} dynamic), {} terrain quads, peak {:.0} MB",
            ms.len(),
            renderer.draw_calls,
            renderer.drawn_quads,
            self.mob_buf.len() / 4,
            renderer.total_quads,
            smoke::footprint_mb().1
        );
        let path = "smoke_entities_test.bin";
        let saved = self.realm.entities(true);
        self.realm.world.save(path, &self.save_state(), &[], &saved).unwrap();
        let file = World::read_save(path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(file.entities, saved);
    }
}

impl Game {
    /// Put the collision centre just over the downhill edge, with the
    /// footprint still supported by the high tile. Use real terrain here.
    pub(super) fn slope_gallery(&self, renderer: &mut Renderer) {
        let w = &self.realm.world;
        let (low, high) = w
            .grid
            .ring(self.player.body.tile, 12)
            .into_iter()
            .find_map(|low| {
                let h = w.surface_height(low);
                if w.get(low, h) != world::GRASS {
                    return None;
                }
                w.grid
                    .neighbors(low)
                    .iter()
                    .copied()
                    .find(|&t| w.surface_height(t) == h + 1 && w.get(t, h + 1) == world::GRASS)
                    .map(|high| (low, high))
            })
            .expect("grass step");
        let upper = w.grid.center(high);
        let lower = w.grid.center(low);
        let dir = upper.lerp(lower, 0.56).normalize();
        let y = w.surface_height(high) as f32 + 1.0001;
        let feet = dir * self.realm.world.spec().radius(y);
        let down = mobs::toward(dir, lower);
        let heading = glam::Quat::from_axis_angle(dir, 0.64) * down;
        let s = self.realm.world.spec().radius(y + 1.) - self.realm.world.spec().radius(y);
        let eye = feet + (dir * 1.85 + down * 3.3) * s;
        let view = glam::camera::rh::view::look_to_mat4(eye, (feet + dir * 0.65 * s - eye).normalize(), dir);
        let vp = glam::camera::rh::proj::directx::perspective_infinite_reverse(48f32.to_radians(), 16. / 9., 0.05) * view;
        let light = (dir + down * 0.65).normalize();
        let (moon, moon_phase) = rest::moon_at(self.time);
        let uniforms = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [light.x, light.y, light.z, 0.],
            moon: [moon.x, moon.y, moon.z, moon_phase],
            params: [0., 0., self.realm.world.spec().r_sea, 0.0035],
            fog_tint: [1., 1., 1., 0.],
            coarse: [0.2, self.realm.world.spec().freq as f32, 0.0, self.realm.world.spec().layer_radius(self.realm.world.spec().sea_level)],
            fx: [0.0; 4],
            sky_fx: [0.0; 4],
            realm: [0.0, 0.0, 1.0, 0.0],
            hollow: [0.0; 4],
            atm_fx: [0.0; 4],
            fog_bank: [0.0; 4],
            lights: [[0.; 4]; 8],
        };
        for kind in std::iter::once(None).chain(Kind::ALL.iter().copied().filter(|k|!crate::defs::creatures::JOBS.contains(k)).map(Some)) {
            let mut v = Vec::new();
            if let Some(k) = kind {
                let mut m = Mobs::new(2);
                m.spawn(w, k, dir, y);
                m.list[0].state.heading = heading;
                m.mesh_into(w, 0., &mut v);
            } else {
                let feet = mobs::stance(w, feet, low, y);
                mobs::mesh_player_into(self.realm.world.spec(), &mut v, mobs::Posture { feet, up: dir, heading, pitch: 0., walk: 0., swim: 0., glide: 0. }, PLAIN);
            }
            let frame = Frame {
                uniforms,
                view_proj: vp,
                cam: eye,
                outline: &[],
                mobs: &v,
                crack: &[],
                particles: &[],
                hand: &[],
                hud: &[],
                coarse: &[],
                draw_chunks: true,
                shadow: render::ShadowView::default(),
            };
            let name = format!("smoke_slope_{}.png", kind.map_or("Player", Kind::name));
            renderer.screenshot(&frame, 960, 540, &name).expect("slope screenshot");
        }
    }

    /// Midnight surface screenshots with each hostile creature 6 blocks ahead,
    /// verifying that terrain and creature bodies are readable at night.
    pub(super) fn night_gallery(&mut self, renderer: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.realm.shots.list.clear();
        self.orbit = false;
        self.message.1 = 0.0;
        let w = &self.realm.world;
        let t = bfs(w, self.player.body.tile, self.realm.world.spec().tile_count(), |t| {
            let h = w.surface_height(t);
            w.get(t, h) == world::GRASS
                && w.grid.ring(t, 5).into_iter().all(|n| (w.surface_height(n) - h).abs() <= 2 && !w.get(n, w.surface_height(n) + 1).is_solid())
        })
        .unwrap_or(self.player.body.tile);
        let dir = w.grid.center(t);
        let y = w.surface_height(t) as f32 + 1.01;
        self.player = Player::new(w, dir, y);
        self.player.pitch = -0.08;
        self.time = noon_at(dir) + DAY_LENGTH * 0.5;
        let spot = self.ahead(6.0, 0.0);
        let spot_tile = self.realm.world.grid.locate(spot);
        let spot_y = self.realm.world.surface_height(spot_tile) as f32 + 1.01;
        let toward = mobs::toward(spot, dir);
        let facing = glam::Quat::from_axis_angle(spot, 0.35) * toward;
        for &kind in Kind::ALL.iter().filter(|k| k.hostile()) {
            self.realm.mobs.list.clear();
            let i = self.realm.mobs.spawn(&self.realm.world, kind, spot, spot_y);
            self.realm.mobs.list[i].state.heading = facing;
            self.mob_buf.clear();
            self.realm.mobs.mesh_into(&self.realm.world, self.time, &mut self.mob_buf);
            let (uniforms, view_proj, cam) = self.frame_data(1280.0 / 720.0);
            let frame = Frame {
                uniforms,
                view_proj,
                cam,
                outline: &[],
                mobs: &self.mob_buf,
                crack: &[],
                particles: &[],
                hand: &[],
                hud: &[],
                coarse: &[],
                draw_chunks: true,
                shadow: self.shadow_view(1280.0 / 720.0),
            };
            let name = format!("smoke_night_{}.png", kind.name());
            renderer.screenshot(&frame, 1280, 720, &name).expect("night screenshot");
            println!("screenshot saved: {name}");
        }
    }
}
