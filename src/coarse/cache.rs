//! Bounded LRU cache and single background worker thread for coarse terrain patches.

use super::build::{build_patch, BuiltPatch};
use super::tree::{
    frustum_planes, patch_dist, patch_in_cap, select_patches_into, use_full_detail, LoadedRegions, PatchBounds, PatchKey, SelectInput,
    SelectScratch, MAX_DEPTH,
};
use super::{CoarseEdits, CoarseStats, CoarseVertex, ViewDistance};
use crate::planet::{Lattice, PlanetSpec};
use crate::world::climate::ClimateGen;
use glam::{Mat4, Vec3, Vec4};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Maximum coarse patches resident in GPU memory at once.
/// `954 * 411 verts * 24 B = 9.4 MB` hard cap on GPU vertex memory (6 x 159-slot u16 slabs).
pub const MAX_CACHED_PATCHES: usize = 954;
/// Maximum GPU uploads applied in one frame so streaming never hitches.
const MAX_UPLOADS_PER_FRAME: usize = 6;
/// Maximum jobs queued to the background worker at once so camera turns stay responsive.
const MAX_IN_FLIGHT: usize = 64;

struct Job {
    key: PatchKey,
    edits: Arc<CoarseEdits>,
}

struct CachedPatch {
    slot: u32,
    index_count: u32,
    last_used: u64,
    edit_rev: u64,
    bounds: PatchBounds,
}

/// One draw item handed to the renderer for the current frame.
#[derive(Clone, Copy, Debug)]
pub struct CoarseDraw {
    pub slot: u32,
    pub index_count: u32,
    pub depth: u8,
}

/// Manages coarse terrain patch selection, LRU caching, and background generation.
pub struct CoarseSystem {
    lat: Arc<Lattice>,
    spec: PlanetSpec,
    seed: u64,
    gen_version: u32,
    edits: Arc<CoarseEdits>,
    cache: HashMap<PatchKey, CachedPatch>,
    free_slots: Vec<u32>,
    next_slot: u32,
    pending: HashSet<PatchKey>,
    prev_splits: HashSet<PatchKey>,
    select_scratch: SelectScratch,
    missing_scratch: Vec<(f32, PatchKey)>,
    jobs: Option<Sender<Job>>,
    done: Receiver<BuiltPatch>,
    worker: Option<std::thread::JoinHandle<()>>,
    tick: u64,
    build_ms_sum: f64,
    build_count: u64,
    pub draw_list: Vec<CoarseDraw>,
    pub stats: CoarseStats,
}

impl CoarseSystem {
    pub fn new(lat: Arc<Lattice>, spec: PlanetSpec, seed: u64, gen_version: u32, edits: Arc<CoarseEdits>) -> Self {
        let (jobs_tx, jobs_rx) = channel::<Job>();
        let (done_tx, done_rx) = channel::<BuiltPatch>();
        let w_lat = lat.clone();
        let w_spec = spec.clone();
        let worker = std::thread::spawn(move || {
            crate::game::set_thread_qos(false);
            let clim = ClimateGen::new(seed, &w_spec);
            while let Ok(job) = jobs_rx.recv() {
                let built = build_patch(job.key, &w_lat, &w_spec, &clim, seed, gen_version, &job.edits);
                if done_tx.send(built).is_err() {
                    break;
                }
            }
        });
        CoarseSystem {
            lat,
            spec,
            seed,
            gen_version,
            edits,
            cache: HashMap::with_capacity(MAX_CACHED_PATCHES),
            free_slots: Vec::new(),
            next_slot: 0,
            pending: HashSet::new(),
            prev_splits: HashSet::new(),
            select_scratch: SelectScratch::default(),
            missing_scratch: Vec::with_capacity(128),
            jobs: Some(jobs_tx),
            done: done_rx,
            worker: Some(worker),
            tick: 1,
            build_ms_sum: 0.0,
            build_count: 0,
            draw_list: Vec::with_capacity(512),
            stats: CoarseStats::default(),
        }
    }

    /// Build the 20 root icosahedron faces and initial visible patches in parallel before frame 0
    /// so the horizon is complete on the very first frame with zero fallback holes.
    pub fn prewarm(
        &mut self,
        eye: Vec3,
        view_distance: ViewDistance,
        loaded: &LoadedRegions,
        threads: usize,
        mut upload: impl FnMut(u32, &[CoarseVertex]),
    ) {
        let mut scratch = SelectScratch::default();
        select_patches_into(
            &SelectInput {
                lat: &self.lat,
                spec: &self.spec,
                eye,
                view_proj: None,
                view_distance,
                orbit: false,
                loaded,
                prev_splits: &self.prev_splits,
            },
            &mut scratch,
        );
        let mut keys: Vec<PatchKey> = Vec::with_capacity(120 + scratch.draw.len());
        // Keep all depth-0 roots and depth-1 patches warm so orbit views have an instant crisp fallback.
        for r in PatchKey::roots() {
            keys.push(r);
            keys.extend_from_slice(&r.children());
        }
        // Also prewarm ancestors of every initial leaf so atomic top-down traversal never stalls.
        for (k, _) in &scratch.draw {
            let mut cur = Some(*k);
            while let Some(p) = cur {
                keys.push(p);
                cur = p.parent();
            }
        }
        keys.sort_unstable();
        keys.dedup();
        keys.truncate(MAX_CACHED_PATCHES);

        let lat = &self.lat;
        let spec = &self.spec;
        let seed = self.seed;
        let gen_version = self.gen_version;
        let edits = &self.edits;
        let per = keys.len().div_ceil(threads.max(1)).max(1);
        let built: Vec<BuiltPatch> = std::thread::scope(|s| {
            let handles: Vec<_> = keys
                .chunks(per)
                .map(|part| {
                    s.spawn(move || {
                        let clim = ClimateGen::new(seed, spec);
                        part.iter().map(|&k| build_patch(k, lat, spec, &clim, seed, gen_version, edits)).collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        for b in built {
            self.install_built(b, &mut upload);
        }
        self.prev_splits = scratch.splits;
    }

    pub fn set_edits(&mut self, edits: Arc<CoarseEdits>) {
        if edits.rev == self.edits.rev {
            return;
        }
        self.edits = edits;
    }

    fn alloc_slot(&mut self) -> Option<u32> {
        if let Some(s) = self.free_slots.pop() {
            return Some(s);
        }
        if (self.next_slot as usize) < MAX_CACHED_PATCHES {
            let s = self.next_slot;
            self.next_slot += 1;
            return Some(s);
        }
        // Evict the oldest non-root patch not touched this frame.
        let victim = self
            .cache
            .iter()
            .filter(|(k, v)| k.depth > 0 && v.last_used < self.tick)
            .min_by_key(|(_, v)| v.last_used)
            .map(|(&k, _)| k)?;
        let old = self.cache.remove(&victim)?;
        Some(old.slot)
    }

    fn install_built(&mut self, b: BuiltPatch, upload: &mut impl FnMut(u32, &[CoarseVertex])) {
        self.build_ms_sum += b.build_ms as f64;
        self.build_count += 1;
        let slot = if let Some(existing) = self.cache.get(&b.key) {
            existing.slot
        } else {
            let Some(s) = self.alloc_slot() else { return };
            s
        };
        upload(slot, &b.verts);
        self.cache.insert(
            b.key,
            CachedPatch {
                slot,
                index_count: b.index_count,
                last_used: self.tick,
                edit_rev: b.edit_rev,
                bounds: b.bounds,
            },
        );
    }

    /// Per-frame update: upload finished patches, run LOD selection, request missing patches,
    /// and populate `self.draw_list` with zero-hole ancestor fallback.
    pub fn update(
        &mut self,
        eye: Vec3,
        view_proj: Mat4,
        view_distance: ViewDistance,
        orbit: bool,
        loaded: &LoadedRegions,
        mut upload: impl FnMut(u32, &[CoarseVertex]),
    ) {
        self.tick += 1;
        let mut uploaded = 0usize;
        while uploaded < MAX_UPLOADS_PER_FRAME {
            let Ok(built) = self.done.try_recv() else { break };
            self.pending.remove(&built.key);
            self.install_built(built, &mut upload);
            uploaded += 1;
        }

        let mut scratch = std::mem::take(&mut self.select_scratch);
        let cap_angle = select_patches_into(
            &SelectInput {
                lat: &self.lat,
                spec: &self.spec,
                eye,
                view_proj: Some(view_proj),
                view_distance,
                orbit,
                loaded,
                prev_splits: &self.prev_splits,
            },
            &mut scratch,
        );
        std::mem::swap(&mut self.prev_splits, &mut scratch.splits);
        let full_detail = use_full_detail(&self.spec, eye.length(), orbit);
        let d_reg = PatchKey::region_depth(&self.lat);
        let planes = frustum_planes(view_proj);
        let cam_dir = eye.normalize_or(Vec3::Y);

        self.draw_list.clear();
        let mut missing = std::mem::take(&mut self.missing_scratch);
        missing.clear();
        let ctx = WalkCtx { eye, cam_dir, cap_angle, planes, full_detail, d_reg, loaded };
        for root in PatchKey::roots() {
            self.emit_atomic(root, &ctx, &mut missing);
        }

        for key in &scratch.prewarm {
            if let Some(entry) = self.cache.get_mut(key) {
                entry.last_used = self.tick;
            } else if !self.pending.contains(key) {
                missing.push((1e6, *key));
            }
        }
        self.select_scratch = scratch;

        // Group draws by GPU slot so the renderer binds each coarse slab at most once per frame.
        self.draw_list.sort_unstable_by_key(|d| d.slot);

        // Request coarsest / nearest missing patches first so parent levels complete before children.
        missing.sort_by(|a, b| a.1.depth.cmp(&b.1.depth).then_with(|| a.0.total_cmp(&b.0)));
        missing.dedup_by_key(|e| e.1);
        if let Some(tx) = &self.jobs {
            for &(_, key) in &missing {
                if self.pending.len() >= MAX_IN_FLIGHT {
                    break;
                }
                if tx.send(Job { key, edits: self.edits.clone() }).is_ok() {
                    self.pending.insert(key);
                }
            }
        }
        self.missing_scratch = missing;

        // Update telemetry.
        let mut tris_by_depth = [0u64; MAX_DEPTH as usize + 1];
        let mut total_tris = 0u64;
        for d in &self.draw_list {
            let tris = (d.index_count / 3) as u64;
            total_tris += tris;
            if (d.depth as usize) < tris_by_depth.len() {
                tris_by_depth[d.depth as usize] += tris;
            }
        }
        self.stats = CoarseStats {
            patches_drawn: self.draw_list.len(),
            patches_cached: self.cache.len(),
            total_tris,
            tris_by_depth,
            avg_build_ms: if self.build_count > 0 { (self.build_ms_sum / self.build_count as f64) as f32 } else { 0.0 },
            total_built: self.build_count,
            pending: self.pending.len(),
            cap_angle,
        };
    }

    #[cfg(test)]
    pub fn cached_count(&self) -> usize {
        self.cache.len()
    }

    pub fn is_idle(&self) -> bool {
        self.pending.is_empty()
    }

    #[cfg(test)]
    pub fn vertex_budget_bytes() -> usize {
        MAX_CACHED_PATCHES * super::build::MAX_PATCH_VERTS * std::mem::size_of::<CoarseVertex>()
    }

    #[cfg(test)]
    pub fn bounds_of(&self, key: PatchKey) -> Option<super::tree::PatchBounds> {
        self.cache.get(&key).map(|c| c.bounds)
    }

    /// Top-down atomic quadtree walk: a parent only descends to its 4 children
    /// once every visible uncovered child is cached, guaranteeing zero holes
    /// and zero ancestor/descendant overlap.
    fn emit_atomic(&mut self, key: PatchKey, ctx: &WalkCtx<'_>, missing: &mut Vec<(f32, PatchKey)>) {
        let b = self.cache.get(&key).map_or_else(|| key.bounds(&self.lat, &self.spec), |e| e.bounds);
        if !patch_in_cap(ctx.cam_dir, ctx.cap_angle, &b) {
            return;
        }
        if ctx.planes.iter().any(|p| p.truncate().dot(b.center) + p.w <= -b.radius) {
            return;
        }
        if ctx.full_detail && key.depth >= ctx.d_reg && ctx.loaded.overlaps(key) {
            return;
        }
        let edit_rev = self.edits.rev;
        let face_edited = !self.edits.faces[key.face as usize].is_empty();
        if let Some(entry) = self.cache.get_mut(&key) {
            entry.last_used = self.tick;
            if entry.edit_rev != edit_rev && face_edited && !self.pending.contains(&key) {
                missing.push((patch_dist(ctx.eye, &b), key));
            }
        }
        if self.prev_splits.contains(&key) {
            let children = key.children();
            let mut all_ready = true;
            for c in children {
                let (cached, cb) = match self.cache.get(&c) {
                    Some(e) => (true, e.bounds),
                    None => (false, c.bounds(&self.lat, &self.spec)),
                };
                let visible = patch_in_cap(ctx.cam_dir, ctx.cap_angle, &cb)
                    && !ctx.planes.iter().any(|p| p.truncate().dot(cb.center) + p.w <= -cb.radius);
                if !visible || (ctx.full_detail && c.depth >= ctx.d_reg && ctx.loaded.overlaps(c)) {
                    continue;
                }
                if !cached {
                    all_ready = false;
                    if !self.pending.contains(&c) {
                        missing.push((patch_dist(ctx.eye, &cb), c));
                    }
                }
            }
            if all_ready {
                for c in children {
                    self.emit_atomic(c, ctx, missing);
                }
                return;
            }
        }
        if let Some(entry) = self.cache.get(&key) {
            self.draw_list.push(CoarseDraw { slot: entry.slot, index_count: entry.index_count, depth: key.depth });
        } else if !self.pending.contains(&key) {
            missing.push((patch_dist(ctx.eye, &b), key));
        }
    }
}

struct WalkCtx<'a> {
    eye: Vec3,
    cam_dir: Vec3,
    cap_angle: f32,
    planes: [Vec4; 5],
    full_detail: bool,
    d_reg: u8,
    loaded: &'a LoadedRegions,
}

impl Drop for CoarseSystem {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
