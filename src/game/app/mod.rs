use super::smoke::{footprint_mb, rss_mb, smoke_results};
use super::*;
use crate::{menu, net};
use cli::{Cli, NetSmoke};
use net_smoke::{ChildGuard, net_smoke_results};
use std::net::SocketAddr;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

mod cli;
mod frame_log;
mod input;
mod net_smoke;
mod smoke_frames;
mod ui_shots;

type WorldJob = std::thread::JoinHandle<(World, f64, f64)>;

/// The world to generate: its seed and size, and on big planets where to
/// load the land first.
#[derive(Clone, Copy, PartialEq)]
struct Plan {
    seed: u64,
    size: crate::planet::PlanetSize,
    start: Vec3,
    gen_version: u32,
}

impl Plan {
    /// The host's world, as the welcome describes it; None for a size this
    /// version does not have.
    fn of_welcome(wl: &crate::net::Welcome) -> Option<Plan> {
        let size = crate::planet::SIZES.iter().copied().find(|s| s.freq == wl.freq as usize)?;
        // a whole planet is the same wherever the player starts
        let start = if size.spec().fits_whole() { first_spawn_dir() } else { lan::welcome_dir(wl) };
        let gen_version = wl.gen_version.clamp(world::OLDEST_KEPT_GENERATOR, world::GENERATOR_VERSION);
        Some(Plan { seed: wl.seed, size, start, gen_version })
    }

    fn of(place: Option<&Place>, cli: &Cli) -> Plan {
        match place {
            Some(p) => {
                let gen_version = if p.about.generator < world::OLDEST_KEPT_GENERATOR {
                    world::GENERATOR_VERSION
                } else {
                    p.about.generator.min(world::GENERATOR_VERSION)
                };
                Plan { seed: p.about.seed, size: p.about.size(), start: p.start_dir().unwrap_or_else(first_spawn_dir), gen_version }
            }
            None => Plan { seed: SEED, size: cli.size, start: first_spawn_dir(), gen_version: world::GENERATOR_VERSION },
        }
    }
}

fn spawn_worldgen(plan: Plan) -> WorldJob {
    let Plan { seed, size, start, gen_version } = plan;
    std::thread::spawn(move || {
        let t = Instant::now();
        let mut grid = Grid::new(size.spec());
        if grid.spec.fits_whole() {
            grid.build_all_geometry(THREADS);
        }
        let grid_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let world = if grid.spec.fits_whole() {
            World::generate_version(grid, seed, THREADS, gen_version)
        } else {
            let mut world = World::unloaded_version(grid, seed, gen_version);
            let map = world::stream::RegionMap::new(&world.grid);
            world.load_near(&map, &[start], world::stream::LOAD_BLOCKS, THREADS);
            world
        };
        let gen_ms = t.elapsed().as_secs_f64() * 1000.0;
        (world, grid_ms, gen_ms)
    })
}

struct App {
    cli: Cli,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    game: Option<Game>,
    menu: menu::Menu,
    menu_audio: Option<Audio>,
    world_job: Option<(Plan, WorldJob)>,
    /// the world single player and hosting play and save to
    place: Option<Place>,
    /// a freshly generated world kept for a join attempt
    spare_world: Option<(Plan, World)>,
    joining: Option<lan::Joining>,
    child: ChildGuard,
    started: bool,
    done: bool,
    gen_ms: f64,
    mesh_ms: f64,
    grid_ms: f64,
    startup: Instant,
    startup_ms: f64,
    menu_last: Instant,
    hud_buf: Vec<render::HudVertex>,
    cursor: (f32, f32),
    frame_log: Option<frame_log::FrameLog>,
    last_frame_end: Option<Instant>,
    frame_period: Option<Duration>,
    next_frame: Option<Instant>,
}

impl App {
    fn new(cli: Cli, startup: Instant) -> App {
        let name = cli.name.clone();
        let frame_log = cli.frame_log.clone().map(frame_log::FrameLog::new);
        let mut menu = menu::Menu::new(name);
        menu.settings = cli.settings;
        menu.worlds.default_creative = cli.creative;
        App {
            cli,
            window: None,
            renderer: None,
            game: None,
            menu,
            menu_audio: None,
            world_job: None,
            place: None,
            spare_world: None,
            joining: None,
            child: ChildGuard(None),
            started: false,
            done: false,
            gen_ms: 0.0,
            mesh_ms: 0.0,
            grid_ms: 0.0,
            startup,
            startup_ms: 0.0,
            menu_last: Instant::now(),
            hud_buf: Vec::new(),
            cursor: (0.0, 0.0),
            frame_log,
            last_frame_end: None,
            frame_period: None,
            next_frame: None,
        }
    }

    /// Create the renderer (with a window, or headless when `window` is None)
    /// and start whatever the command line asked for.
    fn begin(&mut self, window: Option<Arc<Window>>) {
        // grid + world generation overlaps GPU init, on THREADS workers
        self.place = if self.cli.any_smoke() { None } else { self.cli.choose_place() };
        self.start_worldgen();
        let renderer = Renderer::new(window.clone(), (1280, 720), self.cli.any_smoke(), self.cli.uncapped);
        self.window = window;
        self.renderer = Some(renderer);
        self.started = true;
        let opts = GameOpts { smoke: self.cli.any_smoke() };
        if self.cli.smoke {
            self.start_single(opts);
        } else if self.cli.net_smoke == Some(NetSmoke::Host) {
            match self.start_host("127.0.0.1:0".parse().unwrap(), None, opts) {
                Ok(()) => self.spawn_smoke_guest(),
                Err(e) => {
                    println!("[host] FAILED: {e}");
                    if let Some(log) = &mut self.frame_log {
            log.finish();
        }
        self.done = true;
                }
            }
        } else if let Some(addr) = self.cli.join.clone() {
            self.begin_join(&addr);
        } else if self.cli.host {
            let bind = SocketAddr::from(([0, 0, 0, 0], self.cli.port));
            if let Err(e) = self.start_host(bind, Some(Vec::new()), opts) {
                eprintln!("{e}");
                self.menu.error("Cannot host");
            }
        } else if self.cli.world.is_some() {
            self.start_single(opts);
        }
    }

    fn plan(&self) -> Plan {
        Plan::of(self.place.as_ref(), &self.cli)
    }

    /// Start generating the chosen world while the menu shows.
    fn start_worldgen(&mut self) {
        let plan = self.plan();
        self.world_job = Some((plan, spawn_worldgen(plan)));
    }

    /// The generated world for the chosen place, waiting for it if needed.
    fn take_world(&mut self) -> World {
        self.take_world_for(self.plan())
    }

    /// The world a guest starts from: the host sends its seed when they differ.
    fn guest_plan() -> Plan {
        Plan { seed: SEED, size: crate::planet::PlanetSize::STANDARD, start: first_spawn_dir(), gen_version: world::GENERATOR_VERSION }
    }

    fn take_world_for(&mut self, plan: Plan) -> World {
        if let Some((p, w)) = self.spare_world.take()
            && p == plan
        {
            return w;
        }
        let job = match self.world_job.take() {
            Some((p, job)) if p == plan => job,
            _ => spawn_worldgen(plan),
        };
        let (w, g, ge) = job.join().expect("worldgen thread");
        self.grid_ms = g;
        self.gen_ms = ge;
        w
    }

    /// Keep a world that was taken but not used, for the next game.
    fn keep_world(&mut self, plan: Plan, w: World) {
        self.spare_world = Some((plan, w));
    }

    /// Mesh the whole world on worker threads and start playing.
    fn start_game(&mut self, mut game: Game) {
        if game.player_look == player::PlayerLook::DEFAULT {
            game.player_look = self.menu.look;
        }
        self.menu_audio = None;
        let Some(renderer) = &mut self.renderer else { return };
        renderer.set_planet(game.realm.world.spec());
        // this meshes the realm the game starts in from scratch
        game.realm_changed = false;
        game.remesh_new.clear();
        game.region_pending.clear();
        let t = Instant::now();
        let pdir = game.player.up();
        let py = game.player.body.y;
        game.last_detail_dir = pdir;
        game.last_detail_y = py;
        let jobs: Vec<(ChunkKey, MeshMode)> = mesh::chunk_keys(&game.realm.world)
            .filter_map(|k| Game::desired_mesh_mode(&game.realm.world, pdir, py, k).map(|m| (k, m)))
            .collect();
        // Mesh on 4 worker threads and pack directly into mapped_at_creation GPU slabs
        // (zero staging copies, bounded in-flight memory, single thread spawn).
        {
            let world_ref = &game.realm.world;
            let jobs_ref = &jobs;
            let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<(ChunkKey, MeshMode, mesh::MeshData)>>(4);
            std::thread::scope(|s| {
                let per = jobs_ref.len().div_ceil(THREADS).max(1);
                for part in jobs_ref.chunks(per) {
                    let tx = tx.clone();
                    s.spawn(move || {
                        for small in part.chunks(32) {
                            let mut batch = Vec::with_capacity(small.len());
                            for &(k, mode) in small {
                                batch.push((k, mode, mesh::mesh_chunk_mode(world_ref, k, mode)));
                            }
                            if tx.send(batch).is_err() {
                                break;
                            }
                        }
                    });
                }
                drop(tx);
                for batch in rx {
                    for (k, mode, m) in batch {
                        renderer.upload_chunk_bulk(k, m);
                        game.chunk_mode[k.id()] = if mode == MeshMode::Full { 2 } else { 1 };
                    }
                }
            });
            renderer.finish_bulk_upload();
        }
        game.realm.world.changed.clear();
        for r in game.realm.world.loaded_regions().collect::<Vec<_>>() {
            game.region_meshed[r] = true;
        }
        game.loaded_dirty = true;
        game.start_coarse(renderer);
        self.mesh_ms = t.elapsed().as_secs_f64() * 1000.0;
        self.startup_ms = self.startup.elapsed().as_secs_f64() * 1000.0;
        println!(
            "startup {:.0} ms: grid {:.0} ms, world {:.0} ms, meshed {} chunks ({} groups x {} layers) in {:.0} ms",
            self.startup_ms,
            self.grid_ms,
            self.gen_ms,
            renderer.loaded_chunks(),
            game.realm.world.grid.group_count(),
            game.realm.world.chunks_y(),
            self.mesh_ms
        );
        game.start_audio();
        game.last = Instant::now();
        self.last_frame_end = None;
        self.menu.busy = false;
        self.game = Some(game);
    }

    fn start_single(&mut self, opts: GameOpts) {
        let w = self.take_world();
        let mut g = Game::new(w, opts);
        if let Some(p) = self.place.clone() {
            g.open_place(p);
            if let Some(r)=self.menu.worlds.pending.take() { g.set_rules(r.0); }
        }
        g.smoke_state.realm.on = self.cli.realm_smoke;
        g.smoke_state.realm.quake.on = self.cli.quake_smoke;
        g.smoke_state.size.on = self.cli.smoke && !self.cli.realm_smoke && self.cli.size != crate::planet::PlanetSize::STANDARD;
        g.settings = self.menu.settings;
        g.name = self.menu.name.clone();
        self.start_game(g);
    }

    fn start_host(&mut self, bind: SocketAddr, beacon: Option<Vec<SocketAddr>>, opts: GameOpts) -> Result<(), String> {
        // bind first, so a busy port leaves the menu and the world untouched
        let listener = net::listen(bind)?;
        let w = self.take_world();
        let mut g = Game::new(w, opts);
        if let Some(p) = self.place.clone() {
            g.open_place(p);
        }
        g.settings = self.menu.settings;
        g.name = if self.cli.net_smoke.is_some() { "Host".into() } else { lan::clean_name(&self.menu.name) };
        g.start_hosting(listener, beacon, self.cli.pvp || g.pvp);
        if let Role::Host(h) = &g.role {
            println!("Hosting a LAN game at {} as {}", h.address, g.name);
        }
        if self.cli.net_smoke == Some(NetSmoke::Host) {
            g.smoke_net = Some(lan::SmokeNet::new(true));
            // the guest appears 4 blocks in front of the host, facing it
            let d = g.ahead(4.0, 0.0);
            let t = g.realm.world.grid.locate(d);
            let y = g.realm.world.surface_height(t) as f32 + 1.01;
            if let Role::Host(h) = &mut g.role {
                h.spawn_override = Some([d.x, d.y, d.z, y]);
            }
        }
        self.start_game(g);
        Ok(())
    }

    fn begin_join(&mut self, addr: &str) {
        // most hosts play the default world; have it ready
        let w = self.take_world_for(Self::guest_plan());
        self.keep_world(Self::guest_plan(), w);
        self.joining = Some(lan::Joining::start(addr, &self.menu.name, crate::planet::layout_hash()));
        self.menu.busy = true;
        self.menu.info("Connecting");
    }

    /// Drop the current game and show the start screen again.
    fn back_to_menu(&mut self) {
        self.set_grab(false);
        if let Some(g) = &mut self.game {
            self.menu.settings = g.settings;
            self.menu.look = g.player_look;
            g.host_shutdown();
            g.guest_leave();
        }
        self.game = None;
        if let Some(r) = &mut self.renderer {
            r.unload_all();
        }
        self.start_worldgen();
        self.menu.busy = false;
        // back to the main screen, as the prompt says, not the join list
        self.menu.close_join();
    }

    fn save_and_back_to_menu(&mut self) {
        if let Some(g) = &mut self.game
            && !g.role.is_guest()
        {
            g.save();
        }
        self.back_to_menu();
    }

    fn apply_pause_action(&mut self, action: overlays::PauseAction) {
        match action {
            overlays::PauseAction::None => {}
            overlays::PauseAction::SaveToMenu => self.save_and_back_to_menu(),
            overlays::PauseAction::QuitGame => self.quit(),
        }
    }

    fn quit(&mut self) {
        if let Some(g) = &mut self.game {
            if !g.role.is_guest() {
                g.save();
            }
            g.host_shutdown();
            g.guest_leave();
        }
        if let Some(log) = &mut self.frame_log {
            log.finish();
        }
        self.done = true;
    }

    fn menu_action(&mut self, a: menu::MenuAction) {
        let opts = GameOpts { smoke: false };
        match a {
            menu::MenuAction::None => {}
            menu::MenuAction::Quit => self.done = true,
            menu::MenuAction::Play(place) => {
                self.place = Some(place);
                self.start_single(opts);
            }
            menu::MenuAction::Host => {
                let bind = SocketAddr::from(([0, 0, 0, 0], self.cli.port));
                if let Err(e) = self.start_host(bind, Some(Vec::new()), opts) {
                    eprintln!("{e}");
                    self.menu.error("Cannot host");
                }
            }
            menu::MenuAction::Join(addr) => self.begin_join(&addr),
        }
    }

    /// One frame. Returns false when the program should exit.
    fn tick(&mut self) -> bool {
        if self.done {
            return false;
        }
        if self.game.is_some() {
            self.game_frame();
        } else {
            self.menu_frame();
        }
        !self.done
    }

    fn menu_frame(&mut self) {
        let start = Instant::now();
        let _dt = (start - self.menu_last).as_secs_f32();
        self.menu_last = start;
        self.menu.poll();
        if let Some(j) = &mut self.joining {
            match j.poll() {
                lan::JoinPoll::Waiting(m) => self.menu.info(m),
                lan::JoinPoll::Failed(e) => {
                    self.joining = None;
                    if self.cli.net_smoke.is_some() {
                        println!("[guest] FAILED to join: {e}");
                        if let Some(log) = &mut self.frame_log {
            log.finish();
        }
        self.done = true;
                        return;
                    }
                    eprintln!("{e}");
                    self.menu.error(menu::join_error(&e));
                }
                lan::JoinPoll::Ready => {
                    let j = self.joining.take().unwrap();
                    let Some(plan) = j.welcome.as_deref().and_then(Plan::of_welcome) else {
                        if self.cli.net_smoke.is_some() {
                            println!("[guest] FAILED to join: the host's planet size is unknown");
                            if let Some(log) = &mut self.frame_log {
            log.finish();
        }
        self.done = true;
                        }
                        self.menu.error("Unknown planet size");
                        return;
                    };
                    let w = self.take_world_for(plan);
                    let opts = GameOpts { smoke: self.cli.any_smoke() };
                    let mut g = Game::new_guest(w, j, opts);
                    g.settings = self.menu.settings;
                    if self.cli.net_smoke == Some(NetSmoke::Guest) {
                        g.smoke_net = Some(lan::SmokeNet::new(false));
                    }
                    self.start_game(g);
                    return;
                }
            }
        }
        let Some(renderer) = &mut self.renderer else { return };
        if self.cli.headless() {
            // nothing to show; wait for the join without spinning
            std::thread::sleep(Duration::from_millis(5));
            return;
        }
        if !self.cli.any_smoke() {
            let audio = self.menu_audio.get_or_insert_with(|| {
                let a = Audio::new();
                a.set_scene(sound::SceneAudio { mood: sound::Mood::Menu, ..Default::default() });
                a
            });
            audio.set_volumes(self.menu.settings.volumes());
        }
        let (w, h) = (renderer.config.width as f32, renderer.config.height as f32);
        let mut hud = Hud::from_buf(std::mem::take(&mut self.hud_buf), w, h);
        self.menu.draw(&mut hud);
        self.hud_buf = hud.v;
        let frame = Self::menu_sky(w, h, &self.hud_buf);
        renderer.set_held_map(None);
        if !renderer.render(&frame) {
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    fn menu_sky(w: f32, h: f32, vertices: &[render::HudVertex]) -> Frame<'_> {
        // a sky behind the menu
        let up = Vec3::new(0.2, 0.3, 1.0).normalize();
        let spec = planet::PlanetSpec::default_size();
        let eye = up * spec.radius(spec.sea_level as f32 + 20.0);
        let fwd = planet::tangent_frame(up).0;
        let dir = (fwd + up * 0.25).normalize();
        let view = glam::camera::rh::view::look_to_mat4(eye, dir, up);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(70f32.to_radians(), w / h.max(1.0), 0.05);
        let vp = proj * view;
        let t = noon_at(up) - DAY_LENGTH * 0.1;
        let sun = rest::sun_at(t);
        let (moon, moon_phase) = rest::moon_at(t);
        let sea_r = spec.layer_radius(spec.sea_level);
        let (drift_s0, drift_c0) = (t * 0.0042 * (145.0 / sea_r.max(36.0))).sin_cos();
        Frame {
            uniforms: Uniforms {
                view_proj: vp.to_cols_array_2d(),
                inv_view_proj: vp.inverse().to_cols_array_2d(),
                cam: [eye.x, eye.y, eye.z, t],
                sun: [sun.x, sun.y, sun.z, 0.0],
                moon: [moon.x, moon.y, moon.z, moon_phase],
                params: [0.0, 0.0, spec.r_sea, 0.0035],
                fog_tint: [1.0, 1.0, 1.0, 0.0],
                coarse: [0.2, spec.freq as f32, 0.0, sea_r],
                fx: [0.0, 0.0, 0.0, 0.0],
                sky_fx: [1.0, 0.0, 0.0, t / DAY_LENGTH * std::f32::consts::TAU],
                realm: [0.0, 0.0, drift_c0, drift_s0],
                hollow: [0.0; 4],
                atm_fx: [0.0; 4],
                fog_bank: [0.0; 4],
            lights: [[0.; 4]; 8],
            },
            view_proj: vp,
            cam: eye,
            outline: &[],
            crack: &[],
            mobs: &[],
            particles: &[],
            hand: &[],
            hud: vertices,
            coarse: &[],
            draw_chunks: true,
            shadow: render::ShadowView::default(),
        }
    }

    fn game_frame(&mut self) {
        if let Some(g) = &mut self.game {
            let regrab = std::mem::take(&mut g.regrab);
            let ungrab = std::mem::take(&mut g.ungrab) || (g.grabbed && g.lost_reason().is_some());
            if regrab {
                self.set_grab(true);
            }
            if ungrab {
                self.set_grab(false);
            }
        }
        let (Some(renderer), Some(game)) = (&mut self.renderer, &mut self.game) else { return };
        let start = Instant::now();
        let log_on = self.frame_log.is_some();
        let gap_ms = match self.last_frame_end {
            Some(prev_end) if log_on => (start.saturating_duration_since(prev_end)).as_secs_f32() * 1000.0,
            _ => 0.0,
        };
        let fixed = game.smoke && game.smoke_net.is_none();
        let dt = if fixed { STEP } else { (start - game.last).as_secs_f32().min(0.25) };
        let f3_ms = (start - game.last).as_secs_f32() * 1000.;
        game.frame_ms = f3_ms;
        game.last = start;
        game.screen = (renderer.config.width as f32, renderer.config.height as f32);
        game.net_frame_begin();
        // fixed-rate simulation: the number of steps depends on real time only
        let mut sim_steps = 0u32;
        if game.is_paused() {
            game.acc = 0.0;
        } else {
            let steps = if fixed {
                1
            } else {
                game.acc += dt;
                let n = (game.acc / STEP).floor() as u32;
                game.acc -= n as f32 * STEP;
                n.min(15)
            };
            sim_steps = steps;
            for _ in 0..steps {
                game.update(STEP);
                game.net_step();
            }
        }
        let t_sim_end = log_on.then(Instant::now);
        game.after_steps(renderer);
        let t_mesh_end = log_on.then(Instant::now);
        game.net_frame_end();
        let aspect = renderer.aspect();
        let (u, vp, eye) = game.frame_data(aspect);
        let t_coarse_start = log_on.then(Instant::now);
        game.update_coarse(renderer, vp, eye);
        let t_coarse_end = log_on.then(Instant::now);
        game.hud(renderer.config.width as f32, renderer.config.height as f32);
        game.mesh_figures();
        game.upload_held_map(renderer);
        let t_prep_end = log_on.then(Instant::now);
        if game.smoke {
            game.smoke_state.update_times.push(start.elapsed().as_secs_f32() * 1000.0);
        }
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
            shadow: game.shadow_view(aspect),
        };
        let presented = renderer.render(&frame);
        if let Some(log) = &mut self.frame_log {
            let end = Instant::now();
            let sim_end = t_sim_end.unwrap();
            let mesh_end = t_mesh_end.unwrap();
            let coarse_start = t_coarse_start.unwrap();
            let coarse_end = t_coarse_end.unwrap();
            let prep_end = t_prep_end.unwrap();
            let ms = |a: Instant, b: Instant| b.saturating_duration_since(a).as_secs_f32() * 1000.0;
            let sim_ms = ms(start, sim_end);
            let mesh_ms = ms(sim_end, mesh_end) + ms(coarse_start, coarse_end);
            let prep_ms = ms(mesh_end, coarse_start) + ms(coarse_end, prep_end);
            let rt = renderer.last_timings;
            let work_ms = ms(start, end);
            let total_ms = if game.frame_no == 0 { work_ms } else { f3_ms };
            self.last_frame_end = Some(end);
            log.push(frame_log::FrameSample {
                frame: game.frame_no,
                steps: sim_steps,
                total_ms,
                work_ms,
                gap_ms,
                sim_ms,
                mesh_ms,
                prep_ms,
                acquire_ms: rt.acquire_ms,
                encode_ms: rt.encode_ms,
                submit_ms: rt.submit_ms,
                present_ms: rt.present_ms,
                poll_ms: rt.poll_ms,
            });
        }
        if game.smoke {
            game.smoke_state.frame_times.push(start.elapsed().as_secs_f32() * 1000.0);
            game.smoke_state.acquire_times.push(renderer.last_acquire_ms);
            game.smoke_state.encode_times.push(renderer.last_encode_ms);
            game.smoke_state.drawn_quads_hist.push(renderer.drawn_quads as f32);
        }

        let frame_before = game.frame_no;
        game.frame_no += 1;
        if game.smoke && self.smoke_after_frame(fixed, frame_before) {
            if let Some(log) = &mut self.frame_log {
            log.finish();
        }
        self.done = true;
            return;
        }
        let is_net_smoke = self.game.as_ref().is_some_and(|g| g.smoke_net.is_some());
        if !presented || self.cli.headless() && is_net_smoke {
            let el = start.elapsed();
            if el < Duration::from_millis(16) {
                std::thread::sleep(Duration::from_millis(16) - el);
            }
        }
    }
}

/// Hint the OS scheduler so the main frame thread keeps performance cores
/// while background generation workers run at utility priority.
#[cfg(target_os = "macos")]
pub fn set_thread_qos(interactive: bool) {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    const QOS_USER_INTERACTIVE: u32 = 0x21;
    const QOS_UTILITY: u32 = 0x11;
    let qos = if interactive { QOS_USER_INTERACTIVE } else { QOS_UTILITY };
    unsafe {
        let _ = pthread_set_qos_class_self_np(qos, 0);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_thread_qos(_interactive: bool) {}

pub(crate) fn run() {
    set_thread_qos(true);
    let startup = Instant::now();
    let cli = match Cli::parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    crate::defs::assets::init(cli.assets.as_deref());
    if let Err(e) = crate::defs::check_tables().and_then(|()| crate::particles::check_table()) {
        eprintln!("Error in the block or item tables: {e}");
        std::process::exit(1);
    }
    if cli.icon_sheet {
        if let Err(e) = crate::game::icon_sheet::write_all() {
            eprintln!("Could not write the icon sheet: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(dir) = &cli.render_audio {
        match crate::sound::wav::render_audio_dir(dir) {
            Ok(files) => {
                println!("rendered {} audio files into {}", files.len(), dir.display());
                return;
            }
            Err(e) => {
                eprintln!("Could not render audio: {e}");
                std::process::exit(1);
            }
        }
    }
    let headless = cli.headless();
    let mut app = App::new(cli, startup);
    if headless {
        // Smoke tests: no window, no event loop, no audio device. Frames are
        // rendered into an offscreen texture.
        app.begin(None);
        while crate::render::autorelease_pool(|| app.tick()) {}
        return;
    }
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    if app.cli.any_smoke() {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder.with_activation_policy(ActivationPolicy::Accessory);
        builder.with_activate_ignoring_other_apps(false);
    }
    let event_loop = builder.build().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut app).expect("run app");
}
