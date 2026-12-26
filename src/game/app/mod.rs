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
mod input;
mod net_smoke;
mod ui_shots;

type WorldJob = std::thread::JoinHandle<(World, f64, f64)>;

/// The world to generate: its seed and size, and on big planets where to
/// load the land first.
#[derive(Clone, Copy, PartialEq)]
struct Plan {
    seed: u64,
    size: crate::planet::PlanetSize,
    start: Vec3,
}

impl Plan {
    /// The host's world, as the welcome describes it; None for a size this
    /// version does not have.
    fn of_welcome(wl: &crate::net::Welcome) -> Option<Plan> {
        let size = crate::planet::SIZES.iter().copied().find(|s| s.freq == wl.freq as usize)?;
        // a whole planet is the same wherever the player starts
        let start = if size.spec().fits_whole() { first_spawn_dir() } else { lan::welcome_dir(wl) };
        Some(Plan { seed: wl.seed, size, start })
    }

    fn of(place: Option<&Place>, cli: &Cli) -> Plan {
        match place {
            Some(p) => Plan { seed: p.about.seed, size: p.about.size(), start: p.start_dir().unwrap_or_else(first_spawn_dir) },
            None => Plan { seed: SEED, size: cli.size, start: first_spawn_dir() },
        }
    }
}

fn spawn_worldgen(plan: Plan) -> WorldJob {
    let Plan { seed, size, start } = plan;
    std::thread::spawn(move || {
        let t = Instant::now();
        let mut grid = Grid::new(size.spec());
        if grid.spec.fits_whole() {
            grid.build_all_geometry(THREADS);
        }
        let grid_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let world = if grid.spec.fits_whole() {
            World::generate(grid, seed, THREADS)
        } else {
            let mut world = World::unloaded(grid, seed);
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
}

impl App {
    fn new(cli: Cli, startup: Instant) -> App {
        let name = cli.name.clone();
        let mut menu = menu::Menu::new(name);
        menu.settings = cli.settings;
        App {
            cli,
            window: None,
            renderer: None,
            game: None,
            menu,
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
        Plan { seed: SEED, size: crate::planet::PlanetSize::STANDARD, start: first_spawn_dir() }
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
        self.menu.busy = false;
        self.game = Some(game);
    }

    fn start_single(&mut self, opts: GameOpts) {
        let w = self.take_world();
        let mut g = Game::new(w, opts);
        if let Some(p) = self.place.clone() {
            g.open_place(p);
        }
        g.smoke_state.realm.on = self.cli.realm_smoke;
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
        g.start_hosting(listener, beacon, self.cli.pvp);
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
        if let Some(g) = &mut self.game {
            g.guest_leave();
            g.host_shutdown();
        }
        self.game = None;
        if let Some(r) = &mut self.renderer {
            r.unload_all();
        }
        self.start_worldgen();
        self.menu.busy = false;
        // back to the main screen, as the prompt says, not the join list
        self.menu.close_join();
        self.set_grab(false);
    }

    fn quit(&mut self) {
        if let Some(g) = &mut self.game {
            g.save();
            g.host_shutdown();
            g.guest_leave();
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
        let (w, h) = (renderer.config.width as f32, renderer.config.height as f32);
        let mut hud = Hud::from_buf(std::mem::take(&mut self.hud_buf), w, h);
        self.menu.draw(&mut hud);
        self.hud_buf = hud.v;
        let frame = Self::menu_sky(w, h, &self.hud_buf);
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
        Frame {
            uniforms: Uniforms {
                view_proj: vp.to_cols_array_2d(),
                inv_view_proj: vp.inverse().to_cols_array_2d(),
                cam: [eye.x, eye.y, eye.z, t],
                sun: [sun.x, sun.y, sun.z, 0.0],
                moon: [moon.x, moon.y, moon.z, moon_phase],
                params: [0.0, 0.0, spec.r_sea, 0.0035],
                fog_tint: [1.0, 1.0, 1.0, 0.0],
                coarse: [0.2, spec.freq as f32, 0.0, spec.layer_radius(spec.sea_level)],
                fx: [0.0, 0.0, 0.0, 0.0],
                sky_fx: [1.0, 0.0, 0.0, t / DAY_LENGTH * std::f32::consts::TAU],
                realm: [0.0; 4],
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
        let fixed = game.smoke && game.smoke_net.is_none();
        let dt = if fixed { STEP } else { (start - game.last).as_secs_f32().min(0.25) };
        game.frame_ms = (start - game.last).as_secs_f32() * 1000.;
        game.last = start;
        game.screen = (renderer.config.width as f32, renderer.config.height as f32);
        game.net_frame_begin();
        // fixed-rate simulation: the number of steps depends on real time only
        let steps = if fixed {
            1
        } else {
            game.acc += dt;
            let n = (game.acc / STEP).floor() as u32;
            game.acc -= n as f32 * STEP;
            n.min(15)
        };
        for _ in 0..steps {
            game.update(STEP);
            game.net_step();
        }
        game.after_steps(renderer);
        game.net_frame_end();
        let aspect = renderer.aspect();
        let (u, vp, eye) = game.frame_data(aspect);
        game.update_coarse(renderer, vp, eye);
        game.hud(renderer.config.width as f32, renderer.config.height as f32);
        game.mesh_figures();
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
        if game.smoke {
            game.smoke_state.frame_times.push(start.elapsed().as_secs_f32() * 1000.0);
            game.smoke_state.acquire_times.push(renderer.last_acquire_ms);
            game.smoke_state.encode_times.push(renderer.last_encode_ms);
            game.smoke_state.drawn_quads_hist.push(renderer.drawn_quads as f32);
        }

        let frame_before = game.frame_no;
        game.frame_no += 1;
        if game.smoke && self.smoke_after_frame(fixed, frame_before) {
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

    fn smoke_after_frame(&mut self, fixed: bool, frame_before: u32) -> bool {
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

/// Drain autoreleased Metal/Cocoa objects after each headless frame so
/// temporary GPU allocations do not pile up without a GUI run loop.
#[cfg(target_os = "macos")]
fn autorelease_frame<R>(f: impl FnOnce() -> R) -> R {
    unsafe extern "C" {
        fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
        fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
    }
    struct Guard(*mut std::ffi::c_void);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { objc_autoreleasePoolPop(self.0); }
        }
    }
    let _g = Guard(unsafe { objc_autoreleasePoolPush() });
    f()
}

#[cfg(not(target_os = "macos"))]
fn autorelease_frame<R>(f: impl FnOnce() -> R) -> R {
    f()
}

pub(crate) fn run() {
    let startup = Instant::now();
    let cli = match Cli::parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let headless = cli.headless();
    let mut app = App::new(cli, startup);
    if headless {
        // Smoke tests: no window, no event loop, no audio device. Frames are
        // rendered into an offscreen texture.
        app.begin(None);
        while autorelease_frame(|| app.tick()) {}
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
