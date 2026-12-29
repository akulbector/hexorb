//! What the offscreen smoke runs do after each frame: run the script,
//! take the screenshots it asks for, and decide when to stop.
use super::*;

impl App {
    pub(super) fn smoke_after_frame(&mut self, fixed: bool, frame_before: u32) -> bool {
        let (Some(renderer), Some(game)) = (&mut self.renderer, &mut self.game) else { return false };
        if game.smoke_state.size.on {
            return Self::size_smoke_after_frame(game, renderer, self.startup_ms);
        }
        if game.smoke_state.realm.on {
            if let Some(name) = game.smoke_state.realm.shot.take() {
                Self::take_smoke_shot(game, renderer, &name);
            }
            if game.smoke_state.realm.done {
                println!("--- realm run results ---");
                println!("startup {:.0} ms", self.startup_ms);
                for l in &game.smoke_state.log {
                    println!("{l}");
                }
                if game.smoke_state.realm.failed {
                    eprintln!("realm run failed");
                    std::process::exit(1);
                }
                return true;
            }
            return false;
        }
        let shot = if fixed {
            match frame_before {
                225 => Some("smoke_ground.png"),
                240 => Some("smoke_craft.png"),
                262 => Some("smoke_mob.png"),
                440 => Some("smoke_fluids.png"),
                570 => Some("smoke_horizon.png"),
                585 => Some("smoke_orbit.png"),
                598 => Some("smoke_inventory.png"),
                _ => game.smoke_state.shot.take(),
            }
        } else {
            game.smoke_net.as_mut().and_then(|s| s.shot.take())
        };
        if let Some(name) = shot {
            Self::take_smoke_shot(game, renderer, name);
        }
        if fixed && game.frame_no == ROUTE_FRAMES {
            smoke_results((self.startup_ms, self.grid_ms, self.gen_ms, self.mesh_ms), game, renderer);
            game.gallery(renderer);
        }
        if fixed && game.frame_no == SMOKE_FRAMES {
            game.crowd_results(renderer);
            game.slope_gallery(renderer);
            game.ui_shots(renderer);
        }
        if fixed && game.frame_no >= SMOKE_FRAMES + smoke_combat::COMBAT_LENGTH {
            game.combat_results(renderer);
            game.night_gallery(renderer);
            game.biome_and_cave_gallery(renderer);
            game.field_gallery(renderer);
            game.light_gallery(renderer);
            game.render_gallery(renderer);
            game.court_gallery(renderer);
            game.creative_gallery(renderer);
            game.build_gallery(renderer);
            game.pose_gallery(renderer);
            game.tack_gallery(renderer);
            game.signal_gallery(renderer);
            game.places_gallery(renderer);
            game.archery_gallery(renderer);
            game.tonic_gallery(renderer);
            game.book_gallery(renderer);
            game.handy_gallery(renderer);
            game.tutorial_gallery(renderer);
            return true;
        }
        let lost = game.lost_reason().map(|s| s.to_string());
        let frame_ms = game.smoke_state.frame_times.last().copied().unwrap_or(0.0);
        if let Some(sn) = &mut game.smoke_net {
            // the frame without the screenshot work
            sn.frame_times.push(frame_ms);
            if sn.finished || lost.is_some() || sn.started.elapsed() > Duration::from_secs(75) {
                if let Some(l) = lost
                    && !sn.finished
                {
                    println!("[guest] FAILED: {l}");
                }
                net_smoke_results(game, self.startup_ms);
                if game.role.is_guest() {
                    game.guest_leave();
                } else {
                    game.host_shutdown();
                    match self.child.wait(Duration::from_secs(15)) {
                        Some(st) if !st.success() => {
                            eprintln!("[host] guest process failed: {st}");
                            std::process::exit(1);
                        }
                        Some(st) => println!("[host] guest process exited: {st}"),
                        None => println!("[host] guest process did not exit in time; killing it"),
                    }
                }
                return true;
            }
        }
        false
    }

    /// After a frame of the size run: take its pictures and, at the end, print what it measured.
    fn size_smoke_after_frame(game: &mut Game, renderer: &mut Renderer, startup_ms: f64) -> bool {
        if let Some(name) = game.smoke_state.size.shot.take() {
            Self::take_smoke_shot(game, renderer, &name);
            let (opaque, water) = renderer.slab_counts();
            let cslabs = renderer.coarse_slab_count();
            println!(
                "{name}: {} regions loaded, {} chunks on the GPU in {opaque}+{water}+{cslabs} slabs, coarse {} tris",
                game.realm.world.loaded_count(),
                renderer.loaded_chunks(),
                renderer.drawn_coarse_tris
            );
            if !game.smoke_state.size.done {
                return false;
            }
            game.bench_ground_frames(renderer, "size ground");
            game.huge_distance_gallery(renderer);
            println!("--- size run results ---");
            println!("planet {} tiles, {} regions; startup {startup_ms:.0} ms", game.realm.world.spec().tile_count(), game.realm.world.grid.region_count());
            for l in &game.smoke_state.log {
                println!("{l}");
            }
            if let Some(c) = &game.realm.coarse {
                let st = c.stats;
                let levels: Vec<String> = st
                    .tris_by_depth
                    .iter()
                    .enumerate()
                    .filter(|&(_, &t)| t > 0)
                    .map(|(d, t)| format!("d{d}={t}"))
                    .collect();
                println!(
                    "coarse: {} drawn ({} tris: {}), {} cached, {} built (avg {:.3} ms/patch), pending {}, cap {:.1} deg, idle {}",
                    st.patches_drawn,
                    st.total_tris,
                    levels.join(" "),
                    st.patches_cached,
                    st.total_built,
                    st.avg_build_ms,
                    st.pending,
                    st.cap_angle.to_degrees(),
                    c.is_idle()
                );
            }
            println!("draw calls {}, drawn quads {}, loaded chunks {}", renderer.draw_calls, renderer.drawn_quads, renderer.loaded_chunks());
            return true;
        }
        false
    }

    fn take_smoke_shot(game: &mut Game, renderer: &mut Renderer, name: &str) {
        if matches!(name, "smoke_net_host.png" | "smoke_net_guest.png") {
            game.lan_ui_shots(renderer);
        }
        // the ground and crafting shots are also taken at 706 x 881, the
        // narrow window size from the playtest; inventory is also checked at 800 x 600
        let extra: Option<(&str, u32, u32)> = match name {
            "smoke_ground.png" => Some(("smoke_ground_706.png", 706, 881)),
            "smoke_craft.png" => Some(("smoke_craft_706.png", 706, 881)),
            "smoke_inventory.png" => Some(("smoke_inventory_800.png", 800, 600)),
            _ => None,
        };
        for (name, sw, sh) in std::iter::once((name, 1280u32, 720u32)).chain(extra) {
            let (u, vp, eye) = game.frame_data(sw as f32 / sh as f32);
            game.update_coarse(renderer, vp, eye);
            game.hud(sw as f32, sh as f32);
            let draw_chunks = game.draw_full_chunks(eye);
            let frame = Frame {
                uniforms: u,
                view_proj: vp,
                cam: eye,
                outline: &game.outline_buf,
                mobs: &game.mob_buf,
                crack: &game.crack_buf,
                particles: &game.particles.gpu,
                hand: &game.hand_buf,
                hud: &game.hud_buf,
                coarse: game.coarse_draws(),
                draw_chunks,
                shadow: game.shadow_view(sw as f32 / sh as f32),
            };
            match renderer.screenshot(&frame, sw, sh, name) {
                Ok(()) => println!(
                    "{}screenshot saved: {name}",
                    if game.smoke_net.is_some() { if game.role.is_guest() { "[guest] " } else { "[host] " } } else { "" }
                ),
                Err(e) => println!("screenshot failed: {e}"),
            }
        }
    }
}
