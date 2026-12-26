use super::*;

impl Game {
    pub(super) fn field_gallery(&mut self, renderer: &mut Renderer) {
        self.frame_no = 0;
        let dir = self.realm.world.grid.center(self.realm.world.grid.tile_of_legacy(158408).unwrap_or(0));
        self.player = Player::new(&self.realm.world, dir, 120.);
        self.player.flying = true;
        self.player.pitch = -0.6;
        self.time = noon_at(dir);
        let center = self.realm.world.grid.locate(self.ahead(10., 0.));
        let tiles = self.realm.world.grid.ring(center, 20);
        let coord = |t: u32, axis: Vec3| self.realm.world.grid.center(t).dot(axis) * self.realm.world.spec().r_sea;

        let mut rows = std::collections::BTreeMap::<i32, Vec<u32>>::new();
        for t in tiles {
            rows.entry(coord(t, self.player.heading).round() as i32)
                .or_default()
                .push(t);
        }
        let mut count = 0;
        for (_, mut row) in rows
            .into_iter()
            .filter(|(i, r)| *i >= 0 && r.len() >= 20)
            .take(20)
        {
            row.sort_by_key(|&t| {
                (self.realm.world.grid.center(t).dot(self.player.right()) * self.realm.world.spec().r_sea.abs() * 1000.)
                    as i32
            });
            for t in row.into_iter().take(20) {
                self.realm.world.set_edit(t, 112, world::TILLED);
                self.realm.world.set_edit(t, 113, world::GRAIN);
                if count % 10 == 0 {
                    self.realm.mobs.spawn(
                        &self.realm.world,
                        Kind::Cow,
                        self.realm.world.grid.center(t),
                        113.01,
                    );
                }
                count += 1;
            }
        }
        assert_eq!(count, 400);
        self.sync_viewpoint_chunks(renderer, dir, 120., true);
        let mut start = Instant::now();
        for i in 0..420 {
            if i == 60 {
                start = Instant::now();
            }
            self.update(STEP);
            self.after_steps(renderer);
            self.mesh_figures();
            let (uniforms, view_proj, cam) = self.frame_data(16. / 9.);
            self.hud(1280., 720.);
            renderer.render(&Frame {
                uniforms,
                view_proj,
                cam,
                outline: &[],
                mobs: &self.mob_buf,
                crack: &[],
                particles: &self.particles.gpu,
                hand: &self.hand_buf,
                hud: &self.hud_buf,
                coarse: &[],
                draw_chunks: true,
                shadow: self.shadow_view(16. / 9.),
            });
        }
        println!(
            "field {:.3} ms, {} calls, {} animals",
            start.elapsed().as_secs_f64() * 1000. / 360.,
            renderer.draw_calls,
            self.realm.mobs.list.len()
        );
        assert_eq!(self.realm.mobs.list.len(), 40);
        assert!(
            self.realm.world
                .edits
                .values()
                .any(|v| v.block() == world::GRAIN && v.state() > 0)
        );
        self.crops_and_pen(renderer);
        self.dive_shots(renderer);
    }
}

impl Game {
    pub(super) fn field_shot(&mut self, r: &mut Renderer, name: &str) {
        self.sync_viewpoint_chunks(r, self.player.up(), self.player.body.y, true);
        self.mesh_figures();
        let (uniforms, view_proj, cam) = self.frame_data(16. / 9.);
        self.hud(1280., 720.);
        r.screenshot(
            &Frame {
                uniforms,
                view_proj,
                cam,
                outline: &[],
                mobs: &self.mob_buf,
                crack: &[],
                particles: &self.particles.gpu,
                hand: &self.hand_buf,
                hud: &self.hud_buf,
                coarse: &[],
                draw_chunks: true,
                shadow: self.shadow_view(16. / 9.),
            },
            1280,
            720,
            name,
        )
        .expect("field screenshot");
    }

    fn crops_and_pen(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.shots.list.clear();
        self.inv = Inventory::new();
        self.message.1 = 0.;
        self.hotbar = 0;
        for i in [
            craft::COPPER_HOE,
            craft::SEEDS,
            craft::ROOT_SEED,
            craft::POD_SEED,
            craft::PEAR_SEED,
            craft::WATER_PAIL,
            craft::GRAIN,
            craft::LOAF,
            craft::BUCKET,
        ] {
            self.inv.add(i, 1);
        }
        let center = self.realm.world.grid.locate(self.ahead(6., 0.));
        let up = self.realm.world.grid.center(center);
        self.player.body.y = 117.;
        self.look_at(up * self.realm.world.spec().radius(113.2));
        let tiles = self.realm.world.grid.ring(center, 12);
        for &t in &tiles {
            self.realm.world.set_edit(t, 112, world::GRASS);
            self.realm.world.set_edit(t, 113, AIR);
        }
        let right = mobs::toward(
            up,
            self.realm.world.grid.center(self.realm.world.grid.neighbors(center)[0]),
        );
        let forward = up.cross(right);
        self.player = Player::new(&self.realm.world, (up - forward * 5. / self.realm.world.spec().r_sea).normalize(), 118.);
        self.look_at(up * self.realm.world.spec().radius(113.3));
        let mut used = HashSet::new();
        for (y, b) in [world::GRAIN, world::ROOT, world::POD, world::MELON]
            .into_iter()
            .enumerate()
        {
            let aim = (up + forward * (y as f32 - 1.5) * 1.8 / self.realm.world.spec().r_sea).normalize();
            let middle = self.realm.world.grid.locate_from(aim, center);
            for x in 0..8 {
                let side = if x < 4 { -right } else { right };
                let mut t = middle;
                for _ in 0..if x < 4 { 4 - x } else { x - 3 } {
                    t = *self
                        .realm.world
                        .grid
                        .neighbors(t)
                        .iter()
                        .max_by(|a, b| {
                            let along = |u: u32| self.realm.world.grid.center(u).dot(side);
                            along(**a).total_cmp(&along(**b))
                        })
                        .unwrap();
                }
                assert!(used.insert(t));
                self.realm.world
                    .set_edit(t, 112, if x < 4 { world::TILLED } else { world::WET });
                self.realm.world.set_edit(t, 113, world::Voxel::new(b, x % 4));
            }
        }
        self.field_shot(r, "smoke_field.png");
        for t in used {
            self.realm.world.set_edit(t, 112, world::GRASS);
            self.realm.world.set_edit(t, 113, AIR);
        }
        self.player = Player::new(&self.realm.world, (up - forward * 6.7 / self.realm.world.spec().r_sea).normalize(), 116.);
        self.pen_shot(r, center, up);
    }

    fn pen_shot(&mut self, r: &mut Renderer, center: u32, up: Vec3) {
        let interior = self.realm.world.grid.ring(center, 3);
        let fence = self.realm.world.grid.ring(center, 4);
        for &t in &fence {
            self.realm.world.set_edit(t, 112, world::GRASS);
            self.realm.world.set_edit(
                t,
                113,
                if interior.contains(&t) {
                    AIR
                } else {
                    world::FENCE
                },
            );
        }
        let front = *fence
            .iter()
            .min_by(|a, b| {
                self.realm.world.grid.center(**a)
                    .distance_squared(self.player.up())
                    .total_cmp(
                        &self.realm.world.grid.center(**b).distance_squared(self.player.up()),
                    )
            })
            .unwrap();
        self.realm.world.set_edit(front, 113, world::GATE);
        self.player.body.y = 116.3;
        self.look_at(up * self.realm.world.spec().radius(113.7));
        for (kind, d, x) in [
            (Kind::Cow, 7.85, -1.55),
            (Kind::Sheep, 7.7, 0.6),
            (Kind::Pig, 5.55, -0.92),
            (Kind::Chicken, 5.95, 1.28),
        ] {
            for offset in [0., 1.] {
                let dir = self.ahead(d - offset * 0.65, x + offset * 0.82);
                let i = self.realm.mobs.spawn(&self.realm.world, kind, dir, 113.01);
                let m = &mut self.realm.mobs.list[i];
                m.state.heading = mobs::toward(dir, self.player.up());
                let mut herd = m.state.herd;
                herd.young = offset * 120.;
                m.set_herd(herd);
            }
        }
        self.field_shot(r, "smoke_pen.png");
    }

    fn dive_shots(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        let sea = self.realm.world.spec().sea_level;
        let t = (0..self.realm.world.spec().tile_count() as u32)
            .find(|&t| {
                self.realm.world.get(t, sea - 5) == world::WATER
                    && self.realm.world.get(t, sea - 6).is_solid()
                    && self.realm.world.get(t, sea) == world::WATER
            })
            .expect("deep coast");
        let dir = self.realm.world.grid.center(t);
        self.time = noon_at(dir);
        self.player = Player::new(&self.realm.world, dir, (sea - 5) as f32 + 0.15);
        self.player.pitch = -0.12;
        self.needs.vitals.food = 64.;
        self.needs.vitals.air = 8.;
        self.player.body.update_fluid(&self.realm.world);
        self.field_shot(r, "smoke_breath.png");
        assert_eq!(self.eye_fluid, Some(false));
        self.player.pitch = 0.7;
        let mut input = Input::none();
        input.forward = 1.;
        input.sprint = true;
        let start = self.player.body.y;
        for _ in 0..36 {
            self.player.update(&self.realm.world, &input, STEP);
        }
        assert!(self.player.body.y > start + 0.8);
        self.player.pitch = 0.08;
        self.field_shot(r, "smoke_swimming.png");
    }
}
