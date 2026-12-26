mod actions;
mod blast;
mod rest;
mod shots;
mod drops;
mod entities;
mod app;
mod chunks;
mod frame;
mod gallery;
mod hud;
mod input;
mod inv_ui;
mod lan;
mod overlays;
mod save;
mod smoke;
mod smoke_combat;
mod update;

pub(crate) use app::run;
use crate::{combat, craft, mesh, mobs, planet, player, render, sound, text, world};

use craft::{Icon, Inventory, Item, NOTHING, RECIPES};
use glam::{Mat4, Vec3};
use mesh::{ChunkKey, MeshMode, CHUNKS_Y};
use mobs::{Kind, MobEvent, Mobs};
use planet::{Grid, R_SEA};
use player::{Input, Player};
use render::{Frame, Renderer, Uniforms};
use sound::{Audio, Sfx};
use lan::{RemoteView, Role};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};
use text::Hud;
use winit::keyboard::KeyCode;
use world::{is_fluid, is_lava, is_water, World, AIR};

const SEED: u64 = 20261225;
const THREADS: usize = 4;
const SAVE_PATH: &str = "planet_save.bin";
const DAY_LENGTH: f32 = 480.0;
const ROUTE_FRAMES: u32 = 610;
const SMOKE_FRAMES: u32 = 720;
/// One simulation step. The game always simulates at 60 steps per second,
/// whatever the frame rate.
pub const STEP: f32 = 1.0 / 60.0;
const REMESH_PER_FRAME: usize = 8;
const LAZY_REMESH_PER_FRAME: usize = 2;
const MAX_HEALTH: f32 = 20.0;

type Cell = (u32, i32);

/// A bit of a broken block or of a burst.
struct Particle {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    look: crate::defs::looks::Material,
}

struct Game {
    world: World,
    player: Player,
    mobs: Mobs,
    drops: drops::Drops,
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
    help: bool,
    debug: bool,
    frame_ms: f32,
    target: Option<(Cell, Option<Cell>)>,
    target_mob: Option<usize>,
    mouse_left: bool,
    /// the right button is held, which draws a launcher
    mouse_right: bool,
    /// seconds the held launcher has been drawn
    drawn: f32,
    /// lying in a bed; see rest.rs
    sleeping: bool,
    slept: f32,
    shots: shots::Shots,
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
    recovery: combat::Recovery,
    ambience_timer: f32,
    smoke_log: Vec<String>,
    /// where the combat part of the smoke log starts
    combat_log: usize,
    /// the smoke test has taken its picture of an ember in flight
    ember_shot: bool,
    /// the layer the smoke test's timed crowd stands on
    crowd_y: f32,
    remesh: BTreeSet<ChunkKey>,
    remesh_lazy: BTreeSet<ChunkKey>,
    chunk_mode: Vec<u8>,
    last_detail_dir: Vec3,
    last_detail_y: f32,
    craft_open: bool,
    inv_ui: inv_ui::InvUi,
    cursor: (f32, f32),
    screen: (f32, f32),
    message: (String, f32),
    spawn: (Vec3, f32),
    deaths: u32,
    /// seconds of respawn safety left (see `mobs::SAFE_TIME`)
    safe: f32,
    /// no hostile creatures spawn before this time of a new world
    first_day_end: f32,
    /// the crafting screen closed by itself; take the mouse back
    regrab: bool,
    /// an in-world interaction opened a screen; free the mouse
    ungrab: bool,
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
    smoke_net: Option<lan::SmokeNet>,
    /// never write the save file (tests)
    no_disk: bool,
}

/// How a game starts.
#[derive(Clone, Copy)]
pub struct GameOpts {
    /// scripted smoke run: silent, no save file
    pub smoke: bool,
    /// load planet_save.bin (single player and host)
    pub load_save: bool,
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
    h > planet::SEA_LEVEL && top.def().spawn_on
}

fn find_spawn(world: &World, dir: Vec3) -> (Vec3, f32) {
    let start = world.grid.locate(dir);
    match bfs(world, start, 200_000, |t| is_dry_land(world, t)) {
        Some(t) => (world.grid.centers[t as usize], world.surface_height(t) as f32 + 1.01),
        None => (world.grid.centers[start as usize], planet::LAYERS as f32),
    }
}

/// Time of day that puts the sun overhead at direction `up`.
fn noon_at(up: Vec3) -> f32 {
    up.z.atan2(up.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * DAY_LENGTH
}

impl Game {
    fn new(world: World, opts: GameOpts) -> Game {
        let smoke = opts.smoke;
        let spawn = find_spawn(&world, Vec3::new(0.2, 0.3, 1.0).normalize());
        let player = Player::new(&world, spawn.0, spawn.1);
        let time = if smoke { noon_at(spawn.0) - DAY_LENGTH * 0.04 } else { noon_at(spawn.0) - DAY_LENGTH * 0.12 };
        let mut world = world;
        let mut save = None;
        let mut saved_players = HashMap::new();
        if opts.load_save && !smoke {
            if let Some(f) = World::read_save(SAVE_PATH) {
                if f.seed == world.seed {
                    world.apply_edits(&f.edits);
                    world.kept_sections = f.kept;
                    println!("Loaded save: {} edited blocks", f.edits.len());
                    for (n, st) in f.players {
                        saved_players.insert(n.to_lowercase(), (n, st));
                    }
                    save = Some((f.state, f.entities));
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
            drops: drops::Drops::default(),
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
            help: false,
            debug: false,
            frame_ms: 0.,
            target: None,
            target_mob: None,
            mouse_left: false,
            mouse_right: false,
            drawn: 0.0,
            sleeping: false,
            slept: 0.0,
            shots: shots::Shots::default(),
            pending_place: false,
            pending_attack: false,
            dig: None,
            eye_fluid: None,
            smoke_shot: None,
            dig_shot_done: false,
            attack_cd: 0.0,
            lava_cd: 0.0,
            recovery: combat::Recovery::default(),
            ambience_timer: 0.0,
            smoke_log: Vec::new(),
            combat_log: 0,
            ember_shot: false,
            crowd_y: 0.,
            remesh: BTreeSet::new(),
            remesh_lazy: BTreeSet::new(),
            chunk_mode: vec![0; chunk_count],
            last_detail_dir: Vec3::ZERO,
            last_detail_y: -1000.0,
            craft_open: false,
            inv_ui: inv_ui::InvUi::new(),
            cursor: (0.0, 0.0),
            screen: (1280.0, 720.0),
            message: (String::new(), 0.0),
            spawn,
            deaths: 0,
            safe: 0.0,
            first_day_end: time + DAY_LENGTH,
            regrab: false,
            ungrab: false,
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
            smoke_net: None,
            no_disk: smoke,
        };
        if let Some((st, entities)) = save {
            g.restore_entities(&entities);
            g.apply_save_state(&st, true);
        }
        g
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
        self.inv.hotbar_item(self.hotbar)
    }

    fn say(&mut self, s: impl Into<String>) {
        self.message = (s.into(), 2.0);
    }

    fn sun_dir(&self) -> Vec3 {
        rest::sun_at(self.time)
    }

    fn is_night(&self) -> bool {
        self.player.up().dot(self.sun_dir()) < -0.05
    }

    /// True during the first seconds after a respawn, when mobs ignore the player.
    fn safe_hidden(&self) -> bool {
        self.safe > mobs::SAFE_TIME - mobs::SAFE_HIDDEN
    }

    fn close_craft(&mut self) {
        if self.craft_open {
            self.craft_open = false;
            self.inv_ui.clear();
            self.regrab = true;
        }
    }
}
