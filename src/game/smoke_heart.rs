//! The Hollowheart part of `--smoke-realm`, run after the rest of it. Go
//! to a sealed gate in Cinderdeep, set a heartkey in each socket and go
//! through the opened gate. In Hollowheart, stand in each biome for a
//! picture, walk a while to time frames, and picture each creature. Then
//! fight the Heartkeeper as a scripted player, with a picture of each
//! phase: arrows while its core is open, a sling stone into the swelling
//! core, the sword while it lies stunned and a tether stone pulled once.
//! After the ending, glide on the sailwing, go home through the way home,
//! save, load again and check that the win and the open gate were kept.

use super::boss::machine::{Attack, Phase};
use super::smoke::footprint_mb;
use super::*;
use crate::defs::biomes::{self, Biome};
use crate::defs::blocks::{GATE_LIGHT, HOME_LIGHT, TETHER_STONE};
use crate::defs::items;
use crate::defs::realms::RealmId;
use crate::defs::shots::Shot;
use world::heart;

const HOLLOW_BIOMES: [Biome; 3] = [biomes::GLOW_LAWNS, biomes::CHIME_SPIRES, biomes::GLASS_FLATS];
/// Frames to wait for a place to load, or a journey to end, before
/// giving up on it.
const LOAD_WAIT: u32 = 900;
/// Frames walked in Hollowheart to time it.
const WALK_FRAMES: u32 = 300;
/// The fight fails if it lasts longer than this many frames.
const FIGHT_FRAMES: u32 = 60 * 300;
/// Frames between the scripted player's shots, and between its swings.
const SHOT_EVERY: u32 = 20;
const SWING_EVERY: u32 = 24;
/// How far from the altar the scripted player stands.
const FIGHT_REACH: f32 = 8.0;
/// Frames glided on the sailwing.
const GLIDE_FRAMES: u32 = 150;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Step {
    #[default]
    Start,
    /// at the first gate's plan in Cinderdeep, waiting for its land
    Gate { since: u32 },
    /// keys set; waiting for the gate to open
    Keys { since: u32 },
    /// going through a gate or the way home to realm `to`
    Through { since: u32, to: RealmId, shot: bool },
    Arrived { since: u32 },
    Biome { n: usize, since: u32, landed: bool },
    Walk { since: u32 },
    /// a creature of `CREATURES` in front of the camera
    Creature { n: usize, since: u32, landed: bool },
    Place { index: usize, since: u32 },
    Keep { since: u32 },
    Fight { since: u32 },
    Ending { since: u32 },
    Victory { since: u32 },
    Glide { since: u32 },
    Home { since: u32 },
    Done,
}

const CREATURES: [Kind; 3] = [Kind::Veilback, Kind::Hushhound, Kind::Bellcrab];

/// Something done on the frame after a picture, so the picture shows the
/// moment before it.
#[derive(Clone, Copy, Debug)]
enum Act {
    Biome(usize),
    ToLawns,
    ToPlace(usize),
    ToKeep,
    ToFight,
    ToGlide,
    SaveAndReload,
}

#[derive(Default)]
pub(super) struct HeartRun {
    step: Step,
    act: Option<Act>,
    /// the picture names of keeper phases already taken
    phases: Vec<&'static str>,
    walk_ms: Vec<f32>,
    fight_ms: Vec<f32>,
    /// the opened gate's centre cell
    gate: Option<Cell>,
    tether_pulled: bool,
    slung: bool,
    glide_from: Option<(Vec3, f32)>,
}

impl HeartRun {
    /// Walking or gliding: forward, and Space held while gliding.
    pub(super) fn input(&self) -> Option<Input> {
        let mut i = Input::none();
        match self.step {
            Step::Walk { .. } => i.forward = 1.0,
            Step::Glide { .. } => {
                i.forward = 1.0;
                i.jump = true;
            }
            _ => return None,
        }
        Some(i)
    }
}

/// The name of the picture of keeper phase `p`, and how many seconds
/// into the phase it is taken.
fn phase_shot(p: Phase) -> Option<(&'static str, f32)> {
    Some(match p {
        Phase::Waking => ("core_keeper_waking.png", 2.0),
        Phase::Hover => ("core_keeper_hover.png", 0.5),
        Phase::Tell(Attack::Volley) => ("core_keeper_tell_volley.png", 1.0),
        Phase::Strike(Attack::Volley) => ("core_keeper_volley.png", 0.5),
        Phase::Tell(Attack::Slam) => ("core_keeper_tell_slam.png", 1.2),
        Phase::Tell(Attack::Wave) => ("core_keeper_tell_wave.png", 0.8),
        Phase::Strike(Attack::Wave) => ("core_keeper_wave.png", 0.5),
        Phase::Stunned => ("core_keeper_stunned.png", 0.8),
        Phase::Shed => ("core_keeper_shed.png", 1.0),
        Phase::Dying => ("core_keeper_dying.png", 1.5),
        _ => return None,
    })
}

impl Game {
    /// One frame of the Hollowheart run; true once it is over.
    pub(super) fn heart_script(&mut self) -> bool {
        if let Some(a) = self.smoke_state.realm.heart.act.take() {
            match a {
                Act::Biome(i) => self.go_to_hollow_biome(i),
                Act::ToLawns => self.go_to_lawns(),
                Act::ToPlace(i) => self.go_to_place(i),
                Act::ToKeep => self.go_to_keep(),
                Act::ToFight => self.stand_to_fight(),
                Act::ToGlide => self.start_glide(),
                Act::SaveAndReload => self.heart_save_and_reload(),
            }
            return false;
        }
        let n = self.frame_no;
        let step = self.smoke_state.realm.heart.step;
        let next = match step {
            Step::Start => Some(self.go_to_gate()),
            Step::Gate { since } => self.gate_step(since),
            Step::Keys { since } => self.keys_step(since),
            Step::Through { since, to, shot } => self.heart_through(since, to, shot),
            Step::Arrived { since } => self.settled(since, 3).then(|| {
                self.heart_shoot_then("core_arrival.png", Act::Biome(0));
                Step::Biome { n: 0, since: n + 1, landed: false }
            }),
            Step::Biome { n: i, since, landed } => self.hollow_biome_step(i, since, landed),
            Step::Walk { since } => self.hollow_walk_step(since),
            Step::Creature { n: i, since, landed } => self.creature_step(i, since, landed),
            Step::Place { index, since } => self.place_step(index, since),
            Step::Keep { since } => self.keep_step(since),
            Step::Fight { since } => self.fight_step(since),
            Step::Ending { since } => self.ending_step(since),
            Step::Victory { since } => self.settled(since, 3).then(|| self.victory_step()),
            Step::Glide { since } => self.glide_step(since),
            Step::Home { since } => self.settled(since, 3).then(|| {
                self.heart_shoot_then("core_home.png", Act::SaveAndReload);
                Step::Done
            }),
            Step::Done => return true,
        };
        if let Some(s) = next {
            self.smoke_state.realm.heart.step = s;
        }
        false
    }

    pub(super) fn shoot(&mut self, name: &str) {
        self.smoke_state.realm.shot = Some(name.into());
    }

    fn heart_shoot_then(&mut self, name: &str, then: Act) {
        self.shoot(name);
        self.smoke_state.realm.heart.act = Some(then);
    }

    pub(super) fn heart_fail(&mut self, why: &str) {
        self.smoke_state.realm.failed = true;
        let why = why.to_string();
        self.smoke_note(|| format!("FAILED: {why}"));
    }

    fn go_to_gate(&mut self) -> Step {
        self.creative = true;
        self.realm.mobs.list.clear();
        let spec = RealmId::CORE.spec(self.surface_freq);
        self.enter_realm(RealmId::CORE, Vec3::Y, spec.layers as f32 - 6.0);
        let [plan, ..] = heart::gate_plans(&self.realm.world.grid.lat, self.realm.world.seed);
        let dir = self.realm.world.grid.center(plan.centre);
        self.enter_realm(RealmId::CORE, dir, spec.layers as f32 - 6.0);
        self.player.flying = true;
        Step::Gate { since: self.frame_no }
    }

    /// The first gate's centre cell, once its land is loaded.
    fn first_gate(&self) -> Option<(heart::GatePlan, Cell)> {
        let [plan, ..] = heart::gate_plans(&self.realm.world.grid.lat, self.realm.world.seed);
        let c = self.heart_cells().find(|c| c.0 == plan.centre)?;
        Some((plan, c))
    }

    /// Picture the sealed gate, then set a heartkey in each socket as a
    /// player standing by it would.
    fn gate_step(&mut self, since: u32) -> Option<Step> {
        let n = self.frame_no;
        let Some((plan, c)) = self.first_gate() else {
            if n > since + LOAD_WAIT {
                self.heart_fail("the first gate never loaded");
                return Some(Step::Done);
            }
            return None;
        };
        if self.smoke_state.realm.shot.is_none() && !self.smoke_state.realm.heart.phases.contains(&"gate") {
            self.view_cell(c, 7.0, 3.0);
            self.smoke_state.realm.heart.phases.push("gate");
            return None;
        }
        if !self.settled(since, 3) {
            return None;
        }
        if self.realm.world.get(c.0, c.1) != GATE_LIGHT && !self.smoke_state.realm.heart.phases.contains(&"sealed") {
            self.smoke_state.realm.heart.phases.push("sealed");
            self.shoot("core_gate_sealed.png");
            return None;
        }
        self.inv.add(items::HEARTKEY, 3);
        let slot = (0..9).find(|&i| self.inv.hotbar_item(i) == items::HEARTKEY).unwrap_or(0);
        let mut set = 0;
        for s in plan.sockets {
            let by = player::Body::new(&self.realm.world, self.realm.world.grid.center(s), c.1 as f32, 0.3, 1.8);
            set += farm::use_in_mode(false, &mut self.realm.world, &mut self.inv, slot, &by, (s, c.1 + 2)) as usize;
        }
        self.smoke_note(|| format!("set {set} heartkeys in the gate at {}/{}", c.0, c.1));
        self.smoke_state.realm.heart.gate = Some(c);
        self.smoke_state.realm.heart.phases.clear();
        Some(Step::Keys { since: n })
    }

    /// Wait for the gate to open, picture it and step into it.
    fn keys_step(&mut self, since: u32) -> Option<Step> {
        let c = self.smoke_state.realm.heart.gate?;
        let open = self.realm.world.get(c.0, c.1) == GATE_LIGHT;
        if !open {
            if self.frame_no > since + 120 {
                self.heart_fail("the gate stayed sealed with three keys set");
                return Some(Step::Done);
            }
            return None;
        }
        if self.frame_no < since + 30 {
            return None;
        }
        if !self.smoke_state.realm.heart.phases.contains(&"open") {
            self.smoke_state.realm.heart.phases.push("open");
            self.shoot("core_gate_open.png");
            return None;
        }
        self.smoke_state.realm.heart.phases.clear();
        let dir = self.realm.world.grid.center(c.0);
        self.player = Player::new(&self.realm.world, dir, c.1 as f32 + 0.01);
        self.player.pitch = -0.2;
        self.well_lock = false;
        Some(Step::Through { since: self.frame_no, to: RealmId::HOLLOW, shot: false })
    }

    /// A journey under way: picture it and note when it is over.
    fn heart_through(&mut self, since: u32, to: RealmId, shot: bool) -> Option<Step> {
        let n = self.frame_no;
        let t = self.travel.as_ref().map(|tr| tr.t);
        if !shot && t.is_some_and(|t| t >= 0.8) {
            self.shoot(if to == RealmId::HOLLOW { "core_travel.png" } else { "core_travel_home.png" });
            return Some(Step::Through { since, to, shot: true });
        }
        let arrived = self.travel.is_none() && self.realm.id == to;
        if !arrived && n < since + LOAD_WAIT {
            return None;
        }
        if !arrived {
            self.heart_fail(&format!("the journey to {} never ended", to.def().name));
            return Some(Step::Done);
        }
        let frames = n - since;
        self.smoke_note(|| format!("journey to {}: {frames} frames", to.def().name));
        Some(if to == RealmId::HOLLOW { Step::Arrived { since: n } } else { Step::Home { since: n } })
    }

    fn go_to_hollow_biome(&mut self, i: usize) {
        let spec = RealmId::HOLLOW.spec(self.surface_freq);
        let seed = RealmId::HOLLOW.seed(self.world_seed);
        let found = world::hollow::find_biome(&spec, seed, HOLLOW_BIOMES[i]);
        if found.is_none() {
            self.heart_fail(&format!("no {} in Hollowheart", HOLLOW_BIOMES[i].name()));
        }
        self.enter_realm(RealmId::HOLLOW, found.unwrap_or(Vec3::Y), spec.layers as f32 - 6.0);
        self.player.flying = true;
    }

    fn hollow_biome_step(&mut self, i: usize, since: u32, landed: bool) -> Option<Step> {
        let n = self.frame_no;
        if !landed {
            let tile = self.player.body.tile;
            if !self.realm.world.is_loaded(tile) && n < since + LOAD_WAIT {
                return None;
            }
            let h = self.realm.world.surface_height(tile) as f32;
            let dir = self.player.up();
            self.player = Player::new(&self.realm.world, dir, h + 1.01);
            // a little up, to show the ground curving up to the Heartlight
            self.player.pitch = 0.12;
            return Some(Step::Biome { n: i, since: n, landed: true });
        }
        if !self.settled(since, 3) {
            return None;
        }
        let here = self.realm.world.biome(self.player.body.tile);
        let wanted = HOLLOW_BIOMES[i];
        self.smoke_note(|| format!("hollow {}: standing in {}", wanted.name(), here.name()));
        let slug = wanted.name().replace(' ', "_").to_lowercase();
        let name = format!("core_biome_{slug}.png");
        if i + 1 < HOLLOW_BIOMES.len() {
            self.heart_shoot_then(&name, Act::Biome(i + 1));
            return Some(Step::Biome { n: i + 1, since: n + 1, landed: false });
        }
        self.shoot(&name);
        self.smoke_state.realm.heart.walk_ms.clear();
        Some(Step::Walk { since: n + 1 })
    }

    fn hollow_walk_step(&mut self, since: u32) -> Option<Step> {
        if let Some(&ms) = self.smoke_state.frame_times.last() {
            self.smoke_state.realm.heart.walk_ms.push(ms);
        }
        if self.frame_no < since + WALK_FRAMES {
            return None;
        }
        let r = &self.smoke_state.realm.heart;
        let avg = r.walk_ms.iter().sum::<f32>() / r.walk_ms.len().max(1) as f32;
        let worst = r.walk_ms.iter().copied().fold(0.0, f32::max);
        let (now, peak) = footprint_mb();
        self.smoke_note(|| format!("hollow walk: avg frame {avg:.2} ms, worst {worst:.1} ms, memory now {now:.0} MB, peak {peak:.0} MB"));
        self.go_to_lawns();
        Some(Step::Creature { n: 0, since: self.frame_no, landed: false })
    }

    /// Fly to the glow lawns, whose mint moss sets off pale and dark hides.
    fn go_to_lawns(&mut self) {
        self.realm.mobs.list.clear();
        let spec = RealmId::HOLLOW.spec(self.surface_freq);
        let lawns = world::hollow::find_biome(&spec, RealmId::HOLLOW.seed(self.world_seed), biomes::GLOW_LAWNS);
        self.enter_realm(RealmId::HOLLOW, lawns.unwrap_or(self.player.up()), spec.layers as f32 - 6.0);
        self.player.flying = true;
    }

    /// Once the lawns are loaded, land and put creature `i` of `CREATURES`
    /// on the ground 3.5 blocks ahead, side on; then picture it.
    fn creature_step(&mut self, i: usize, since: u32, landed: bool) -> Option<Step> {
        let n = self.frame_no;
        if !landed {
            if !self.realm.world.is_loaded(self.player.body.tile) && n < since + LOAD_WAIT {
                return None;
            }
            let w = &self.realm.world;
            let at = self.player.up();
            self.player = Player::new(w, at, w.surface_height(w.grid.locate(at)) as f32 + 1.01);
            self.player.pitch = -0.3;
            let w = &self.realm.world;
            let ahead = (at + self.player.heading * (3.5 / w.spec().r_sea)).normalize();
            let ground = w.surface_height(w.grid.locate(ahead)) as f32 + 1.01;
            let m = self.realm.mobs.spawn(&self.realm.world, CREATURES[i], ahead, ground);
            self.realm.mobs.list[m].state.heading = ahead.cross(self.player.heading).normalize_or(self.player.heading);
            return Some(Step::Creature { n: i, since: n, landed: true });
        }
        if n < since + 3 {
            return None;
        }
        let name = format!("core_{}.png", CREATURES[i].def().name.to_lowercase());
        if i + 1 < CREATURES.len() {
            self.heart_shoot_then(&name, Act::ToLawns);
            return Some(Step::Creature { n: i + 1, since: n + 1, landed: false });
        }
        self.heart_shoot_then(&name, Act::ToPlace(0));
        Some(Step::Place { index: 0, since: n + 1 })
    }

    fn go_to_place(&mut self, i: usize) {
        use world::hollow::places::{FLOOR, PLACES};
        self.realm.mobs.list.clear();
        let w = &self.realm.world;
        let point = |q, r| w.grid.center(PLACES[i].tile(&w.grid.lat, w.seed, q, r));
        let up = point(-6, 12);
        let y = FLOOR as f32 + if i == 0 { 5. } else { 8. };
        let target = point(0, 0) * w.spec().radius(FLOOR as f32 + if i == 0 { 4. } else { 0. });
        self.enter_realm(RealmId::HOLLOW, up, y);
        self.player.flying = true;
        // Aim in the inverted sky seen by the camera.
        let eye = self.player.eye_world(self.realm.world.spec());
        let to = target / target.length_squared() - eye / eye.length_squared();
        let flat = to - up * to.dot(up);
        self.player.heading = flat.normalize_or(self.player.heading);
        self.player.fix_heading();
        self.player.pitch = (-to.dot(up)).atan2(flat.length());
    }

    fn place_step(&mut self, i: usize, since: u32) -> Option<Step> {
        use world::hollow::places::PLACES;
        if !self.settled(since, 25) { return None; }
        let name = format!("core_place_{}.png", PLACES[i].slug);
        let since = self.frame_no + 1;
        if i + 1 < PLACES.len() {
            self.heart_shoot_then(&name, Act::ToPlace(i + 1));
            Some(Step::Place { index: i + 1, since })
        } else {
            self.heart_shoot_then(&name, Act::ToKeep);
            Some(Step::Keep { since })
        }
    }

    fn go_to_keep(&mut self) {
        self.realm.mobs.list.clear();
        let spec = self.realm.world.spec().clone();
        let centre = heart::keep_centre(&self.realm.world.grid.lat, self.realm.world.seed);
        self.enter_realm(RealmId::HOLLOW, self.realm.world.grid.center(centre), spec.layers as f32 - 6.0);
        self.player.flying = true;
    }

    /// Picture the keep with the keeper resting, then stand on its floor.
    fn keep_step(&mut self, since: u32) -> Option<Step> {
        let Some(altar) = self.keep_altar() else {
            if self.frame_no > since + LOAD_WAIT {
                self.heart_fail("the keep never loaded");
                return Some(Step::Done);
            }
            return None;
        };
        if !self.smoke_state.realm.heart.phases.contains(&"keep") {
            self.smoke_state.realm.heart.phases.push("keep");
            // high over the floor, above the height that wakes the keeper
            self.player = Player::new(&self.realm.world, self.fight_spot(altar), altar.1 as f32 + 15.0);
            self.player.flying = true;
            self.face_keeper(altar);
            return None;
        }
        if !self.settled(since, 3) {
            return None;
        }
        self.heart_shoot_then("core_keep.png", Act::ToFight);
        Some(Step::Fight { since: self.frame_no + 1 })
    }

    /// Stand on the keep's floor, which wakes the keeper.
    fn stand_to_fight(&mut self) {
        let Some(altar) = self.keep_altar() else { return };
        self.smoke_state.realm.heart.phases.clear();
        self.smoke_state.realm.heart.fight_ms.clear();
        self.creative = false;
        self.player = Player::new(&self.realm.world, self.fight_spot(altar), altar.1 as f32 + 0.01);
    }

    /// A spot on the floor `FIGHT_REACH` from the altar, towards the way
    /// home, which lies between two tether stones.
    fn fight_spot(&self, altar: Cell) -> Vec3 {
        let w = &self.realm.world;
        let plan = heart::keep_plan(&w.grid.lat, w.seed);
        let centre = w.grid.center(altar.0);
        let to = w.grid.center(plan.home) - centre;
        let toward = (to - centre * to.dot(centre)).normalize_or(planet::tangent_frame(centre).0);
        (centre + toward * (FIGHT_REACH / w.spec().r_sea)).normalize()
    }

    /// Look at the keeper's core from the player's eye.
    fn face_keeper(&mut self, altar: Cell) -> (Vec3, Vec3) {
        let spec = self.realm.world.spec().clone();
        let core = self.realm.boss.core(&spec, altar);
        let eye = self.player.body.world_at(&spec, player::EYE);
        let up = self.player.up();
        let to = core - eye;
        let flat = to - up * to.dot(up);
        self.player.heading = flat.normalize_or(self.player.heading);
        self.player.fix_heading();
        self.player.pitch = to.dot(up).atan2(flat.length());
        (eye, core)
    }

    /// One frame of the scripted fight.
    fn fight_step(&mut self, since: u32) -> Option<Step> {
        let n = self.frame_no;
        let altar = self.keep_altar()?;
        self.player.health = MAX_HEALTH;
        self.realm.mobs.list.clear();
        if let Some(&ms) = self.smoke_state.frame_times.last() {
            self.smoke_state.realm.heart.fight_ms.push(ms);
        }
        let (eye, core) = self.face_keeper(altar);
        let k = self.realm.boss.k;
        if let Some((name, at)) = phase_shot(k.phase)
            && k.t >= at
            && !self.smoke_state.realm.heart.phases.contains(&name)
        {
            self.smoke_state.realm.heart.phases.push(name);
            self.shoot(name);
        }
        let spec = self.realm.world.spec().clone();
        let aim = (core - eye).normalize();
        let from = eye + aim * 0.6;
        let h = &mut self.smoke_state.realm.heart;
        match k.phase {
            // the first volley: a sling stone into the swelling core
            Phase::Tell(Attack::Volley) if !h.slung && k.t > 0.6 => {
                h.slung = true;
                self.realm.shots.fire(&spec, Shot::SlingStone, from, aim, 1.0, shots::Owner::Player(0));
            }
            _ if k.open() && !k.low() && n.is_multiple_of(SHOT_EVERY) => {
                self.realm.shots.fire(&spec, Shot::Arrow, from, aim, 1.0, shots::Owner::Player(0));
            }
            Phase::Stunned if n.is_multiple_of(SWING_EVERY) => {
                self.swing_at_keeper(combat::Blow { damage: 7.0, knockback: 0.0, from: self.player.up() });
            }
            // once in the second stage: pull a tether stone to drag it down
            Phase::Hover if k.stage() == 1 && !h.tether_pulled => {
                h.tether_pulled = true;
                self.pull_tether(altar);
            }
            _ => {}
        }
        if self.realm.boss.k.wins > 0 {
            if self.ending.is_none() {
                self.heart_fail("the keeper fell but the ending did not start");
            }
            let r = &self.smoke_state.realm.heart;
            let avg = r.fight_ms.iter().sum::<f32>() / r.fight_ms.len().max(1) as f32;
            let worst = r.fight_ms.iter().copied().fold(0.0, f32::max);
            let secs = (n - since) as f32 / 60.0;
            let shots = r.phases.len();
            self.smoke_note(|| format!("the keeper fell after {secs:.0} s: avg frame {avg:.2} ms, worst {worst:.1} ms, {shots} phase pictures"));
            return Some(Step::Ending { since: n });
        }
        if n > since + FIGHT_FRAMES {
            self.heart_fail("the scripted fight never ended");
            return Some(Step::Done);
        }
        None
    }

    /// Use the first tether stone, as a player standing by it would.
    fn pull_tether(&mut self, altar: Cell) {
        let plan = heart::keep_plan(&self.realm.world.grid.lat, self.realm.world.seed);
        let t = plan.tethers[0];
        if self.realm.world.get(t, altar.1) != TETHER_STONE {
            return;
        }
        let by = player::Body::new(&self.realm.world, self.realm.world.grid.center(t), altar.1 as f32 + 1.0, 0.3, 1.8);
        let pulled = farm::use_cell(&mut self.realm.world, &mut self.inv, self.hotbar, &by, (t, altar.1));
        self.smoke_note(|| format!("pulled a tether stone: {pulled}"));
    }

    /// Picture the ending twice, then skip the rest of it.
    fn ending_step(&mut self, since: u32) -> Option<Step> {
        let n = self.frame_no;
        if n == since + 150 {
            self.shoot("core_ending.png");
        }
        if n == since + 480 {
            self.shoot("core_ending_late.png");
        }
        if n < since + 490 {
            return None;
        }
        let skipped = self.skip_ending();
        let seen = self.seen_ending.contains("");
        self.smoke_note(|| format!("ending skipped {skipped}, seen once {seen}"));
        if !seen {
            self.heart_fail("the ending was not kept as seen");
        }
        let altar = self.keep_altar()?;
        self.view_cell(altar, 12.0, 4.0);
        Some(Step::Victory { since: n + 1 })
    }

    /// Picture the keep after the win, check the prizes, then glide off
    /// the keep wearing the sailwing.
    fn victory_step(&mut self) -> Step {
        let count = |g: &Game, item| g.realm.drops.list.iter().filter(|d| d.state.stack.item == item).map(|d| d.state.stack.count as usize).sum::<usize>();
        let (trophy, wing) = (count(self, items::KEEPER_TROPHY), count(self, items::SAILWING));
        let plan = heart::keep_plan(&self.realm.world.grid.lat, self.realm.world.seed);
        let altar = self.keep_altar().unwrap_or((plan.centre, 0));
        let home = self.realm.world.get(plan.home, altar.1) == HOME_LIGHT;
        let wins = self.realm.boss.k.wins;
        self.smoke_note(|| format!("prizes: {trophy} trophy, {wing} sailwing, way home open {home}, wins {wins}"));
        if trophy != 1 || wing != 1 || !home || wins != 1 {
            self.heart_fail("the first win's prizes are wrong");
        }
        self.heart_shoot_then("core_victory.png", Act::ToGlide);
        Step::Glide { since: self.frame_no + 1 }
    }

    /// Wear the sailwing and step off high over the keep.
    fn start_glide(&mut self) {
        self.realm.drops.list.clear();
        self.inv.add(items::SAILWING, 1);
        if let Some(i) = (0..craft::SLOTS).find(|&i| self.inv.slot(i).is_some_and(|s| s.item == items::SAILWING)) {
            self.inv.equip(i);
        }
        let w = &self.realm.world;
        let start = w.grid.center(heart::keep_centre(&w.grid.lat, w.seed));
        let y = self.keep_altar().map_or(110.0, |a| a.1 as f32) + 16.0;
        self.player = Player::new(&self.realm.world, start, y);
        self.player.pitch = -0.2;
        self.smoke_state.realm.heart.glide_from = Some((start, y));
    }

    fn glide_step(&mut self, since: u32) -> Option<Step> {
        let n = self.frame_no;
        if n == since + 90 {
            self.shoot("core_glide.png");
        }
        if n < since + GLIDE_FRAMES {
            return None;
        }
        let (from, y0) = self.smoke_state.realm.heart.glide_from?;
        let went = self.realm.world.spec().blocks_between(from, self.player.up());
        let sank = y0 - self.player.body.y;
        let wear = self.inv.slot(craft::armour_slot(craft::ArmourSlot::Body)).map_or(0, |s| s.durability);
        self.smoke_note(|| format!("glided {went:.1} blocks, sank {sank:.1} layers in {:.1} s, sailwing wear left {wear}", GLIDE_FRAMES as f32 / 60.0));
        if went < 2.0 * sank {
            self.heart_fail("the sailwing did not glide");
        }
        // home through the way home the win opened
        let plan = heart::keep_plan(&self.realm.world.grid.lat, self.realm.world.seed);
        let altar = self.keep_altar()?;
        self.player = Player::new(&self.realm.world, self.realm.world.grid.center(plan.home), altar.1 as f32 + 0.01);
        self.well_lock = false;
        Some(Step::Through { since: n, to: RealmId::SURFACE, shot: false })
    }

    /// Save at home, load the world again as a new session does, and
    /// check that the win, the ending and the open gate were kept.
    fn heart_save_and_reload(&mut self) {
        let dir = std::env::temp_dir().join(format!("hexorb-smoke-heart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        self.place = Some(Place { dir: dir.clone(), about: world::About::new("Smoke heart", self.surface_freq, self.world_seed), old_file: None });
        let saved = self.write_place();
        let world = World::generate(Grid::new(planet::PlanetSpec::new(self.surface_freq)), self.world_seed, THREADS);
        self.realm = realm::Realm::new(RealmId::SURFACE, world);
        self.away.clear();
        self.seen_ending.clear();
        match Place::at(dir.clone()) {
            Some(p) => self.open_place(p),
            None => self.heart_fail("the saved world would not open"),
        }
        self.ensure_realm(RealmId::HOLLOW);
        let wins = self.in_realm(RealmId::HOLLOW, |g| g.realm.boss.k.wins).unwrap_or(0);
        let seen = self.seen_ending.contains("");
        let gate = self.smoke_state.realm.heart.gate.is_some_and(|(t, k)| self.wells.get((RealmId::CORE, t, k)).is_some());
        self.smoke_note(|| format!("saved at home ({saved:?}) and loaded again: wins {wins}, ending seen {seen}, gate kept {gate}"));
        if wins != 1 || !seen || !gate {
            self.heart_fail("the win, the ending or the gate was lost on loading");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
