mod bees;
mod beacon;
mod compost;
mod bench;
mod mending;
pub(crate) mod upgrade;
mod books;
mod companions;
mod dials;
mod display;
mod experience;
mod signs;
mod riding;
mod chat;
mod wildlife;
mod festival;
mod stats;
pub(crate) mod rules;
mod palette;
mod calls;
mod carried;
mod kinchest;
mod creative;
mod actions;
mod dig;
mod farm;
mod firering;
mod construct;
mod court;
mod court_save;
mod pedlar;
mod barter;
mod blast;
mod realm;
mod realms;
mod realm_save;
mod raft;
mod cart;
mod hearth;
mod gates;
mod boss;
mod quake;
mod glide;
mod travel;
mod wells;
mod rest;
mod shots;
mod fishing;
mod drops;
mod entities;
mod app;
mod chunks;
mod frame;
mod gallery;
mod goals;
pub(crate) mod tutorial;
mod tutorial_draw;
mod guide;
pub(crate) mod hand;
mod hud;
mod icon_sheet;
mod input;
mod inv_ui;
mod lan;
mod maps;
mod overlays;
mod raid;
mod raid_ai;
mod save;
mod signal;
mod spyglass;
mod storage;
mod storm;
mod smoke;
mod smoke_build;
mod smoke_field;
mod smoke_light;
mod smoke_tutorial;
mod smoke_quake;
mod smoke_realm;
mod smoke_heart;
mod smoke_render;
mod smoke_court;
mod smoke_creative;
mod smoke_biomes;
mod smoke_coarse;
mod smoke_combat;
mod smoke_places;
mod smoke_signal;
mod smoke_size;
mod update;
mod survival;
mod tonics;
mod stream;
mod worlds;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod build_tests;
#[cfg(test)]
mod carried_tests;
pub use worlds::{delete_place, list_worlds, rename_place, Place};

pub(crate) use app::{run, set_thread_qos};
use crate::{coarse, combat, craft, mesh, mobs, planet, player, render, sound, text, world};

use craft::{Model, Inventory, Item, NOTHING, RECIPES};
use glam::{Mat4, Vec3};
use mesh::{ChunkKey, MeshMode};
use mobs::{Kind, MobEvent, Mobs};
use planet::{Grid, PlanetSpec};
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
/// Chunks of newly loaded regions (plus light updates) meshed per frame.
const NEW_REMESH_PER_FRAME: usize = 4;
/// Chunks remeshed per frame because their light changed.
const LIGHT_REMESH_PER_FRAME: usize = 4;
/// CPU budget for background chunk meshing per frame (urgent edits run outside this cap).
const BG_REMESH_BUDGET: Duration = Duration::from_micros(1_400);
const MAX_HEALTH: f32 = 20.0;

type Cell = (u32, i32);

/// Camera view mode, cycled with F5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraView {
    #[default]
    First,
    ThirdBack,
    ThirdFront,
}

impl CameraView {
    pub fn next(self) -> Self {
        match self {
            Self::First => Self::ThirdBack,
            Self::ThirdBack => Self::ThirdFront,
            Self::ThirdFront => Self::First,
        }
    }
}

struct Game {
    /// the realm this game's player is in, with its world and creatures
    realm: realm::Realm,
    /// the other realms opened in this game; see realms.rs
    away: Vec<realm::Realm>,
    /// an away realm is in place of the player's realm for a moment
    visiting: bool,
    /// sound and particles of creatures and blocks in an away realm, which
    /// the player cannot hear or see; swapped in while visiting
    elsewhere: Option<Box<(Audio, crate::particles::Particles)>>,
    /// the world's seed and the surface's size, from which every realm is made
    world_seed: u64,
    surface_freq: usize,
    /// the player changed realm: every chunk on the GPU belongs to the old one
    realm_changed: bool,
    /// every lit well and its partner, in all realms
    wells: wells::Wells,
    /// a journey through a well under way
    travel: Option<travel::Travel>,
    /// the player arrived standing in well light and has not left it yet
    well_lock: bool,
    /// the ember hearth in Cinderdeep was kindled (hearth.rs)
    kindled: bool,
    /// surface Hexfolk court centre tiles seen by a player (shown on wayglass)
    known_courts: BTreeSet<u32>,
    player: Player,
    inv: Inventory,
    audio: Audio,
    keys: HashSet<KeyCode>,
    sprint: input::Sprint,
    fly_shift: input::FlyShift,
    grabbed: bool,
    hotbar: usize,
    time: f32,
    orbit: bool,
    smoke: bool,
    frame_no: u32,
    last: Instant,
    help: bool,
    pause_open: bool,
    pause_sel: usize,
    looks_open: bool,
    pub(crate) player_look: player::PlayerLook,
    pub(crate) camera_view: CameraView,
    rules: rules::Rules,
    rules_page: rules::Page,
    spectator: bool,
    stats: stats::Book,
    fireworks: Vec<festival::Burst>,
    follow: Option<u16>,
    settings_open: bool,
    settings_sel: usize,
    disconnect_sel: Option<usize>,
    debug: bool,
    frame_ms: f32,
    target: Option<(Cell, Option<Cell>)>,
    target_mob: Option<usize>,
    target_raft: Option<u32>,
    target_cart: Option<u32>,
    /// the boss whose body is under the crosshair
    target_boss: Option<quake::BossAim>,
    /// seconds into the ending, while it shows
    ending: Option<f32>,
    /// players who have seen the ending, by lower-case name ("" for this one)
    seen_ending: std::collections::HashSet<String>,
    /// seconds of gliding not yet worn into the sailwing
    glide_secs: f32,
    mouse_left: bool,
    /// the right button is held, which draws a launcher
    mouse_right: bool,
    /// seconds the held launcher has been drawn
    drawn: f32,
    /// the right button reeled in a line and has not been let go yet
    reeled: bool,
    /// the right button just loaded or fired a crank bow and has not been let go yet
    crank_lock: bool,
    /// seconds Space has been held while riding, up to a full jump's charge
    leap_charge: f32,
    /// see riding.rs
    mount_lock: f32,
    /// previous `(cart_id, dir, heading)` while riding a cart, to turn view on bends
    cart_view_ref: Option<(u32, Vec3, Vec3)>,
    /// raid mark level (0..=3) from defeating a roaming raider captain
    raid_omen: u8,
    /// per-player progression goals, saved per world and synced to guests
    goals: goals::GoalState,
    goals_open: bool,
    /// first-day tutorial steps and one-time hints (tutorial.rs)
    tutorial: tutorial::Tutorial,
    /// lying in a bed; see rest.rs
    sleeping: bool,
    slept: f32,
    pending_place: bool,
    pending_attack: bool,
    dig: Option<(Cell, f32)>,
    dig_chip_cd: f32,
    eat_crumb_cd: f32,
    /// smoothed sky/fog tint for the biome the player is in
    sky_tint: Vec3,
    haze_density: f32,
    haze_tint: Vec3,
    /// fluid the camera is under, from the last frame (Some(true) for lava)
    eye_fluid: Option<bool>,
    /// smoothed sprint FOV boost (0..1)
    fov_boost: f32,
    /// how far the farglass has narrowed the view (0..1)
    zoom: f32,
    /// view bob cycle phase (radians) and smoothed amplitude
    bob_phase: f32,
    bob_amp: f32,
    /// first-person swing animation progress (0 = rest, 0..1 = swinging)
    hand_swing: f32,
    attack_cd: f32,
    lava_cd: f32,
    needs: survival::Needs,
    recovery: combat::Recovery,
    ambience_timer: f32,
    remesh: BTreeSet<ChunkKey>,
    remesh_lazy: BTreeSet<ChunkKey>,
    /// drawn chunks whose light changed
    remesh_light: BTreeSet<ChunkKey>,
    /// chunks of regions that just loaded, and of the chunks next to them
    remesh_new: VecDeque<ChunkKey>,
    remesh_new_dirty: bool,
    remesh_new_dir: Vec3,
    chunk_mode: Vec<u8>,
    last_detail_dir: Vec3,
    last_detail_y: f32,
    craft_open: bool,
    inv_ui: inv_ui::InvUi,
    cursor: (f32, f32),
    screen: (f32, f32),
    chat: chat::Chat,
    message: (String, f32),
    /// whether the message on screen says an action failed
    message_failed: bool,
    /// how many times an action failed, so a caller can tell whether the
    /// action it ran failed
    failures: u32,
    /// full-inventory notice already shown since space was last free
    full_notice_shown: bool,
    spawn: (Vec3, f32),
    deaths: u32,
    /// seconds of respawn safety left (see `mobs::SAFE_TIME`)
    safe: f32,
    /// no hostile creatures spawn before this time of a new world
    first_day_end: f32,
    nights: HashMap<String,(u8,bool)>,
    /// the crafting screen closed by itself; take the mouse back
    regrab: bool,
    /// an in-world interaction opened a screen; free the mouse
    ungrab: bool,
    kills: u32,
    smoke_state: smoke::SmokeState,
    hud_buf: Vec<render::HudVertex>,
    mob_buf: Vec<mesh::Vertex>,
    outline_buf: Vec<[f32; 3]>,
    /// dig damage overlay on the block being dug
    crack_buf: Vec<mesh::Vertex>,
    /// first-person arm and held item vertices
    hand_buf: Vec<mesh::Vertex>,
    /// table-driven particle pool (chips, splashes, embers, rain, snow, bursts)
    particles: crate::particles::Particles,
    /// active lightning bolts, sky flash, and delayed thunder
    storm: storm::StormFx,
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
    /// the realm each guest seen before was in, by lower-case name
    saved_realms: HashMap<String, crate::defs::realms::RealmId>,
    smoke_net: Option<lan::SmokeNet>,
    /// the world folder this game saves to; None in tests, smoke runs and on guests
    place: Option<Place>,
    creative: bool,
    settings: crate::settings::GraphicsSettings,
    /// true once every non-sealed chunk of region `r` is on the GPU
    region_meshed: Vec<bool>,
    /// non-sealed chunks of region `r` still waiting to be meshed
    region_pending: HashMap<usize, u8>,
    loaded_ready: coarse::LoadedRegions,
    loaded_dirty: bool,
    coarse_edit_rev: u64,
    /// Reusable per-frame/tick scratch buffers for streaming and host drop pickup.
    stream_dirs: Vec<Vec3>,
    pickup_near: Vec<(f32, u16, usize)>,
    pickup_dirty: Vec<usize>,
    map_scratch: maps::MapScratch,
    /// display blocks near the player that hold something (display.rs)
    shown: display::Shown,
}

/// How a game starts.
#[derive(Clone, Copy)]
pub struct GameOpts {
    /// scripted smoke run: silent, no save file
    pub smoke: bool,
}

/// Breadth-first search from `start` for a tile matching `ok`.
fn bfs(world: &World, start: u32, limit: usize, ok: impl Fn(u32) -> bool) -> Option<u32> {
    // a set, not a bitmap of the planet: the search covers `limit` tiles at most
    let mut seen = std::collections::HashSet::with_capacity(limit.min(1 << 16));
    seen.insert(start);
    let mut queue = VecDeque::with_capacity(256);
    queue.push_back(start);
    while let Some(t) = queue.pop_front() {
        if ok(t) {
            return Some(t);
        }
        if seen.len() > limit {
            break;
        }
        for n in world.grid.neighbors(t) {
            if seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    None
}

fn is_dry_land(world: &World, t: u32) -> bool {
    let h = world.surface_height(t);
    let top = world.get(t, h);
    h > world.spec().sea_level && top.def().spawn_on
}

/// Where a new world puts its first player, before looking for dry land.
pub fn first_spawn_dir() -> Vec3 {
    Vec3::new(0.2, 0.3, 1.0).normalize()
}

fn find_spawn(world: &World, dir: Vec3) -> (Vec3, f32) {
    let start = world.grid.locate(dir);
    match bfs(world, start, 200_000, |t| world.is_loaded(t) && is_dry_land(world, t)) {
        Some(t) => (world.grid.center(t), world.surface_height(t) as f32 + 1.01),
        None => (world.grid.center(start), world.spec().layers as f32),
    }
}

/// Time of day that puts the sun overhead at direction `up`.
fn noon_at(up: Vec3) -> f32 {
    up.z.atan2(up.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * DAY_LENGTH
}

/// Time of day after noon when the sun is just above the horizon at
/// direction `up`, which is later or earlier with latitude.
fn dusk_at(up: Vec3) -> f32 {
    let noon = noon_at(up);
    (0..500).map(|i| noon + DAY_LENGTH * 0.5 * i as f32 / 500.).find(|&t| rest::sun_at(t).dot(up) < 0.03).unwrap_or(noon)
}

impl Game {
    fn new(world: World, opts: GameOpts) -> Game {
        let smoke = opts.smoke;
        let spawn = find_spawn(&world, first_spawn_dir());
        let player = Player::new(&world, spawn.0, spawn.1);
        let time = if smoke { noon_at(spawn.0) - DAY_LENGTH * 0.04 } else { noon_at(spawn.0) - DAY_LENGTH * 0.12 };
        let chunk_count = mesh::chunk_count(&world);
        let region_count = world.grid.region_count();
        let loaded_ready = coarse::LoadedRegions::empty(&world.grid.lat);
        let seed = world.seed;
        let surface_freq = world.spec().freq;
        let mut g = Game {
            realm: realm::Realm::new(crate::defs::realms::RealmId::SURFACE, world),
            away: Vec::new(),
            visiting: false,
            elsewhere: Some(Box::new((Audio::silent(), crate::particles::Particles::new(seed)))),
            world_seed: seed,
            surface_freq,
            realm_changed: false,
            wells: Default::default(),
            travel: None,
            well_lock: false,
            kindled: false,
            known_courts: BTreeSet::new(),
            player,
            inv: Inventory::new(),
            // the audio device opens after startup (see start_audio)
            audio: Audio::silent(),
            keys: HashSet::new(),
            sprint: input::Sprint::default(),
            fly_shift: input::FlyShift::default(),
            grabbed: false,
            hotbar: 0,
            time,
            orbit: false,
            smoke,
            frame_no: 0,
            last: Instant::now(),
            help: false,
            pause_open: false,
            pause_sel: 0,
            looks_open: false,
            player_look: player::PlayerLook::DEFAULT,
            camera_view: CameraView::First,
            stats: Default::default(),
            fireworks: Vec::new(),
            rules: Default::default(), rules_page: Default::default(), spectator: false, follow: None,
            settings_open: false,
            settings_sel: 0,
            disconnect_sel: None,
            debug: false,
            frame_ms: 0.,
            target: None,
            target_mob: None,
            target_raft: None,
            target_cart: None,
            target_boss: None,
            ending: None,
            seen_ending: Default::default(),
            glide_secs: 0.0,
            mouse_left: false,
            mouse_right: false,
            drawn: 0.0,
            reeled: false,
            crank_lock: false,
            leap_charge: 0.0,
            mount_lock: 0.0,
            cart_view_ref: None,
            raid_omen: 0,
            goals: goals::GoalState::default(),
            goals_open: false,
            tutorial: Default::default(),
            sleeping: false,
            slept: 0.0,
            pending_place: false,
            pending_attack: false,
            dig: None,
            dig_chip_cd: 0.0,
            eat_crumb_cd: 0.0,
            sky_tint: Vec3::ONE,
            haze_density: 0.0,
            haze_tint: Vec3::new(0.5, 0.55, 0.52),
            eye_fluid: None,
            fov_boost: 0.0,
            zoom: 0.0,
            bob_phase: 0.0,
            bob_amp: 0.0,
            hand_swing: 0.0,
            attack_cd: 0.0,
            lava_cd: 0.0,
            needs:Default::default(),
            recovery: combat::Recovery::default(),
            ambience_timer: 0.0,
            remesh: BTreeSet::new(),
            remesh_lazy: BTreeSet::new(),
            remesh_light: BTreeSet::new(),
            remesh_new: VecDeque::new(),
            remesh_new_dirty: false,
            remesh_new_dir: Vec3::ZERO,
            chunk_mode: vec![0; chunk_count],
            last_detail_dir: Vec3::ZERO,
            last_detail_y: -1000.0,
            craft_open: false,
            inv_ui: inv_ui::InvUi::new(),
            cursor: (0.0, 0.0),
            screen: (1280.0, 720.0),
            chat: Default::default(),
            message: (String::new(), 0.0),
            message_failed: false,
            failures: 0,
            full_notice_shown: false,
            spawn,
            deaths: 0,
            safe: 0.0,
            first_day_end: time + DAY_LENGTH,
            nights: HashMap::new(),
            regrab: false,
            ungrab: false,
            kills: 0,
            smoke_state: smoke::SmokeState::default(),
            hud_buf: Vec::with_capacity(8192),
            mob_buf: Vec::with_capacity(2048),
            outline_buf: Vec::with_capacity(48),
            crack_buf: Vec::with_capacity(64),
            hand_buf: Vec::with_capacity(256),
            particles: crate::particles::Particles::new(seed),
            storm: storm::StormFx::default(),
            role: Role::Single,
            name: lan::default_name(),
            sim_steps: 0,
            acc: 0.0,
            remotes: Vec::new(),
            target_player: None,
            pvp: false,
            saved_players: HashMap::new(),
            saved_realms: HashMap::new(),
            smoke_net: None,
            place: None,
            creative: false,
            settings: crate::settings::GraphicsSettings::default(),
            region_meshed: vec![false; region_count],
            region_pending: HashMap::new(),
            loaded_ready,
            loaded_dirty: true,
            coarse_edit_rev: 0,
            stream_dirs: Vec::with_capacity(8),
            pickup_near: Vec::with_capacity(8),
            pickup_dirty: Vec::with_capacity(8),
            map_scratch: maps::MapScratch::default(),
            shown: display::Shown::default(),
        };
        g.start_streaming();
        g.realm.world.changed.clear();
        g
    }

    /// Record a line in the smoke test log when running a smoke test.
    pub(super) fn smoke_note(&mut self, msg: impl FnOnce() -> String) {
        if self.smoke {
            self.smoke_state.log.push(msg());
        }
    }

    /// Open the audio device. Done after startup so the stream does not
    /// start while every core is busy building the world.
    fn start_audio(&mut self) {
        if !self.smoke {
            self.audio = Audio::new();
            self.audio.set_volumes(self.settings.volumes());
            println!("{}", self.audio.status);
        }
    }

    fn held(&self) -> Item {
        self.inv.hotbar_item(self.hotbar)
    }

    fn say(&mut self, s: impl Into<String>) {
        self.message = (s.into(), 2.0);
        self.message_failed = false;
    }

    /// Say that an action failed. The next action that works clears it.
    fn say_failed(&mut self, s: impl Into<String>) {
        self.say(s);
        self.message_failed = true;
        self.failures += 1;
    }

    /// An action worked, so a failure still on screen no longer applies.
    fn action_worked(&mut self) {
        if self.message_failed {
            self.message.1 = 0.0;
            self.message_failed = false;
        }
    }

    /// Where the sun is. Under a vault or in a hollow there is none: the
    /// light comes from straight above everywhere, so it is never night
    /// there.
    fn sun_dir(&self) -> Vec3 {
        if !self.realm.id.def().sky.has_sun() {
            return self.player.up();
        }
        rest::sun_at(self.time)
    }

    fn under_vault(&self) -> bool {
        self.realm.id.def().sky == crate::defs::realms::Sky::Vault
    }

    fn is_night(&self) -> bool {
        self.player.up().dot(self.sun_dir()) < -0.05
    }

    /// True during the first seconds after a respawn, when mobs ignore the player.
    fn safe_hidden(&self) -> bool {
        self.safe > mobs::SAFE_TIME - mobs::SAFE_HIDDEN
    }

    pub(super) fn is_paused(&self) -> bool {
        self.pause_open && matches!(self.role, Role::Single)
    }

    pub(super) fn open_pause(&mut self) {
        self.pause_open = true;
        self.pause_sel = 0;
        self.rules_page.open = false;
        self.stats.open=false;
        self.ungrab = true;
        self.pending_attack = false;
        self.pending_place = false;
        self.mouse_left = false;
        self.mouse_right = false;
        self.drawn = 0.0;
        self.sprint = Default::default();
        self.fly_shift = Default::default();
    }

    pub(super) fn close_pause(&mut self) {
        if self.pause_open {
            self.pause_open = false;
            self.settings_open = false;
            self.regrab = true;
        }
    }

    fn close_craft(&mut self) {
        if self.craft_open {
            if self.inv_ui.store.is_some()
                && let Role::Guest(g) = &mut self.role
            {
                g.conn.send(&crate::net::Msg::CloseStore);
            }
            self.craft_open = false;
            self.inv_ui.clear();
            self.regrab = true;
        }
    }
}
