use super::*;

impl Game {
    pub(super) fn field_gallery(&mut self, renderer: &mut Renderer) {
        let dir = self.world.grid.centers[158408];
        self.player = Player::new(&self.world, dir, 120.);
        self.player.flying = true;
        self.player.pitch = -0.6;
        self.time = noon_at(dir);
        let center = self.world.grid.locate(self.ahead(10., 0.));
        let mut tiles = self.world.grid.ring(center, 20);
        let coord = |t: u32, axis: Vec3| self.world.grid.centers[t as usize].dot(axis) * R_SEA;
        tiles.sort_by_key(|&t| ((coord(t, self.player.heading) - 10.).abs() * 1000.) as i32);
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
                (self.world.grid.centers[t as usize].dot(self.player.right()) * R_SEA.abs() * 1000.)
                    as i32
            });
            for t in row.into_iter().take(20) {
                self.world.set_edit(t, 112, world::DIRT);
                self.world.set_edit(t, 113, world::TALL_GRASS);
                if count % 10 == 0 {
                    self.mobs.spawn(
                        &self.world,
                        Kind::Cow,
                        self.world.grid.centers[t as usize],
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
                hud: &self.hud_buf,
            });
        }
        println!(
            "field {:.3} ms, {} calls, {} animals",
            start.elapsed().as_secs_f64() * 1000. / 360.,
            renderer.draw_calls,
            self.mobs.list.len()
        );
    }
}
