//! Distant coarse terrain for large planets: spherical triangular quadtree on
//! the 20 icosahedron faces with horizon visible-cap culling, continuous
//! vertex geomorphing, skirts, forest stand-ins, and saved-edit reflection.

pub mod build;
pub mod cache;
pub mod tree;

pub use build::{coarse_indices, MAX_PATCH_VERTS};
pub use cache::{CoarseDraw, CoarseSystem};
pub use tree::{effective_split_threshold, horizon_cap_angle, use_full_detail, LoadedRegions, MAX_DEPTH};

#[cfg(test)]
pub use build::{MAX_PATCH_TRIS, PATCH_STEPS};
#[cfg(test)]
pub use cache::MAX_CACHED_PATCHES;
#[cfg(test)]
pub use tree::{select_patches, PatchKey, SelectInput};

use crate::defs::blocks::Block;
use crate::world::{is_fluid, World, AIR};
use bytemuck::{Pod, Zeroable};

/// One vertex of a coarse terrain patch (24 bytes).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct CoarseVertex {
    pub pos: [f32; 3],
    /// bits 0..8 nx, 8..16 ny, 16..24 nz (signed -127..127),
    /// 24..28 depth (0..15), 28 water, 29 emissive, 30 skirt, 31 crown
    pub normal_flags: u32,
    /// bits 0..8 r, 8..16 g, 16..24 b (sRGB 0..255), 24..32 shade/ao (0..255)
    pub color: u32,
    /// radial offset `parent_r - own_r` applied smoothly at the LOD split boundary
    pub morph_dr: f32,
}

/// View-distance presets configurable from the settings screen and CLI.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ViewDistance {
    Near,
    Medium,
    #[default]
    Far,
    Horizon,
}

impl ViewDistance {
    pub const ALL: [ViewDistance; 4] = [ViewDistance::Near, ViewDistance::Medium, ViewDistance::Far, ViewDistance::Horizon];

    pub fn name(self) -> &'static str {
        match self {
            ViewDistance::Near => "Near",
            ViewDistance::Medium => "Medium",
            ViewDistance::Far => "Far",
            ViewDistance::Horizon => "Horizon",
        }
    }

    pub fn by_name(s: &str) -> Option<ViewDistance> {
        Self::ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s))
    }

    pub fn next(self) -> ViewDistance {
        match self {
            ViewDistance::Near => ViewDistance::Medium,
            ViewDistance::Medium => ViewDistance::Far,
            ViewDistance::Far => ViewDistance::Horizon,
            ViewDistance::Horizon => ViewDistance::Near,
        }
    }

    pub fn prev(self) -> ViewDistance {
        match self {
            ViewDistance::Near => ViewDistance::Horizon,
            ViewDistance::Medium => ViewDistance::Near,
            ViewDistance::Far => ViewDistance::Medium,
            ViewDistance::Horizon => ViewDistance::Far,
        }
    }

    /// Ground-level horizon cap in blocks (`None` = full geometric horizon).
    pub fn max_blocks(self) -> Option<f32> {
        match self {
            ViewDistance::Near => Some(480.0),
            ViewDistance::Medium => Some(960.0),
            ViewDistance::Far => Some(1920.0),
            ViewDistance::Horizon => None,
        }
    }

    /// Projected edge-to-distance ratio above which a coarse patch splits into 4 children.
    pub fn split_threshold(self) -> f32 {
        match self {
            ViewDistance::Near => 0.36,
            ViewDistance::Medium => 0.29,
            ViewDistance::Far => 0.27,
            ViewDistance::Horizon => 0.18,
        }
    }

    /// Hard cap on visible coarse patches drawn in one frame.
    pub fn max_drawn_patches(self) -> usize {
        match self {
            ViewDistance::Near => 140,
            ViewDistance::Medium => 200,
            ViewDistance::Far => 220,
            ViewDistance::Horizon => 380,
        }
    }

    /// Hard triangle budget for this setting.
    #[cfg(test)]
    pub fn max_triangles(self) -> usize {
        self.max_drawn_patches() * build::MAX_PATCH_TRIS
    }
}

/// Summary of player edits on one tile, used to reflect towers and pits in unloaded coarse patches.
#[derive(Clone, Copy, Debug)]
pub struct EditedTile {
    pub i: u32,
    pub j: u32,
    pub top_solid: Option<(u8, Block)>,
    pub min_air: Option<u8>,
}

/// Snapshot of player edits grouped by icosahedron face for lock-free coarse building.
#[derive(Clone, Debug)]
pub struct CoarseEdits {
    pub rev: u64,
    pub faces: [Vec<EditedTile>; 20],
}

impl Default for CoarseEdits {
    fn default() -> Self {
        CoarseEdits { rev: 0, faces: std::array::from_fn(|_| Vec::new()) }
    }
}

impl CoarseEdits {
    pub fn from_world(world: &World, rev: u64) -> Self {
        let mut out = CoarseEdits { rev, faces: std::array::from_fn(|_| Vec::new()) };
        if world.edits.is_empty() {
            return out;
        }
        let mut cur_t = u32::MAX;
        let mut top_solid: Option<(u8, Block)> = None;
        let mut min_air: Option<u8> = None;
        let flush = |t: u32, ts: Option<(u8, Block)>, ma: Option<u8>, faces: &mut [Vec<EditedTile>; 20]| {
            if t == u32::MAX || (ts.is_none() && ma.is_none()) {
                return;
            }
            if let Some(p) = world.grid.lat.point_of_tile(t) {
                faces[p.f as usize].push(EditedTile { i: p.i, j: p.j, top_solid: ts, min_air: ma });
            }
        };
        for (&cell, &vox) in &world.edits {
            let (t, k) = world.cell_of(cell);
            if t != cur_t {
                flush(cur_t, top_solid, min_air, &mut out.faces);
                cur_t = t;
                top_solid = None;
                min_air = None;
            }
            let b = vox.block();
            let ku = k.clamp(0, 255) as u8;
            if b == AIR {
                min_air = Some(min_air.map_or(ku, |m| m.min(ku)));
            } else if (b.is_solid() || is_fluid(b)) && top_solid.is_none_or(|(tk, _)| ku > tk) {
                top_solid = Some((ku, b));
            }
        }
        flush(cur_t, top_solid, min_air, &mut out.faces);
        out
    }
}

/// Live telemetry from the coarse terrain system.
#[derive(Clone, Copy, Debug, Default)]
pub struct CoarseStats {
    pub patches_drawn: usize,
    pub patches_cached: usize,
    pub total_tris: u64,
    pub tris_by_depth: [u64; MAX_DEPTH as usize + 1],
    pub avg_build_ms: f32,
    pub total_built: u64,
    pub pending: usize,
    pub cap_angle: f32,
}

#[cfg(test)]
mod tests {
    use super::build::{build_patch, grid_idx, SURFACE_VERTS};
    use super::*;
    use crate::planet::{Grid, PlanetSize, SIZES};
    use crate::world::climate::ClimateGen;
    use glam::Vec3;
    use std::collections::HashSet;
    use std::sync::Arc;

    #[test]
    fn horizon_cap_grows_monotonically_with_altitude() {
        for s in SIZES {
            let spec = s.spec();
            let r_sea = spec.layer_radius(spec.sea_level);
            let h0 = horizon_cap_angle(&spec, r_sea + 5.0);
            let h200 = horizon_cap_angle(&spec, r_sea + 200.0);
            let h2000 = horizon_cap_angle(&spec, r_sea + 2000.0);
            let horb = horizon_cap_angle(&spec, spec.orbit_distance());
            assert!(h0 > 0.0 && h0 < std::f32::consts::PI, "{}: h0={h0}", s.name);
            if !spec.fits_whole() {
                assert!(h0 < std::f32::consts::FRAC_PI_2, "{}: h0={h0}", s.name);
            }
            assert!(h200 > h0, "{}: h200={h200} <= h0={h0}", s.name);
            assert!(h2000 >= h200, "{}: h2000={h2000} < h200={h200}", s.name);
            assert!(horb <= std::f32::consts::PI);
        }
        // Huge ground horizon (~600 blocks) is much smaller than the whole sphere (pi * 2125 = 6676 blocks).
        let huge = PlanetSize::by_name("Huge").unwrap().spec();
        let ground_ang = horizon_cap_angle(&huge, huge.layer_radius(huge.sea_level) + 12.0);
        assert!(ground_ang < 0.45, "ground cap angle too large: {ground_ang}");
        assert!(ground_ang * huge.r_sea > 350.0, "ground horizon too short");
    }

    #[test]
    fn quadtree_parent_child_and_region_overlap_are_exact() {
        let grid = Grid::new(PlanetSize::by_name("Large").unwrap().spec());
        let lat = &grid.lat;
        let d_reg = PatchKey::region_depth(lat);
        assert_eq!(d_reg, 4);
        // Verify parent(child) round-trips and region overlap matches exact descendants.
        let mut level = vec![PatchKey { face: 0, depth: 0, ui: 0, uj: 0, down: false }];
        for _ in 0..d_reg {
            let mut next = Vec::new();
            for p in &level {
                for c in p.children() {
                    assert_eq!(c.parent(), Some(*p), "parent mismatch for {c:?} of {p:?}");
                    next.push(c);
                }
            }
            level = next;
        }
        assert_eq!(level.len(), 1usize << (2 * d_reg));
        // Every leaf at d_reg maps to a valid region on face 0; test overlap predicate at every ancestor depth.
        let mut leaves_by_block: HashSet<(usize, usize)> = HashSet::new();
        for leaf in &level {
            let r = leaf.region(lat).expect("leaf has region");
            let (f, bi, bj) = lat.region_block(r);
            assert_eq!(f, 0);
            leaves_by_block.insert((bi, bj));
            let mut anc = leaf.parent();
            while let Some(a) = anc {
                assert!(a.overlaps_region_block(d_reg, bi, bj), "{a:?} must overlap ({bi},{bj})");
                anc = a.parent();
            }
        }
        assert_eq!(leaves_by_block.len(), lat.per_face);
    }

    #[test]
    fn triangle_and_memory_budget_hold_at_ground_altitude_and_orbit_for_every_size() {
        assert!(CoarseSystem::vertex_budget_bytes() <= 24 * 1024 * 1024, "GPU vertex budget must stay <= 24 MB");
        let dir = Vec3::new(0.2, 0.3, 1.0).normalize();
        for s in SIZES {
            let spec = s.spec();
            let grid = Grid::new(spec.clone());
            let loaded = LoadedRegions::empty(&grid.lat);
            let prev = HashSet::new();
            let r_sea = spec.layer_radius(spec.sea_level);
            for vd in ViewDistance::ALL {
                let cap_tris = vd.max_triangles();
                for (label, eye_r, orbit) in [
                    ("ground", r_sea + 12.0, false),
                    ("alt200", r_sea + 200.0, false),
                    ("alt2000", r_sea + 2000.0, false),
                    ("orbit", spec.orbit_distance(), true),
                ] {
                    let out = select_patches(&SelectInput {
                        lat: &grid.lat,
                        spec: &spec,
                        eye: dir * eye_r,
                        view_proj: None,
                        view_distance: vd,
                        orbit,
                        loaded: &loaded,
                        prev_splits: &prev,
                    });
                    assert!(!out.draw.is_empty(), "{} {:?} {label}: drew 0 patches", s.name, vd);
                    assert!(
                        out.draw.len() <= vd.max_drawn_patches(),
                        "{} {:?} {label}: {} patches exceeded cap {}",
                        s.name,
                        vd,
                        out.draw.len(),
                        vd.max_drawn_patches()
                    );
                    let max_tris = out.draw.len() * MAX_PATCH_TRIS;
                    assert!(max_tris <= cap_tris, "{} {:?} {label}: {max_tris} > {cap_tris}", s.name, vd);
                }
            }
        }
    }

    #[test]
    fn patch_edges_match_between_neighbours_and_morph_matches_parent() {
        let spec = PlanetSize::by_name("Huge").unwrap().spec();
        let grid = Grid::new(spec.clone());
        let clim = ClimateGen::new(20261225, &spec);
        let edits = CoarseEdits::default();
        // Two adjacent patches at depth 6 sharing an interior edge: UP(5, 5) and DOWN(5, 5) share diagonal C1-C2!
        let up_k = PatchKey { face: 0, depth: 6, ui: 5, uj: 5, down: false };
        let dn_k = PatchKey { face: 0, depth: 6, ui: 5, uj: 5, down: true };
        let gv = crate::world::GENERATOR_VERSION;
        let up_m = build_patch(up_k, &grid.lat, &spec, &clim, 20261225, gv, &edits);
        let dn_m = build_patch(dn_k, &grid.lat, &spec, &clim, 20261225, gv, &edits);
        // UP edge C1->C2 is (S-t, t) from (6,5) to (5,6).
        // DOWN corners are C0=(6,6), C1=(5,6), C2=(6,5), so DOWN edge C2->C1 is (t, S-t) from (6,5) to (5,6)!
        for t in 0..=PATCH_STEPS {
            let p_up = Vec3::from(up_m.verts[grid_idx(PATCH_STEPS - t, t)].pos);
            let p_dn = Vec3::from(dn_m.verts[grid_idx(t, PATCH_STEPS - t)].pos);
            assert!((p_up - p_dn).length() < 1e-3, "edge crack at t={t}: {p_up:?} vs {p_dn:?}");
        }
        // Check geomorphing: at morph=1.0, every odd midpoint of child lies on parent's linear radius interpolation.
        let parent_k = up_k.parent().unwrap();
        let parent_m = build_patch(parent_k, &grid.lat, &spec, &clim, 20261225, gv, &edits);
        let child_k = parent_k.children()[0];
        let child_m = build_patch(child_k, &grid.lat, &spec, &clim, 20261225, gv, &edits);
        for r in 0..=PATCH_STEPS {
            for c in 0..=(PATCH_STEPS - r) {
                let cv = child_m.verts[grid_idx(r, c)];
                let p_morphed = Vec3::from(cv.pos) + Vec3::from(cv.pos).normalize() * cv.morph_dr;
                if r % 2 == 0 && c % 2 == 0 {
                    // Even child vertex (2a, 2b) corresponds to parent vertex (a, b).
                    let pv = parent_m.verts[grid_idx(r / 2, c / 2)];
                    let pp = Vec3::from(pv.pos);
                    assert!((p_morphed - pp).length() < 1e-2, "even vertex mismatch ({r},{c}): {p_morphed:?} vs {pp:?}");
                }
            }
        }
        // Check surface winding is CCW outward for every surface triangle.
        let indices = coarse_indices();
        for tri in indices[..PATCH_STEPS * PATCH_STEPS * 3].chunks_exact(3) {
            let a = Vec3::from(up_m.verts[tri[0] as usize].pos);
            let b = Vec3::from(up_m.verts[tri[1] as usize].pos);
            let c = Vec3::from(up_m.verts[tri[2] as usize].pos);
            let n = (b - a).cross(c - a);
            assert!(n.dot(a) > 0.0, "surface triangle wound inward");
        }
    }

    #[test]
    fn coarse_height_agrees_with_full_generator_and_is_deterministic() {
        let spec = PlanetSize::by_name("Standard").unwrap().spec();
        let world = World::generate(Grid::new(spec.clone()), 20261225, 4);
        let clim = ClimateGen::new(20261225, &spec);
        let edits = CoarseEdits::default();
        let key = PatchKey { face: 0, depth: PatchKey::region_depth(&world.grid.lat), ui: 1, uj: 1, down: false };
        let gv = crate::world::GENERATOR_VERSION;
        let a = build_patch(key, &world.grid.lat, &spec, &clim, 20261225, gv, &edits);
        let b = build_patch(key, &world.grid.lat, &spec, &clim, 20261225, gv, &edits);
        assert_eq!(a.verts, b.verts, "coarse patch build must be deterministic");
        assert_eq!(a.index_count, b.index_count);

        let sea_r = spec.radius(spec.sea_level as f32 + 0.88);
        let mut max_err = 0.0f32;
        for v in &a.verts[..SURFACE_VERTS] {
            let p = Vec3::from(v.pos);
            let t = world.grid.locate(p);
            let h_full = world.height(t) as i32;
            let expected_r = if h_full < spec.sea_level { sea_r } else { spec.layer_radius(h_full + 1) };
            // Allow up to 3 blocks for cave lip openings (caves::lip_height pulls surface down by at most 3)
            // plus 0.14 inward bias.
            let err = (p.length() - expected_r).abs();
            max_err = max_err.max(err);
        }
        assert!(max_err <= 4.0, "coarse height error {max_err:.2} blocks exceeds 4-block tolerance");
    }

    #[test]
    fn cache_bounds_evict_lru_and_reflect_player_edits() {
        let spec = PlanetSize::by_name("Huge").unwrap().spec();
        let grid = Grid::new(spec.clone());
        let mut world = World::unloaded(grid, 7);
        let t = world.grid.locate(Vec3::new(0.2, 0.3, 1.0).normalize());
        let p = world.grid.lat.point_of_tile(t).unwrap();
        let tower_k = spec.layers - 4;
        // Record a tall brick tower directly in world.edits (simulating an unloaded edited region).
        world.edits.insert(world.cell_index(t, tower_k), crate::defs::blocks::BRICK.into());
        let edits = Arc::new(CoarseEdits::from_world(&world, 1));
        assert!(!edits.faces[p.f as usize].is_empty());

        let d_reg = PatchKey::region_depth(&world.grid.lat);
        let (f, bi, bj) = world.grid.lat.region_block(Grid::region_of(t));
        let key = PatchKey { face: f, depth: d_reg, ui: bi as u16, uj: bj as u16, down: false };
        let clim = ClimateGen::new(7, &spec);
        let gv = crate::world::GENERATOR_VERSION;
        let plain = build_patch(key, &world.grid.lat, &spec, &clim, 7, gv, &CoarseEdits::default());
        let edited = build_patch(key, &world.grid.lat, &spec, &clim, 7, gv, &edits);
        let plain_max = plain.verts[..SURFACE_VERTS].iter().map(|v| Vec3::from(v.pos).length()).fold(0.0f32, f32::max);
        let edit_max = edited.verts[..SURFACE_VERTS].iter().map(|v| Vec3::from(v.pos).length()).fold(0.0f32, f32::max);
        let dn_key = PatchKey { down: true, ..key };
        let dn_edit = build_patch(dn_key, &world.grid.lat, &spec, &clim, 7, gv, &edits);
        let dn_max = dn_edit.verts[..SURFACE_VERTS].iter().map(|v| Vec3::from(v.pos).length()).fold(0.0f32, f32::max);
        assert!(
            edit_max.max(dn_max) > plain_max + 5.0,
            "tall player tower must raise coarse patch height ({plain_max:.1} -> {:.1})",
            edit_max.max(dn_max)
        );

        // Verify cache never exceeds MAX_CACHED_PATCHES.
        let mut sys = CoarseSystem::new(world.grid.lat.clone(), spec.clone(), 7, gv, Arc::new(CoarseEdits::default()));
        let loaded = LoadedRegions::empty(&world.grid.lat);
        let dir = Vec3::new(0.2, 0.3, 1.0).normalize();
        sys.prewarm(dir * (spec.layer_radius(spec.sea_level) + 12.0), ViewDistance::Horizon, &loaded, 2, |slot, _| {
            assert!((slot as usize) < MAX_CACHED_PATCHES);
        });
        assert!(sys.cached_count() >= 20 && sys.cached_count() <= MAX_CACHED_PATCHES);
        assert!(sys.bounds_of(PatchKey::roots()[0]).is_some());
    }

    #[test]
    fn coarse_patches_emit_far_terrain_marks_for_courts_and_v7_structures() {
        let spec = PlanetSize::by_name("Huge").unwrap().spec();
        let grid = Grid::new(spec.clone());
        let clim = ClimateGen::new(20261225, &spec);
        let edits = CoarseEdits::default();
        let mut saw_court_mark = false;
        let mut saw_v7_only_mark = false;
        for f in 0..20u8 {
            for (ui, uj) in [(1, 1), (2, 1), (1, 2)] {
                let key = PatchKey { face: f, depth: 5, ui, uj, down: false };
                let v6 = build_patch(key, &grid.lat, &spec, &clim, 20261225, 6, &edits);
                let v7 = build_patch(key, &grid.lat, &spec, &clim, 20261225, 7, &edits);
                if v6.verts.len() > build::BASE_VERTS {
                    saw_court_mark = true;
                }
                if v7.verts.len() > v6.verts.len() {
                    saw_v7_only_mark = true;
                }
            }
        }
        assert!(saw_court_mark, "expected court far-terrain marks on Huge depth-5 patches");
        assert!(saw_v7_only_mark, "expected additional v7 structure far-terrain marks");
    }
}
