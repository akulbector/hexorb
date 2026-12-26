//! The short smoke run for planet sizes other than Standard: a ground and
//! an orbit picture, a fast straight flight for a minute of game time, then
//! a jump to the far side of the planet once its regions have loaded.

use super::smoke::footprint_mb;
use super::*;

const GROUND_SHOT: u32 = 20;
const ORBIT_ON: u32 = 24;
const ORBIT_SHOT: u32 = 26;
const FLY_START: u32 = 30;
/// One minute of game time.
const FLY_FRAMES: u32 = 3600;
const FLY_END: u32 = FLY_START + FLY_FRAMES;
/// Frames to wait for the far side to load before giving up.
const FAR_WAIT: u32 = 900;
/// Flying height above the sea; fast because flying speeds up with height.
const FLY_ABOVE_SEA: f32 = 32.0;

/// What the size run measures.
#[derive(Default)]
pub(super) struct SizeRun {
    pub on: bool,
    pub done: bool,
    /// picture to take after this frame
    pub shot: Option<String>,
    fly_from: Option<(Instant, u64)>,
    worst_ms: f32,
    sum_ms: f32,
    count_ms: u32,
    most_loaded: usize,
    /// blocks flown, and where the player was last frame
    flown: f32,
    last_dir: Option<Vec3>,
    /// flight frames whose tile was not loaded
    unloaded_frames: u32,
    far_since: Option<u32>,
}

impl Game {
    pub(super) fn size_smoke_input(&self) -> Input {
        let mut i = Input::none();
        if (FLY_START..FLY_END).contains(&self.frame_no) {
            i.forward = 1.0;
            i.sprint = true;
        }
        i
    }

    fn size_name(&self) -> String {
        let f = self.realm.world.spec().freq;
        let size = planet::SIZES.iter().find(|s| s.freq == f).map_or("Unnamed", |s| s.name);
        size.to_lowercase()
    }

    /// One frame of the size run.
    pub(super) fn size_script(&mut self) {
        let n = self.frame_no;
        let name = self.size_name();
        let shot = |s: &str| Some(format!("size_{name}_{s}.png"));
        match n {
            GROUND_SHOT => {
                self.player.pitch = -0.15;
                self.smoke_state.size.shot = shot("ground");
            }
            ORBIT_ON => self.orbit = true,
            ORBIT_SHOT => self.smoke_state.size.shot = shot("orbit"),
            FLY_START => {
                self.orbit = false;
                self.player.flying = true;
                self.player.pitch = 0.0;
                self.player.body.y = self.realm.world.spec().sea_level as f32 + FLY_ABOVE_SEA;
                let made = self.realm.stream.as_ref().map_or(0, |s| s.made);
                self.smoke_state.size.fly_from = Some((Instant::now(), made));
            }
            n if n < FLY_START => {}
            n if n < FLY_END => {
                self.size_flight_frame();
                if n == FLY_START + FLY_FRAMES / 2 {
                    self.player.pitch = -0.25;
                    self.smoke_state.size.shot = shot("flight");
                }
            }
            FLY_END => self.size_flight_results(),
            _ => self.size_far_side(name),
        }
    }

    fn size_flight_frame(&mut self) {
        let last = self.smoke_state.frame_times.last().copied();
        let (spec, dir) = (self.realm.world.spec(), self.player.body.dir);
        let run = &mut self.smoke_state.size;
        if let Some(ms) = last {
            run.worst_ms = run.worst_ms.max(ms);
            run.sum_ms += ms;
            run.count_ms += 1;
        }
        run.flown += run.last_dir.map_or(0.0, |d| spec.blocks_between(d, dir));
        run.last_dir = Some(dir);
        run.most_loaded = run.most_loaded.max(self.realm.world.loaded_count());
        if !self.realm.world.is_loaded(self.player.body.tile) {
            run.unloaded_frames += 1;
        }
        // stay at flying height over hills
        let ground = self.realm.world.surface_height(self.player.body.tile) as f32 + 6.0;
        let fly_y = self.realm.world.spec().sea_level as f32 + FLY_ABOVE_SEA;
        self.player.body.y = self.player.body.y.max(ground).max(fly_y);
    }

    fn size_flight_results(&mut self) {
        let Some((t0, made0)) = self.smoke_state.size.fly_from else { return };
        let secs = t0.elapsed().as_secs_f64();
        let made = self.realm.stream.as_ref().map_or(0, |s| s.made) - made0;
        let (now, peak) = footprint_mb();
        let r = &self.smoke_state.size;
        let mut log = Vec::new();
        log.push(format!("size flight: {:.0} blocks in {FLY_FRAMES} frames ({secs:.1} s real)", r.flown));
        log.push(format!(
            "size flight: regions loaded now {}, most {}, generated {made} ({:.1}/s), frames over unloaded ground {}",
            self.realm.world.loaded_count(),
            r.most_loaded,
            made as f64 / secs.max(1e-3),
            r.unloaded_frames
        ));
        let avg_ms = if r.count_ms > 0 { r.sum_ms / r.count_ms as f32 } else { 0.0 };
        log.push(format!("size flight: avg frame {avg_ms:.2} ms, worst frame {:.1} ms, memory now {now:.0} MB, peak {peak:.0} MB", r.worst_ms));
        self.smoke_state.log.extend(log);
    }

    /// Jump to the far side, wait for it to load and land there.
    fn size_far_side(&mut self, name: String) {
        let n = self.frame_no;
        let Some(since) = self.smoke_state.size.far_since else {
            let far = -first_spawn_dir();
            self.player = Player::new(&self.realm.world, far, self.realm.world.spec().layers as f32 - 8.0);
            self.time = noon_at(far);
            self.player.flying = true;
            self.smoke_state.size.far_since = Some(n);
            return;
        };
        let t = self.player.body.tile;
        let ready = self.realm.world.is_loaded(t) && self.remesh_new.is_empty() && self.realm.stream.as_ref().is_none_or(|s| s.idle());
        if n == since + 1 || !ready && n < since + FAR_WAIT {
            return;
        }
        if self.smoke_state.size.done {
            return;
        }
        if self.player.flying {
            let spot = bfs(&self.realm.world, t, 20_000, |s| self.realm.world.is_loaded(s) && is_dry_land(&self.realm.world, s)).unwrap_or(t);
            self.player = Player::new(&self.realm.world, self.realm.world.grid.center(spot), self.realm.world.surface_height(spot) as f32 + 1.01);
            self.player.pitch = -0.15;
            self.smoke_note(|| format!("far side: loaded after {} frames", n - since));
            return;
        }
        if !self.smoke_state.size.done {
            self.smoke_state.size.shot = Some(format!("size_{name}_far.png"));
            let (_, peak) = footprint_mb();
            self.smoke_note(|| format!("size run done: peak memory {peak:.0} MB"));
            super::smoke::print_light_figures(self);
            self.smoke_state.size.done = true;
        }
    }
}
