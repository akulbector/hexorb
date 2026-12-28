//! The short smoke run of the realms (`--smoke-realm`): look at a ruined
//! well, build a well near the spawn point, light it with a bell and go
//! down through it to the core. There, stand in each of its biomes for a
//! picture and walk a while to time frames, go to the ember hearth with
//! the core's creatures round it and kindle it, then go back to the
//! arrival well and up through it to the surface. Last, save in the
//! core, load the world again as a new session would, die there and check
//! that the land at home is loaded and drawn. Then go to Hollowheart and fight
//! its keeper (smoke_heart.rs).

use super::smoke::footprint_mb;
use super::*;
use crate::defs::biomes::{self, Biome};
use crate::defs::blocks::{WELLSTONE, WELL_LIGHT};
use crate::defs::realms::RealmId;

const CORE_BIOMES: [Biome; 4] = [biomes::EMBER_FLATS, biomes::SHARD_GROVE, biomes::ASH_DUNES, biomes::VENT_RIDGES];
/// Frames to wait for a place to load before going on without it.
const LOAD_WAIT: u32 = 900;
/// Frames walked in the core to time it.
const WALK_FRAMES: u32 = 300;
/// Frames spent in the core after loading, so a surface left alone has
/// time to unload if it wrongly would.
const RELOAD_FRAMES: u32 = 60;
/// Seconds into the way down when the picture of the journey is taken.
const TRAVEL_SHOT_AT: f32 = 0.8;

/// What the realm run is doing; `since` is the frame the stage began.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Stage {
    #[default]
    Start,
    Ruin { since: u32 },
    /// a ring of wellstone round `centre`, not lit yet
    Build { since: u32, centre: Cell },
    Light { since: u32, centre: Cell },
    /// going through the well to realm `to`; `shot` once the journey is pictured
    Through { since: u32, to: RealmId, shot: bool },
    Arrived { since: u32 },
    /// going to biome n of `CORE_BIOMES`
    Biome { n: usize, since: u32, landed: bool },
    Walk { since: u32 },
    /// at the ember hearth: cold, then kindled
    Hearth { since: u32, landed: bool },
    Kindled { since: u32 },
    /// back to the arrival well to go home through it
    Return { since: u32 },
    Home { since: u32 },
    /// saved in the core and loaded again; dies once the surface has sat
    /// unused for a while
    Reloaded { since: u32 },
    /// died in the core and woke at home
    Woke { since: u32 },
    /// the Hollowheart run (smoke_heart.rs)
    Heart,
    Done,
}

/// Something done on the frame after a picture, so the picture shows the
/// moment before it.
#[derive(Clone, Copy, Debug)]
enum Act {
    BuildRing(Cell),
    Light(Cell),
    StepIn(Cell),
    CoreBiome(usize),
    ToHearth,
    Kindle,
    ToArrivalWell,
    SaveAndReload,
}

#[derive(Default)]
pub(super) struct RealmRun {
    pub on: bool,
    pub done: bool,
    /// picture to take after this frame
    pub shot: Option<String>,
    stage: Stage,
    act: Option<Act>,
    pub(super) heart: super::smoke_heart::HeartRun,
    /// the Quakeback run, `--smoke-quake`, done instead of the rest
    pub quake: super::smoke_quake::QuakeRun,
    walk_ms: Vec<f32>,
    travel_ms: Vec<f32>,
    peak_core: f64,
    /// a check of the run failed; the run exits with an error
    pub failed: bool,
}

impl Game {
    pub(super) fn realm_smoke_input(&self) -> Input {
        if let Some(i) = self.smoke_state.realm.heart.input() {
            return i;
        }
        let mut i = Input::none();
        if matches!(self.smoke_state.realm.stage, Stage::Walk { .. }) {
            i.forward = 1.0;
        }
        i
    }

    /// The regions round the player are loaded and meshed.
    fn place_ready(&self) -> bool {
        self.realm.world.is_loaded(self.player.body.tile) && self.remesh_new.is_empty() && self.region_pending.is_empty() && self.realm.stream.as_ref().is_none_or(|s| s.idle())
    }

    /// Ready for a picture `wait` frames or more after frame `since`.
    pub(super) fn settled(&self, since: u32, wait: u32) -> bool {
        let n = self.frame_no;
        (self.place_ready() || n > since + LOAD_WAIT) && n >= since + wait
    }

    /// Hover `back` blocks from cell `c` and at least `rise` layers above
    /// it, looking straight at it.
    pub(super) fn view_cell(&mut self, c: Cell, back: f32, rise: f32) {
        let w = &self.realm.world;
        let centre = w.grid.center(c.0);
        let away = planet::tangent_frame(centre).0;
        let pos = (centre + away * (back / w.spec().r_sea)).normalize();
        let ground = w.surface_height(w.grid.locate(pos)) as f32 + 1.0;
        let y = ground.max(c.1 as f32 + rise);
        self.player = Player::new(w, pos, y + 0.01);
        self.player.flying = true;
        let up = self.player.up();
        let to = centre - pos;
        self.player.heading = (to - up * to.dot(up)).normalize_or(away);
        self.player.fix_heading();
        self.player.pitch = (c.1 as f32 + 0.5 - (y + player::EYE)).atan2(back);
    }

    /// One frame of the realm run.
    pub(super) fn realm_script(&mut self) {
        if self.smoke_state.realm.quake.on {
            return self.quake_script();
        }
        if let Some(a) = self.smoke_state.realm.act.take() {
            match a {
                Act::BuildRing(c) => self.build_test_ring(c),
                Act::Light(c) => self.light_test_well(c),
                Act::StepIn(c) => self.step_into(c),
                Act::CoreBiome(i) => self.go_to_core_biome(i),
                Act::ToHearth => self.go_to_hearth(),
                Act::Kindle => self.light_braziers(),
                Act::ToArrivalWell => self.back_to_arrival_well(),
                Act::SaveAndReload => self.save_and_reload(),
            }
            return;
        }
        let n = self.frame_no;
        let stage = self.smoke_state.realm.stage;
        let next = match stage {
            Stage::Start => (n >= 10).then(|| self.go_to_ruin()),
            Stage::Ruin { since } => self.settled(since, 3).then(|| {
                let centre = self.test_ring_site();
                self.shoot_then("realm_ruin.png", Act::BuildRing(centre));
                Stage::Build { since: n + 1, centre }
            }),
            Stage::Build { since, centre } => self.settled(since, 3).then(|| {
                self.shoot_then("realm_well_unlit.png", Act::Light(centre));
                Stage::Light { since: n + 1, centre }
            }),
            Stage::Light { since, centre } => (n >= since + 30).then(|| {
                self.shoot_then("realm_well_lit.png", Act::StepIn(centre));
                Stage::Through { since: n + 1, to: RealmId::CORE, shot: false }
            }),
            Stage::Through { since, to, shot } => self.through_step(since, to, shot),
            Stage::Arrived { since } => self.settled(since, 3).then(|| {
                let (_, peak) = footprint_mb();
                self.smoke_note(|| format!("arrival: peak memory {peak:.0} MB"));
                self.shoot_then("realm_arrival.png", Act::CoreBiome(0));
                Stage::Biome { n: 0, since: n + 1, landed: false }
            }),
            Stage::Biome { n: i, since, landed } => self.realm_biome_step(i, since, landed),
            Stage::Walk { since } => {
                if let Some(&ms) = self.smoke_state.frame_times.last() {
                    self.smoke_state.realm.walk_ms.push(ms);
                }
                (n >= since + WALK_FRAMES).then(|| {
                    self.realm_walk_results();
                    self.smoke_state.realm.act = Some(Act::ToHearth);
                    Stage::Hearth { since: n + 1, landed: false }
                })
            }
            Stage::Hearth { since, landed } => self.hearth_step(since, landed),
            Stage::Kindled { since } => (self.kindled && self.settled(since, 3) || n > since + LOAD_WAIT).then(|| {
                self.realm.mobs.list.clear();
                let kindled = self.kindled;
                self.smoke_note(|| format!("hearth kindled {kindled}"));
                self.shoot_then("realm_hearth_kindled.png", Act::ToArrivalWell);
                Stage::Return { since: n + 1 }
            }),
            Stage::Return { since } => self.return_step(since),
            Stage::Home { since } => self.settled(since, 3).then(|| self.home_step()),
            Stage::Reloaded { since } => (n >= since + RELOAD_FRAMES).then(|| {
                self.creative = false;
                self.safe = 0.0;
                self.player.flying = false;
                self.player.health = 0.0;
                Stage::Woke { since: n + 1 }
            }),
            Stage::Woke { since } => self.settled(since, 3).then(|| self.woke_step()),
            Stage::Heart => self.heart_script().then(|| self.realm_run_done()),
            Stage::Done => None,
        };
        if let Some(s) = next {
            self.smoke_state.realm.stage = s;
        }
    }

    /// Take picture `name` after this frame and do `then` on the next.
    fn shoot_then(&mut self, name: &str, then: Act) {
        self.smoke_state.realm.shot = Some(name.into());
        self.smoke_state.realm.act = Some(then);
    }

    /// Stand by the nearest ruined well on the surface.
    fn go_to_ruin(&mut self) -> Stage {
        let n = self.frame_no;
        match self.nearest_well() {
            Some(dir) => {
                let t = self.realm.world.grid.locate(dir);
                let k = self.realm.world.region(Grid::region_of(t)).and_then(|r| r.ruins.iter().find(|c| c.0 == t)).map_or(self.realm.world.surface_height(t), |c| c.1);
                self.view_cell((t, k), 6.0, 3.0);
                self.smoke_note(|| format!("ruined well at tile {t}"));
            }
            None => self.smoke_note(|| "no ruined well in the loaded land".into()),
        }
        Stage::Ruin { since: n }
    }

    /// Level ground near the spawn point for the run's well.
    fn test_ring_site(&self) -> Cell {
        let w = &self.realm.world;
        let ahead = (self.spawn.0 + planet::tangent_frame(self.spawn.0).1 * (12.0 / w.spec().r_sea)).normalize();
        wells::site_near(w, ahead)
    }

    /// A ring of wellstone round `centre`, not lit.
    fn build_test_ring(&mut self, (t, k): Cell) {
        let w = &self.realm.world;
        let cells: Vec<(u32, i32, world::Voxel)> = wells::well_cells(w, (t, k)).into_iter().map(|(c, l, v)| (c, l, if v.block() == WELL_LIGHT { AIR.into() } else { v })).collect();
        for (c, l, b) in cells {
            self.change_block(c, l, b);
        }
        self.view_cell((t, k), 5.0, 7.0);
        let stones = self.realm.world.grid.neighbors(t).into_iter().filter(|&c| self.realm.world.get(c, k) == WELLSTONE).count();
        self.smoke_note(|| format!("built a ring of {stones} wellstone round {t}/{k}"));
    }

    /// Ring a bell at the ring round `centre`, as a player would.
    fn light_test_well(&mut self, centre: Cell) {
        self.inv.add(craft::DELVING_BELL, 1);
        if let Some(slot) = (0..9).find(|&i| self.inv.hotbar_item(i) == craft::DELVING_BELL) {
            self.hotbar = slot;
        }
        self.target = Some(((centre.0, centre.1 - 1), None));
        let lit = self.ring_bell() && self.realm.world.get(centre.0, centre.1) == WELL_LIGHT;
        self.smoke_note(|| format!("rang the bell: well lit {lit}"));
    }

    /// Put the player in the well light at `centre`, which sends them off.
    fn step_into(&mut self, centre: Cell) {
        let dir = self.realm.world.grid.center(centre.0);
        self.player = Player::new(&self.realm.world, dir, centre.1 as f32 + 0.01);
        self.player.pitch = -0.2;
        self.well_lock = false;
        self.smoke_state.realm.travel_ms.clear();
    }

    /// A journey to realm `to` under way: picture it, time its frames, and
    /// note when it is over.
    fn through_step(&mut self, since: u32, to: RealmId, shot: bool) -> Option<Stage> {
        let n = self.frame_no;
        if let Some(&ms) = self.smoke_state.frame_times.last() {
            self.smoke_state.realm.travel_ms.push(ms);
        }
        let t = self.travel.as_ref().map(|tr| tr.t);
        if !shot && t.is_some_and(|t| t >= TRAVEL_SHOT_AT) {
            let name = if to == RealmId::CORE { "realm_travel.png" } else { "realm_travel_home.png" };
            self.smoke_state.realm.shot = Some(name.into());
            return Some(Stage::Through { since, to, shot: true });
        }
        let arrived = self.travel.is_none() && self.realm.id == to;
        if !arrived && n < since + LOAD_WAIT {
            return None;
        }
        let ms = &self.smoke_state.realm.travel_ms;
        let worst = ms.iter().copied().fold(0.0, f32::max);
        let frames = ms.len();
        self.smoke_note(|| format!("journey to {}: {frames} frames, worst frame {worst:.1} ms, arrived {arrived}", to.def().name));
        self.player.pitch = -0.3;
        Some(if to == RealmId::CORE { Stage::Arrived { since: n } } else { Stage::Home { since: n } })
    }

    fn go_to_core_biome(&mut self, i: usize) {
        let spec = RealmId::CORE.spec(self.surface_freq);
        let seed = RealmId::CORE.seed(self.world_seed);
        let dir = crate::world::core::find_biome(&spec, seed, CORE_BIOMES[i]).unwrap_or(self.player.up());
        self.enter_realm(RealmId::CORE, dir, spec.layers as f32 - 6.0);
        self.player.flying = true;
    }

    fn realm_biome_step(&mut self, i: usize, since: u32, landed: bool) -> Option<Stage> {
        let n = self.frame_no;
        if !landed {
            let tile = self.player.body.tile;
            if !self.realm.world.is_loaded(tile) && n < since + LOAD_WAIT {
                return None;
            }
            let h = self.realm.world.surface_height(tile) as f32;
            let dir = self.player.up();
            self.player = Player::new(&self.realm.world, dir, h + 1.01);
            self.player.pitch = -0.32;
            self.smoke_note(|| format!("core {}: loaded after {} frames", CORE_BIOMES[i].name(), n - since));
            return Some(Stage::Biome { n: i, since: n, landed: true });
        }
        if !self.settled(since, 3) {
            return None;
        }
        let slug = CORE_BIOMES[i].name().replace(' ', "_").to_lowercase();
        let (_, peak) = footprint_mb();
        self.smoke_state.realm.peak_core = self.smoke_state.realm.peak_core.max(peak);
        let name = format!("realm_biome_{slug}.png");
        if i + 1 < CORE_BIOMES.len() {
            self.shoot_then(&name, Act::CoreBiome(i + 1));
            return Some(Stage::Biome { n: i + 1, since: n + 1, landed: false });
        }
        self.smoke_state.realm.shot = Some(name);
        Some(Stage::Walk { since: n + 1 })
    }

    fn realm_walk_results(&mut self) {
        let r = &self.smoke_state.realm;
        let avg = r.walk_ms.iter().sum::<f32>() / r.walk_ms.len().max(1) as f32;
        let worst = r.walk_ms.iter().copied().fold(0.0, f32::max);
        let (now, peak) = footprint_mb();
        let loaded = self.realm.world.loaded_count();
        let biomes_peak = r.peak_core;
        self.smoke_note(|| format!("core walk: avg frame {avg:.2} ms, worst {worst:.1} ms, {loaded} regions loaded, memory now {now:.0} MB, peak {peak:.0} MB ({biomes_peak:.0} MB by the last biome)"));
    }

    /// The ember hearth's cell, if its region is loaded.
    fn hearth_cell(&self) -> Option<Cell> {
        let w = &self.realm.world;
        let plan = world::structures::hearth_plan(&w.grid.lat, w.seed);
        w.region(Grid::region_of(plan.centre)).and_then(|r| r.hearth.iter().copied().find(|c| c.0 == plan.centre))
    }

    fn go_to_hearth(&mut self) {
        if let Some(dir) = self.hearth_dir() {
            self.enter_realm(RealmId::CORE, dir, self.realm.world.spec().layers as f32 - 6.0);
            self.player.flying = true;
        }
    }

    /// Wait for the hearth's land, then picture it cold with one of each
    /// core creature in front of it.
    fn hearth_step(&mut self, since: u32, landed: bool) -> Option<Stage> {
        let n = self.frame_no;
        if !landed {
            let c = self.hearth_cell()?;
            self.view_cell(c, 10.0, 4.0);
            return Some(Stage::Hearth { since: n, landed: true });
        }
        if !self.settled(since, 3) {
            return None;
        }
        let c = self.hearth_cell()?;
        let w = &self.realm.world;
        let (centre, eye) = (w.grid.center(c.0), self.player.up());
        // on the hearth's floor, in a row in front of it, facing the eye
        let front = mobs::toward(centre, eye);
        let side = front.cross(centre);
        let r = w.spec().r_sea;
        for (i, kind) in [Kind::Ashwader, Kind::SlagRam, Kind::Shardshell, Kind::Cindermite].into_iter().enumerate() {
            let along = (i as f32 - 1.5) * 1.25;
            let dir = (centre + front * (1.4 / r) + side * (along / r)).normalize();
            let m = self.realm.mobs.spawn(&self.realm.world, kind, dir, c.1 as f32 + 0.01);
            self.realm.mobs.list[m].state.heading = mobs::toward(dir, eye);
        }
        self.shoot_then("realm_hearth_cold.png", Act::Kindle);
        Some(Stage::Kindled { since: n + 1 })
    }

    /// Light the three braziers with cinders, standing by each in turn.
    fn light_braziers(&mut self) {
        let Some(c) = self.hearth_cell() else { return };
        let w = &self.realm.world;
        let braziers: Vec<Cell> = w.loaded_regions().flat_map(|r| w.region(r).into_iter().flat_map(|reg| reg.hearth.iter().copied())).filter(|&b| b != c).collect();
        self.inv.add(craft::CINDER, 3);
        let slot = (0..9).find(|&i| self.inv.hotbar_item(i) == craft::CINDER).unwrap_or(0);
        let mut lit = 0;
        for b in braziers {
            let by = player::Body::new(&self.realm.world, self.realm.world.grid.center(b.0), b.1 as f32 + 1.0, 0.3, 1.8);
            lit += farm::use_cell(&mut self.realm.world, &mut self.inv, slot, &by, b) as usize;
        }
        self.smoke_note(|| format!("lit {lit} braziers"));
    }

    /// Fly to the core end of the well the run came down, to go back up.
    fn back_to_arrival_well(&mut self) {
        let well = self.wells.list.iter().find(|w| w.at.0 == RealmId::CORE).map(|w| w.at);
        if let Some((_, t, k)) = well {
            let dir = self.realm.world.grid.center(t);
            self.enter_realm(RealmId::CORE, dir, k as f32 + 0.01);
            self.player.flying = true;
            self.well_lock = false;
        }
    }

    /// Waiting at the core well for its land to load and the journey home
    /// to start.
    fn return_step(&mut self, since: u32) -> Option<Stage> {
        if self.travel.is_some() {
            self.smoke_state.realm.travel_ms.clear();
            return Some(Stage::Through { since: self.frame_no, to: RealmId::SURFACE, shot: false });
        }
        (self.frame_no > since + LOAD_WAIT).then(|| {
            self.smoke_note(|| "the core well never sent the player home".into());
            Stage::Home { since: self.frame_no }
        })
    }

    /// Home on the surface: a picture, then save in the core and load again.
    fn home_step(&mut self) -> Stage {
        let (_, peak) = footprint_mb();
        let realm = self.realm.id.def().name;
        self.smoke_note(|| format!("home: in {realm}, peak memory {peak:.0} MB"));
        self.shoot_then("realm_home.png", Act::SaveAndReload);
        Stage::Reloaded { since: self.frame_no + 1 }
    }

    fn reload_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("hexorb-smoke-realm-{}", std::process::id()))
    }

    /// Stand in the core and save there, then load the world again as a
    /// new session does: a freshly made surface with the save on top.
    fn save_and_reload(&mut self) {
        let dir = Self::reload_dir();
        let _ = std::fs::remove_dir_all(&dir);
        let up = self.player.up();
        let top = RealmId::CORE.spec(self.surface_freq).layers as f32 - 6.0;
        self.enter_realm(RealmId::CORE, up, top);
        self.player.flying = true;
        self.place = Some(Place { dir: dir.clone(), about: world::About::new("Smoke realm", self.surface_freq, self.world_seed), old_file: None });
        let saved = self.write_place();
        let world = World::generate(Grid::new(planet::PlanetSpec::new(self.surface_freq)), self.world_seed, THREADS);
        self.realm = realm::Realm::new(RealmId::SURFACE, world);
        self.away.clear();
        match Place::at(dir) {
            Some(p) => self.open_place(p),
            None => self.smoke_state.realm.failed = true,
        }
        let realm = self.realm.id.def().name;
        self.smoke_note(|| format!("saved in the core ({saved:?}) and loaded again: in {realm}"));
    }

    /// Woke at home after dying in the core of a loaded save: the ground
    /// under the player must be loaded and drawn.
    fn woke_step(&mut self) -> Stage {
        let t = self.player.body.tile;
        let r = Grid::region_of(t);
        let home = self.realm.id == RealmId::SURFACE;
        let loaded = self.realm.world.is_loaded(t);
        let drawn = self.region_meshed.get(r).copied().unwrap_or(false);
        let biome = self.realm.world.biome(t).name();
        let ok = home && loaded && drawn;
        self.smoke_state.realm.failed |= !ok;
        self.smoke_note(|| format!("died in the core after loading: home {home}, ground loaded {loaded}, drawn {drawn}, biome {biome}"));
        self.smoke_state.realm.shot = Some("realm_death_home.png".into());
        let _ = std::fs::remove_dir_all(Self::reload_dir());
        Stage::Heart
    }

    fn realm_run_done(&mut self) -> Stage {
        let (_, peak) = footprint_mb();
        let failed = self.smoke_state.realm.failed;
        self.smoke_note(|| format!("realm run done: peak memory {peak:.0} MB, failed {failed}"));
        self.smoke_state.realm.done = true;
        Stage::Done
    }
}
