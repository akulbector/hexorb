//! Offscreen figure checks after the normal smoke route. A raised platform
//! keeps the same sight lines even if the terrain generator changes.
use super::*;

/// A player figure with no armour and the first cap colour.
const PLAIN: mobs::Outfit = mobs::Outfit { cap: 0, hurt: false, armour: [craft::NOTHING; craft::ARMOUR_SLOTS], guard: false };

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
                    mobs::mesh_player_into(&mut vertices, feet, dir, heading, 0.25, if x > 0. { 1.5 } else { 0. }, PLAIN);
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

impl Game {
    pub(super) fn smoke_drops(&mut self) {
        self.drops.list.clear();
        self.mobs.list.clear();
        self.message.1 = 0.;
        let w = &self.world;
        let t = bfs(w, self.player.body.tile, 40000, |t| {
            let h = w.surface_height(t);
            w.get(t, h) == world::GRASS && w.grid.ring(t, 3).iter().all(|&n| w.surface_height(n) == h && w.get(n, h) == world::GRASS)
        })
        .expect("flat meadow");
        let dir = w.grid.centers[t as usize];
        let y = w.surface_height(t) as f32 + 1.01;
        self.player = Player::new(w, dir, y);
        self.time = noon_at(dir);
        self.player.pitch = -0.45;
        for (i, item) in [craft::BRICK, craft::GLIMMER, craft::IRON_PICK, craft::RAW_MEAT, craft::LOG]
            .into_iter()
            .enumerate()
        {
            let pos = self.ahead(2.78, (i as f32 - 2.) * 0.89) * planet::radius(y + 0.6);
            self.drops.spawn(w, pos, craft::Stack::new(item, 1).unwrap());
        }
    }

    pub(super) fn smoke_crowd(&mut self) {
        assert_eq!(self.drops.list.len(), 5);
        assert!(self.drops.list.iter().all(|d| d.body.on_ground));
        self.drops.list.clear();
        let w = &self.world;
        let mut meadow: Vec<_> = w
            .grid
            .ring(self.player.body.tile, 24)
            .into_iter()
            .filter(|&t| {
                let dir = w.grid.centers[t as usize];
                let h = w.surface_height(t);
                let ahead = (dir - self.player.up()).dot(self.player.heading) * R_SEA;
                ahead > 3. && w.get(t, h) == world::GRASS && w.get(t, h + 1) == AIR
            })
            .collect();
        meadow.sort_by(|&a, &b| {
            let key = |t: u32| (w.grid.centers[t as usize] - self.player.up()).length();
            key(a).total_cmp(&key(b))
        });
        assert!(meadow.len() >= 140);
        for (i, &t) in meadow.iter().take(140).enumerate() {
            let dir = w.grid.centers[t as usize];
            let y = w.surface_height(t) as f32 + 1.01;
            if i % 7 < 2 {
                let kind = [Kind::Cow, Kind::Sheep, Kind::Chicken, Kind::Pig][i % 4];
                self.mobs.spawn(w, kind, dir, y);
            } else {
                let stack = craft::Stack::new([craft::BRICK, craft::LOG, craft::STONE, craft::LAMP][i % 4], 64).unwrap();
                self.drops.spawn(w, dir * planet::radius(y + 0.45), stack);
            }
        }
        self.player.flying = true;
        self.player.body.y += 4.;
        self.player.pitch = -0.56;
    }

    pub(super) fn crowd_results(&self, renderer: &Renderer) {
        let counts = (self.mobs.list.len(), self.drops.list.len());
        assert_eq!(counts, (40, 100));
        let mut ms = self.frame_times[660..].to_vec();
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
        let saved = self.entities(true);
        self.world.save(path, &self.save_state(), &[], &saved).unwrap();
        let file = World::read_save(path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(file.entities, saved);
    }
}

impl Game {
    /// Put the collision centre just over the downhill edge, with the
    /// footprint still supported by the high tile. Use real terrain here.
    pub(super) fn slope_gallery(&self, renderer: &mut Renderer) {
        let w = &self.world;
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
        let upper = w.grid.centers[high as usize];
        let lower = w.grid.centers[low as usize];
        let dir = upper.lerp(lower, 0.56).normalize();
        let y = w.surface_height(high) as f32 + 1.0001;
        let feet = dir * planet::radius(y);
        let down = mobs::toward(dir, lower);
        let heading = glam::Quat::from_axis_angle(dir, 0.64) * down;
        let s = planet::radius(y + 1.) - planet::radius(y);
        let eye = feet + (dir * 1.85 + down * 3.3) * s;
        let view = glam::camera::rh::view::look_to_mat4(eye, (feet + dir * 0.65 * s - eye).normalize(), dir);
        let vp = glam::camera::rh::proj::directx::perspective_infinite_reverse(48f32.to_radians(), 16. / 9., 0.05) * view;
        let light = (dir + down * 0.65).normalize();
        let uniforms = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [light.x, light.y, light.z, 0.],
            params: [0., 0., R_SEA, 0.],
        };
        for kind in std::iter::once(None).chain(Kind::ALL.iter().copied().map(Some)) {
            let mut v = Vec::new();
            if let Some(k) = kind {
                let mut m = Mobs::new(2);
                m.spawn(w, k, dir, y);
                m.list[0].state.heading = heading;
                m.mesh_into(w, 0., &mut v);
            } else {
                mobs::mesh_player_into(&mut v, mobs::stance(w, feet, low, y), dir, heading, 0., 0., PLAIN);
            }
            let frame = Frame {
                uniforms,
                view_proj: vp,
                cam: eye,
                outline: &[],
                mobs: &v,
                crack: &[],
                hud: &[],
            };
            let name = format!("smoke_slope_{}.png", kind.map_or("Player", Kind::name));
            renderer.screenshot(&frame, 960, 540, &name).expect("slope screenshot");
        }
    }
}
