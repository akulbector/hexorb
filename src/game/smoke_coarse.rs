//! Huge-planet distance gallery and ground-to-orbit climb benchmark.
//! Runs after the existing `size_*` frames so existing screenshots stay intact.

use super::smoke::footprint_mb;
use super::*;

impl Game {
    /// Wait briefly until all requested coarse patches for `(vp, eye)` have built and uploaded.
    fn settle_coarse(&mut self, renderer: &mut Renderer, vp: Mat4, eye: Vec3) {
        for _ in 0..80 {
            self.update_coarse(renderer, vp, eye);
            if self.realm.coarse.as_ref().is_none_or(|c| c.is_idle()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.update_coarse(renderer, vp, eye);
    }

    fn shoot_coarse_frame(&mut self, renderer: &mut Renderer, name: &str, label: &str) {
        let (_, vp, eye) = self.frame_data(1280.0 / 720.0);
        self.settle_coarse(renderer, vp, eye);
        let (u, vp, eye) = self.frame_data(1280.0 / 720.0);
        self.hud(1280.0, 720.0);
        let draw_chunks = self.draw_full_chunks(eye);
        let frame = Frame {
            uniforms: u,
            view_proj: vp,
            cam: eye,
            outline: &[],
            mobs: &[],
            crack: &[],
            particles: &[],
            hand: &[],
            hud: &self.hud_buf,
            coarse: self.coarse_draws(),
            draw_chunks,
            shadow: self.shadow_view(1280.0 / 720.0),
        };
        renderer.screenshot(&frame, 1280, 720, name).expect("coarse gallery screenshot");
        let levels = self.coarse_level_summary();
        println!("screenshot saved: {name} ({label}: {levels}, draw calls {})", renderer.draw_calls);
    }

    fn coarse_level_summary(&self) -> String {
        let Some(c) = &self.realm.coarse else { return "no coarse".into() };
        let st = c.stats;
        let parts: Vec<String> = st
            .tris_by_depth
            .iter()
            .enumerate()
            .filter(|&(_, &t)| t > 0)
            .map(|(d, t)| format!("d{d}={t}"))
            .collect();
        format!("{} tris [{}]", st.total_tris, parts.join(" "))
    }

    /// Find an elevated dry tile with an open downhill vista toward the horizon
    /// and no tree trunks or foliage blocking the camera view.
    fn find_vista_spot(&self, want_peak: bool) -> (Vec3, f32, Vec3) {
        let w = &self.realm.world;
        let sea = w.spec().sea_level;
        let clear_above = |t: u32, h: i32| -> bool {
            ((h + 1)..=(h + 6).min(w.spec().layers - 1)).all(|k| !w.get(t, k).is_solid())
        };
        let mut best: Option<(f32, Vec3, f32, Vec3)> = None;
        for r in w.loaded_regions() {
            let Some(geo) = w.grid.region_geo(r) else { continue };
            for &t in geo.tiles.iter().step_by(9) {
                let h = w.surface_height(t);
                if h <= sea + 3 || !w.get(t, h).def().spawn_on || !clear_above(t, h) {
                    continue;
                }
                let dir = w.grid.center(t);
                let (e1, e2) = planet::tangent_frame(dir);
                let base_score = if want_peak {
                    h as f32 * 2.0
                } else {
                    14.0 - ((h - (sea + 10)) as f32).abs()
                };
                for k in 0..8 {
                    let ang = k as f32 / 8.0 * std::f32::consts::TAU;
                    let cand = (e1 * ang.cos() + e2 * ang.sin()).normalize();
                    let axis = dir.cross(cand).normalize();
                    let mut blocked = false;
                    for near in [1.5f32, 3.0, 5.0, 8.0] {
                        let d = glam::Quat::from_axis_angle(axis, w.spec().angle(near)) * dir;
                        let nt = w.grid.locate(d);
                        let nh = w.surface_height(nt);
                        if nh > h || ((h + 1)..=(h + 5).min(w.spec().layers - 1)).any(|kk| w.get(nt, kk).is_solid()) {
                            blocked = true;
                            break;
                        }
                    }
                    if blocked {
                        continue;
                    }
                    let mut drop = 0.0f32;
                    for far in [14.0f32, 26.0, 42.0] {
                        let d = glam::Quat::from_axis_angle(axis, w.spec().angle(far)) * dir;
                        let nt = w.grid.locate(d);
                        drop += (h - w.surface_height(nt)) as f32;
                    }
                    let score = base_score + drop * 0.45;
                    if best.is_none_or(|(bs, _, _, _)| score > bs) {
                        best = Some((score, dir, h as f32 + 1.01, cand));
                    }
                }
            }
        }
        if let Some((_, dir, y, head)) = best {
            (dir, y, head)
        } else {
            let t = self.player.body.tile;
            let dir = w.grid.center(t);
            (dir, w.surface_height(t) as f32 + 1.01, planet::tangent_frame(dir).0)
        }
    }

    /// Run the Huge distance gallery and climb-to-orbit benchmark after `size_*_far.png`.
    pub(super) fn huge_distance_gallery(&mut self, renderer: &mut Renderer) {
        if self.realm.world.spec().fits_whole() {
            return;
        }
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.message.1 = 0.0;
        self.orbit = false;
        self.player.flying = true;

        // 1. Ground at noon looking across a valley to the horizon.
        let (vdir, vy, vhead) = self.find_vista_spot(false);
        self.player = Player::new(&self.realm.world, vdir, vy);
        self.player.flying = false;
        self.player.heading = vhead;
        self.player.fix_heading();
        self.player.pitch = -0.04;
        self.time = noon_at(vdir) - DAY_LENGTH * 0.05;
        self.shoot_coarse_frame(renderer, "size_huge_valley.png", "ground valley noon");

        // 2. Mountain top overlooking the landscape to the horizon.
        let (mdir, my, mhead) = self.find_vista_spot(true);
        self.player = Player::new(&self.realm.world, mdir, my);
        self.player.flying = true;
        self.player.heading = mhead;
        self.player.fix_heading();
        self.player.pitch = -0.09;
        self.time = noon_at(mdir) - DAY_LENGTH * 0.05;
        self.shoot_coarse_frame(renderer, "size_huge_mountain.png", "mountain top noon");

        // 3. Handover pair up close: camera near edge of loaded disc looking across the seam.
        self.shoot_handover_pair(renderer, mdir, mhead);

        // 4. Climb from ground to orbit (180 frames), capturing 200 up, 2000 up, orbit lit, and orbit dusk.
        self.run_climb_and_orbit_shots(renderer, mdir, mhead);
    }

    fn shoot_handover_pair(&mut self, renderer: &mut Renderer, origin: Vec3, heading: Vec3) {
        let spec = self.realm.world.spec().clone();
        let axis = origin.cross(heading).normalize();
        // Stand ~95 blocks toward the edge of the loaded disc so the loaded-to-coarse seam (~192 blocks from origin)
        // lies ~95 blocks ahead in the middle of the frame.
        let pos_a = glam::Quat::from_axis_angle(axis, spec.angle(95.0)) * origin;
        self.player = Player::new(&self.realm.world, pos_a, spec.sea_level as f32 + 46.0);
        self.player.flying = true;
        self.player.heading = (heading - pos_a * heading.dot(pos_a)).normalize_or(planet::tangent_frame(pos_a).0);
        self.player.fix_heading();
        self.player.pitch = -0.24;
        // the same seam at noon, at dusk and at midnight, before and after it loads
        let times = [(noon_at(pos_a) - DAY_LENGTH * 0.04, "size_huge_handover"), (dusk_at(pos_a), "size_huge_handover_dusk"), (noon_at(pos_a) + DAY_LENGTH * 0.5, "size_huge_handover_midnight")];
        for (time, name) in times {
            self.time = time;
            self.shoot_coarse_frame(renderer, &format!("{name}_a.png"), "handover before load");
        }

        // Advance 40 frames of streaming & meshing around pos_a so full-detail chunks take over the seam ahead.
        for _ in 0..80 {
            self.after_steps(renderer);
            let (_, vp, eye) = self.frame_data(1280.0 / 720.0);
            self.update_coarse(renderer, vp, eye);
            if self.remesh_new.is_empty() && self.realm.stream.as_ref().is_none_or(|s| s.idle()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        for (time, name) in times {
            self.time = time;
            self.shoot_coarse_frame(renderer, &format!("{name}_b.png"), "handover after load");
        }
    }

    fn run_climb_and_orbit_shots(&mut self, renderer: &mut Renderer, dir: Vec3, heading: Vec3) {
        let spec = self.realm.world.spec().clone();
        let sea = spec.sea_level as f32;
        let sea_r = spec.layer_radius(spec.sea_level);
        let orbit_alt = spec.orbit_distance() - sea_r;

        self.player = Player::new(&self.realm.world, dir, sea + 18.0);
        self.player.flying = true;
        self.player.heading = heading;
        self.player.fix_heading();
        self.time = noon_at(dir) - DAY_LENGTH * 0.04;

        let mut climb_times = Vec::with_capacity(180);
        let mut shot200 = false;
        let mut shot2000 = false;
        let frames = 180u32;
        for f in 0..frames {
            let t0 = Instant::now();
            let frac = f as f32 / (frames - 1) as f32;
            // Exponential altitude curve from 18 blocks up to orbit distance.
            let alt = 18.0 * (orbit_alt / 18.0).powf(frac);
            self.player.body.y = spec.layer_of_radius(sea_r + alt);
            self.player.pitch = -0.10 - 0.52 * frac;
            self.orbit = false;

            let (u, vp, eye) = self.frame_data(1280.0 / 720.0);
            self.update_coarse(renderer, vp, eye);
            self.hud(1280.0, 720.0);
            let draw_chunks = self.draw_full_chunks(eye);
            let frame = Frame {
                uniforms: u,
                view_proj: vp,
                cam: eye,
                outline: &[],
                mobs: &[],
                crack: &[],
                particles: &[],
                hand: &[],
                hud: &self.hud_buf,
                coarse: self.coarse_draws(),
                draw_chunks,
                shadow: self.shadow_view(1280.0 / 720.0),
            };
            renderer.render(&frame);
            climb_times.push(t0.elapsed().as_secs_f32() * 1000.0);

            if !shot200 && alt >= 200.0 {
                shot200 = true;
                self.player.body.y = spec.layer_of_radius(sea_r + 200.0);
                self.player.pitch = -0.22;
                self.shoot_coarse_frame(renderer, "size_huge_alt200.png", "200 blocks up");
            }
            if !shot2000 && alt >= 2000.0 {
                shot2000 = true;
                self.player.body.y = spec.layer_of_radius(sea_r + 2000.0);
                self.player.pitch = -0.95;
                self.shoot_coarse_frame(renderer, "size_huge_alt2000.png", "2000 blocks up");
            }
        }
        let avg = climb_times.iter().sum::<f32>() / climb_times.len().max(1) as f32;
        let worst = climb_times.iter().copied().fold(0.0f32, f32::max);
        let (_, peak) = footprint_mb();
        self.smoke_note(|| format!("climb to orbit ({frames} frames): avg {avg:.2} ms, worst {worst:.2} ms, peak memory {peak:.0} MB"));

        // Orbit lit (equatorial view with north up, sun overhead-ish so whole visible disc is lit).
        let eq = Vec3::new(0.85, 0.08, 0.52).normalize();
        self.player = Player::new(&self.realm.world, eq, sea + 20.0);
        self.player.heading = Vec3::Y;
        self.player.fix_heading();
        self.orbit = true;
        self.time = noon_at(eq) - DAY_LENGTH * 0.04;
        self.shoot_coarse_frame(renderer, "size_huge_orbit_lit.png", "orbit lit");

        // Orbit at dusk (sun 90 deg to the side so day, dusk terminator, night side and rim all show).
        self.time = noon_at(eq) + DAY_LENGTH * 0.23;
        self.shoot_coarse_frame(renderer, "size_huge_orbit_dusk.png", "orbit dusk");
        self.orbit = false;
    }
}
