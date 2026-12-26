mod craft;
mod lan;
mod menu;
mod mesh;
mod mobs;
mod net;
mod noise;
mod planet;
mod player;
mod render;
mod sound;
mod text;
mod world;

use craft::{Inventory, Item, NOTHING, RECIPES};
use glam::{Mat4, Vec3};
use mesh::{ChunkKey, MeshMode, CHUNKS_Y};
use mobs::{Kind, MobEvent, Mobs};
use planet::{Grid, R_SEA};
use player::{Input, Player};
use render::{Frame, Renderer, Uniforms};
use sound::{Audio, Sfx};
use lan::{RemoteView, Role};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use text::Hud;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};
use world::{is_fluid, is_lava, is_water, World, AIR};

const SEED: u64 = 20261225;
const THREADS: usize = 4;
const SAVE_PATH: &str = "planet_save.bin";
const DAY_LENGTH: f32 = 480.0;
const SMOKE_FRAMES: u32 = 590;
/// One simulation step. The game always simulates at 60 steps per second,
/// whatever the frame rate.
pub const STEP: f32 = 1.0 / 60.0;
const REMESH_PER_FRAME: usize = 8;
const LAZY_REMESH_PER_FRAME: usize = 2;
const MAX_HEALTH: f32 = 20.0;
const HELP1: &str = "WASD move  Space jump/swim  Ctrl sprint  LMB dig/hit  RMB place  1-9/wheel select";
const HELP2: &str = "C craft  F fly  O orbit  M mute  T fast time  P save  Esc free mouse, Esc again quit";

type Cell = (u32, i32);

/// A bit of a broken block.
struct Particle {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    b: world::Block,
}

/// Dig progress after `dt` more seconds of digging `cell`, which takes
/// `need` seconds. Progress starts over when the target changes.
fn dig_progress(prev: Option<(Cell, f32)>, cell: Cell, dt: f32, need: f32) -> f32 {
    match prev {
        Some((c, p)) if c == cell => p + dt / need,
        _ => dt / need,
    }
}

struct Game {
    world: World,
    player: Player,
    mobs: Mobs,
    inv: Inventory,
    audio: Audio,
    keys: HashSet<KeyCode>,
    grabbed: bool,
    hotbar: usize,
    time: f32,
    orbit: bool,
    smoke: bool,
    frame_no: u32,
    frame_times: Vec<f32>,
    update_times: Vec<f32>,
    acquire_times: Vec<f32>,
    encode_times: Vec<f32>,
    drawn_quads_hist: Vec<f32>,
    fluid_times: Vec<f32>,
    remesh_times: Vec<f32>,
    last: Instant,
    title_timer: f32,
    fps_frames: u32,
    target: Option<(Cell, Option<Cell>)>,
    target_mob: Option<usize>,
    mouse_left: bool,
    pending_place: bool,
    pending_attack: bool,
    dig: Option<(Cell, f32)>,
    /// fluid the camera is under, from the last frame (Some(true) for lava)
    eye_fluid: Option<bool>,
    /// screenshot the smoke script asks for this frame
    smoke_shot: Option<&'static str>,
    dig_shot_done: bool,
    attack_cd: f32,
    lava_cd: f32,
    regen: f32,
    ambience_timer: f32,
    smoke_log: Vec<String>,
    remesh: BTreeSet<ChunkKey>,
    remesh_lazy: BTreeSet<ChunkKey>,
    chunk_mode: Vec<u8>,
    last_detail_dir: Vec3,
    last_detail_y: f32,
    craft_open: bool,
    craft_sel: usize,
    cursor: (f32, f32),
    screen: (f32, f32),
    message: (String, f32),
    spawn: (Vec3, f32),
    deaths: u32,
    /// seconds of respawn safety left (see `mobs::SAFE_TIME`)
    safe: f32,
    /// the crafting screen closed by itself; take the mouse back
    regrab: bool,
    kills: u32,
    fluid_test: Option<(u32, u32)>,
    hud_buf: Vec<render::HudVertex>,
    mob_buf: Vec<mesh::Vertex>,
    outline_buf: Vec<[f32; 3]>,
    /// dig damage overlay on the block being dug
    crack_buf: Vec<mesh::Vertex>,
    /// bits of a broken block flying apart
    particles: Vec<Particle>,
    // ---- LAN play
    role: Role,
    name: String,
    /// simulation steps run so far
    sim_steps: u64,
    /// real time not yet simulated
    acc: f32,
    /// other players as drawn this frame
    remotes: Vec<RemoteView>,
    target_player: Option<u16>,
    pvp: bool,
    /// guests seen before, by lower-case name: (name, state)
    saved_players: HashMap<String, (String, world::SaveState)>,
    grid_hash: u64,
    mismatch_note: Option<String>,
    smoke_net: Option<lan::SmokeNet>,
    /// never write the save file (tests)
    no_disk: bool,
    last_vp: Mat4,
}

/// How a game starts.
#[derive(Clone, Copy)]
pub struct GameOpts {
    /// scripted smoke run: silent, no save file
    pub smoke: bool,
    /// load planet_save.bin (single player and host)
    pub load_save: bool,
}


#[cfg(target_os = "macos")]
fn footprint_mb() -> (f64, f64) {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut buf = [0u64; 40];
    let rc = unsafe { proc_pid_rusage(std::process::id() as i32, 4, buf.as_mut_ptr()) };
    if rc == 0 {
        (buf[9] as f64 / (1024.0 * 1024.0), buf[30] as f64 / (1024.0 * 1024.0))
    } else {
        (0.0, 0.0)
    }
}

/// Linux has no phys_footprint; report resident memory now and at its peak
/// (VmRSS and VmHWM from /proc/self/status) instead.
#[cfg(not(target_os = "macos"))]
fn footprint_mb() -> (f64, f64) {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| -> f64 {
        s.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<f64>().ok())
            .map(|kb| kb / 1024.0)
            .unwrap_or(0.0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

fn rss_mb() -> Option<f64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.trim().parse::<f64>().ok().map(|kb| kb / 1024.0)
}

/// Breadth-first search from `start` for a tile matching `ok`.
fn bfs(world: &World, start: u32, limit: usize, ok: impl Fn(u32) -> bool) -> Option<u32> {
    let mut seen = vec![0u64; planet::TILE_COUNT.div_ceil(64)];
    let mut seen_count = 1usize;
    let mut queue = VecDeque::with_capacity(256);
    queue.push_back(start);
    seen[start as usize >> 6] |= 1u64 << (start & 63);
    while let Some(t) = queue.pop_front() {
        if ok(t) {
            return Some(t);
        }
        if seen_count > limit {
            break;
        }
        for &n in world.grid.neighbors(t) {
            let word = &mut seen[n as usize >> 6];
            let bit = 1u64 << (n & 63);
            if *word & bit == 0 {
                *word |= bit;
                seen_count += 1;
                queue.push_back(n);
            }
        }
    }
    None
}

fn is_dry_land(world: &World, t: u32) -> bool {
    let h = world.surface_height(t);
    let top = world.get(t, h);
    h > planet::SEA_LEVEL && !is_fluid(top) && top != world::LEAVES && top != world::LOG
}

fn find_spawn(world: &World, dir: Vec3) -> (Vec3, f32) {
    let start = world.grid.locate(dir);
    match bfs(world, start, 200_000, |t| is_dry_land(world, t)) {
        Some(t) => (world.grid.centers[t as usize], world.surface_height(t) as f32 + 1.01),
        None => (world.grid.centers[start as usize], planet::LAYERS as f32),
    }
}

/// March along a world-space ray through the block cells.
fn raycast(world: &World, origin: Vec3, dir: Vec3, max: f32, hint: u32) -> Option<(Cell, Option<Cell>)> {
    let mut prev: Option<Cell> = None;
    let mut tile = hint;
    let mut t = 0.0;
    while t < max {
        let p = origin + dir * t;
        tile = world.grid.locate_from(p.normalize(), tile);
        let k = planet::layer_of_radius(p.length()).floor() as i32;
        let cell = (tile, k);
        if Some(cell) != prev {
            let b = world.get(tile, k);
            if b != AIR && !is_fluid(b) {
                return Some((cell, prev));
            }
            prev = Some(cell);
        }
        t += 0.02;
    }
    None
}

/// How bright a block sounds when stepped on or broken.
fn brightness(b: world::Block) -> f32 {
    match b {
        world::STONE | world::BRICK | world::ORE | world::BEDROCK | world::LAMP => 1.0,
        world::LOG | world::PLANKS => 0.6,
        world::SAND | world::SNOW => 0.35,
        _ => 0.1,
    }
}

/// Time of day that puts the sun overhead at direction `up`.
fn noon_at(up: Vec3) -> f32 {
    up.z.atan2(up.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * DAY_LENGTH
}

struct CraftLayout {
    x0: f32,
    y0: f32,
    row_h: f32,
    width: f32,
    px: f32,
    /// left edge of the inventory column
    ix: f32,
    /// bottom of the panel
    bottom: f32,
    /// top of the line for messages, below the panel and above the hotbar label
    msg_y: f32,
}

fn craft_layout(w: f32, h: f32) -> CraftLayout {
    let s = text::ui_scale(w, h);
    let (x0, ix) = (w * 0.08, w * 0.62);
    // the longest recipe line plus its icon must fit left of the inventory column
    let longest = RECIPES.iter().map(|r| craft::recipe_text(r).chars().count()).max().unwrap_or(30) as f32;
    let fit = (ix - x0 - 12.0 * s) / (6.0 * longest + 11.0);
    let px = (2.0 * s).min(fit);
    // leave one message line between the panel and the selected-item label
    // above the hotbar (which starts 84 * s from the bottom)
    let msg_h = 20.0 * s;
    let bottom = (h * 0.8).min(h - 84.0 * s - msg_h - 12.0 * s);
    let y0 = h * 0.17;
    // rows must fit between the title and the bottom of the panel
    let row_h = (12.0 * px).min((bottom - y0) / RECIPES.len() as f32);
    CraftLayout { x0, y0, row_h, width: ix - x0 - 8.0 * s, px, ix, bottom, msg_y: bottom + 6.0 * s }
}

impl CraftLayout {
    /// Text size for the inventory column, so the longest line fits.
    fn inventory_px(&self, w: f32, lines: &[String]) -> f32 {
        let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(9).max(9) as f32;
        self.px
            .min((w * 0.95 - self.ix - 8.0) / (6.0 * longest + 10.0))
            .min((self.bottom - self.y0) / (10.0 * (lines.len() as f32 + 1.0)))
    }
}

impl Game {
    fn new(world: World, opts: GameOpts) -> Game {
        let smoke = opts.smoke;
        let spawn = find_spawn(&world, Vec3::new(0.2, 0.3, 1.0).normalize());
        let player = Player::new(&world, spawn.0, spawn.1);
        let time = if smoke { noon_at(spawn.0) - DAY_LENGTH * 0.04 } else { noon_at(spawn.0) - DAY_LENGTH * 0.12 };
        let mut world = world;
        let mut loaded = String::new();
        let mut save = None;
        let mut saved_players = HashMap::new();
        if opts.load_save && !smoke {
            if let Some(f) = World::read_save(SAVE_PATH) {
                if f.seed == world.seed {
                    world.apply_edits(&f.edits);
                    loaded = format!("Loaded save: {} edited blocks", f.edits.len());
                    println!("{loaded}");
                    for (n, st) in f.players {
                        saved_players.insert(n.to_lowercase(), (n, st));
                    }
                    save = Some(f.state);
                }
            }
        }
        world.changed.clear();
        // the audio device opens after startup (see start_audio)
        let audio = Audio::silent();
        let chunk_count = mesh::chunk_count(&world);
        let mut g = Game {
            world,
            player,
            mobs: Mobs::new(SEED),
            inv: Inventory::new(),
            audio,
            keys: HashSet::new(),
            grabbed: false,
            hotbar: 0,
            time,
            orbit: false,
            smoke,
            frame_no: 0,
            frame_times: Vec::new(),
            update_times: Vec::new(),
            acquire_times: Vec::new(),
            encode_times: Vec::new(),
            drawn_quads_hist: Vec::new(),
            fluid_times: Vec::new(),
            remesh_times: Vec::new(),
            last: Instant::now(),
            title_timer: 0.0,
            fps_frames: 0,
            target: None,
            target_mob: None,
            mouse_left: false,
            pending_place: false,
            pending_attack: false,
            dig: None,
            eye_fluid: None,
            smoke_shot: None,
            dig_shot_done: false,
            attack_cd: 0.0,
            lava_cd: 0.0,
            regen: 0.0,
            ambience_timer: 0.0,
            smoke_log: Vec::new(),
            remesh: BTreeSet::new(),
            remesh_lazy: BTreeSet::new(),
            chunk_mode: vec![0; chunk_count],
            last_detail_dir: Vec3::ZERO,
            last_detail_y: -1000.0,
            craft_open: false,
            craft_sel: 0,
            cursor: (0.0, 0.0),
            screen: (1280.0, 720.0),
            message: (if loaded.is_empty() { "Click to play. Press C to craft.".into() } else { loaded }, 5.0),
            spawn,
            deaths: 0,
            safe: 0.0,
            regrab: false,
            kills: 0,
            fluid_test: None,
            hud_buf: Vec::with_capacity(8192),
            mob_buf: Vec::with_capacity(2048),
            outline_buf: Vec::with_capacity(48),
            crack_buf: Vec::with_capacity(64),
            particles: Vec::new(),
            role: Role::Single,
            name: lan::default_name(),
            sim_steps: 0,
            acc: 0.0,
            remotes: Vec::new(),
            target_player: None,
            pvp: false,
            saved_players,
            grid_hash: 0,
            mismatch_note: None,
            smoke_net: None,
            no_disk: smoke,
            last_vp: Mat4::IDENTITY,
        };
        if let Some(st) = save {
            g.apply_save_state(&st, true);
        }
        g
    }

    /// Put the player where a save says (position, heading, health, items).
    fn apply_save_state(&mut self, st: &world::SaveState, with_time: bool) {
        let p = st.player;
        let pos = Vec3::new(p[0], p[1], p[2]);
        if pos.is_finite() && pos.length() > 1.0 {
            self.player = Player::new(&self.world, pos.normalize(), planet::layer_of_radius(pos.length()));
            self.player.heading = Vec3::new(p[3], p[4], p[5]);
            if !self.player.heading.is_finite() {
                self.player.heading = Vec3::X;
            }
            self.player.fix_heading();
            if with_time && p[6].is_finite() {
                self.time = p[6];
            }
            if p[7] > 0.0 && p[7] <= MAX_HEALTH {
                self.player.health = p[7];
            }
            self.inv.set_all(&st.inventory, st.hotbar);
            // A save made in mid-air (fly mode) must not drop the player to their death.
            let ground = self.world.surface_height(self.player.body.tile) as f32;
            if self.player.body.y > ground + 3.0 {
                self.player.flying = true;
            }
        }
    }

    /// Open the audio device. Done after startup so the stream does not
    /// start while every core is busy building the world.
    fn start_audio(&mut self) {
        if !self.smoke {
            self.audio = Audio::new();
            // HEXORB_MUTE=1 starts the game muted (M still turns sound on).
            if std::env::var_os("HEXORB_MUTE").is_some() && !self.audio.muted() {
                self.audio.toggle_mute();
            }
            println!("{}", self.audio.status);
        }
    }

    fn held(&self) -> Item {
        self.inv.hotbar[self.hotbar]
    }

    fn say(&mut self, s: impl Into<String>) {
        self.message = (s.into(), 3.0);
    }

    fn save_state(&self) -> world::SaveState {
        let p = self.player.feet_world();
        let h = self.player.heading;
        world::SaveState {
            player: [p.x, p.y, p.z, h.x, h.y, h.z, self.time, self.player.health],
            inventory: self.inv.items(),
            hotbar: self.inv.hotbar,
        }
    }

    fn save(&mut self) {
        if self.role.is_guest() {
            self.say("The host saves the world and your items");
            return;
        }
        if self.smoke || self.no_disk {
            return;
        }
        let players = self.all_player_saves();
        match self.world.save(SAVE_PATH, &self.save_state(), &players) {
            Ok(()) => {
                let m = format!("Saved {} edited blocks to {SAVE_PATH}", self.world.edits.len());
                println!("{m}");
                self.say(m);
            }
            Err(e) => {
                eprintln!("Save failed: {e}");
                self.say(format!("Save failed: {e}"));
            }
        }
    }

    /// Save without a message on screen (the host does this when a guest leaves).
    fn save_quiet(&mut self) {
        if self.smoke || self.no_disk || self.role.is_guest() {
            return;
        }
        let players = self.all_player_saves();
        if let Err(e) = self.world.save(SAVE_PATH, &self.save_state(), &players) {
            eprintln!("Save failed: {e}");
        }
    }

    fn sun_dir(&self) -> Vec3 {
        let a = self.time / DAY_LENGTH * std::f32::consts::TAU;
        Vec3::new(a.cos(), 0.3, a.sin()).normalize()
    }

    fn is_night(&self) -> bool {
        self.player.up().dot(self.sun_dir()) < -0.05
    }

    fn input(&self) -> Input {
        if self.smoke_net.is_some() {
            return Input::none();
        }
        if self.smoke {
            let n = self.frame_no;
            let mut i = Input::none();
            if (60..140).contains(&n) || (536..560).contains(&n) {
                i.forward = 1.0;
            }
            if (100..106).contains(&n) || (476..536).contains(&n) {
                i.jump = true;
            }
            return i;
        }
        if !self.grabbed || self.craft_open {
            return Input::none();
        }
        let k = |c: KeyCode| self.keys.contains(&c);
        Input {
            forward: (k(KeyCode::KeyW) as i32 - k(KeyCode::KeyS) as i32) as f32,
            strafe: (k(KeyCode::KeyD) as i32 - k(KeyCode::KeyA) as i32) as f32,
            jump: k(KeyCode::Space),
            down: k(KeyCode::ShiftLeft) || k(KeyCode::ShiftRight),
            sprint: k(KeyCode::ControlLeft) || k(KeyCode::KeyR),
        }
    }

    fn collect_changes(&mut self) {
        let changed = std::mem::take(&mut self.world.changed);
        for (t, k) in changed {
            let mut tiles = [0u32; 7];
            tiles[0] = t;
            let nbs = self.world.grid.neighbors(t);
            tiles[1..1 + nbs.len()].copy_from_slice(nbs);
            for &tt in &tiles[..1 + nbs.len()] {
                for dk in -1..=1 {
                    if let Some(key) = ChunkKey::of_cell(&self.world, tt, k + dk) {
                        self.remesh.insert(key);
                    }
                }
            }
        }
    }

    fn desired_mesh_mode(world: &World, player_dir: Vec3, player_y: f32, key: ChunkKey) -> Option<MeshMode> {
        let gi = key.group as usize;
        if world.group_edited[gi] {
            return Some(MeshMode::Full);
        }
        let near_cos = (52.0f32 / planet::R_SEA).cos();
        let near_horiz = world.grid.group_dirs[gi].dot(player_dir) >= near_cos;
        let cy_bot = key.cy as i32 * mesh::CL;
        let cy_top = cy_bot + mesh::CL;
        let near_vert = cy_top as f32 >= player_y - 36.0 && cy_bot as f32 <= player_y + 36.0;
        if near_horiz && near_vert {
            Some(MeshMode::Full)
        } else if mesh::chunk_is_sealed_deep(world, key) {
            None
        } else {
            Some(MeshMode::Surface)
        }
    }

    fn update_chunk_detail(&mut self, renderer: &mut Renderer) {
        let pdir = self.player.up();
        let py = self.player.body.y;
        let moved_horiz = pdir.dot(self.last_detail_dir) < (8.0f32 / planet::R_SEA).cos();
        let moved_vert = (py - self.last_detail_y).abs() >= 6.0;
        if !moved_horiz && !moved_vert {
            return;
        }
        self.last_detail_dir = pdir;
        self.last_detail_y = py;
        let near_cos = (52.0f32 / planet::R_SEA).cos();
        let far_cos = (76.0f32 / planet::R_SEA).cos();
        for gi in 0..self.world.grid.groups.len() {
            let d = self.world.grid.group_dirs[gi].dot(pdir);
            let edited = self.world.group_edited[gi];
            if d >= near_cos {
                for cy in 0..CHUNKS_Y as u8 {
                    let cy_bot = cy as i32 * mesh::CL;
                    let cy_top = cy_bot + mesh::CL;
                    if cy_top as f32 >= py - 36.0 && cy_bot as f32 <= py + 36.0 {
                        let key = ChunkKey { group: gi as u32, cy };
                        if self.chunk_mode[key.id()] != 2 {
                            self.remesh_lazy.insert(key);
                        }
                    }
                }
            } else if d < far_cos && !edited {
                for cy in 0..CHUNKS_Y as u8 {
                    let key = ChunkKey { group: gi as u32, cy };
                    let id = key.id();
                    if self.chunk_mode[id] == 2 && mesh::chunk_is_sealed_deep(&self.world, key) {
                        renderer.unload_chunk(key);
                        self.chunk_mode[id] = 0;
                    }
                }
            }
        }
    }

    fn remesh_some(&mut self, renderer: &mut Renderer, limit: usize) {
        if self.remesh.is_empty() && self.remesh_lazy.is_empty() {
            return;
        }
        let pdir = self.player.up();
        let py = self.player.body.y;
        let mut jobs: Vec<(ChunkKey, MeshMode)> = Vec::with_capacity(limit);
        let urgent_keys: Vec<ChunkKey> = self.remesh.iter().take(limit).copied().collect();
        for key in urgent_keys {
            self.remesh.remove(&key);
            self.remesh_lazy.remove(&key);
            match Self::desired_mesh_mode(&self.world, pdir, py, key) {
                Some(mode) => jobs.push((key, mode)),
                None => {
                    renderer.unload_chunk(key);
                    self.chunk_mode[key.id()] = 0;
                }
            }
        }
        if jobs.is_empty() && !self.remesh_lazy.is_empty() {
            let lazy_keys: Vec<ChunkKey> = self.remesh_lazy.iter().take(LAZY_REMESH_PER_FRAME).copied().collect();
            for key in lazy_keys {
                self.remesh_lazy.remove(&key);
                if self.chunk_mode[key.id()] == 2 {
                    continue;
                }
                if let Some(mode) = Self::desired_mesh_mode(&self.world, pdir, py, key) {
                    jobs.push((key, mode));
                }
            }
        }
        if jobs.len() >= 3 {
            let meshes = mesh::mesh_many_modes(&self.world, &jobs, THREADS.min(jobs.len()));
            for ((key, m), &(_, mode)) in meshes.into_iter().zip(jobs.iter()) {
                renderer.upload_chunk(key, m);
                self.chunk_mode[key.id()] = if mode == MeshMode::Full { 2 } else { 1 };
            }
        } else {
            for (key, mode) in jobs {
                let m = mesh::mesh_chunk_mode(&self.world, key, mode);
                renderer.upload_chunk(key, m);
                self.chunk_mode[key.id()] = if mode == MeshMode::Full { 2 } else { 1 };
            }
        }
    }

    fn damage(&mut self, amount: f32, from: Option<Vec3>) {
        if self.player.flying && !self.smoke || self.safe_hidden() {
            return;
        }
        // the world does not pause while crafting, so a hit closes the screen
        self.close_craft();
        self.player.health -= amount;
        self.player.hurt_timer = 0.45;
        self.regen = 0.0;
        self.audio.play(Sfx::Hurt);
        if let Some(f) = from {
            let away = -mobs::toward(self.player.up(), f);
            self.player.body.vel += away * 7.0;
            self.player.body.vy = 5.0;
        }
    }

    fn respawn(&mut self) {
        self.deaths += 1;
        self.player = Player::new(&self.world, self.spawn.0, self.spawn.1);
        self.player.health = MAX_HEALTH;
        self.dig = None;
        self.mouse_left = false;
        self.close_craft();
        // stalkers near the spawn point are removed (on a guest the host does
        // it), and for a few seconds no stalker targets or hurts the player
        self.mobs.clear_stalkers_near(self.player.body.dir);
        self.safe = mobs::SAFE_TIME;
        self.say("You died. Back at the spawn point; your items are kept.");
    }

    /// True during the first seconds after a respawn, when mobs ignore the player.
    fn safe_hidden(&self) -> bool {
        self.safe > mobs::SAFE_TIME - mobs::SAFE_HIDDEN
    }

    fn close_craft(&mut self) {
        if self.craft_open {
            self.craft_open = false;
            self.regrab = true;
        }
    }

    /// Point the camera at a world position.
    fn look_at(&mut self, p: Vec3) {
        let v = (p - self.player.eye_world()).normalize();
        let up = self.player.up();
        self.player.heading = v - up * v.dot(up);
        self.player.fix_heading();
        self.player.pitch = v.dot(up).clamp(-0.99, 0.99).asin();
    }

    /// Direction `blocks` ahead of the player along the heading.
    fn ahead(&self, blocks: f32, side: f32) -> Vec3 {
        let up = self.player.up();
        let m = self.player.heading * blocks + self.player.right() * side;
        let axis = up.cross(m.normalize()).normalize();
        glam::Quat::from_axis_angle(axis, m.length() / R_SEA) * up
    }

    fn smoke_script(&mut self) {
        let n = self.frame_no;
        if let Some((_, p)) = self.dig {
            if p >= 0.5 && !self.dig_shot_done {
                self.dig_shot_done = true;
                self.smoke_shot = Some("smoke_dig.png");
                self.smoke_log.push(format!("dig shot: progress {p:.2}, damage stage {} of {}", mesh::dig_stage(p) + 1, mesh::DIG_STAGES));
            }
        }
        match n {
            145 => self.player.pitch = -0.7,
            150 => self.mouse_left = true,
            215 => self.mouse_left = false,
            220 => {
                if let Some(slot) = self.inv.hotbar.iter().position(|&i| i == world::DIRT) {
                    self.hotbar = slot;
                    let before = self.inv.count(world::DIRT);
                    self.pending_place = true;
                    self.smoke_log.push(format!("place: holding Dirt x{before}"));
                } else {
                    self.smoke_log.push("place: no dirt in hotbar".into());
                }
            }
            222 => self.smoke_log.push(format!("after place: Dirt x{}", self.inv.count(world::DIRT))),
            230 => {
                for (i, c) in [(world::LOG, 2), (world::STONE, 6), (craft::GLIMMER, 5), (world::SNOW, 4)] {
                    self.inv.add(i, c);
                }
                self.craft_open = true;
                for r in [0usize, 0, 1, 1, 2, 4, 5, 7, 8] {
                    let ok = self.craft(r);
                    self.smoke_log.push(format!("craft '{}': {}", craft::recipe_text(&RECIPES[r]), if ok { "ok" } else { "FAILED" }));
                }
                self.craft_sel = 3;
            }
            245 => {
                self.craft_open = false;
                let inv: Vec<String> = self.inv.items().iter().map(|(i, c)| format!("{} x{c}", craft::item_name(*i))).collect();
                self.smoke_log.push(format!("inventory after crafting: {}", inv.join(", ")));
                self.smoke_log.push(format!(
                    "dig time for stone: hand {:.2} s, wood pick {:.2} s, stone pick {:.2} s, glimmer pick {:.2} s",
                    craft::dig_time(world::STONE, NOTHING),
                    craft::dig_time(world::STONE, craft::WOOD_PICK),
                    craft::dig_time(world::STONE, craft::STONE_PICK),
                    craft::dig_time(world::STONE, craft::GLIMMER_PICK)
                ));
                if let Some(slot) = self.inv.hotbar.iter().position(|&i| i == craft::GLIMMER_PICK) {
                    self.hotbar = slot;
                }
            }
            248 => {
                // move to open, level grass so the creatures are in view
                let w = &self.world;
                let open = |t: u32| {
                    let h = w.surface_height(t);
                    w.get(t, h) == world::GRASS
                        && w.grid.ring(t, 4).iter().all(|&n| (w.surface_height(n) - h).abs() <= 1 && w.get(n, w.surface_height(n)) == world::GRASS)
                };
                if let Some(t) = bfs(w, self.player.body.tile, 40_000, open) {
                    let h = self.world.surface_height(t) as f32 + 1.01;
                    let heading = self.player.heading;
                    self.player = Player::new(&self.world, self.world.grid.centers[t as usize], h);
                    self.player.heading = heading;
                    self.player.fix_heading();
                    self.smoke_log.push(format!("moved to open grass at tile {t}"));
                }
            }
            250 => {
                self.time = noon_at(self.player.up());
                for (kind, dist, side) in [(Kind::Mossback, 3.5, -0.8), (Kind::Gloomstalker, 5.5, 1.3)] {
                    let d = self.ahead(dist, side);
                    let t = self.world.grid.locate(d);
                    let y = self.world.surface_height(t) as f32 + 1.5;
                    self.mobs.spawn(&self.world, kind, d, y);
                }
                self.smoke_log.push(format!("spawned {} mobs in front of the player", self.mobs.list.len()));
            }
            251..=262 => {
                if let Some(m) = self.mobs.list.first() {
                    let p = m.body.world_at(0.2);
                    let q = self.mobs.list.last().map(|x| x.body.world_at(1.0)).unwrap_or(p);
                    self.look_at((p + q) * 0.5);
                }
            }
            290..=335 => {
                if let Some(m) = self.mobs.list.iter().find(|m| m.kind == Kind::Gloomstalker) {
                    let p = m.body.world_at(1.2);
                    self.look_at(p);
                }
                if n % 8 == 0 {
                    self.pending_attack = true;
                }
            }
            336 => {
                self.smoke_log.push(format!(
                    "after the fight: health {:.0}/{MAX_HEALTH}, mobs died {}, mobs left {}",
                    self.player.health,
                    self.kills,
                    self.mobs.list.len()
                ));
            }
            340 => {
                // flatten a patch of ground, then put a lava pool and a
                // water source on it 5 blocks apart
                let level = self.player.body.y.floor() as i32 - 1;
                let center = self.world.grid.locate(self.ahead(4.0, 0.0));
                for t in self.world.grid.ring(center, 8) {
                    for k in level - 3..level + 8 {
                        let b = if k < level { world::DIRT } else if k == level { world::GRASS } else { AIR };
                        if self.world.get(t, k) != b {
                            self.world.set_edit(t, k, b);
                        }
                    }
                }
                self.player.body.y = level as f32 + 1.01;
                self.player.body.vy = 0.0;
                let la = self.world.grid.locate(self.ahead(3.0, 0.0));
                let wa = self.world.grid.locate(self.ahead(8.0, 0.0));
                let pool = self.world.grid.ring(la, 1);
                for &t in &pool {
                    self.world.set_edit(t, level + 1, world::LAVA);
                }
                self.world.set_edit(wa, level + 1, world::WATER);
                self.fluid_test = Some((la, wa));
                self.smoke_log.push(format!(
                    "fluids: flattened ground at layer {level}, lava pool of {} sources and a water source 5 blocks apart on layer {}",
                    pool.len(),
                    level + 1
                ));
            }
            341..=440 => {
                if let Some((la, wa)) = self.fluid_test {
                    let a = self.world.grid.centers[la as usize] * planet::radius(self.player.body.y);
                    let b = self.world.grid.centers[wa as usize] * planet::radius(self.player.body.y);
                    self.look_at(a * 0.55 + b * 0.45);
                    self.player.pitch = self.player.pitch.min(-0.45);
                }
            }
            441 => {
                if let Some((la, _)) = self.fluid_test {
                    let area = self.world.grid.ring(la, 9);
                    let (mut wc, mut lc) = (0, 0);
                    for &t in &area {
                        for k in planet::SEA_LEVEL - 10..planet::LAYERS {
                            let b = self.world.get(t, k);
                            wc += is_water(b) as usize;
                            lc += is_lava(b) as usize;
                        }
                    }
                    self.smoke_log.push(format!(
                        "fluids after 1.7 s: {wc} water cells, {lc} lava cells nearby, {} lava cells turned to stone, active fluid cells {}",
                        self.world.stone_made,
                        self.world.active_fluid_cells()
                    ));
                }
            }
            475 => {
                let start = self.player.body.tile;
                let w = &self.world;
                if let Some(t) = bfs(w, start, 250_000, |t| w.surface_height(t) == planet::SEA_LEVEL && w.get(t, planet::SEA_LEVEL - 3) == world::WATER) {
                    self.player = Player::new(&self.world, self.world.grid.centers[t as usize], planet::SEA_LEVEL as f32 - 3.0);
                    self.player.health = MAX_HEALTH;
                    self.smoke_log.push(format!("swim test start: layer {:.2}", self.player.body.y));
                }
            }
            476 => self.smoke_log.push(format!("swim test: in water {}", self.player.body.in_water)),
            477 => self.smoke_shot = Some("smoke_underwater.png"),
            478 => self.smoke_log.push(format!(
                "underwater shot: feet {:.2} below the surface, eye under water {}",
                self.player.body.fluid_depth,
                self.eye_fluid == Some(false)
            )),
            533 => self.smoke_shot = Some("smoke_wading.png"),
            534 => self.smoke_log.push(format!(
                "chest-deep shot: feet {:.2} below the surface, in water {}, eye under water {}",
                self.player.body.fluid_depth,
                self.player.body.in_water,
                self.eye_fluid == Some(false)
            )),
            535 => {
                let p = &self.player.body;
                self.smoke_log.push(format!("swim test end: layer {:.2}, in water {}", p.y, p.in_water));
                let pent = (0..planet::TILE_COUNT as u32).find(|&t| self.world.grid.is_pentagon(t) && is_dry_land(&self.world, t));
                let pent = pent.unwrap_or(0);
                let h = self.world.surface_height(pent) as f32 + 1.01;
                self.player = Player::new(&self.world, self.world.grid.centers[pent as usize], h);
                self.player.pitch = -0.3;
                self.fluid_test = Some((pent, pent));
                self.smoke_log.push(format!(
                    "pentagon test start: tile {pent} sides {} layer {h:.2} top block {}",
                    self.world.grid.sides(pent),
                    self.world.get(pent, h as i32 - 1)
                ));
            }
            560 => {
                let p = &self.player;
                let pent = self.fluid_test.map(|f| f.0).unwrap_or(0);
                let d = p.up().angle_between(self.world.grid.centers[pent as usize]) * R_SEA;
                self.smoke_log.push(format!(
                    "pentagon test end: walked {:.1} blocks, tile {} sides {} layer {:.2} on ground {}",
                    d,
                    p.body.tile,
                    self.world.grid.sides(p.body.tile),
                    p.body.y,
                    p.body.on_ground
                ));
            }
            561 => {
                self.player.flying = true;
                self.player.body.y = planet::SEA_LEVEL as f32 + 45.0;
                self.player.pitch = -0.6;
                self.time = noon_at(self.player.up()) - DAY_LENGTH * 0.06;
            }
            575 => self.orbit = true,
            _ => {}
        }
    }

    fn craft(&mut self, r: usize) -> bool {
        let ok = self.inv.craft(&RECIPES[r]);
        if ok {
            self.audio.play(Sfx::Craft);
            let (i, c) = RECIPES[r].output;
            self.say(format!("Made {c} {}", craft::item_name(i)));
        } else {
            self.say("Not enough materials");
        }
        ok
    }

    /// One simulation step of `dt` seconds (always STEP outside tests).
    fn update(&mut self, dt: f32) {
        if self.smoke && self.smoke_net.is_none() {
            self.smoke_script();
        }
        if self.smoke_net.is_some() {
            self.smoke_net_step();
        }
        let guest = self.role.is_guest();
        let input = self.input();
        let vy_before = self.player.body.vy;
        let was_in_water = self.player.body.in_water;
        self.player.update(&self.world, &input, dt);
        let p = &self.player.body;
        if p.on_ground && !self.player.flying && vy_before < -17.0 {
            self.damage((-vy_before - 17.0) * 0.6, None);
        }
        if self.player.body.in_water && !was_in_water && vy_before < -4.0 {
            self.audio.play(Sfx::Splash);
        }
        self.lava_cd = (self.lava_cd - dt).max(0.0);
        if self.player.body.in_lava && self.lava_cd <= 0.0 {
            self.lava_cd = 0.5;
            self.damage(2.0, None);
        }
        // only the host (or a single player) runs time, fluids and mobs
        let speed = if self.keys.contains(&KeyCode::KeyT) && !guest { 40.0 } else { 1.0 };
        self.time += dt * speed;
        if !guest {
            let tf = Instant::now();
            self.world.tick_fluids(dt);
            self.fluid_times.push(tf.elapsed().as_secs_f32() * 1000.0);
        }

        self.update_mobs(dt, guest);
        self.update_targets();
        self.attack(dt);
        self.dig_block(dt);
        self.place_block();

        // bits of broken blocks fall and fade
        for q in &mut self.particles {
            let up = q.pos.normalize();
            q.vel -= up * 20.0 * dt;
            q.pos += q.vel * dt;
            q.life -= dt;
        }
        self.particles.retain(|q| q.life > 0.0);

        // health
        self.safe = (self.safe - dt).max(0.0);
        if self.player.health <= 0.0 {
            if self.smoke {
                self.smoke_log.push("player died and respawned".into());
            }
            self.respawn();
        }
        self.regen += dt;
        if self.regen > 5.0 && self.player.health < MAX_HEALTH {
            self.player.health = (self.player.health + 1.0).min(MAX_HEALTH);
            self.regen = 4.0;
        }

        self.update_ambience(dt);
        self.message.1 -= dt;
    }

    fn update_mobs(&mut self, dt: f32, guest: bool) {
        let night = self.is_night();
        let sun = self.sun_dir();
        let events = if guest {
            Vec::new()
        } else {
            let (others, ids, others_safe) = self.guest_bodies();
            let mut bodies: Vec<&player::Body> = Vec::with_capacity(1 + others.len());
            bodies.push(&self.player.body);
            bodies.extend(others.iter());
            let mut safe = vec![self.safe];
            safe.extend(others_safe);
            let ev = self.mobs.update_safe(&self.world, &bodies, &safe, night, sun, !self.smoke, dt);
            // map player indices to guest ids for hits on guests
            ev.into_iter()
                .filter_map(|e| match e {
                    MobEvent::HitPlayer { target, damage, from } if target > 0 => {
                        self.hurt_guest(ids[target - 1], damage, from);
                        None
                    }
                    e => Some(e),
                })
                .collect()
        };
        for e in events {
            match e {
                MobEvent::HitPlayer { damage, from, .. } => {
                    self.damage(damage, Some(from));
                    if self.smoke {
                        self.smoke_log.push(format!("gloomstalker hit the player: health {:.0}", self.player.health));
                    }
                }
                MobEvent::Call { kind, pos } => {
                    self.broadcast_mob_sound(kind, pos);
                    let d = (pos - self.player.eye_world()).length();
                    let g = (1.0 - d / 30.0).max(0.0);
                    if g > 0.0 {
                        self.audio.play(match kind {
                            Kind::Mossback => Sfx::MossbackCall(g),
                            Kind::Gloomstalker => Sfx::StalkerGrowl(g),
                        });
                    }
                }
                MobEvent::Died { kind, .. } => {
                    self.kills += 1;
                    self.audio.play(Sfx::MobHurt);
                    if self.smoke {
                        self.smoke_log.push(format!("{} died", kind.name()));
                    }
                }
            }
        }
    }

    fn update_targets(&mut self) {
        let eye = self.player.eye_world();
        let look = self.player.look_dir();
        let scale = planet::radius(self.player.body.y + 1.0) - planet::radius(self.player.body.y);
        let reach = 6.0 * scale;
        self.target = if self.orbit { None } else { raycast(&self.world, eye, look, reach, self.player.body.tile) };
        let block_dist = self.target.map(|((t, k), _)| {
            (self.world.grid.centers[t as usize] * planet::radius(k as f32 + 0.5) - eye).length()
        });
        self.target_mob = if self.orbit {
            None
        } else {
            self.mobs
                .ray_hit(eye, look, 4.0 * scale)
                .filter(|(_, d)| block_dist.is_none_or(|bd| *d < bd))
                .map(|(i, _)| i)
        };
        self.target_player = None;
        if self.pvp && !self.orbit && self.target_mob.is_none() {
            let mut best: Option<(u16, f32)> = None;
            for r in &self.remotes {
                if let Some(d) = mobs::ray_hits_figure(eye, look, 4.0 * scale, r.feet, r.up) {
                    if block_dist.is_none_or(|bd| d < bd) && best.is_none_or(|b| d < b.1) {
                        best = Some((r.id, d));
                    }
                }
            }
            self.target_player = best.map(|b| b.0);
        }
    }

    fn attack(&mut self, dt: f32) {
        self.attack_cd = (self.attack_cd - dt).max(0.0);
        if self.pending_attack {
            self.pending_attack = false;
            let dmg = match self.held() {
                craft::GLIMMER_PICK => 5.0,
                h if craft::is_tool(h) => 4.0,
                _ => 2.0,
            };
            if let (None, Some(pid)) = (self.target_mob, self.target_player) {
                if self.attack_cd <= 0.0 {
                    self.attack_cd = 0.3;
                    self.hit_player(pid, dmg);
                    self.audio.play(Sfx::MobHurt);
                }
            }
            if let Some(i) = self.target_mob {
                if self.attack_cd <= 0.0 {
                    self.attack_cd = 0.3;
                    let kind = self.mobs.list[i].kind;
                    let was = self.mobs.list[i].health;
                    self.hit_mob(i, dmg);
                    self.audio.play(Sfx::MobHurt);
                    if self.smoke {
                        self.smoke_log.push(format!("player hit {} for {dmg}: health {:.0}", kind.name(), (was - dmg).max(0.0)));
                    }
                }
            }
        }
    }

    fn dig_block(&mut self, dt: f32) {
        let digging = self.mouse_left && self.target_mob.is_none() && self.target_player.is_none() && !self.craft_open && self.lost_reason().is_none();
        match (digging, self.target) {
            (true, Some((cell, _))) => {
                let b = self.world.get(cell.0, cell.1);
                if b == world::BEDROCK {
                    self.dig = None;
                } else {
                    let need = craft::dig_time(b, self.held());
                    let prog = dig_progress(self.dig, cell, dt, need);
                    if prog >= 1.0 {
                        self.change_block(cell.0, cell.1, AIR);
                        self.audio.play(Sfx::Break(brightness(b)));
                        self.burst(cell, b);
                        if let Some(item) = craft::drop_of(b) {
                            self.inv.add(item, 1);
                        }
                        self.dig = None;
                        if self.smoke {
                            self.smoke_log.push(format!(
                                "dug {} at {cell:?} in {need:.2} s, inventory now has {} x{}",
                                world::block_name(b),
                                craft::drop_of(b).map(craft::item_name).unwrap_or("-"),
                                craft::drop_of(b).map(|i| self.inv.count(i)).unwrap_or(0)
                            ));
                        }
                    } else {
                        self.dig = Some((cell, prog));
                    }
                }
            }
            _ => self.dig = None,
        }
    }

    fn place_block(&mut self) {
        if self.pending_place {
            self.pending_place = false;
            let item = self.held();
            if let Some((_, Some(cell))) = self.target {
                if !craft::is_block_item(item) {
                    if item != NOTHING {
                        self.say(format!("{} cannot be placed", craft::item_name(item)));
                    }
                } else if self.player.body.intersects_cell(&self.world, cell.0, cell.1) {
                    if self.smoke {
                        self.smoke_log.push("place: cell overlaps player".into());
                    }
                } else if self.mobs.list.iter().any(|m| m.body.intersects_cell(&self.world, cell.0, cell.1)) {
                    self.say("A creature is in the way");
                } else if self.remotes.iter().any(|r| r.body(&self.world).intersects_cell(&self.world, cell.0, cell.1)) {
                    self.say("Another player is in the way");
                } else if self.lost_reason().is_some() {
                    self.say("Not connected to the host");
                } else if self.inv.remove(item, 1) {
                    self.change_block(cell.0, cell.1, item);
                    self.audio.play(Sfx::Place);
                    if self.smoke {
                        let got = self.world.get(cell.0, cell.1);
                        self.smoke_log.push(format!("placed {} at {cell:?}, world now has block {got}", craft::item_name(item)));
                    }
                }
            } else if self.smoke {
                self.smoke_log.push("place: no target".into());
            }
        }
    }

    fn update_ambience(&mut self, dt: f32) {
        if self.player.stride > 1.7 {
            self.player.stride = 0.0;
            let below = self.world.get(self.player.body.tile, self.player.body.y.floor() as i32 - 1);
            self.audio.play(Sfx::Step(brightness(below)));
        }
        self.ambience_timer -= dt;
        if self.ambience_timer <= 0.0 {
            self.ambience_timer = 0.5;
            let (mut w, mut l) = (0, 0);
            let y = self.player.body.y as i32;
            for t in self.world.grid.ring(self.player.body.tile, 4) {
                for k in y - 4..y + 4 {
                    let b = self.world.get(t, k);
                    w += is_water(b) as u32;
                    l += is_lava(b) as u32;
                }
            }
            self.audio.set_ambience(w as f32 / 40.0, l as f32 / 12.0);
        }
    }

    /// Once per frame after the simulation steps: rebuild changed meshes.
    fn after_steps(&mut self, renderer: &mut Renderer) {
        let tr = Instant::now();
        self.update_chunk_detail(renderer);
        self.collect_changes();
        self.remesh_some(renderer, REMESH_PER_FRAME);
        self.remesh_times.push(tr.elapsed().as_secs_f32() * 1000.0);
    }

    /// A few small bits of block `b` flying out of cell `c` when it breaks.
    fn burst(&mut self, c: Cell, b: world::Block) {
        let up = self.world.grid.centers[c.0 as usize];
        let centre = up * planet::radius(c.1 as f32 + 0.5);
        let (e1, e2) = planet::tangent_frame(up);
        for i in 0..10 {
            let a = i as f32 * 2.4 + self.frame_no as f32 * 0.37;
            let side = e1 * a.cos() + e2 * a.sin();
            let r = (i as f32 * 0.618).fract();
            self.particles.push(Particle { pos: centre + side * 0.25 * r, vel: side * (1.0 + 1.5 * r) + up * (2.5 + 2.0 * r), life: 0.5 + 0.3 * r, b });
        }
    }

    fn camera(&self, aspect: f32) -> (Mat4, Vec3, f32) {
        let (eye, dir, up) = if self.orbit {
            let up = self.player.up();
            let eye = up * planet::R_SEA * 3.4;
            (eye, -up, self.player.heading)
        } else {
            (self.player.eye_world(), self.player.look_dir(), self.player.up())
        };
        let view = glam::camera::rh::view::look_to_mat4(eye, dir, up);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(70f32.to_radians(), aspect, 0.05);
        let top = planet::radius(planet::LAYERS as f32);
        let alt = ((eye.length() - top) / (planet::R_SEA * 1.2)).clamp(0.0, 1.0);
        (proj * view, eye, alt)
    }

    fn draw_item_icon(hud: &mut Hud, x: f32, y: f32, size: f32, item: Item) {
        let c = craft::item_color(item);
        let col = [c[0], c[1], c[2], 1.0];
        if craft::is_tool(item) || item == craft::STICK {
            let handle = [0.5, 0.36, 0.2, 1.0];
            let u = size / 8.0;
            for i in 0..6 {
                let fx = x + (1.0 + i as f32) * u;
                let fy = y + (6.0 - i as f32) * u;
                hud.rect(fx, fy, fx + u, fy + u, handle);
            }
            if item == craft::WOOD_SHOVEL {
                hud.rect(x + 5.0 * u, y + 0.5 * u, x + 7.5 * u, y + 3.0 * u, col);
            } else if item != craft::STICK {
                hud.rect(x + 3.0 * u, y + 0.5 * u, x + 7.5 * u, y + 1.6 * u, col);
                hud.rect(x + 6.4 * u, y + 0.5 * u, x + 7.5 * u, y + 4.5 * u, col);
            }
        } else if item == craft::GLIMMER {
            hud.rect(x + size * 0.3, y + size * 0.2, x + size * 0.7, y + size * 0.8, col);
            hud.rect(x + size * 0.15, y + size * 0.4, x + size * 0.85, y + size * 0.6, col);
        } else {
            hud.rect(x, y, x + size, y + size, col);
        }
    }

    fn hud(&mut self, w: f32, h: f32) {
        let mut hud = Hud::from_buf(std::mem::take(&mut self.hud_buf), w, h);
        let s = hud.scale;
        let px = 2.0 * s;
        let white = [1.0, 1.0, 1.0, 1.0];
        if !self.orbit {
            if self.eye_fluid == Some(false) {
                hud.rect(0.0, 0.0, w, h, [0.1, 0.25, 0.6, 0.35]);
            }
            if self.eye_fluid == Some(true) {
                hud.rect(0.0, 0.0, w, h, [1.0, 0.35, 0.05, 0.45]);
            }
            if self.player.hurt_timer > 0.0 {
                hud.rect(0.0, 0.0, w, h, [0.8, 0.0, 0.0, 0.35 * self.player.hurt_timer / 0.45]);
            }
            let (cx, cy) = (w * 0.5, h * 0.5);
            let l = 10.0 * s;
            let t = 1.5 * s;
            let cc = if self.target_mob.is_some() { [1.0, 0.4, 0.3, 0.95] } else { [1.0, 1.0, 1.0, 0.85] };
            hud.rect(cx - l, cy - t, cx + l, cy + t, cc);
            hud.rect(cx - t, cy - l, cx + t, cy + l, cc);
            if let Some((_, p)) = self.dig {
                let bw = 60.0 * s;
                hud.rect(cx - bw * 0.5, cy + 18.0 * s, cx + bw * 0.5, cy + 24.0 * s, [0.0, 0.0, 0.0, 0.6]);
                hud.rect(cx - bw * 0.5, cy + 18.0 * s, cx - bw * 0.5 + bw * p, cy + 24.0 * s, [1.0, 0.85, 0.3, 0.95]);
            }
        }
        // hotbar
        let slot = 44.0 * s;
        let gap = 6.0 * s;
        let total = 9.0 * slot + 8.0 * gap;
        let x0 = (w - total) * 0.5;
        let y0 = h - slot - 14.0 * s;
        hud.rect(x0 - gap, y0 - gap, x0 + total + gap, y0 + slot + gap, [0.0, 0.0, 0.0, 0.45]);
        for i in 0..9 {
            let x = x0 + i as f32 * (slot + gap);
            if i == self.hotbar {
                hud.rect(x - 3.0 * s, y0 - 3.0 * s, x + slot + 3.0 * s, y0 + slot + 3.0 * s, [1.0, 1.0, 1.0, 0.95]);
                hud.rect(x, y0, x + slot, y0 + slot, [0.15, 0.15, 0.15, 1.0]);
            }
            let item = self.inv.hotbar[i];
            if item != NOTHING {
                Self::draw_item_icon(&mut hud, x + 6.0 * s, y0 + 6.0 * s, slot - 12.0 * s, item);
                let c = self.inv.count(item);
                if !craft::is_tool(item) {
                    let t = format!("{c}");
                    let tw = Hud::text_width(&t, s * 1.5);
                    hud.text(x + slot - tw - 2.0 * s, y0 + slot - 12.0 * s, &t, s * 1.5, white);
                }
            }
            hud.text(x + 3.0 * s, y0 + 3.0 * s, &format!("{}", i + 1), s, [1.0, 1.0, 1.0, 0.6]);
        }
        // health
        let hp = self.player.health.max(0.0);
        hud.text(14.0 * s, 14.0 * s, &format!("Health {:.0}/{MAX_HEALTH:.0}", hp.ceil()), px, white);
        for i in 0..10 {
            let x = 14.0 * s + i as f32 * 16.0 * s;
            let y = 34.0 * s;
            let fill = ((hp - i as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
            hud.rect(x, y, x + 13.0 * s, y + 11.0 * s, [0.2, 0.0, 0.0, 0.7]);
            if fill > 0.0 {
                hud.rect(x, y, x + 13.0 * s * fill, y + 11.0 * s, [0.9, 0.12, 0.12, 1.0]);
            }
        }
        // selected item
        let item = self.held();
        let sel = if item == NOTHING {
            "Empty hand".to_string()
        } else if craft::is_tool(item) {
            craft::item_name(item).to_string()
        } else {
            format!("{} x{}", craft::item_name(item), self.inv.count(item))
        };
        let tw = Hud::text_width(&sel, px);
        hud.text((w - tw) * 0.5, y0 - 26.0 * s, &sel, px, white);
        // status, top right
        let status = format!(
            "{}{}{}mobs {}",
            if self.player.flying { "FLY  " } else { "" },
            if self.audio.muted() { "MUTED  " } else { "" },
            if self.is_night() { "night  " } else { "day  " },
            self.mobs.list.len()
        );
        // the status must not run into the health text on narrow windows
        let left_used = 14.0 * s + Hud::text_width("Health 20/20", px) + 16.0 * s;
        let spx = Hud::fit_px(&status, px, w - left_used - 14.0 * s);
        let tw = Hud::text_width(&status, spx);
        hud.text(w - tw - 14.0 * s, 14.0 * s, &status, spx, white);
        // LAN: who is here, and the address to join
        let mut ly = 14.0 * s + 12.0 * px;
        let mut lan_lines: Vec<String> = Vec::new();
        match &self.role {
            Role::Host(hn) => lan_lines.push(format!("Hosting at {}", hn.address)),
            Role::Guest(g) => lan_lines.push(format!("Playing on {}'s world", g.host_name)),
            Role::Single => {}
        }
        if !matches!(self.role, Role::Single) {
            lan_lines.push(format!("Players: {}", self.players_online().join(", ")));
        }
        if let Some(n) = &self.mismatch_note {
            lan_lines.push(n.clone());
        }
        let lpx = px * 0.8;
        for l in &lan_lines {
            for part in Hud::wrap(l, lpx, w * 0.6) {
                let tw = Hud::text_width(&part, lpx);
                hud.text(w - tw - 14.0 * s, ly, &part, lpx, [0.85, 0.95, 1.0, 0.9]);
                ly += 10.0 * lpx;
            }
        }
        // names over other players
        if !self.orbit {
            let eye = self.player.eye_world();
            for r in &self.remotes {
                let top = r.up * planet::radius(r.y + 2.15);
                let dist = (top - eye).length();
                if dist > 80.0 {
                    continue;
                }
                let c = self.last_vp * top.extend(1.0);
                if c.w <= 0.01 {
                    continue;
                }
                let (nx, ny) = (c.x / c.w, c.y / c.w);
                if nx.abs() > 1.2 || ny.abs() > 1.2 {
                    continue;
                }
                let npx = (px * 6.0 / dist.max(3.0)).clamp(px * 0.6, px);
                let label = if self.pvp { format!("{} {:.0}", r.name, r.health.max(0.0).ceil()) } else { r.name.clone() };
                let tw = Hud::text_width(&label, npx);
                let (sx, sy) = ((nx * 0.5 + 0.5) * w, (0.5 - ny * 0.5) * h - 8.0 * npx);
                hud.rect(sx - tw * 0.5 - 3.0 * s, sy - 3.0 * s, sx + tw * 0.5 + 3.0 * s, sy + 7.0 * npx + 3.0 * s, [0.0, 0.0, 0.0, 0.45]);
                hud.text(sx - tw * 0.5, sy, &label, npx, white);
            }
        }
        // help lines, wrapped to the window width, growing upward from the
        // hotbar; the crafting screen has its own hint and message line
        let hp1 = s * 1.4;
        let mut lines: Vec<String> = Vec::new();
        if !self.craft_open {
            for line in [HELP1, HELP2] {
                lines.extend(Hud::wrap(line, hp1, w - 24.0 * s));
            }
        }
        let line_h = 12.0 * s;
        let base = y0 - 62.0 * s + line_h;
        let n = lines.len() as f32;
        for (i, line) in lines.iter().enumerate() {
            let tw = Hud::text_width(line, hp1);
            let y = base - (n - 1.0 - i as f32) * line_h;
            hud.text((w - tw) * 0.5, y, line, hp1, [1.0, 1.0, 1.0, 0.75]);
        }
        if self.craft_open {
            self.craft_screen(&mut hud);
        }
        if self.message.1 > 0.0 {
            let c = [1.0, 0.95, 0.6, self.message.1.min(1.0)];
            if self.craft_open {
                // one line of its own between the panel and the hotbar label
                let y = craft_layout(w, h).msg_y;
                let mpx = Hud::fit_px(&self.message.0, px, w - 28.0 * s);
                let tw = Hud::text_width(&self.message.0, mpx);
                hud.text((w - tw) * 0.5, y, &self.message.0, mpx, c);
            } else {
                hud.text_wrapped_centered(w * 0.5, h * 0.3, &self.message.0, px, w - 28.0 * s, 10.0 * px, c);
            }
        }
        if let Some(why) = self.lost_reason() {
            let why = why.to_string();
            hud.rect(0.0, h * 0.35, w, h * 0.62, [0.0, 0.0, 0.0, 0.75]);
            let mut y = h * 0.38;
            y += hud.text_wrapped_centered(w * 0.5, y, &why, px, w - 40.0 * s, 10.0 * px, [1.0, 0.7, 0.5, 1.0]);
            hud.text_wrapped_centered(w * 0.5, y + 6.0 * s, "Press Enter for the main menu or Esc to quit", px, w - 40.0 * s, 10.0 * px, white);
        }
        self.hud_buf = hud.v;
    }

    fn craft_screen(&self, hud: &mut Hud) {
        let (w, h) = (hud.w, hud.h);
        let s = hud.scale;
        let lay = craft_layout(w, h);
        let px = lay.px;
        hud.rect(w * 0.05, h * 0.06, w * 0.95, lay.bottom, [0.05, 0.05, 0.08, 0.88]);
        hud.text(lay.x0, h * 0.08, "Crafting", px * 1.5, [1.0, 0.9, 0.5, 1.0]);
        let hint = "Up/Down or mouse to choose, Enter or click to make, C to close";
        let hpx = Hud::fit_px(hint, px * 0.7, w * 0.95 - lay.x0 - 8.0);
        hud.text(lay.x0, h * 0.08 + 13.0 * px, hint, hpx, [0.8, 0.8, 0.8, 1.0]);
        for (i, r) in RECIPES.iter().enumerate() {
            let y = lay.y0 + i as f32 * lay.row_h;
            if i == self.craft_sel {
                hud.rect(lay.x0 - 6.0 * s, y - 4.0 * s, lay.x0 + lay.width, y + lay.row_h - 6.0 * s, [0.3, 0.3, 0.45, 0.9]);
            }
            let ok = self.inv.can_craft(r);
            Self::draw_item_icon(hud, lay.x0, y, 8.0 * px, r.output.0);
            let c = if ok { [0.6, 1.0, 0.6, 1.0] } else { [0.6, 0.6, 0.6, 1.0] };
            hud.text(lay.x0 + 11.0 * px, y + px, &craft::recipe_text(r), px, c);
        }
        let ix = lay.ix;
        let items = self.inv.items();
        let lines: Vec<String> = items.iter().map(|(item, c)| format!("{} x{c}", craft::item_name(*item))).collect();
        let ipx = lay.inventory_px(w, &lines);
        hud.text(ix, lay.y0, "Inventory", ipx, [1.0, 0.9, 0.5, 1.0]);
        for (j, ((item, _), line)) in items.iter().zip(&lines).enumerate() {
            let y = lay.y0 + (j as f32 + 1.0) * 10.0 * ipx;
            Self::draw_item_icon(hud, ix, y, 7.0 * ipx, *item);
            hud.text(ix + 10.0 * ipx, y + ipx * 0.5, line, ipx, [1.0, 1.0, 1.0, 1.0]);
        }
    }

    fn craft_row_at(&self, x: f32, y: f32) -> Option<usize> {
        let lay = craft_layout(self.screen.0, self.screen.1);
        if x < lay.x0 - 10.0 || x > lay.x0 + lay.width {
            return None;
        }
        let i = ((y - lay.y0 + 4.0) / lay.row_h).floor();
        if i >= 0.0 && (i as usize) < RECIPES.len() { Some(i as usize) } else { None }
    }

    /// Mob and player-figure geometry for this frame.
    fn mesh_figures(&mut self) {
        self.mobs.mesh_into(self.time, &mut self.mob_buf);
        let eye = self.player.eye_world();
        for r in &self.remotes {
            // A figure standing where the camera is would fill the view with its inside.
            if !self.orbit && (r.feet + r.up * 0.9).distance(eye) < 0.9 {
                continue;
            }
            mobs::mesh_player_into(&mut self.mob_buf, r.feet, r.up, r.heading, r.pitch, r.walk, (r.id % 4) as u8, r.hurt);
        }
        for q in &self.particles {
            let up = q.pos.normalize();
            let (e1, e2) = planet::tangent_frame(up);
            let s = 0.07 * (q.life / 0.4).min(1.0);
            mesh::push_cube(&mut self.mob_buf, q.pos, [e1 * s, up * s, e2 * s], q.b);
        }
    }

    fn frame_data(&mut self, aspect: f32) -> (Uniforms, Mat4, Vec3) {
        let (vp, eye, alt) = self.camera(aspect);
        let sun = self.sun_dir();
        // tint only while the eye itself is below a water or lava surface
        self.eye_fluid = if self.orbit {
            None
        } else {
            let t = self.world.grid.locate_from(eye.normalize(), self.player.body.tile);
            world::eye_fluid(&self.world, t, planet::layer_of_radius(eye.length()), self.eye_fluid)
        };
        let under = match self.eye_fluid {
            None => 0.0,
            Some(false) => 1.0,
            Some(true) => 2.0,
        };
        self.last_vp = vp;
        let u = Uniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            cam: [eye.x, eye.y, eye.z, self.time],
            sun: [sun.x, sun.y, sun.z, 0.0],
            params: [alt, under, planet::R_SEA, 0.0],
        };
        match (self.target, self.target_mob) {
            (Some(((t, k), _)), None) => mesh::cell_outline_into(&self.world, t, k, &mut self.outline_buf),
            _ => self.outline_buf.clear(),
        }
        match self.dig {
            Some(((t, k), p)) if !self.orbit => mesh::cell_crack_into(&self.world, t, k, mesh::dig_stage(p), &mut self.crack_buf),
            _ => self.crack_buf.clear(),
        }
        (u, vp, eye)
    }

    fn circumnavigation_test(world: &World) -> String {
        let start_dir = Vec3::new(0.1, 0.2, 1.0).normalize();
        let mut p = Player::new(world, start_dir, planet::LAYERS as f32 - 1.0);
        p.flying = true;
        let start = p.up();
        let input = Input { forward: 1.0, ..Input::none() };
        let mut travelled = 0.0f32;
        let mut prev = start;
        let mut closest = f32::MAX;
        let mut tiles = HashSet::new();
        for _ in 0..200_000 {
            p.update(world, &input, 1.0 / 60.0);
            let up = p.up();
            travelled += prev.angle_between(up);
            prev = up;
            tiles.insert(p.body.tile);
            if travelled > std::f32::consts::PI * 1.5 {
                closest = closest.min(up.angle_between(start));
                if travelled > std::f32::consts::TAU + 0.3 {
                    break;
                }
            }
        }
        format!(
            "circumnavigation (flying): travelled {:.2} rad over {} tiles, closest return to start {:.3} blocks",
            travelled,
            tiles.len(),
            closest * planet::R_SEA
        )
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum NetSmoke {
    Host,
    Guest,
}

/// Command-line options.
struct Cli {
    smoke: bool,
    uncapped: bool,
    /// show a window during smoke tests (default: headless, nothing on screen)
    window: bool,
    net_smoke: Option<NetSmoke>,
    host: bool,
    join: Option<String>,
    name: String,
    port: u16,
    pvp: bool,
}

impl Cli {
    fn parse() -> Result<Cli, String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut c = Cli { smoke: false, uncapped: false, window: false, net_smoke: None, host: false, join: None, name: lan::default_name(), port: net::DEFAULT_PORT, pvp: false };
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            let mut value = || -> Result<String, String> {
                i += 1;
                args.get(i).cloned().ok_or_else(|| format!("{a} needs a value"))
            };
            match a {
                "--smoke-test" => c.smoke = true,
                "--uncapped" => c.uncapped = true,
                "--window" => c.window = true,
                "--smoke-test-net" => c.net_smoke = Some(NetSmoke::Host),
                "--smoke-test-net-guest" => c.net_smoke = Some(NetSmoke::Guest),
                "--host" => c.host = true,
                "--join" => c.join = Some(value()?),
                "--name" => c.name = lan::clean_name(&value()?),
                "--port" => c.port = value()?.parse().map_err(|_| "--port needs a number".to_string())?,
                "--pvp" => c.pvp = true,
                "--version" => {
                    println!("Hexorb {} (LAN protocol {})", net::GAME_VERSION, net::PROTOCOL);
                    std::process::exit(0);
                }
                "--help" | "-h" => {
                    println!("hexorb [--host [--port N] [--pvp]] [--join ADDRESS[:PORT]] [--name NAME]");
                    println!("       hexorb --smoke-test | --smoke-test-net   (scripted tests; no window unless --window)");
                    std::process::exit(0);
                }
                _ => return Err(format!("unknown option {a} (try --help)")),
            }
            i += 1;
        }
        Ok(c)
    }

    fn any_smoke(&self) -> bool {
        self.smoke || self.net_smoke.is_some()
    }

    fn headless(&self) -> bool {
        self.any_smoke() && !self.window
    }
}

/// Kills the guest process of `--smoke-test-net` if the host exits first.
struct ChildGuard(Option<std::process::Child>);

impl ChildGuard {
    fn wait(&mut self, max: Duration) -> Option<std::process::ExitStatus> {
        let t = Instant::now();
        while let Some(c) = &mut self.0 {
            if let Ok(Some(st)) = c.try_wait() {
                self.0 = None;
                return Some(st);
            }
            if t.elapsed() > max {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

type WorldJob = std::thread::JoinHandle<(World, f64, f64)>;

fn spawn_worldgen(seed: u64) -> WorldJob {
    std::thread::spawn(move || {
        let t = Instant::now();
        let grid = Grid::new();
        let grid_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let world = World::generate(grid, seed, THREADS);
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
    world_job: Option<WorldJob>,
    /// a freshly generated world kept for a join attempt
    spare_world: Option<World>,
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
        App {
            cli,
            window: None,
            renderer: None,
            game: None,
            menu: menu::Menu::new(name),
            world_job: None,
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
        self.world_job = Some(spawn_worldgen(SEED));
        let renderer = Renderer::new(window.clone(), (1280, 720), 0, self.cli.any_smoke(), self.cli.uncapped);
        self.window = window;
        self.renderer = Some(renderer);
        self.started = true;
        let opts = GameOpts { smoke: self.cli.any_smoke(), load_save: !self.cli.any_smoke() };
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
                self.menu.error(e);
            }
        }
    }

    fn take_world(&mut self) -> World {
        if let Some(w) = self.spare_world.take() {
            return w;
        }
        let job = self.world_job.take().unwrap_or_else(|| spawn_worldgen(SEED));
        let (w, g, ge) = job.join().expect("worldgen thread");
        self.grid_ms = g;
        self.gen_ms = ge;
        w
    }

    /// Mesh the whole world on worker threads and start playing.
    fn start_game(&mut self, mut game: Game) {
        let Some(renderer) = &mut self.renderer else { return };
        renderer.set_chunk_count(mesh::chunk_count(&game.world));
        let t = Instant::now();
        let pdir = game.player.up();
        let py = game.player.body.y;
        game.last_detail_dir = pdir;
        game.last_detail_y = py;
        let jobs: Vec<(ChunkKey, MeshMode)> = (0..mesh::chunk_count(&game.world))
            .map(ChunkKey::from_id)
            .filter_map(|k| Game::desired_mesh_mode(&game.world, pdir, py, k).map(|m| (k, m)))
            .collect();
        // Mesh on 4 worker threads and pack directly into mapped_at_creation GPU slabs
        // (zero staging copies, bounded in-flight memory, single thread spawn).
        {
            let world_ref = &game.world;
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
        game.world.changed.clear();
        self.mesh_ms = t.elapsed().as_secs_f64() * 1000.0;
        self.startup_ms = self.startup.elapsed().as_secs_f64() * 1000.0;
        println!(
            "startup {:.0} ms: grid {:.0} ms, world {:.0} ms, meshed {} chunks ({} groups x {} layers) in {:.0} ms",
            self.startup_ms,
            self.grid_ms,
            self.gen_ms,
            renderer.loaded_chunks(),
            game.world.grid.groups.len(),
            CHUNKS_Y,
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
        g.name = self.menu.name.clone();
        self.start_game(g);
    }

    fn start_host(&mut self, bind: SocketAddr, beacon: Option<Vec<SocketAddr>>, opts: GameOpts) -> Result<(), String> {
        // bind first, so a busy port leaves the menu and the world untouched
        let listener = net::listen(bind)?;
        let w = self.take_world();
        let hashes = w.chunk_hashes(THREADS);
        let gh = w.grid_hash();
        let mut g = Game::new(w, opts);
        g.grid_hash = gh;
        g.name = if self.cli.net_smoke.is_some() { "Host".into() } else { lan::clean_name(&self.menu.name) };
        g.start_hosting(listener, beacon, self.cli.pvp, hashes);
        if let Role::Host(h) = &g.role {
            println!("Hosting a LAN game at {} as {}", h.address, g.name);
        }
        if self.cli.net_smoke == Some(NetSmoke::Host) {
            g.smoke_net = Some(lan::SmokeNet::new(true));
            // the guest appears 4 blocks in front of the host, facing it
            let d = g.ahead(4.0, 0.0);
            let t = g.world.grid.locate(d);
            let y = g.world.surface_height(t) as f32 + 1.01;
            if let Role::Host(h) = &mut g.role {
                h.spawn_override = Some([d.x, d.y, d.z, y]);
            }
        }
        self.start_game(g);
        Ok(())
    }

    fn begin_join(&mut self, addr: &str) {
        let w = self.take_world();
        let gh = w.grid_hash();
        self.spare_world = Some(w);
        self.joining = Some(lan::Joining::start(addr, &self.menu.name, gh));
        self.menu.busy = true;
        self.menu.info(format!("Connecting to {addr} ..."));
    }

    fn spawn_smoke_guest(&mut self) {
        let Some(Role::Host(h)) = self.game.as_ref().map(|g| &g.role) else { return };
        let addr = h.address.clone();
        let exe = std::env::current_exe().expect("current exe");
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--smoke-test-net-guest", "--join", &addr, "--name", "Guest"]);
        if self.cli.window {
            cmd.arg("--window");
        }
        match cmd.spawn() {
            Ok(c) => {
                println!("[host] started the guest process (pid {}) joining {addr}", c.id());
                self.child = ChildGuard(Some(c));
            }
            Err(e) => {
                println!("[host] FAILED to start the guest process: {e}");
                self.done = true;
            }
        }
    }

    /// Drop the current game and show the start screen again.
    fn back_to_menu(&mut self, msg: Option<String>) {
        if let Some(g) = &mut self.game {
            g.guest_leave();
            g.host_shutdown();
        }
        self.game = None;
        if let Some(r) = &mut self.renderer {
            r.unload_all();
        }
        self.world_job = Some(spawn_worldgen(SEED));
        self.menu.busy = false;
        // back to the main screen, as the prompt says, not the join list
        self.menu.close_join();
        self.set_grab(false);
        match msg {
            Some(m) => self.menu.error(m),
            None => self.menu.info(""),
        }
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
        let opts = GameOpts { smoke: false, load_save: true };
        match a {
            menu::MenuAction::None => {}
            menu::MenuAction::Quit => self.done = true,
            menu::MenuAction::Single => self.start_single(opts),
            menu::MenuAction::Host => {
                let bind = SocketAddr::from(([0, 0, 0, 0], self.cli.port));
                if let Err(e) = self.start_host(bind, Some(Vec::new()), opts) {
                    self.menu.error(e);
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
                    self.menu.error(e);
                }
                lan::JoinPoll::Ready => {
                    let j = self.joining.take().unwrap();
                    let mut w = self.take_world();
                    if let Some(seed) = j.seed() {
                        if seed != w.seed {
                            // the host uses another seed: build that world instead
                            w = World::generate(Grid::new(), seed, THREADS);
                        }
                    }
                    let opts = GameOpts { smoke: self.cli.any_smoke(), load_save: false };
                    let mut g = Game::new_guest(w, j, opts);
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
        // a sky behind the menu
        let up = Vec3::new(0.2, 0.3, 1.0).normalize();
        let eye = up * planet::radius(planet::SEA_LEVEL as f32 + 20.0);
        let fwd = planet::tangent_frame(up).0;
        let dir = (fwd + up * 0.25).normalize();
        let view = glam::camera::rh::view::look_to_mat4(eye, dir, up);
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(70f32.to_radians(), w / h.max(1.0), 0.05);
        let vp = proj * view;
        let t = noon_at(up) - DAY_LENGTH * 0.1;
        let a = t / DAY_LENGTH * std::f32::consts::TAU;
        let sun = Vec3::new(a.cos(), 0.3, a.sin()).normalize();
        let frame = Frame {
            uniforms: Uniforms {
                view_proj: vp.to_cols_array_2d(),
                inv_view_proj: vp.inverse().to_cols_array_2d(),
                cam: [eye.x, eye.y, eye.z, t],
                sun: [sun.x, sun.y, sun.z, 0.0],
                params: [0.0, 0.0, planet::R_SEA, 0.0],
            },
            view_proj: vp,
            cam: eye,
            outline: &[],
            crack: &[],
            mobs: &[],
            hud: &self.hud_buf,
        };
        if !renderer.render(&frame) {
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    fn game_frame(&mut self) {
        if let Some(g) = &mut self.game {
            if std::mem::take(&mut g.regrab) {
                self.set_grab(true);
            }
        }
        let (Some(renderer), Some(game)) = (&mut self.renderer, &mut self.game) else { return };
        let start = Instant::now();
        let fixed = game.smoke && game.smoke_net.is_none();
        let dt = if fixed { STEP } else { (start - game.last).as_secs_f32().min(0.25) };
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
        game.hud(renderer.config.width as f32, renderer.config.height as f32);
        game.mesh_figures();
        game.update_times.push(start.elapsed().as_secs_f32() * 1000.0);
        let frame = Frame { uniforms: u, view_proj: vp, cam: eye, outline: &game.outline_buf, mobs: &game.mob_buf, crack: &game.crack_buf, hud: &game.hud_buf };
        let presented = renderer.render(&frame);
        game.frame_times.push(start.elapsed().as_secs_f32() * 1000.0);
        game.acquire_times.push(renderer.last_acquire_ms);
        game.encode_times.push(renderer.last_encode_ms);
        game.drawn_quads_hist.push(renderer.drawn_quads as f32);

        let shot = if fixed {
            match game.frame_no {
                225 => Some("smoke_ground.png"),
                240 => Some("smoke_craft.png"),
                262 => Some("smoke_mob.png"),
                440 => Some("smoke_fluids.png"),
                570 => Some("smoke_horizon.png"),
                585 => Some("smoke_orbit.png"),
                _ => game.smoke_shot.take(),
            }
        } else {
            game.smoke_net.as_mut().and_then(|s| s.shot.take())
        };
        if let (true, Some(name)) = (game.smoke, shot) {
            // the ground and crafting shots are also taken at 706 x 881, the
            // narrow window size from the playtest
            let narrow = match name {
                "smoke_ground.png" => Some("smoke_ground_706.png"),
                "smoke_craft.png" => Some("smoke_craft_706.png"),
                _ => None,
            };
            for (name, sw, sh) in std::iter::once((name, 1280u32, 720u32)).chain(narrow.map(|n| (n, 706, 881))) {
                let (u, vp, eye) = game.frame_data(sw as f32 / sh as f32);
                game.hud(sw as f32, sh as f32);
                let frame = Frame { uniforms: u, view_proj: vp, cam: eye, outline: &game.outline_buf, mobs: &game.mob_buf, crack: &game.crack_buf, hud: &game.hud_buf };
                match renderer.screenshot(&frame, sw, sh, name) {
                    Ok(()) => println!("{}screenshot saved: {name}", if game.smoke_net.is_some() { if game.role.is_guest() { "[guest] " } else { "[host] " } } else { "" }),
                    Err(e) => println!("screenshot failed: {e}"),
                }
            }
        }

        game.frame_no += 1;
        game.fps_frames += 1;
        game.title_timer += dt;
        if game.title_timer > 1.0 {
            if let Some(window) = &self.window {
                window.set_title(&format!("Hexorb | {} fps", game.fps_frames));
            }
            game.title_timer = 0.0;
            game.fps_frames = 0;
        }

        if fixed && game.frame_no >= SMOKE_FRAMES {
            smoke_results((self.startup_ms, self.grid_ms, self.gen_ms, self.mesh_ms), game, renderer);
            self.done = true;
            return;
        }
        let lost = game.lost_reason().map(|s| s.to_string());
        let frame_ms = game.frame_times.last().copied().unwrap_or(0.0);
        if let Some(sn) = &mut game.smoke_net {
            // the frame without the screenshot work
            sn.frame_times.push(frame_ms);
            if sn.finished || lost.is_some() || sn.started.elapsed() > Duration::from_secs(75) {
                if let Some(l) = lost {
                    if !sn.finished {
                        println!("[guest] FAILED: {l}");
                    }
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
                self.done = true;
                return;
            }
        }
        if !presented || self.cli.headless() && game.smoke_net.is_some() {
            let el = start.elapsed();
            if el < Duration::from_millis(16) {
                std::thread::sleep(Duration::from_millis(16) - el);
            }
        }
    }

    fn set_grab(&mut self, grab: bool) {
        let (Some(window), Some(game)) = (&self.window, &mut self.game) else { return };
        if game.smoke {
            return;
        }
        if grab {
            let _ = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            window.set_cursor_visible(false);
            game.grabbed = true;
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
            game.grabbed = false;
            game.mouse_left = false;
        }
    }

    fn key(&mut self, code: KeyCode) {
        let Some(game) = &mut self.game else { return };
        if game.lost_reason().is_some() {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let why = game.lost_reason().map(|s| s.to_string());
                    self.back_to_menu(why);
                }
                KeyCode::Escape => self.done = true,
                _ => {}
            }
            return;
        }
        if game.craft_open {
            match code {
                KeyCode::ArrowUp | KeyCode::KeyW => game.craft_sel = (game.craft_sel + RECIPES.len() - 1) % RECIPES.len(),
                KeyCode::ArrowDown | KeyCode::KeyS => game.craft_sel = (game.craft_sel + 1) % RECIPES.len(),
                KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                    let r = game.craft_sel;
                    game.craft(r);
                }
                KeyCode::KeyC | KeyCode::KeyE | KeyCode::Escape => {
                    game.craft_open = false;
                    self.set_grab(true);
                }
                _ => {}
            }
            return;
        }
        match code {
            KeyCode::Escape => {
                if game.grabbed {
                    self.set_grab(false);
                } else {
                    self.quit();
                }
            }
            KeyCode::KeyC | KeyCode::KeyE => {
                game.craft_open = true;
                self.set_grab(false);
            }
            KeyCode::KeyF => game.player.flying = !game.player.flying,
            KeyCode::KeyO => game.orbit = !game.orbit,
            KeyCode::KeyP => game.save(),
            KeyCode::KeyM => {
                let m = game.audio.toggle_mute();
                game.say(if m { "Sound muted" } else { "Sound on" });
            }
            KeyCode::Digit1 => game.hotbar = 0,
            KeyCode::Digit2 => game.hotbar = 1,
            KeyCode::Digit3 => game.hotbar = 2,
            KeyCode::Digit4 => game.hotbar = 3,
            KeyCode::Digit5 => game.hotbar = 4,
            KeyCode::Digit6 => game.hotbar = 5,
            KeyCode::Digit7 => game.hotbar = 6,
            KeyCode::Digit8 => game.hotbar = 7,
            KeyCode::Digit9 => game.hotbar = 8,
            _ => {}
        }
    }
}

/// Numbers printed at the end of each side of `--smoke-test-net`.
fn net_smoke_results(game: &mut Game, startup_ms: f64) {
    let who = if game.role.is_guest() { "guest" } else { "host" };
    let Some(sn) = &game.smoke_net else { return };
    let (sent, recv) = game.net_bytes();
    let secs = sn.joined_at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0).max(0.001);
    let (s0, r0) = sn.bytes_at_join;
    let mut ft = sn.frame_times.clone();
    let skip = ft.len().min(10);
    ft.drain(..skip);
    ft.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = if ft.is_empty() { 0.0 } else { ft.iter().sum::<f32>() / ft.len() as f32 };
    let p95 = ft.get((ft.len() as f32 * 0.95) as usize).copied().unwrap_or(0.0);
    let max = ft.last().copied().unwrap_or(0.0);
    println!("[{who}] --- net smoke results ---");
    println!("[{who}] startup {startup_ms:.0} ms (world, meshing and, for the guest, joining)");
    match &game.role {
        Role::Guest(g) => println!("[{who}] join time {:.0} ms from connect to standing in the edited world; {}", g.join_ms.unwrap_or(-1.0), g.world_check),
        Role::Host(h) => {
            for c in &h.clients {
                println!("[{who}] guest {} was in the world {:.0} ms after its Hello", c.name, c.join_ms.unwrap_or(-1.0));
            }
        }
        Role::Single => {}
    }
    println!("[{who}] bytes: sent {sent}, received {recv} in total; while playing {:.0} B/s sent, {:.0} B/s received over {secs:.1} s", (sent - s0.min(sent)) as f64 / secs, (recv - r0.min(recv)) as f64 / secs);
    println!("[{who}] frame time avg {avg:.2} ms, p95 {p95:.2} ms, max {max:.2} ms over {} frames ({} simulation steps)", ft.len(), game.sim_steps);
    let mb = rss_mb().unwrap_or(0.0);
    let (cur, peak) = footprint_mb();
    println!("[{who}] resident memory {mb:.0} MB, phys_footprint {cur:.0} MB (peak {peak:.0} MB)");
    println!("[{who}] mobs {}, players seen {}, edits {}", game.mobs.list.len(), game.remotes.len(), game.world.edits.len());
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("Hexorb")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        if self.cli.any_smoke() {
            attrs = attrs.with_active(false);
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        self.begin(Some(window));
        if self.done {
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let smoke = self.cli.any_smoke();
        match event {
            WindowEvent::CloseRequested => {
                self.quit();
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => self.set_grab(false),
            _ if smoke => {}
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                if self.game.is_none() {
                    if event.state == ElementState::Pressed {
                        let a = self.menu.key(code);
                        if let Some(t) = &event.text {
                            if !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Backspace | KeyCode::Tab | KeyCode::Escape) {
                                self.menu.text(t);
                            }
                        }
                        self.menu_action(a);
                    }
                } else if event.state == ElementState::Pressed {
                    if !event.repeat {
                        self.key(code);
                    }
                    if let Some(g) = &mut self.game {
                        g.keys.insert(code);
                    }
                } else if let Some(g) = &mut self.game {
                    g.keys.remove(&code);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if self.game.is_none() {
                    self.menu.hover(self.cursor.0, self.cursor.1);
                }
                if let Some(g) = &mut self.game {
                    g.cursor = self.cursor;
                    if g.craft_open {
                        if let Some(r) = g.craft_row_at(g.cursor.0, g.cursor.1) {
                            g.craft_sel = r;
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.game.is_none() {
                    if state == ElementState::Pressed && button == MouseButton::Left {
                        let a = self.menu.click(self.cursor.0, self.cursor.1);
                        self.menu_action(a);
                    }
                    return;
                }
                let Some(g) = &mut self.game else { return };
                if g.craft_open {
                    if state == ElementState::Pressed && button == MouseButton::Left {
                        if let Some(r) = g.craft_row_at(g.cursor.0, g.cursor.1) {
                            g.craft_sel = r;
                            g.craft(r);
                        }
                    }
                    return;
                }
                if !g.grabbed {
                    if state == ElementState::Pressed && g.lost_reason().is_none() {
                        self.set_grab(true);
                    }
                    return;
                }
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) => {
                        g.mouse_left = true;
                        g.pending_attack = true;
                    }
                    (MouseButton::Left, ElementState::Released) => g.mouse_left = false,
                    (MouseButton::Right, ElementState::Pressed) => g.pending_place = true,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(g) = &mut self.game {
                    let d = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y / 20.0) as f32,
                    };
                    if d.abs() >= 0.5 {
                        if g.craft_open {
                            let n = RECIPES.len() as i32;
                            g.craft_sel = ((g.craft_sel as i32 - d.signum() as i32).rem_euclid(n)) as usize;
                        } else {
                            g.hotbar = ((g.hotbar as i32 - d.signum() as i32).rem_euclid(9)) as usize;
                        }
                    }
                }
            }
            _ => {}
        }
        if self.done {
            event_loop.exit();
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if let Some(g) = &mut self.game {
                if g.grabbed && !g.smoke && !g.craft_open {
                    g.player.turn(delta.0 as f32 * 0.0025, delta.1 as f32 * 0.0025);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.tick() {
            event_loop.exit();
        }
    }
}

fn main() {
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
        while app.tick() {}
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

/// Print the numbers and checks at the end of `--smoke-test`.
/// `t` is (startup, grid, worldgen, meshing) in ms.
fn smoke_results(t: (f64, f64, f64, f64), game: &mut Game, renderer: &Renderer) {
    let stats = |v: &[f32]| {
        let v = &v[10..];
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        let mut s = v.to_vec();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (avg, s[(s.len() as f32 * 0.95) as usize], s[s.len() - 1])
    };
    let (avg, p95, _) = stats(&game.frame_times);
    let (uavg, up95, umax) = stats(&game.update_times);
    println!("--- smoke test results ---");
    for l in &game.smoke_log {
        println!("{l}");
    }
    println!("{}", Game::circumnavigation_test(&game.world));
    let tmp = "smoke_save_test.bin";
    let state = game.save_state();
    let ok = game.world.save(tmp, &state, &[]).is_ok();
    let back = World::read_save(tmp);
    let _ = std::fs::remove_file(tmp);
    match back {
        Some(f) if ok => println!(
            "save/load: wrote {} edits, read back {} edits, seed match {}, player/inventory match {}",
            game.world.edits.len(),
            f.edits.len(),
            f.seed == game.world.seed,
            f.state == state
        ),
        _ => println!("save/load: FAILED"),
    }
    println!(
        "world: {} tiles ({} pentagons) x {} layers = {} blocks",
        planet::TILE_COUNT,
        (0..planet::TILE_COUNT as u32).filter(|&t| game.world.grid.is_pentagon(t)).count(),
        planet::LAYERS,
        planet::TILE_COUNT * planet::LAYERS as usize
    );
    println!("surface radius {:.1} blocks, circumference {:.0} blocks", planet::R_SEA, planet::R_SEA * std::f32::consts::TAU);
    println!(
        "startup {:.0} ms: grid {:.0} ms, worldgen {:.0} ms, initial meshing + upload {:.0} ms",
        t.0, t.1, t.2, t.3
    );
    let (oslabs, wslabs) = renderer.slab_counts();
    println!(
        "chunks with meshes {} / {}, quads {}, chunks drawn last frame {}, draw calls last frame {}, slabs {oslabs}+{wslabs}",
        renderer.loaded_chunks(),
        mesh::chunk_count(&game.world),
        renderer.total_quads,
        renderer.drawn_chunks,
        renderer.draw_calls
    );
    println!("frame time (incl. vsync wait) avg {avg:.2} ms, p95 {p95:.2} ms, frames {}", game.frame_no);
    println!("CPU update+HUD+mob mesh per frame avg {uavg:.2} ms, p95 {up95:.2} ms, max {umax:.2} ms");
    let (eavg, ep95, _) = stats(&game.encode_times);
    let (aavg, ap95, _) = stats(&game.acquire_times);
    let (qavg, qp95, qmax) = stats(&game.drawn_quads_hist);
    let (favg, _, fmax) = stats(&game.fluid_times);
    let (ravg, _, rmax) = stats(&game.remesh_times);
    println!("render: encode+submit avg {eavg:.2} ms (p95 {ep95:.2}), waiting for the next swapchain image avg {aavg:.2} ms (p95 {ap95:.2})");
    println!("drawn quads per frame: avg {:.0}, p95 {:.0}, max {:.0}, last {}", qavg, qp95, qmax, renderer.drawn_quads);
    println!("update breakdown: fluids avg {favg:.3} ms (max {fmax:.2}), remesh avg {ravg:.3} ms (max {rmax:.2})");
    let gpu_times = renderer.read_gpu_times_ms();
    if gpu_times.len() > 20 {
        let (gavg, gp95, gmax) = stats(&gpu_times);
        println!("GPU render pass time: avg {gavg:.2} ms, p95 {gp95:.2} ms, max {gmax:.2} ms (samples {})", gpu_times.len());
    } else {
        println!("GPU render pass time: unavailable (samples {})", gpu_times.len());
    }
    let lstats = renderer.layer_stats();
    for (cy, (cnt, oq, wq)) in lstats.iter().enumerate() {
        println!("  layer cy={cy} (k={}..{}): chunks={cnt}, opaque_quads={oq}, water_quads={wq}", cy * 16, (cy + 1) * 16);
    }
    println!("mobs alive {}, sound: {}", game.mobs.list.len(), game.audio.status);
    if let Some(mb) = rss_mb() {
        let (cur, peak) = footprint_mb();
        println!("resident memory {mb:.0} MB, phys_footprint {cur:.0} MB (peak {peak:.0} MB)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dig_damage_grows_in_stages_and_resets() {
        use mesh::{dig_stage, DIG_STAGES};
        let a: Cell = (10, 50);
        let b: Cell = (11, 50);
        let need = 1.0;
        let dt = 1.0 / 60.0;
        let mut dig: Option<(Cell, f32)> = None;
        let mut stages = Vec::new();
        for _ in 0..59 {
            let p = dig_progress(dig, a, dt, need);
            dig = Some((a, p));
            stages.push(dig_stage(p));
        }
        assert!(stages.windows(2).all(|w| w[0] <= w[1]), "stages went backwards");
        assert_eq!(stages[0], 0);
        assert_eq!(*stages.last().unwrap(), DIG_STAGES - 1);
        let distinct: std::collections::BTreeSet<_> = stages.iter().collect();
        assert_eq!(distinct.len(), DIG_STAGES as usize);
        assert_eq!(dig_stage(0.5), 5);
        // a different block starts over
        let p = dig_progress(dig, b, dt, need);
        assert!(p < 0.02 && dig_stage(p) == 0);
        // releasing the button clears `dig`, and the next press starts over
        assert!(dig_progress(None, a, dt, need) < 0.02);
    }

    #[test]
    fn crack_overlay_covers_the_visible_faces_just_outside_the_block() {
        let mut world = World::flat(Grid::new(), 50);
        let t = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        let mut v = Vec::new();
        // only the top is open: a hexagon top is two quads
        mesh::cell_crack_into(&world, t, 50, 3, &mut v);
        assert_eq!(v.len(), 8);
        let top = planet::radius(51.0);
        assert!(v.iter().all(|q| Vec3::from(q.pos).length() > top));
        assert!(v.iter().all(|q| (q.data & 255) as u8 == mesh::CRACK_ID + 3));
        // open one neighbour and its side face appears too
        world.set_raw(world.grid.neighbors(t)[0], 50, AIR);
        mesh::cell_crack_into(&world, t, 50, 3, &mut v);
        assert_eq!(v.len(), 12);
    }

    /// The crafting screen's two columns and its message line never overlap
    /// each other or the hotbar label, at any window at least 640 wide.
    #[test]
    fn crafting_screen_fits_every_window() {
        let all: Vec<Item> = (1..=14).chain(100..=105).collect();
        let lines: Vec<String> = all.iter().map(|&i| format!("{} x999", craft::item_name(i))).collect();
        for w in (640..=3840).step_by(37) {
            for h in [480, 600, 720, 881, 1080, 1440, 2160] {
                let (w, h) = (w as f32, h as f32);
                let s = text::ui_scale(w, h);
                let lay = craft_layout(w, h);
                let recipe_right = RECIPES
                    .iter()
                    .map(|r| lay.x0 + 11.0 * lay.px + Hud::text_width(&craft::recipe_text(r), lay.px))
                    .fold(0.0, f32::max);
                assert!(recipe_right < lay.ix - 4.0, "{w}x{h}: recipes end at {recipe_right}, inventory starts at {}", lay.ix);
                assert!(lay.x0 + lay.width <= lay.ix, "{w}x{h}: highlight runs into the inventory");
                let ipx = lay.inventory_px(w, &lines);
                let inv_right = lines.iter().map(|l| lay.ix + 10.0 * ipx + Hud::text_width(l, ipx)).fold(0.0, f32::max);
                assert!(inv_right <= w * 0.95, "{w}x{h}: inventory ends at {inv_right}");
                let inv_bottom = lay.y0 + (lines.len() as f32 + 1.0) * 10.0 * ipx;
                assert!(inv_bottom <= lay.bottom + 0.5, "{w}x{h}: inventory runs below the panel");
                let rows_bottom = lay.y0 + RECIPES.len() as f32 * lay.row_h;
                assert!(rows_bottom <= lay.bottom + 0.5, "{w}x{h}: recipes run below the panel");
                // the message line sits below the panel and above the selected-item label
                let label_top = h - 44.0 * s - 14.0 * s - 26.0 * s;
                assert!(lay.msg_y >= lay.bottom && lay.msg_y + 7.0 * 2.0 * s <= label_top, "{w}x{h}: message line overlaps");
                assert!(ipx >= 1.0 && lay.px >= 1.0, "{w}x{h}: text too small ({ipx}, {})", lay.px);
            }
        }
    }
}
