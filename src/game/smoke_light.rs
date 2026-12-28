//! Smoke gallery for light: a cave hall lit by one lamp, a sealed room
//! without and with a lamp, a house by day with a window and a torch, a
//! forest floor at noon and a lamp post at dusk and at midnight.
use super::*;

impl Game {
    pub(super) fn light_gallery(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.message.1 = 0.;
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let c = self.realm.world.grid.locate(dir);
        let ground = y as i32 - 1;
        let east = planet::tangent_frame(dir).0;
        self.time = noon_at(dir);
        self.cave_shots(r, c, ground - 30, east);
        self.house_shots(r, c, ground, east);
        self.forest_shot(r);
        self.roof_cost(self.tiles_toward(c, -east, 30));
    }

    /// How long the light takes to settle after the whole roof of a big
    /// dark hall goes at once, and the most one step costs.
    fn roof_cost(&mut self, c: u32) {
        let hall = self.realm.world.grid.ring(c, 12);
        let inside: HashSet<u32> = self.realm.world.grid.ring(c, 11).into_iter().collect();
        // on top of the highest ground there, but low enough that the roof
        // is inside the planet with open sky above it
        let ground = hall.iter().map(|&t| self.realm.world.surface_height(t)).max().unwrap_or(0) + 1;
        let roof = (ground + 12).min(self.realm.world.spec().layers - 2);
        let floor = roof - 12;
        for &t in &hall {
            for k in floor..roof + 16 {
                let wall = k == floor || k == roof || (k < roof && !inside.contains(&t));
                self.realm.world.set_edit(t, k, if wall { world::STONE } else { AIR });
            }
        }
        self.realm.world.settle_light();
        let dark = self.realm.world.sky_light(c, floor + 1);
        for &t in &hall {
            self.realm.world.set_edit(t, roof, AIR);
        }
        let (mut steps, mut worst) = (0, 0f64);
        let start = Instant::now();
        while self.realm.world.light_pending() > 0 {
            let step = Instant::now();
            self.realm.world.update_light(world::light::STEP_BUDGET);
            worst = worst.max(step.elapsed().as_secs_f64() * 1000.);
            steps += 1;
        }
        let lit = self.realm.world.sky_light(c, floor + 1);
        println!(
            "light: taking the {}-cell roof off a dark hall settles in {steps} steps, {:.1} ms in all, worst step {worst:.1} ms; sky light on its floor {dark} -> {lit}",
            hall.len(),
            start.elapsed().as_secs_f64() * 1000.,
        );
        assert_eq!((dark, lit), (0, 15), "the hall must be dark under its roof and lit without it");
    }

    /// The tile `steps` tiles from `t` toward `toward`.
    pub(super) fn tiles_toward(&self, mut t: u32, toward: Vec3, steps: usize) -> u32 {
        let along = |u: &&u32| self.realm.world.grid.center(**u).dot(toward);
        for _ in 0..steps {
            t = *self.realm.world.grid.neighbors(t).iter().max_by(|a, b| along(a).total_cmp(&along(b))).unwrap_or(&t);
        }
        t
    }

    pub(super) fn cell_point(&self, t: u32, k: f32) -> Vec3 {
        self.realm.world.grid.center(t) * self.realm.world.spec().radius(k)
    }

    /// Stand at tile `t` on layer `k` and look at the middle of `at`.
    pub(super) fn stand_looking(&mut self, t: u32, k: f32, at: Vec3) {
        self.player = Player::new(&self.realm.world, self.realm.world.grid.center(t), k);
        self.player.flying = true;
        self.look_at(at);
    }

    /// An empty room of `radius` tiles round `c`, `height` cells tall from
    /// layer `k0`, inside a shell of stone.
    fn hollow(&mut self, c: u32, radius: usize, k0: i32, height: i32) {
        let inside: HashSet<u32> = self.realm.world.grid.ring(c, radius).into_iter().collect();
        for t in self.realm.world.grid.ring(c, radius + 1) {
            for k in k0 - 1..=k0 + height {
                let open = k >= k0 && k < k0 + height && inside.contains(&t);
                self.realm.world.set_edit(t, k, if open { AIR } else { world::STONE });
            }
        }
    }

    fn cave_shots(&mut self, r: &mut Renderer, c: u32, k0: i32, east: Vec3) {
        self.hollow(c, 7, k0, 4);
        self.realm.world.set_edit(c, k0, world::LAMP);
        let stand = self.tiles_toward(c, east, 6);
        self.stand_looking(stand, k0 as f32 + 0.01, self.cell_point(c, k0 as f32 + 0.5));
        self.field_shot(r, "smoke_light_cave.png");
        let room = self.tiles_toward(c, -east, 16);
        self.hollow(room, 3, k0, 3);
        let wall = self.tiles_toward(room, -east, 3);
        self.stand_looking(self.tiles_toward(room, east, 2), k0 as f32 + 0.01, self.cell_point(wall, k0 as f32 + 1.2));
        self.field_shot(r, "smoke_light_room_dark.png");
        self.realm.world.set_edit(self.tiles_toward(room, -east, 1), k0, world::LAMP);
        self.field_shot(r, "smoke_light_room_lamp.png");
    }

    fn house_shots(&mut self, r: &mut Renderer, c: u32, ground: i32, east: Vec3) {
        let h0 = ground + 1;
        let yard = self.realm.world.grid.ring(c, 9);
        let room: HashSet<u32> = self.realm.world.grid.ring(c, 3).into_iter().collect();
        for &t in &yard {
            for k in ground - 3..h0 + 10 {
                let b = match k {
                    _ if k > ground => AIR,
                    _ if k < ground => world::DIRT,
                    _ if room.contains(&t) => world::PLANKS,
                    _ => world::GRASS,
                };
                self.realm.world.set_edit(t, k, b);
            }
        }
        for t in self.realm.world.grid.ring(c, 4) {
            for k in h0..=h0 + 4 {
                if k == h0 + 4 || !room.contains(&t) {
                    self.realm.world.set_edit(t, k, world::PLANKS);
                }
            }
        }
        // a window in the east wall and a torch on the north one
        let mid = self.tiles_toward(c, east, 4);
        for t in std::iter::once(mid).chain(self.realm.world.grid.neighbors(mid).iter().copied()) {
            if !room.contains(&t) && self.realm.world.grid.center(t).dot(east) > self.realm.world.grid.center(c).dot(east) {
                for k in h0 + 1..h0 + 3 {
                    self.realm.world.set_edit(t, k, world::WINDOW);
                }
            }
        }
        let north = self.realm.world.grid.center(c).cross(east);
        let inner = self.tiles_toward(c, north, 3);
        let outer = self.tiles_toward(c, north, 4);
        if let Some(s) = self.realm.world.fixture_state((inner, h0 + 2), (outer, h0 + 2), false) {
            self.realm.world.set_edit(inner, h0 + 2, world::Voxel::new(world::PITCH_TORCH, s));
        }
        self.stand_looking(self.tiles_toward(c, -east, 2), h0 as f32 + 0.01, self.cell_point(mid, h0 as f32 + 1.6));
        self.field_shot(r, "smoke_light_house.png");
        // a lamp post outside, seen at dusk and at midnight
        let post = self.tiles_toward(c, north, 7);
        // grey paving round it, where the lantern's warm light shows
        for t in self.realm.world.grid.ring(post, 2) {
            self.realm.world.set_edit(t, ground, world::STONE);
        }
        for k in h0..h0 + 3 {
            self.realm.world.set_edit(post, k, world::FENCE);
        }
        self.realm.world.set_edit(post, h0 + 3, world::LANTERN);
        let dir = self.realm.world.grid.center(c);
        self.stand_looking(self.tiles_toward(self.tiles_toward(c, east, 7), north, 2), h0 as f32 + 0.5, self.cell_point(post, h0 as f32 + 1.5));
        for (time, name) in [(dusk_at(dir), "smoke_light_post_dusk.png"), (noon_at(dir) + DAY_LENGTH * 0.5, "smoke_light_post_midnight.png")] {
            self.time = time;
            self.field_shot(r, name);
        }
    }

    /// Under a thick canopy at noon.
    fn forest_shot(&mut self, r: &mut Renderer) {
        let w = &self.realm.world;
        let leafy = |t: u32| w.get(t, w.surface_height(t)) == world::LEAVES;
        let floor = |t: u32| {
            let h = w.surface_height(t);
            let g = (h - 12..h).rev().find(|&k| w.get(t, k).is_solid() && w.get(t, k) != world::LEAVES && w.get(t, k) != world::LOG)?;
            (h - g > 4 && (g + 1..g + 4).all(|k| w.get(t, k) == AIR || w.get(t, k).is_plant())).then_some(g)
        };
        let spot = (0..w.spec().tile_count() as u32).filter(|&t| w.is_loaded(t)).find_map(|t| {
            let g = floor(t)?;
            (leafy(t) && w.grid.ring(t, 3).into_iter().filter(|&u| leafy(u)).count() >= 30).then_some((t, g))
        });
        let Some((t, g)) = spot else {
            println!("light: no forest floor found");
            return;
        };
        let dir = self.realm.world.grid.center(t);
        self.time = noon_at(dir);
        self.player = Player::new(&self.realm.world, dir, g as f32 + 1.01);
        self.player.flying = true;
        self.player.pitch = -0.08;
        self.field_shot(r, "smoke_light_forest.png");
    }
}
