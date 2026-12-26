use super::*;
use crate::defs::creatures::JOBS;
use world::structures::Site;

impl Game {
    fn court_angle(&self, t: u32) -> Vec3 {
        let dir = self.realm.world.grid.center(t);
        let east = planet::tangent_frame(dir).0;
        (0..12)
            .map(|i| {
                glam::Quat::from_axis_angle(dir, i as f32 * std::f32::consts::TAU / 12.) * east
            })
            .min_by_key(|&v| {
                (10..=23)
                    .map(|d| self.realm.world.surface_height(self.tiles_toward(t, v, d)))
                    .max()
            })
            .unwrap_or(east)
    }

    pub(super) fn court_gallery(&mut self, r: &mut Renderer) {
        self.realm.mobs = Mobs::new(SEED);
        self.inv = Inventory::new();
        self.inv.add(craft::WOOL, 12);
        self.close_craft();
        self.message.1 = 0.;
        let mut samples = [None; 8];
        for i in self.realm.world.loaded_regions() {
            for &s in &self.realm.world.region(i).unwrap().sites {
                let t = s.tile(&self.realm.world.grid.lat, (0, 0));
                if self.realm.world.get(t, s.floor + 3) == world::LAMP {
                    samples[s.biome.0 as usize] = Some(s);
                }
            }
        }
        let stage = self.stage();
        for kind in JOBS {
            let mut v = Vec::new();
            self.figures(&mut v, kind, &stage, 0.);
            stage.shoot(r, v, &format!("smoke_job_{kind:?}.png"));
        }
        let mut picked = None;
        for s in samples.into_iter().flatten() {
            let t = s.tile(&self.realm.world.grid.lat, (0, 0));
            let dir = self.realm.world.grid.center(t);
            self.time = noon_at(dir);
            self.sync_viewpoint_chunks(r, dir, s.floor as f32, false);
            let from = self.tiles_toward(t, self.court_angle(t), 14);
            self.stand_looking(
                from,
                s.floor as f32 + 14.,
                self.cell_point(t, s.floor as f32 + 1.8),
            );
            self.render_shot(
                r,
                &format!("smoke_court_biome_{}.png", s.biome.0),
                false,
                false,
            );
            if picked.is_none() || s.biome == world::biomes::MEADOW {
                picked = Some(s);
            }
        }
        if let Some(s) = picked {
            self.court_views(r, s);
        }
    }

    fn court_views(&mut self, r: &mut Renderer, s: Site) {
        let t = s.tile(&self.realm.world.grid.lat, (0, 0));
        let dir = self.realm.world.grid.center(t);
        let east = self.court_angle(t);
        let h = s.floor as f32;
        self.time = noon_at(dir);
        self.sync_viewpoint_chunks(r, dir, h, false);
        let at = self.cell_point(t, h + 2.);
        self.stand_looking(s.meeting(&self.realm.world.grid.lat, 2), h + 1., at);
        self.realm.courts.step(
            &mut self.realm.world,
            &mut self.realm.mobs,
            &mut self.realm.storage,
            &[&self.player.body],
            (dir, 0.),
            1.,
        );
        let id = self.realm.courts.records[&t].people[0];
        self.bench_ground_frames(r, "Standard court");
        let start = Instant::now();
        for _ in 0..120 {
            self.realm.courts.step(
                &mut self.realm.world,
                &mut self.realm.mobs,
                &mut self.realm.storage,
                &[&self.player.body],
                (dir, 0.),
                1. / 60.,
            );
            self.realm.mobs.update_safe(
                &self.realm.world,
                &[&self.player.body],
                &[0.],
                dir,
                &mobs::Spawning {
                    on: false,
                    hostile: false,
                    homes: &[],
                },
                1. / 60.,
            );
        }
        println!(
            "Court simulation, {} actors: {:.3} ms per tick",
            self.realm.mobs.list.len(),
            start.elapsed().as_secs_f64() * 1000. / 120.
        );
        for (label, steps, lift) in [("day", 17, 10.), ("air", 3, 19.), ("night", 22, 13.)] {
            if label == "night" {
                self.time += DAY_LENGTH * 0.5;
            }
            self.stand_looking(self.tiles_toward(t, east, steps), h + lift, at);
            self.render_shot(r, &format!("smoke_court_{label}.png"), false, false);
        }
        self.attack_view(r, s);
        barter::raise_lens(&mut self.realm.world, t);
        self.stand_looking(
            self.tiles_toward(t, east, 12),
            h + 10.,
            self.cell_point(t, h + 5.),
        );
        self.sync_viewpoint_chunks(r, dir, h, true);
        self.render_shot(r, "smoke_court_crown.png", false, false);
        self.time = noon_at(dir);
        self.inside_views(r, s, id);
    }
    fn attack_view(&mut self, r: &mut Renderer, s: Site) {
        let h = s.floor as f32;
        let dir = self.realm.world.grid.center(s.tile(&self.realm.world.grid.lat, (0, 0)));
        let enemy = s.meeting(&self.realm.world.grid.lat, 4);
        let i = self.realm.mobs.spawn(
            &self.realm.world,
            Kind::Gloomstalker,
            self.realm.world.grid.center(enemy),
            h + 1.,
        );
        self.stand_looking(
            s.spoke(&self.realm.world.grid.lat, 4, -4, 0),
            h + 2.0,
            self.cell_point(enemy, h + 2.),
        );
        self.realm.courts.step(
            &mut self.realm.world,
            &mut self.realm.mobs,
            &mut self.realm.storage,
            &[&self.player.body],
            (-dir, 0.),
            1.,
        );
        assert!(self.realm.mobs.list[i].state.hurt_flash > 0.);
        self.render_shot(r, "smoke_court_attack.png", false, false);
    }
    fn inside_views(&mut self, r: &mut Renderer, s: Site, id: u32) {
        let t = s.tile(&self.realm.world.grid.lat, (0, 0));
        let h = s.floor as f32;
        let dir = self.realm.world.grid.center(s.tile(&self.realm.world.grid.lat, (0, 0)));
        for (arm, label) in [(0, "home"), (2, "work")] {
            let seat = s.spoke(&self.realm.world.grid.lat, arm, 0, 0);
            let k = (s.floor - 1..=s.floor + 1)
                .find(|&k| self.realm.world.get(seat, k) == world::PLANKS)
                .unwrap();
            let door = s.spoke(&self.realm.world.grid.lat, arm, -2, 0);
            self.realm.world
                .set_edit(door, k + 1, world::Voxel::new(world::SHUTTER, 1));
            self.sync_viewpoint_chunks(r, dir, h, true);
            let idx = self
                .realm.mobs
                .index_of(self.realm.courts.records[&t].people[arm as usize])
                .unwrap();
            self.realm.mobs.list[idx].state.heading =
                mobs::toward(self.realm.world.grid.center(seat), self.realm.world.grid.center(door));
            self.stand_looking(
                door,
                k as f32 + 1.,
                self.cell_point(s.spoke(&self.realm.world.grid.lat, arm, 0, 1), k as f32 + 2.),
            );
            self.render_shot(r, &format!("smoke_court_{label}.png"), false, false);
        }
        self.open_inventory(inv_ui::InvFocus::Slots);
        for (label, give) in [("short", 1), ("fair", 4)] {
            self.inv_ui.deal = Some(barter::Deal { id, row: 0, give });
            for (w, h) in [(1280, 720), (800, 600)] {
                self.render_shot_sized(
                    r,
                    &format!("smoke_court_{label}_{w}.png"),
                    w,
                    h,
                    true,
                    false,
                );
            }
        }
        // a trade that just went through: the pile is back to one
        self.inv_ui.deal = Some(barter::Deal { id, row: 0, give: 1 });
        self.inv_ui.deal_flash = barter::DEAL_FLASH * 0.6;
        self.render_shot_sized(r, "smoke_court_done_800.png", 800, 600, true, false);
        self.inv_ui.deal_flash = 0.0;
        println!("Court gallery peak {:.0} MB", smoke::footprint_mb().1);
    }
}
