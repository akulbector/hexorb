//! Generating the regions near players while the game runs, for planets
//! too big to hold in memory whole.
//!
//! Worker threads generate regions nearest the players first. The game
//! takes finished regions each frame, installs them and drops regions that
//! every player has left far behind.

use super::regiongen::{generate_region, GenCtx};
use super::*;
use crate::planet::RegionGeo;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Regions reaching within this many blocks of a player are loaded.
pub const LOAD_BLOCKS: f32 = 192.0;
/// Regions with no tile within this many blocks of any player are dropped.
pub const UNLOAD_BLOCKS: f32 = 224.0;
/// Most regions loaded at once for each player (430 KB of cells each, plus
/// their meshes).
pub const MAX_LOADED: usize = 220;
/// Worker threads; meshing uses the other two of the game's four.
pub const WORKERS: usize = 2;
/// Regions asked for and not yet installed. Few enough that a request made
/// before the player turned does not hold up nearer regions for long.
const MAX_PENDING: usize = 3 * WORKERS;

type Made = (usize, Region, Arc<RegionGeo>);

/// A region to generate, with the edits it holds.
type Job = (usize, Vec<(Cell, Voxel)>);

/// Generate region `r`, put `edits` in it and light it.
pub fn make_region(ctx: &GenCtx, r: usize, edits: &[(Cell, Voxel)]) -> Made {
    let (mut region, geo) = generate_region(ctx, r);
    let lay = ctx.spec.layers as usize;
    for &(i, v) in edits {
        let (t, k) = ((i / lay as Cell) as u32, (i % lay as Cell) as usize);
        region.cells.set(region::slot(t), k, v);
    }
    super::light::light_region(&mut region, &geo, lay);
    (r, region, geo)
}

/// Middle direction and angular reach of every region of a planet, indexed
/// with 20 face bounding cones so `within` skips far faces.
pub struct RegionMap {
    mids: Vec<Vec3>,
    /// angle from the middle to the farthest tile
    reach: Vec<f32>,
    per_face: usize,
    face_mids: [Vec3; 20],
    face_reach: [f32; 20],
    max_reach: f32,
}

impl RegionMap {
    pub fn new(grid: &Grid) -> RegionMap {
        let per_face = grid.lat.per_face;
        let (mids, reach): (Vec<Vec3>, Vec<f32>) = (0..grid.region_count())
            .map(|r| {
                let (mid, far) = grid.lat.region_extent(r);
                (mid.as_vec3(), far as f32)
            })
            .unzip();
        let max_reach = reach.iter().copied().fold(0.0f32, f32::max);
        let mut face_mids = [Vec3::Y; 20];
        let mut face_reach = [0.0f32; 20];
        for f in 0..20 {
            let fc = grid.lat.face_corners(f);
            let mid = (fc[0] + fc[1] + fc[2]).normalize();
            let far = fc.iter().map(|c| mid.angle_between(*c)).fold(0.0f64, f64::max) as f32;
            face_mids[f] = mid.as_vec3();
            face_reach[f] = far + max_reach + 0.01;
        }
        RegionMap { mids, reach, per_face, face_mids, face_reach, max_reach }
    }

    /// Blocks from the nearest of `dirs` to the nearest tile of region `r`
    /// (at most), less than 0 when inside it: the more, the deeper inside.
    pub fn nearest(&self, spec: &PlanetSpec, r: usize, dirs: &[Vec3]) -> f32 {
        let ang = dirs.iter().map(|d| self.mids[r].angle_between(*d)).fold(f32::MAX, f32::min);
        (ang - self.reach[r]) * spec.r_sea
    }

    /// Regions within `blocks` of any of `dirs`, nearest first.
    pub fn within(&self, spec: &PlanetSpec, dirs: &[Vec3], blocks: f32) -> Vec<usize> {
        let req_ang = spec.angle(blocks);
        let cos = (req_ang + self.max_reach).min(std::f32::consts::PI).cos();
        let mut near: Vec<(f32, usize)> = Vec::new();
        for f in 0..20 {
            let f_cos = (req_ang + self.face_reach[f]).min(std::f32::consts::PI).cos();
            if !dirs.iter().any(|d| self.face_mids[f].dot(*d) >= f_cos) {
                continue;
            }
            let r0 = f * self.per_face;
            let r1 = (r0 + self.per_face).min(self.mids.len());
            for r in r0..r1 {
                if dirs.iter().any(|d| self.mids[r].dot(*d) >= cos) {
                    let dist = self.nearest(spec, r, dirs);
                    if dist <= blocks {
                        near.push((dist, r));
                    }
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().map(|(_, r)| r).collect()
    }
}

/// Worker threads generating regions on request.
pub struct Streamer {
    pub map: RegionMap,
    jobs: Option<Sender<Job>>,
    inbox: Arc<Mutex<Receiver<Job>>>,
    done: Receiver<Made>,
    workers: Vec<std::thread::JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
    pending: HashSet<usize>,
    /// regions generated since the game started
    pub made: u64,
}

impl Streamer {
    pub fn new(world: &World) -> Streamer {
        let ctx = Arc::new(GenCtx::of(world));
        let (jobs, inbox) = channel::<Job>();
        let inbox = Arc::new(Mutex::new(inbox));
        let (outbox, done) = channel::<Made>();
        let stop = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicUsize::new(WORKERS));
        let workers = (0..WORKERS)
            .map(|_| {
                let (ctx, inbox, outbox, stop, active) =
                    (ctx.clone(), inbox.clone(), outbox.clone(), stop.clone(), active.clone());
                std::thread::spawn(move || {
                    crate::game::set_thread_qos(false);
                    while !stop.load(Ordering::Acquire) {
                        let job = inbox.lock().ok().and_then(|rx| rx.recv().ok());
                        let Some((r, edits)) = job else { break };
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        let made = make_region(&ctx, r, &edits);
                        if stop.load(Ordering::Acquire) || outbox.send(made).is_err() {
                            break;
                        }
                    }
                    active.fetch_sub(1, Ordering::Release);
                })
            })
            .collect();
        Streamer {
            map: RegionMap::new(&world.grid),
            jobs: Some(jobs),
            inbox,
            done,
            workers,
            stop,
            active,
            pending: HashSet::new(),
            made: 0,
        }
    }

    /// Tell worker threads to stop after their current region and discard queued work.
    pub fn request_stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.jobs = None;
        if let Ok(rx) = self.inbox.lock() {
            while rx.try_recv().is_ok() {}
        }
    }

    /// Whether stop has already been requested on this streamer.
    pub fn is_stopping(&self) -> bool {
        self.jobs.is_none()
    }

    /// Whether every worker thread has exited.
    pub fn stopped(&self) -> bool {
        self.active.load(Ordering::Acquire) == 0
    }

    /// Ask for the nearest missing regions around `dirs`.
    pub fn request(&mut self, world: &World, dirs: &[Vec3]) {
        if self.pending.len() >= MAX_PENDING {
            return;
        }
        let room = (MAX_LOADED * dirs.len().max(1)).saturating_sub(world.loaded_count() + self.pending.len());
        let want = self.map.within(world.spec(), dirs, LOAD_BLOCKS);
        let take = room.min(MAX_PENDING - self.pending.len());
        let missing: Vec<usize> = want.into_iter().filter(|&r| world.region(r).is_none() && !self.pending.contains(&r)).take(take).collect();
        for r in missing {
            if let Some(jobs) = &self.jobs
                && jobs.send((r, world.region_edits(r))).is_ok()
            {
                self.pending.insert(r);
            }
        }
    }

    /// Whether no region is being generated.
    pub fn idle(&self) -> bool {
        self.pending.is_empty()
    }

    /// Regions finished since the last call, at most `max`.
    pub fn take_done(&mut self, max: usize) -> Vec<Made> {
        let out: Vec<Made> = self.done.try_iter().take(max).collect();
        for (r, ..) in &out {
            self.pending.remove(r);
        }
        self.made += out.len() as u64;
        out
    }

    /// Loaded regions no player is near, farthest first; when more than
    /// `MAX_LOADED` for each player are loaded, also the farthest of the rest.
    pub fn far_regions(&self, world: &World, dirs: &[Vec3]) -> Vec<usize> {
        let spec = world.spec();
        let mut loaded: Vec<(f32, usize)> = world.loaded_regions().map(|r| (self.map.nearest(spec, r, dirs), r)).collect();
        loaded.sort_by(|a, b| b.0.total_cmp(&a.0));
        let over = loaded.len().saturating_sub(MAX_LOADED * dirs.len().max(1));
        loaded.iter().enumerate().filter(|&(i, &(d, _))| i < over || d > UNLOAD_BLOCKS).map(|(_, &(_, r))| r).collect()
    }
}

impl Drop for Streamer {
    fn drop(&mut self) {
        self.request_stop();
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

impl World {
    /// Generate and install the regions within `blocks` of `dirs` now, on
    /// `threads` threads. Used before play starts.
    pub fn load_near(&mut self, map: &RegionMap, dirs: &[Vec3], blocks: f32, threads: usize) {
        let want: Vec<Job> = map.within(self.spec(), dirs, blocks).into_iter().filter(|&r| self.region(r).is_none()).map(|r| (r, self.region_edits(r))).collect();
        let ctx = GenCtx::of(self);
        let per = want.len().div_ceil(threads.max(1)).max(1);
        let made: Vec<Made> = std::thread::scope(|s| {
            let ctx = &ctx;
            let parts: Vec<_> = want.chunks(per).map(|part| s.spawn(move || part.iter().map(|(r, edits)| make_region(ctx, *r, edits)).collect::<Vec<_>>())).collect();
            parts.into_iter().flat_map(|p| p.join().unwrap_or_default()).collect()
        });
        for (r, region, geo) in made {
            self.install_region(r, region, geo);
        }
        self.settle_light();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::PlanetSize;

    fn huge() -> World {
        World::unloaded(Grid::new(PlanetSize::by_name("Huge").unwrap().spec()), 3)
    }

    #[test]
    fn regions_near_a_point_cover_it_and_nearest_comes_first() {
        let w = huge();
        let map = RegionMap::new(&w.grid);
        let dir = Vec3::new(0.3, 0.8, -0.2).normalize();
        let near = map.within(w.spec(), &[dir], LOAD_BLOCKS);
        let here = Grid::region_of(w.grid.locate(dir));
        assert_eq!(near.first(), Some(&here));
        // a disc of 192 blocks holds about 72 regions of 1600 tiles
        assert!((40..160).contains(&near.len()), "{} regions", near.len());
        for t in w.grid.ring(w.grid.locate(dir), 60) {
            assert!(near.contains(&Grid::region_of(t)), "tile {t} 60 steps out is not covered");
        }
    }

    #[test]
    fn streaming_loads_near_regions_and_keeps_the_count_capped() {
        let mut w = huge();
        let mut s = Streamer::new(&w);
        let mut dir = Vec3::new(0.0, 0.0, 1.0);
        let step = glam::Quat::from_rotation_y(w.spec().angle(150.0));
        for _ in 0..12 {
            let dirs = [dir];
            for r in s.far_regions(&w, &dirs) {
                w.unload_region(r);
            }
            s.request(&w, &dirs);
            // generation runs on other threads, so wait by the clock: a
            // busy machine can take far longer than an idle one
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(60) {
                for (r, region, geo) in s.take_done(64) {
                    w.install_region(r, region, geo);
                }
                if s.pending.is_empty() {
                    s.request(&w, &dirs);
                    if s.pending.is_empty() {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(w.loaded_count() <= MAX_LOADED);
            assert!(w.is_loaded(w.grid.locate(dir)));
            dir = step * dir;
        }
        assert!(s.made > 100);
    }
}
