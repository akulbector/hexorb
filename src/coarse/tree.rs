//! Spherical triangular quadtree on the 20 icosahedron faces, horizon
//! visible-cap culling, and priority-bounded LOD level selection.

use super::ViewDistance;
use crate::planet::{Lattice, PlanetSpec};
use glam::{Mat4, Vec3, Vec4};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

/// Maximum depth supported in the triangular quadtree (2^10 = 1024 segments/face).
pub const MAX_DEPTH: u8 = 10;

/// Altitude above sea level (in blocks) where streaming planets switch from
/// full-detail + coarse to pure coarse terrain all the way to orbit.
pub const FULL_DETAIL_MAX_ALT: f32 = 320.0;

/// Pre-warm coarse patches underneath the player once climbing past this altitude.
pub const PREWARM_ALT: f32 = 240.0;

/// A triangular patch on one of the 20 icosahedron faces.
///
/// At `depth`, each face edge is split into `side = 1 << depth` segments:
/// - `!down` (UP): corners `(ui, uj)`, `(ui + 1, uj)`, `(ui, uj + 1)`, with `ui + uj < side`.
/// - `down` (DOWN): corners `(ui + 1, uj + 1)`, `(ui, uj + 1)`, `(ui + 1, uj)`, with `ui + uj + 2 <= side`.
///
/// Both orientations are counter-clockwise when viewed from outside the sphere.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct PatchKey {
    pub face: u8,
    pub depth: u8,
    pub ui: u16,
    pub uj: u16,
    pub down: bool,
}

/// Geometric bounds of a coarse patch on the sphere.
#[derive(Clone, Copy, Debug)]
pub struct PatchBounds {
    pub dir: Vec3,
    pub ang_r: f32,
    pub center: Vec3,
    pub radius: f32,
    pub edge_blocks: f32,
}

impl PatchKey {
    pub fn roots() -> [PatchKey; 20] {
        std::array::from_fn(|f| PatchKey { face: f as u8, depth: 0, ui: 0, uj: 0, down: false })
    }

    pub fn children(self) -> [PatchKey; 4] {
        let d = self.depth + 1;
        let (i2, j2) = (self.ui * 2, self.uj * 2);
        if !self.down {
            [
                PatchKey { face: self.face, depth: d, ui: i2, uj: j2, down: false },
                PatchKey { face: self.face, depth: d, ui: i2 + 1, uj: j2, down: false },
                PatchKey { face: self.face, depth: d, ui: i2, uj: j2 + 1, down: false },
                PatchKey { face: self.face, depth: d, ui: i2, uj: j2, down: true },
            ]
        } else {
            [
                PatchKey { face: self.face, depth: d, ui: i2 + 1, uj: j2 + 1, down: true },
                PatchKey { face: self.face, depth: d, ui: i2, uj: j2 + 1, down: true },
                PatchKey { face: self.face, depth: d, ui: i2 + 1, uj: j2, down: true },
                PatchKey { face: self.face, depth: d, ui: i2 + 1, uj: j2 + 1, down: false },
            ]
        }
    }

    pub fn parent(self) -> Option<PatchKey> {
        if self.depth == 0 {
            return None;
        }
        let d = self.depth - 1;
        let pi = self.ui / 2;
        let pj = self.uj / 2;
        let (ri, rj) = (self.ui % 2, self.uj % 2);
        // Check which parent orientation produced this child.
        let p_down = if self.down {
            // DOWN child of UP has (ri, rj) == (0, 0); DOWN children of DOWN have (1,1), (0,1), (1,0).
            !(ri == 0 && rj == 0)
        } else {
            // UP child of DOWN has (ri, rj) == (1, 1); UP children of UP have (0,0), (1,0), (0,1).
            ri == 1 && rj == 1
        };
        Some(PatchKey { face: self.face, depth: d, ui: pi, uj: pj, down: p_down })
    }

    /// The three corners of this patch in face `(i, j)` coordinates scaled to `0..=(1 << depth)`.
    pub fn corner_coords(self) -> [(u32, u32); 3] {
        let (i, j) = (self.ui as u32, self.uj as u32);
        if !self.down {
            [(i, j), (i + 1, j), (i, j + 1)]
        } else {
            [(i + 1, j + 1), (i, j + 1), (i + 1, j)]
        }
    }

    /// Region-level depth where each triangle lies completely inside one `Lattice` region.
    pub fn region_depth(lat: &Lattice) -> u8 {
        lat.m.trailing_zeros() as u8
    }

    /// If `self.depth >= region_depth(lat)`, returns the single owning region index.
    #[cfg(test)]
    pub fn region(self, lat: &Lattice) -> Option<usize> {
        let d_reg = Self::region_depth(lat);
        if self.depth < d_reg {
            return None;
        }
        let shift = (self.depth - d_reg) as u32;
        let bi = (self.ui as usize) >> shift;
        let bj = (self.uj as usize) >> shift;
        if bi + bj >= lat.m {
            return None;
        }
        let tri = bi * lat.m - bi * bi.saturating_sub(1) / 2 + bj;
        Some(self.face as usize * lat.per_face + tri)
    }

    /// True if any region-level descendant of this patch belongs to region block `(bi, bj)` on `self.face`.
    pub fn overlaps_region_block(self, d_reg: u8, bi: usize, bj: usize) -> bool {
        if self.depth >= d_reg {
            let shift = (self.depth - d_reg) as u32;
            return ((self.ui as usize) >> shift) == bi && ((self.uj as usize) >> shift) == bj;
        }
        let scale = 1usize << (d_reg - self.depth);
        let bi0 = self.ui as usize * scale;
        let bj0 = self.uj as usize * scale;
        if bi < bi0 || bj < bj0 || bi >= bi0 + scale || bj >= bj0 + scale {
            return false;
        }
        let di = bi - bi0;
        let dj = bj - bj0;
        if !self.down {
            di + dj < scale
        } else {
            di + dj + 1 >= scale
        }
    }

    /// Compute unit-sphere corners and conservative 3D bounds for this patch.
    pub fn bounds(self, lat: &Lattice, spec: &PlanetSpec) -> PatchBounds {
        let fc = lat.face_corners(self.face as usize);
        let side = (1u32 << self.depth) as f64;
        let inv = 1.0 / side;
        let cc = self.corner_coords();
        let corners: [_; 3] = std::array::from_fn(|k| {
            let (ci, cj) = (cc[k].0 as f64, cc[k].1 as f64);
            let w0 = (side - ci - cj) * inv;
            let w1 = ci * inv;
            let w2 = cj * inv;
            (fc[0] * w0 + fc[1] * w1 + fc[2] * w2).normalize()
        });
        let mid_d = (corners[0] + corners[1] + corners[2]).normalize();
        let dir = mid_d.as_vec3();
        let mut ang_r = 0.0f32;
        for c in &corners {
            ang_r = ang_r.max(mid_d.angle_between(*c) as f32);
        }
        // Small safety margin for spherical curvature at low depths.
        ang_r = (ang_r * 1.04 + 0.002).min(std::f32::consts::FRAC_PI_2);
        let r_lo = spec.layer_radius((spec.sea_level - 26).max(0));
        let r_hi = spec.layer_radius(spec.layers - 1);
        let r_mid = 0.5 * (r_lo + r_hi);
        let center = dir * (r_mid * ang_r.cos());
        let chord = r_hi * ang_r.sin();
        let thick = r_hi - r_lo * ang_r.cos();
        let radius = (chord * chord + thick * thick).sqrt() + 2.0;
        let edge_blocks = spec.freq as f32 / (1u32 << self.depth) as f32;
        PatchBounds { dir, ang_r, center, radius, edge_blocks }
    }
}

/// True when full-detail voxel chunks should be drawn for this camera state.
pub fn use_full_detail(spec: &PlanetSpec, eye_r: f32, orbit: bool) -> bool {
    if spec.fits_whole() {
        return true;
    }
    !orbit && (eye_r - spec.layer_radius(spec.sea_level)) < FULL_DETAIL_MAX_ALT
}

/// Geometric horizon cap angle (radians from `cam_dir`) visible from eye radius `eye_r`,
/// accounting for mountain peaks up to `layers - 1` rising over the horizon.
pub fn horizon_cap_angle(spec: &PlanetSpec, eye_r: f32) -> f32 {
    let r_occ = if eye_r > spec.layer_radius(spec.sea_level + 1) {
        spec.layer_radius(spec.sea_level - 2)
    } else {
        spec.r0()
    };
    let r_max = spec.layer_radius(spec.layers - 1);
    let theta_eye = if eye_r > r_occ { (r_occ / eye_r).clamp(-1.0, 1.0).acos() } else { 0.0 };
    let theta_peak = if r_max > r_occ { (r_occ / r_max).clamp(-1.0, 1.0).acos() } else { 0.0 };
    (theta_eye + theta_peak + 0.01).min(std::f32::consts::PI)
}

/// Effective maximum angular cap combining geometric horizon and view-distance setting.
/// High-altitude and orbit views always see the full geometric horizon so the planet sphere is complete.
pub fn effective_cap_angle(spec: &PlanetSpec, eye_r: f32, orbit: bool, vd: ViewDistance) -> f32 {
    let geom = horizon_cap_angle(spec, eye_r);
    if orbit {
        return geom;
    }
    let alt = (eye_r - spec.layer_radius(spec.sea_level)).max(0.0);
    let Some(max_blocks) = vd.max_blocks() else {
        return geom;
    };
    // Smoothly lift the view-distance cap as the camera climbs toward space.
    let lift = ((alt - 160.0) / 240.0).clamp(0.0, 1.0);
    let vd_ang = spec.angle(max_blocks * 1.08);
    let cap = vd_ang + (geom - vd_ang).max(0.0) * lift;
    cap.min(geom)
}

/// Loaded-region acceleration table: per icosahedron face, the `(bi, bj)` blocks of loaded+meshed regions.
pub struct LoadedRegions {
    pub d_reg: u8,
    by_face: [Vec<(u16, u16)>; 20],
    pub total: usize,
}

impl LoadedRegions {
    pub fn empty(lat: &Lattice) -> Self {
        LoadedRegions { d_reg: PatchKey::region_depth(lat), by_face: std::array::from_fn(|_| Vec::new()), total: 0 }
    }

    pub fn from_regions(lat: &Lattice, regions: impl IntoIterator<Item = usize>) -> Self {
        let mut out = Self::empty(lat);
        for r in regions {
            let (f, bi, bj) = lat.region_block(r);
            out.by_face[f as usize].push((bi as u16, bj as u16));
            out.total += 1;
        }
        out
    }

    pub fn overlaps(&self, key: PatchKey) -> bool {
        let list = &self.by_face[key.face as usize];
        if list.is_empty() {
            return false;
        }
        list.iter().any(|&(bi, bj)| key.overlaps_region_block(self.d_reg, bi as usize, bj as usize))
    }
}

/// Inputs to coarse patch selection for one frame.
pub struct SelectInput<'a> {
    pub lat: &'a Lattice,
    pub spec: &'a PlanetSpec,
    pub eye: Vec3,
    pub view_proj: Option<Mat4>,
    pub view_distance: ViewDistance,
    pub orbit: bool,
    pub loaded: &'a LoadedRegions,
    pub prev_splits: &'a HashSet<PatchKey>,
}

/// Output of coarse patch selection for one frame.
pub struct SelectOutput {
    /// Visible coarse leaf patches to draw (excludes patches covered by loaded full-detail regions).
    pub draw: Vec<(PatchKey, PatchBounds)>,
    /// Patches to pre-warm in the cache (e.g. patches under the player while climbing near handover).
    pub prewarm: Vec<PatchKey>,
    /// Internal split nodes kept for next-frame hysteresis.
    pub splits: HashSet<PatchKey>,
    pub cap_angle: f32,
}

#[derive(Clone, Copy)]
struct HeapItem {
    key: PatchKey,
    bounds: PatchBounds,
    priority: f32,
    forced: bool,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        self.forced
            .cmp(&other.forced)
            .then_with(|| self.priority.total_cmp(&other.priority))
            .then_with(|| self.key.cmp(&other.key))
    }
}

/// Distance from `eye` to the closest point on a patch's bounding sphere (clamped >= 1.0).
pub(super) fn patch_dist(eye: Vec3, b: &PatchBounds) -> f32 {
    (eye.distance(b.center) - b.radius).max(1.0)
}

pub(super) fn frustum_planes(m: Mat4) -> [Vec4; 5] {
    let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 - r2].map(|p| p / p.truncate().length().max(1e-6))
}

/// Effective split threshold: slightly tighter in orbit so whole-planet views stay crisp.
pub fn effective_split_threshold(vd: ViewDistance, orbit: bool) -> f32 {
    if orbit {
        (vd.split_threshold() * 0.62).max(0.11)
    } else {
        vd.split_threshold()
    }
}

/// Priority-queue quadtree refinement enforcing a hard patch-count budget at every altitude.
pub fn select_patches(inp: &SelectInput<'_>) -> SelectOutput {
    let eye_r = inp.eye.length();
    let cam_dir = inp.eye / eye_r.max(1e-3);
    let cap_angle = effective_cap_angle(inp.spec, eye_r, inp.orbit, inp.view_distance);
    let full_detail = use_full_detail(inp.spec, eye_r, inp.orbit);
    let d_reg = PatchKey::region_depth(inp.lat);
    let max_depth = d_reg.min(MAX_DEPTH);
    let planes = inp.view_proj.map(frustum_planes);
    let split_t = effective_split_threshold(inp.view_distance, inp.orbit);
    let max_patches = inp.view_distance.max_drawn_patches();

    let mut heap: BinaryHeap<HeapItem> = BinaryHeap::with_capacity(max_patches + 64);
    let mut leaves: Vec<(PatchKey, PatchBounds)> = Vec::with_capacity(max_patches);
    let mut prewarm: Vec<PatchKey> = Vec::new();
    let mut splits: HashSet<PatchKey> = HashSet::with_capacity(max_patches);

    let in_cap = |b: &PatchBounds| cam_dir.angle_between(b.dir) - b.ang_r <= cap_angle;
    let in_frustum = |b: &PatchBounds| match &planes {
        Some(ps) => !ps.iter().any(|p| p.truncate().dot(b.center) + p.w <= -b.radius),
        None => true,
    };

    let alt = (eye_r - inp.spec.layer_radius(inp.spec.sea_level)).max(0.0);
    let want_prewarm = full_detail && alt >= PREWARM_ALT;

    let push_node = |key: PatchKey, heap: &mut BinaryHeap<HeapItem>, leaves: &mut Vec<(PatchKey, PatchBounds)>, prewarm: &mut Vec<PatchKey>| {
        let b = key.bounds(inp.lat, inp.spec);
        if !in_cap(&b) {
            return;
        }
        if !in_frustum(&b) {
            return;
        }
        let overlaps_loaded = full_detail && inp.loaded.overlaps(key);
        if key.depth >= d_reg && overlaps_loaded {
            if want_prewarm {
                prewarm.push(key);
            }
            return;
        }
        let dist = patch_dist(inp.eye, &b);
        let metric = b.edge_blocks / dist;
        let hysteresis = if inp.prev_splits.contains(&key) { 0.78 } else { 1.0 };
        let wants_split = key.depth < max_depth && (overlaps_loaded || metric > split_t * hysteresis);
        if wants_split {
            heap.push(HeapItem { key, bounds: b, priority: metric, forced: overlaps_loaded });
        } else {
            leaves.push((key, b));
        }
    };

    for root in PatchKey::roots() {
        push_node(root, &mut heap, &mut leaves, &mut prewarm);
    }

    while let Some(top) = heap.pop() {
        // Total visible patches if we stop now is leaves.len() + heap.len() + 1.
        // Splitting adds at most 3 net patches; forced splits around loaded regions always proceed
        // so loaded regions are never doubled with coarse ancestors.
        let current_total = leaves.len() + heap.len() + 1;
        if !top.forced && current_total + 3 > max_patches {
            leaves.push((top.key, top.bounds));
            continue;
        }
        splits.insert(top.key);
        for child in top.key.children() {
            push_node(child, &mut heap, &mut leaves, &mut prewarm);
        }
    }

    SelectOutput { draw: leaves, prewarm, splits, cap_angle }
}
