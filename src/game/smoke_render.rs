//! Smoke gallery for rendering features: sun/moon shadows, time of day, fast
//! preset comparison, shore & underwater, glass-over-water sorting, clouds from
//! ground/above/orbit, rain & snow weather, all particle uses, first-person
//! held-item poses, midnight lamp pool, and the settings overlay.

use super::*;
use crate::particles::ParticleKind;
use crate::settings::{GraphicsSettings, ParticleAmount};

impl Game {
    /// Measure 60 steady ground frames at the current viewpoint and report
    /// average, 95th percentile, draw calls, and preset.
    pub(super) fn bench_ground_frames(&mut self, r: &mut Renderer, label: &str) -> (f32, f32, usize) {
        self.mesh_figures();
        let aspect = 1280.0 / 720.0;
        let (u, vp, eye) = self.frame_data(aspect);
        self.update_coarse(r, vp, eye);
        self.hud(1280.0, 720.0);
        let draw_chunks = self.draw_full_chunks(eye);
        let frame = Frame {
            uniforms: u,
            view_proj: vp,
            cam: eye,
            outline: &self.outline_buf,
            mobs: &self.mob_buf,
            crack: &self.crack_buf,
            particles: &self.particles.gpu,
            hand: &self.hand_buf,
            hud: &self.hud_buf,
            coarse: self.coarse_draws(),
            draw_chunks,
            shadow: self.shadow_view(aspect),
        };
        for _ in 0..4 {
            r.render(&frame);
        }
        let mut ms = Vec::with_capacity(60);
        for _ in 0..60 {
            let t0 = Instant::now();
            r.render(&frame);
            ms.push(t0.elapsed().as_secs_f32() * 1000.0);
        }
        ms.sort_by(f32::total_cmp);
        let avg = ms.iter().sum::<f32>() / ms.len() as f32;
        let p95 = ms[(ms.len() * 95 / 100).min(ms.len() - 1)];
        let calls = r.draw_calls;
        println!(
            "{label}: avg {avg:.2} ms, p95 {p95:.2} ms, {calls} calls, shadows {:?}, water {:?}, clouds {}",
            self.settings.shadows, self.settings.water, self.settings.clouds
        );
        (avg, p95, calls)
    }

    /// Capture a 1280x720 screenshot at the current camera & state.
    pub(super) fn render_shot(&mut self, r: &mut Renderer, name: &str, draw_hud: bool, draw_hand: bool) {
        self.render_shot_sized(r, name, 1280, 720, draw_hud, draw_hand);
    }

    pub(super) fn render_shot_sized(&mut self, r: &mut Renderer, name: &str, w: u32, h: u32, draw_hud: bool, draw_hand: bool) {
        let aspect = w as f32 / h as f32;
        self.mesh_figures();
        let (u, vp, eye) = self.frame_data(aspect);
        self.update_coarse(r, vp, eye);
        if draw_hud {
            self.hud(w as f32, h as f32);
        }
        if draw_hand {
            self.upload_held_map(r);
        } else {
            r.set_held_map(None);
        }
        let draw_chunks = self.draw_full_chunks(eye);
        let hand: &[mesh::Vertex] = if draw_hand { &self.hand_buf } else { &[] };
        let hud: &[render::HudVertex] = if draw_hud { &self.hud_buf } else { &[] };
        let frame = Frame {
            uniforms: u,
            view_proj: vp,
            cam: eye,
            outline: &self.outline_buf,
            mobs: &self.mob_buf,
            crack: &self.crack_buf,
            particles: &self.particles.gpu,
            hand,
            hud,
            coarse: self.coarse_draws(),
            draw_chunks,
            shadow: self.shadow_view(aspect),
        };
        r.screenshot(&frame, w, h, name).expect("render gallery screenshot");
        println!("screenshot saved: {name} (calls {}, quads {})", r.draw_calls, r.drawn_quads);
    }

    /// Full rendering showcase run after `light_gallery`.
    pub(super) fn render_gallery(&mut self, r: &mut Renderer) {
        let saved = self.settings;
        self.settings = GraphicsSettings::default();
        self.orbit = false;
        self.settings_open = false;
        self.message.1 = 0.0;
        self.recovery = combat::Recovery::default();
        self.needs.bite = 0.0;
        self.hand_swing = 0.0;
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.realm.shots.list.clear();
        self.particles.clear();
        self.realm.weather.set_forced(0.0);

        self.render_day_cycle_and_lamp(r);
        self.render_water_and_window(r);
        self.render_clouds_and_weather(r);
        self.render_particle_showcase(r);
        self.render_held_items(r);
        self.render_settings_shots(r);
        self.render_sea_biomes(r);
        self.render_haze_shots(r);
        self.render_rail_and_cart_showcase(r);

        self.settings = saved;
        self.realm.weather.set_forced(0.0);
        self.settings_open = false;
    }

    /// Noon (default + fast + ground bench), dawn, dusk, midnight, and midnight lamp pool.
    fn render_day_cycle_and_lamp(&mut self, r: &mut Renderer) {
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let c = self.realm.world.grid.locate(dir);
        let ground = y as i32 - 1;
        let east = planet::tangent_frame(dir).0;
        let north = dir.cross(east);
        // Build a neat stone & timber courtyard with an arch and trees in view so
        // shadow edges, soft PCF, ground contact, and lamp light are easy to inspect.
        let center = self.tiles_toward(c, north, 14);
        let base_h = self.realm.world.surface_height(center);
        for t in self.realm.world.grid.ring(center, 6) {
            for k in (base_h - 2)..=(base_h + 10) {
                let b = if k < base_h {
                    world::DIRT
                } else if k == base_h {
                    world::GRASS
                } else {
                    AIR
                };
                self.realm.world.set_edit(t, k, b);
            }
        }
        // Stone & timber archway to cast distinct soft shadows onto the grass.
        let p1 = self.tiles_toward(center, -east, 2);
        let m_l = self.tiles_toward(center, -east, 1);
        let m_r = self.tiles_toward(center, east, 1);
        let p2 = self.tiles_toward(center, east, 2);
        for k in (base_h + 1)..=(base_h + 4) {
            self.realm.world.set_edit(p1, k, world::BRICK);
            self.realm.world.set_edit(p2, k, world::LOG);
        }
        for t in [p1, m_l, center, m_r, p2] {
            self.realm.world.set_edit(t, base_h + 4, world::PLANKS);
        }
        let stand = self.tiles_toward(center, -north, 5);
        self.stand_looking(stand, base_h as f32 + 1.4, self.cell_point(center, base_h as f32 + 2.0));
        self.sync_viewpoint_chunks(r, self.player.up(), base_h as f32 + 1.0, true);

        // Place two creatures under the sun so figure shadows show clearly too.
        self.realm.mobs.list.clear();
        let m1 = self.tiles_toward(center, east, 1);
        let m2 = self.tiles_toward(center, -east, 1);
        self.realm.mobs.spawn(&self.realm.world, Kind::Mossback, self.realm.world.grid.center(m1), base_h as f32 + 1.01);
        self.realm.mobs.spawn(&self.realm.world, Kind::Cow, self.realm.world.grid.center(m2), base_h as f32 + 1.01);
        self.sky_tint = Vec3::ONE;

        // Noon (slightly off-zenith so cast shadows stretch cleanly across the grass).
        let noon = noon_at(self.realm.world.grid.center(center));
        self.time = noon - DAY_LENGTH * 0.06;
        self.settings = GraphicsSettings::default();
        self.render_shot(r, "render_noon.png", false, false);
        self.bench_ground_frames(r, "Standard ground (default)");

        // Exact same noon scene on the Fast preset.
        self.settings = GraphicsSettings::fast();
        self.render_shot(r, "render_noon_fast.png", false, false);
        self.bench_ground_frames(r, "Standard ground (fast)");

        // Restore default preset for dawn, dusk, midnight.
        self.settings = GraphicsSettings::default();
        self.time = noon - DAY_LENGTH * 0.235;
        self.render_shot(r, "render_dawn.png", false, false);
        self.time = dusk_at(self.realm.world.grid.center(center)) - DAY_LENGTH * 0.015;
        self.render_shot(r, "render_dusk.png", false, false);
        self.time = noon + DAY_LENGTH * 0.50;
        self.render_shot(r, "render_midnight.png", false, false);

        // Lamp & torch making a clear warm pool of light at midnight.
        for t in self.realm.world.grid.ring(center, 2) {
            self.realm.world.set_edit(t, base_h, world::STONE);
        }
        self.realm.world.set_edit(center, base_h + 1, world::LAMP);
        let torch_t = self.tiles_toward(p2, -north, 1);
        if let Some(s) = self.realm.world.fixture_state((torch_t, base_h + 2), (p2, base_h + 2), false) {
            self.realm.world.set_edit(torch_t, base_h + 2, world::Voxel::new(world::PITCH_TORCH, s));
        }
        self.realm.world.settle_light();
        self.sync_viewpoint_chunks(r, self.player.up(), base_h as f32 + 1.0, true);
        self.time = noon + DAY_LENGTH * 0.50;
        self.render_shot(r, "render_lamp_night.png", false, false);
        self.realm.mobs.list.clear();
        let _ = ground;
    }

    /// Shore glint variants: Simple water, dawn, twilight dusk, and moonlight.
    fn render_shore_variants(&mut self, r: &mut Renderer, shore_dir: Vec3) {
        let saved_time = self.time;
        let saved_settings = self.settings;
        self.settings = GraphicsSettings::fast();
        self.render_shot(r, "render_shore_fast.png", false, false);
        self.settings = saved_settings;
        let noon = noon_at(shore_dir);
        self.time = noon - DAY_LENGTH * 0.235;
        self.render_shot(r, "render_shore_dawn.png", false, false);
        self.time = dusk_at(shore_dir) - DAY_LENGTH * 0.015;
        self.render_shot(r, "render_shore_dusk.png", false, false);
        self.time = noon + DAY_LENGTH * 0.50;
        self.render_shot(r, "render_shore_moon.png", false, false);
        self.time = saved_time;
    }

    /// Shore with shallow & deep water, underwater view, and window-over-water sorting.
    fn render_water_and_window(&mut self, r: &mut Renderer) {
        let sea = self.realm.world.spec().sea_level;
        // Find a natural shore tile: dry land next to water.
        let shore = (0..self.realm.world.spec().tile_count() as u32)
            .find(|&t| {
                self.realm.world.is_loaded(t)
                    && self.realm.world.height(t) as i32 > sea
                    && self.realm.world.height(t) as i32 <= sea + 3
                    && self.realm.world.grid.neighbors(t).iter().any(|&n| self.realm.world.get(n, sea) == world::WATER)
            })
            .unwrap_or(self.player.body.tile);
        let shore_dir = self.realm.world.grid.center(shore);
        let water_nb = self
            .realm.world
            .grid
            .neighbors(shore)
            .iter()
            .copied()
            .find(|&n| self.realm.world.get(n, sea) == world::WATER)
            .unwrap_or_else(|| self.realm.world.grid.neighbors(shore)[0]);
        let toward_sea = (self.realm.world.grid.center(water_nb) - shore_dir).normalize_or(planet::tangent_frame(shore_dir).0);
        let side = shore_dir.cross(toward_sea).normalize();

        // Carve a gentle sloping sandy shelf into deep water so both shallow turquoise
        // caustics and deep sapphire absorption are visible together.
        for dist in 1..=11usize {
            let row_c = self.tiles_toward(shore, toward_sea, dist);
            let bed = (sea - 1 - (dist as i32)).max(sea - 9);
            for t in self.realm.world.grid.ring(row_c, 3) {
                if t == shore || self.realm.world.grid.center(t).dot(toward_sea) <= shore_dir.dot(toward_sea) {
                    continue;
                }
                for k in (sea - 10)..=(sea + 4) {
                    let b = if k < bed {
                        world::STONE
                    } else if k == bed {
                        world::SAND
                    } else if k <= sea {
                        world::WATER
                    } else {
                        AIR
                    };
                    self.realm.world.set_edit(t, k, b);
                }
            }
        }
        self.realm.world.settle_light();
        self.time = noon_at(shore_dir) - DAY_LENGTH * 0.08;
        self.sky_tint = Vec3::ONE;

        // 1. Shore shot: looking out from the beach over shallow -> deep water.
        let beach = self.tiles_toward(shore, -toward_sea, 2);
        let beach_h = self.realm.world.surface_height(beach).max(sea + 1);
        let sea_far = self.tiles_toward(shore, toward_sea, 9);
        self.stand_looking(beach, beach_h as f32 + 2.2, self.cell_point(sea_far, sea as f32 - 0.5));
        self.sync_viewpoint_chunks(r, self.player.up(), sea as f32 + 1.0, true);
        self.render_shot(r, "render_shore.png", false, false);
        self.render_shore_variants(r, shore_dir);

        // 2. Underwater shot: camera submerged looking across sunlit sandy seabed & surface.
        let sub_t = self.tiles_toward(shore, toward_sea, 4);
        let look_t = self.tiles_toward(shore, toward_sea, 1);
        self.stand_looking(sub_t, sea as f32 - 2.6, self.cell_point(look_t, sea as f32 + 0.7));
        self.particles.clear();
        let bub_base = self.cell_point(self.tiles_toward(shore, toward_sea, 2), sea as f32 - 3.0);
        for _ in 0..10 {
            self.particles.emit(ParticleKind::Bubble, bub_base, None, ParticleAmount::Full, look_t);
            self.particles.update(&self.realm.world, STEP * 4.0, ParticleAmount::Full);
        }
        self.render_shot(r, "render_underwater.png", false, false);
        self.particles.clear();

        // 3. View through overlapping windows & glass panes out over water.
        let frame_t = self.tiles_toward(shore, -toward_sea, 1);
        let floor_h = sea + 2;
        let cam_t = self.tiles_toward(frame_t, -toward_sea, 3);
        // Clear a clean wooden terrace so the camera has an unobstructed view through both panes.
        for t in self.realm.world.grid.ring(self.tiles_toward(frame_t, -toward_sea, 1), 3) {
            if self.realm.world.grid.center(t).dot(toward_sea) > self.realm.world.grid.center(frame_t).dot(toward_sea) + 0.004 {
                continue;
            }
            for k in (floor_h - 1)..=(floor_h + 6) {
                let b = if k < floor_h {
                    world::STONE
                } else if k == floor_h {
                    world::PLANKS
                } else {
                    AIR
                };
                self.realm.world.set_edit(t, k, b);
            }
        }
        for d_side in [-1i32, 0, 1] {
            let t = if d_side < 0 {
                self.tiles_toward(frame_t, -side, 1)
            } else if d_side > 0 {
                self.tiles_toward(frame_t, side, 1)
            } else {
                frame_t
            };
            self.realm.world.set_edit(t, floor_h, world::PLANKS);
            for k in (floor_h + 1)..=(floor_h + 2) {
                self.realm.world.set_edit(t, k, world::WINDOW);
            }
            self.realm.world.set_edit(t, floor_h + 3, world::PLANKS);
        }
        // Second overlapping glass pane one tile closer so two transparent panes
        // must sort properly in front of the water behind them.
        let inner_t = self.tiles_toward(frame_t, -toward_sea, 1);
        let inner_side = self.tiles_toward(inner_t, side, 1);
        for k in (floor_h + 1)..=(floor_h + 2) {
            self.realm.world.set_edit(inner_side, k, world::GLASS);
        }
        self.realm.world.settle_light();
        self.stand_looking(cam_t, floor_h as f32 + 1.0, self.cell_point(sea_far, sea as f32 + 0.3));
        self.sync_viewpoint_chunks(r, self.player.up(), floor_h as f32 + 1.0, true);
        self.render_shot(r, "render_window_water.png", false, false);
    }

    /// Clouds from ground, above deck, and orbit; rain (with roof check) and snow.
    fn render_clouds_and_weather(&mut self, r: &mut Renderer) {
        // Use clean terrain on the opposite hemisphere, well away from light_gallery's hall.
        let (dir, y) = find_spawn(&self.realm.world, -first_spawn_dir());
        let c = self.realm.world.grid.locate(dir);
        let east = planet::tangent_frame(dir).0;
        self.time = noon_at(dir) - DAY_LENGTH * 0.08;
        self.realm.weather.set_forced(0.0);
        self.sky_tint = Vec3::ONE;

        // 1. Clouds from the ground looking up ~32 degrees into clear open sky.
        self.player = Player::new(&self.realm.world, dir, y + 1.2);
        self.player.flying = true;
        self.player.heading = east;
        self.player.fix_heading();
        self.player.pitch = 0.56;
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.render_shot(r, "render_clouds_ground.png", false, false);

        // 2. Clouds from above (above both cloud layers looking down onto cloud tops & planet).
        let sea_r = self.realm.world.spec().layer_radius(self.realm.world.spec().sea_level);
        let above_y = self.realm.world.spec().layer_of_radius(sea_r + 64.0);
        self.player.body.y = above_y;
        self.player.pitch = -0.68;
        self.render_shot(r, "render_clouds_above.png", false, false);

        // 3. Clouds as a shell from orbit.
        self.player.body.y = y + 2.0;
        self.orbit = true;
        self.render_shot(r, "render_clouds_orbit.png", false, false);
        self.orbit = false;

        // 4. Rain on open grass with a roofed shelter beside the player verifying roof_stop.
        let rain_t = self.tiles_toward(c, east, 6);
        let rh = self.realm.world.surface_height(rain_t);
        let shelter_c = self.tiles_toward(rain_t, east, 5);
        let sh = self.realm.world.surface_height(shelter_c);
        for t in self.realm.world.grid.ring(shelter_c, 2) {
            for k in (sh + 1)..=(sh + 4) {
                self.realm.world.set_edit(t, k, if k == sh + 4 { world::PLANKS } else { AIR });
            }
        }
        let post_a = self.tiles_toward(shelter_c, -east, 2);
        let post_b = self.tiles_toward(shelter_c, east, 2);
        for k in (sh + 1)..=(sh + 3) {
            self.realm.world.set_edit(post_a, k, world::LOG);
            self.realm.world.set_edit(post_b, k, world::LOG);
        }
        self.realm.world.settle_light();
        self.stand_looking(rain_t, rh as f32 + 1.2, self.cell_point(shelter_c, sh as f32 + 2.0));
        self.sync_viewpoint_chunks(r, self.player.up(), rh as f32 + 1.0, true);
        self.realm.weather.set_forced(1.0);
        self.particles.clear();
        let eye = self.player.eye_world(self.realm.world.spec());
        for _ in 0..42 {
            self.particles.emit_weather(&self.realm.world, eye, self.player.body.tile, 1.0, false, ParticleAmount::Full);
            self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
        }
        let under_roof_sky = self.realm.world.sky_light(shelter_c, sh + 2);
        assert!(under_roof_sky < 13, "shelter interior should block sky light (got {under_roof_sky})");
        self.render_shot(r, "render_rain.png", false, false);

        // 5. Snow on dry land in Polar Cap or Boreal Pines.
        let sea = self.realm.world.spec().sea_level;
        let cold = (0..self.realm.world.spec().tile_count() as u32)
            .find(|&t| {
                self.realm.world.is_loaded(t)
                    && matches!(
                        self.realm.world.biome(t),
                        crate::defs::biomes::POLAR_CAP | crate::defs::biomes::BOREAL
                    )
                    && self.realm.world.height(t) as i32 >= sea + 3
                    && self.realm.world.grid.ring(t, 3).into_iter().all(|n| self.realm.world.height(n) as i32 > sea)
            })
            .unwrap_or(rain_t);
        let cold_dir = self.realm.world.grid.center(cold);
        let ch = self.realm.world.surface_height(cold);
        self.player = Player::new(&self.realm.world, cold_dir, ch as f32 + 1.4);
        self.player.flying = true;
        self.player.pitch = -0.05;
        self.time = noon_at(cold_dir) - DAY_LENGTH * 0.1;
        self.sync_viewpoint_chunks(r, cold_dir, ch as f32 + 1.0, true);
        self.particles.clear();
        let eye = self.player.eye_world(self.realm.world.spec());
        for _ in 0..50 {
            self.particles.emit_weather(&self.realm.world, eye, self.player.body.tile, 1.0, true, ParticleAmount::Full);
            self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
        }
        self.render_shot(r, "render_snow.png", false, false);
        self.realm.weather.set_forced(0.0);
        self.particles.clear();

        // 6. Thunderstorm with darkened sky, slanted heavy rain, lightning rod, and sky bolt.
        let north = dir.cross(east).normalize();
        let cam_t = self.tiles_toward(c, north, 6);
        let cam_h = self.realm.world.surface_height(cam_t);
        let rod_t = self.tiles_toward(cam_t, north, 14);
        let rod_h = self.realm.world.surface_height(rod_t);
        for t in self.realm.world.grid.ring(rod_t, 3) {
            for k in (rod_h + 1)..=(rod_h + 10) {
                self.realm.world.set_edit(t, k, AIR);
            }
        }
        self.realm.world.set_edit(rod_t, rod_h, world::STONE);
        self.realm.world.set_edit(rod_t, rod_h + 1, world::LIGHTNING_ROD);
        self.realm.world.settle_light();
        self.stand_looking(cam_t, cam_h as f32 + 2.2, self.cell_point(rod_t, rod_h as f32 + 8.5));
        self.sync_viewpoint_chunks(r, self.player.up(), cam_h as f32 + 1.5, true);
        self.realm.weather.set_forced_storm();
        self.storm.bolts.clear();
        let _ = self.trigger_lightning(rod_t);
        self.storm.flash = 0.42;
        let lw = self.local_weather();
        let eye = self.player.eye_world(self.realm.world.spec());
        for _ in 0..45 {
            self.particles.emit_weather_local(&self.realm.world, eye, self.player.body.tile, &lw, ParticleAmount::Full);
            self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
        }
        self.render_shot(r, "render_thunderstorm.png", false, false);
        self.storm.bolts.clear();
        self.storm.flash = 0.0;
        self.storm.thunder.clear();
        self.realm.weather.clear_storm();
        self.particles.clear();
    }

    /// Showcase every remaining particle kind clearly in-world.
    fn render_particle_showcase(&mut self, r: &mut Renderer) {
        let (dir, _) = find_spawn(&self.realm.world, -first_spawn_dir());
        let c = self.realm.world.grid.locate(dir);
        let east = planet::tangent_frame(dir).0;
        let north = dir.cross(east);
        let stage = self.tiles_toward(c, -north, 14);
        let h = self.realm.world.surface_height(stage);
        for t in self.realm.world.grid.ring(stage, 5) {
            for k in (h - 1)..=(h + 6) {
                self.realm.world.set_edit(t, k, if k <= h { world::STONE } else { AIR });
            }
        }
        let left = self.tiles_toward(stage, -east, 2);
        let right = self.tiles_toward(stage, east, 2);
        self.realm.world.set_edit(left, h + 1, world::ORE);
        self.realm.world.set_edit(stage, h + 1, world::DIRT);
        self.realm.world.set_edit(right, h, world::GRASS);
        self.realm.world.settle_light();
        let cam_t = self.tiles_toward(stage, -north, 4);
        self.stand_looking(cam_t, h as f32 + 1.3, self.cell_point(stage, h as f32 + 1.6));
        self.sync_viewpoint_chunks(r, self.player.up(), h as f32 + 1.0, true);
        self.time = noon_at(self.realm.world.grid.center(stage)) - DAY_LENGTH * 0.08;
        self.sky_tint = Vec3::ONE;

        // Shot A: DigChip (left), BlockBreak (center), Footstep (right).
        self.particles.clear();
        let toward_cam = -north * 0.55;
        for _ in 0..4 {
            self.particles.emit(ParticleKind::DigChip, self.cell_point(left, h as f32 + 1.9) + toward_cam, Some([0.32, 0.72, 0.85]), ParticleAmount::Full, left);
            self.particles.emit(ParticleKind::Footstep, self.cell_point(right, h as f32 + 1.35), Some([0.45, 0.72, 0.34]), ParticleAmount::Full, right);
        }
        self.particles.emit(ParticleKind::BlockBreak, self.cell_point(stage, h as f32 + 2.0) + toward_cam, Some([0.62, 0.42, 0.24]), ParticleAmount::Full, stage);
        for _ in 0..2 {
            self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
        }
        self.render_shot(r, "render_particles_mining.png", false, false);

        // Shot B: MobHit (left), ShardBurst (center), Splash (right).
        self.realm.world.set_edit(left, h + 1, AIR);
        self.realm.world.set_edit(stage, h + 1, AIR);
        self.realm.world.set_edit(right, h, world::WATER);
        self.realm.world.settle_light();
        self.sync_viewpoint_chunks(r, self.player.up(), h as f32 + 1.0, true);
        self.realm.mobs.list.clear();
        self.realm.mobs.spawn(&self.realm.world, Kind::Gloomstalker, self.realm.world.grid.center(left), h as f32 + 1.01);
        self.realm.mobs.spawn(&self.realm.world, Kind::Shardbloom, self.realm.world.grid.center(stage), h as f32 + 1.01);
        self.particles.clear();
        self.particles.emit(ParticleKind::MobHit, self.cell_point(left, h as f32 + 2.0) + toward_cam, None, ParticleAmount::Full, left);
        self.particles.emit(ParticleKind::ShardBurst, self.cell_point(stage, h as f32 + 1.9), None, ParticleAmount::Full, stage);
        self.particles.emit(ParticleKind::Splash, self.cell_point(right, h as f32 + 1.3), None, ParticleAmount::Full, right);
        for _ in 0..4 {
            self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
        }
        self.render_shot(r, "render_particles_combat.png", false, false);
        self.realm.mobs.list.clear();

        // Shot C: LavaEmber, TorchEmber, CropGrow, EatCrumb, ItemPickup.
        self.realm.world.set_edit(left, h, world::LAVA);
        self.realm.world.set_edit(stage, h, world::TILLED);
        self.realm.world.set_edit(stage, h + 1, world::Voxel::new(world::GRAIN, 2));
        self.realm.world.set_edit(right, h, world::PLANKS);
        self.realm.world.set_edit(right, h + 1, world::PITCH_TORCH);
        self.realm.world.settle_light();
        self.sync_viewpoint_chunks(r, self.player.up(), h as f32 + 1.0, true);
        self.particles.clear();
        for _ in 0..4 {
            self.particles.emit(ParticleKind::LavaEmber, self.cell_point(left, h as f32 + 1.1), None, ParticleAmount::Full, left);
            self.particles.emit(ParticleKind::TorchEmber, self.cell_point(right, h as f32 + 1.7), None, ParticleAmount::Full, right);
        }
        self.particles.emit(ParticleKind::CropGrow, self.cell_point(stage, h as f32 + 1.6), None, ParticleAmount::Full, stage);
        let mid_l = self.tiles_toward(stage, -east, 1);
        let mid_r = self.tiles_toward(stage, east, 1);
        self.particles.emit(ParticleKind::EatCrumb, self.cell_point(mid_l, h as f32 + 2.0), Some([0.82, 0.42, 0.24]), ParticleAmount::Full, mid_l);
        self.particles.emit(ParticleKind::ItemPickup, self.cell_point(mid_r, h as f32 + 1.8), None, ParticleAmount::Full, mid_r);
        for _ in 0..5 {
            self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
        }
        self.render_shot(r, "render_particles_world.png", false, false);
        self.particles.clear();
    }

    /// First-person held item poses: block, pick, sword mid-swing, sling drawn, food eating.
    fn render_held_items(&mut self, r: &mut Renderer) {
        let (dir, y) = find_spawn(&self.realm.world, -first_spawn_dir());
        let c = self.realm.world.grid.locate(dir);
        let east = planet::tangent_frame(dir).0;
        self.player = Player::new(&self.realm.world, dir, y + 0.01);
        self.player.flying = true;
        self.player.heading = east;
        self.player.fix_heading();
        self.player.pitch = -0.10;
        self.time = noon_at(dir) - DAY_LENGTH * 0.08;
        self.sky_tint = Vec3::ONE;
        self.sync_viewpoint_chunks(r, dir, y, true);

        let set_held = |g: &mut Game, item: Item| {
            g.inv = Inventory::new();
            if item != NOTHING {
                g.inv.add(item, 1);
            }
            g.hotbar = 0;
            g.hand_swing = 0.0;
            g.needs.bite = 0.0;
            g.drawn = 0.0;
            g.mouse_right = false;
            g.particles.clear();
        };

        set_held(self, craft::BRICK);
        self.render_shot(r, "render_hand_block.png", true, true);

        set_held(self, craft::IRON_PICK);
        self.render_shot(r, "render_hand_pick.png", true, true);

        set_held(self, craft::IRON_SWORD);
        self.hand_swing = 0.45;
        self.render_shot(r, "render_hand_sword_swing.png", true, true);

        set_held(self, craft::SLING);
        self.drawn = craft::SLING.def().draw * 0.90;
        self.render_shot(r, "render_hand_sling_drawn.png", true, true);

        set_held(self, craft::ROAST);
        self.needs.bite = 0.45;
        let mouth = self.player.eye_world(self.realm.world.spec()) + self.player.look_dir() * 0.55 - self.player.up() * 0.12;
        self.particles.emit(ParticleKind::EatCrumb, mouth, Some([0.82, 0.42, 0.24]), ParticleAmount::Full, c);
        self.particles.update(&self.realm.world, STEP * 2.0, ParticleAmount::Full);
        self.render_shot(r, "render_hand_food_eat.png", true, true);

        // Held regional chart: bind at spawn, then fly a loop so far-terrain colours fill
        // in around the centre, with dyed marker posts, a known court, bed and player arrow.
        set_held(self, craft::WIDE_CHART);
        let saved_spawn = self.spawn;
        let saved_courts = self.known_courts.clone();
        let (meast, mnorth) = world::maps::tangent_en(dir);
        self.spawn = (dir, y);
        self.player.body.dir = dir;
        self.step_held_maps();
        let m1_t = self.tiles_toward(c, meast, 26);
        let m2_t = self.tiles_toward(c, mnorth, 28);
        let court_t = self.tiles_toward(c, (-meast + mnorth).normalize(), 34);
        let m1_h = self.realm.world.surface_height(m1_t);
        let m2_h = self.realm.world.surface_height(m2_t);
        self.realm.world.set_edit(m1_t, m1_h + 1, world::Voxel::new(world::MARKER, 0));
        self.realm.world.set_edit(m2_t, m2_h + 1, world::Voxel::new(world::MARKER, 3));
        self.known_courts.insert(court_t);
        let r_sea = self.realm.world.spec().r_sea;
        for step in 0..48 {
            let a = step as f32 / 48.0 * std::f32::consts::TAU;
            let rad = (30.0 + 36.0 * (a * 2.0).cos()) / r_sea;
            let offset = (meast * a.cos() + mnorth * a.sin()) * rad;
            self.player.body.dir = (dir + offset).normalize();
            self.step_held_maps();
            self.step_held_maps();
        }
        let end_dir = (dir + (meast * 22.0 - mnorth * 18.0) / r_sea).normalize();
        self.player = Player::new(&self.realm.world, end_dir, y + 8.0);
        self.player.flying = true;
        self.player.heading = (-meast * 0.6 + mnorth * 0.8).normalize();
        self.player.fix_heading();
        self.player.pitch = -0.14;
        self.sync_viewpoint_chunks(r, end_dir, y + 8.0, true);
        self.render_shot(r, "render_held_map.png", true, true);
        self.spawn = saved_spawn;
        self.known_courts = saved_courts;

        set_held(self, NOTHING);
        r.set_held_map(None);
    }

    /// In-game settings overlay at 1280x720 and 800x600.
    fn render_settings_shots(&mut self, r: &mut Renderer) {
        self.settings = GraphicsSettings::default();
        self.settings_open = true;
        self.render_shot_sized(r, "render_settings_1280x720.png", 1280, 720, true, false);
        self.render_shot_sized(r, "render_settings_800x600.png", 800, 600, true, false);
        self.settings_open = false;
    }

    /// Underwater smoke shots of all five sea biomes (Shallows, Kelp Forest,
    /// Warm Reef, Cold Deeps with vent bubbles, and Ice Floes).
    fn render_sea_biomes(&mut self, r: &mut Renderer) {
        use crate::defs::biomes;
        let sea = self.realm.world.spec().sea_level;
        let targets = [
            (biomes::SEA_SHALLOWS, "smoke_sea_shallows.png"),
            (biomes::KELP_FOREST, "smoke_sea_kelp.png"),
            (biomes::WARM_REEF, "smoke_sea_reef.png"),
            (biomes::COLD_DEEPS, "smoke_sea_deeps.png"),
            (biomes::ICE_FLOES, "smoke_sea_floes.png"),
        ];
        self.settings = GraphicsSettings::default();
        self.realm.mobs.list.clear();
        self.particles.clear();
        for (biome, file) in targets {
            let best = (0..self.realm.world.spec().tile_count() as u32)
                .filter(|&t| self.realm.world.is_loaded(t) && self.realm.world.biome(t) == biome)
                .find(|&t| {
                    let h = self.realm.world.height(t) as i32;
                    if h > sea - 2 {
                        return false;
                    }
                    let above = self.realm.world.get(t, h + 1);
                    match biome {
                        biomes::SEA_SHALLOWS => above == world::SEA_GRASS,
                        biomes::KELP_FOREST => above == world::KELP,
                        biomes::WARM_REEF => matches!(above, world::CORAL_ROSE | world::CORAL_AMBER | world::CORAL_TEAL),
                        biomes::COLD_DEEPS => self.realm.world.get(t, h) == world::BRINE_VENT || above == world::BRINE_BULB,
                        biomes::ICE_FLOES => {
                            self.realm.world.grid.center(t).y > 0.2
                                && self.realm.world.get(t, sea) == world::FROST_ICE
                                && h <= sea - 4
                        }
                        _ => true,
                    }
                })
                .or_else(|| {
                    (0..self.realm.world.spec().tile_count() as u32)
                        .find(|&t| self.realm.world.is_loaded(t) && self.realm.world.biome(t) == biome && (self.realm.world.height(t) as i32) <= sea - 2)
                });
            let Some(focus) = best else { continue };
            let dir = self.realm.world.grid.center(focus);
            let h = self.realm.world.height(focus) as i32;
            let east = planet::tangent_frame(dir).0;
            let cam_t = self.tiles_toward(focus, east, 4);
            let cam_h = self.realm.world.height(cam_t) as i32;
            let cam_y = if biome == biomes::ICE_FLOES {
                ((cam_h + 2) as f32).min(sea as f32 - 2.0)
            } else {
                ((cam_h.max(h) + 2) as f32).min(sea as f32 - 1.3)
            };
            let look_y = if biome == biomes::ICE_FLOES {
                sea as f32 - 0.6
            } else {
                h as f32 + 1.4
            };
            self.time = noon_at(dir) - DAY_LENGTH * 0.05;
            self.sky_tint = Vec3::ONE;
            self.stand_looking(cam_t, cam_y, self.cell_point(focus, look_y));
            self.sync_viewpoint_chunks(r, self.player.up(), cam_y, true);
            self.particles.clear();
            if biome == biomes::COLD_DEEPS {
                let vent_p = self.cell_point(focus, h as f32 + 1.05);
                for _ in 0..14 {
                    self.particles.emit(ParticleKind::Bubble, vent_p, None, ParticleAmount::Full, focus);
                    self.particles.update(&self.realm.world, STEP * 3.0, ParticleAmount::Full);
                }
            }
            self.render_shot(r, file, false, false);
        }
        self.particles.clear();
    }

    /// Smoke shots of Mire Fen fog bank and windy Sun Dunes sand haze.
    fn render_haze_shots(&mut self, r: &mut Renderer) {
        use crate::defs::biomes;
        let sea = self.realm.world.spec().sea_level;
        self.settings = GraphicsSettings::default();
        self.realm.weather.clear_storm();
        self.particles.clear();
        for (biome, file, windy) in [
            (biomes::MIRE_FEN, "smoke_fen_fog.png", false),
            (biomes::SUN_DUNES, "smoke_dune_haze.png", true),
        ] {
            let Some(t) = (0..self.realm.world.spec().tile_count() as u32).find(|&t| {
                self.realm.world.is_loaded(t)
                    && self.realm.world.biome(t) == biome
                    && (self.realm.world.height(t) as i32) > sea
                    && (self.realm.world.height(t) as i32) <= sea + 7
                    && (!windy
                        || self.realm.world.grid.ring(t, 4).into_iter().all(|n| {
                            self.realm.world.is_loaded(n)
                                && self.realm.world.biome(n) == biome
                                && self.realm.world.get(n, self.realm.world.surface_height(n)) == world::SAND
                        }))
            }) else {
                continue;
            };
            let dir = self.realm.world.grid.center(t);
            let h = self.realm.world.surface_height(t);
            let east = planet::tangent_frame(dir).0;
            let look_t = self.tiles_toward(t, east, 12);
            let look_h = self.realm.world.surface_height(look_t);
            self.time = noon_at(dir) - DAY_LENGTH * 0.06;
            self.sky_tint = Vec3::from(biome.def().sky_tint);
            if windy {
                self.realm.weather.set_forced_storm();
                self.realm.weather.forced = Some(world::weather::Precip::None);
            } else {
                self.realm.weather.clear_storm();
            }
            self.stand_looking(t, h as f32 + 1.8, self.cell_point(look_t, look_h as f32 + 2.0));
            self.sync_viewpoint_chunks(r, self.player.up(), h as f32 + 1.5, true);
            let lw = self.local_weather();
            let (hd, hc) = self.local_haze(&lw, self.sun_dir());
            self.haze_density = hd;
            self.haze_tint = hc;
            if windy {
                let eye = self.player.eye_world(self.realm.world.spec());
                for _ in 0..25 {
                    self.particles.emit_sand_haze(&self.realm.world, eye, t, lw.wind_dir * lw.wind_strength, ParticleAmount::Full);
                    self.particles.update(&self.realm.world, STEP, ParticleAmount::Full);
                }
            }
            self.render_shot(r, file, false, false);
            self.particles.clear();
        }
        self.realm.weather.clear_storm();
        self.haze_density = 0.0;
    }
}
