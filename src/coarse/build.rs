//! Coarse terrain patch mesh builder: samples climate in 4-wide SIMD batches,
//! derives colours from block looks, builds smooth normals, skirts, geomorph
//! deltas, forest canopy stand-ins, and applies saved player edits.

use super::tree::{PatchBounds, PatchKey};
use super::{CoarseEdits, CoarseVertex};
use crate::defs::biomes::{Biome, CrownShape};
use crate::noise::hash01;
use crate::planet::{Lattice, PlanetSpec};
use crate::world::climate::{ClimateGen, CoarseSample};
use crate::world::terrain::surface_block;
use glam::Vec3;

/// Subdivisions along each edge of a coarse triangular patch (must be even and divide `REGION_STEPS`).
pub const PATCH_STEPS: usize = 20;
/// Surface vertices in one patch: `(S+1)(S+2)/2`.
pub const SURFACE_VERTS: usize = (PATCH_STEPS + 1) * (PATCH_STEPS + 2) / 2;
/// Skirt bottom vertices along the three edges of a patch.
pub const SKIRT_VERTS: usize = 3 * PATCH_STEPS;
/// Base vertices (surface + skirt) per patch.
pub const BASE_VERTS: usize = SURFACE_VERTS + SKIRT_VERTS;
/// Maximum 3D forest canopy stand-in pyramids emitted per patch.
pub const MAX_CROWNS: usize = 24;
/// Vertices per canopy pyramid (4 base + 1 apex).
pub const VERTS_PER_CROWN: usize = 5;
/// Maximum vertices in any single coarse patch (fixed GPU slot stride).
pub const MAX_PATCH_VERTS: usize = BASE_VERTS + MAX_CROWNS * VERTS_PER_CROWN;
/// Base triangles (surface + skirt) per patch.
pub const BASE_TRIS: usize = PATCH_STEPS * PATCH_STEPS + 3 * PATCH_STEPS * 2;
/// Maximum triangles in any single coarse patch.
pub const MAX_PATCH_TRIS: usize = BASE_TRIS + MAX_CROWNS * 4;

/// Built coarse mesh ready for GPU upload.
pub struct BuiltPatch {
    pub key: PatchKey,
    pub edit_rev: u64,
    pub verts: Vec<CoarseVertex>,
    pub index_count: u32,
    pub bounds: PatchBounds,
    pub build_ms: f32,
}

#[inline]
pub fn grid_idx(r: usize, c: usize) -> usize {
    // Row r has (PATCH_STEPS + 1 - r) vertices.
    let s1 = PATCH_STEPS + 1;
    r * s1 - r * r.saturating_sub(1) / 2 + c
}

/// Shared static triangle index buffer for every coarse patch (surface, skirts, and crowns).
pub fn coarse_indices() -> Vec<u32> {
    let mut idx = Vec::with_capacity(MAX_PATCH_TRIS * 3);
    // 1. Surface triangles (CCW outward).
    for r in 0..PATCH_STEPS {
        let cols = PATCH_STEPS - r;
        for c in 0..cols {
            let a = grid_idx(r, c) as u32;
            let b = grid_idx(r + 1, c) as u32;
            let d = grid_idx(r, c + 1) as u32;
            idx.extend_from_slice(&[a, b, d]);
            if c + 1 < cols {
                let e = grid_idx(r + 1, c + 1) as u32;
                idx.extend_from_slice(&[b, e, d]);
            }
        }
    }
    // 2. Three perimeter skirts (outward-facing quads).
    let edge_top = edge_ring_indices();
    let skirt_base = SURFACE_VERTS as u32;
    for k in 0..SKIRT_VERTS {
        let kn = (k + 1) % SKIRT_VERTS;
        let t0 = edge_top[k] as u32;
        let t1 = edge_top[kn] as u32;
        let b0 = skirt_base + k as u32;
        let b1 = skirt_base + kn as u32;
        // As k walks CCW around the perimeter (C0->C1->C2->C0), outside is to the right,
        // so (t0, b0, b1) and (t0, b1, t1) face outward away from the patch interior.
        idx.extend_from_slice(&[t0, b0, b1, t0, b1, t1]);
    }
    // 3. Up to MAX_CROWNS 4-sided pyramids (5 verts, 4 tris each).
    for k in 0..MAX_CROWNS {
        let base = (BASE_VERTS + k * VERTS_PER_CROWN) as u32;
        let (b0, b1, b2, b3, tip) = (base, base + 1, base + 2, base + 3, base + 4);
        idx.extend_from_slice(&[b0, b1, tip, b1, b2, tip, b2, b3, tip, b3, b0, tip]);
    }
    idx
}

/// Ordered perimeter vertex indices walking CCW around the triangle: C0->C1, C1->C2, C2->C0.
fn edge_ring_indices() -> [usize; SKIRT_VERTS] {
    let mut ring = [0usize; SKIRT_VERTS];
    let mut k = 0;
    for r in 0..PATCH_STEPS {
        ring[k] = grid_idx(r, 0);
        k += 1;
    }
    for t in 0..PATCH_STEPS {
        ring[k] = grid_idx(PATCH_STEPS - t, t);
        k += 1;
    }
    for t in 0..PATCH_STEPS {
        ring[k] = grid_idx(0, PATCH_STEPS - t);
        k += 1;
    }
    ring
}

#[inline]
fn pack_normal_flags(n: Vec3, depth: u8, water: bool, emissive: bool, skirt: bool, crown: bool) -> u32 {
    let enc = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8 as u32;
    let flags = ((depth.min(15) as u32) << 24)
        | ((water as u32) << 28)
        | ((emissive as u32) << 29)
        | ((skirt as u32) << 30)
        | ((crown as u32) << 31);
    enc(n.x) | (enc(n.y) << 8) | (enc(n.z) << 16) | flags
}

#[inline]
fn pack_color(rgb: [f32; 3], shade: f32) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    ch(rgb[0]) | (ch(rgb[1]) << 8) | (ch(rgb[2]) << 16) | (ch(shade) << 24)
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Weighted canopy cover, colour, average height, emissive flag, and spire-ness from a biome's tree table.
fn canopy_info(b: Biome) -> (f32, [f32; 3], f32, bool, bool) {
    let trees = b.def().trees;
    if trees.is_empty() {
        return (0.0, [0.0; 3], 0.0, false, false);
    }
    let mut dens = 0.0f32;
    let mut col = [0.0f32; 3];
    let mut tall = 0.0f32;
    let mut glow = false;
    let mut spire = 0.0f32;
    for t in trees {
        dens += t.density;
        let lc = t.leaves.coarse_color();
        col[0] += lc[0] * t.density;
        col[1] += lc[1] * t.density;
        col[2] += lc[2] * t.density;
        tall += 0.5 * (t.min_height + t.max_height) as f32 * t.density;
        glow |= t.leaves.coarse_emissive();
        if matches!(t.shape, CrownShape::Spire | CrownShape::Prism) {
            spire += t.density;
        }
    }
    let inv = 1.0 / dens.max(1e-6);
    (dens, [col[0] * inv, col[1] * inv, col[2] * inv], tall * inv, glow, spire > dens * 0.5)
}

/// Linear-space alpha blend matching `fs_water` (`alpha = 0.68` over `seabed`)
/// with gentle deep-water darkening so coarse bays match full-detail water seamlessly.
fn blend_water_over_seabed(seabed: [f32; 3], depth: f32) -> [f32; 3] {
    // Average `fs_water` sRGB base colour.
    const WATER_SRGB: [f32; 3] = [0.18, 0.385, 0.775];
    let seabed_share = 0.32 * (0.38 + 0.62 * (-depth * 0.08).exp());
    let water_share = 1.0 - seabed_share;
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        let w_lin = WATER_SRGB[i].powf(2.2);
        let s_lin = seabed[i].max(0.0).powf(2.2);
        out[i] = (w_lin * water_share + s_lin * seabed_share).powf(1.0 / 2.2);
    }
    out
}

/// Surface colour (top & side) for one sampled point, combining block looks, ocean depth tint,
/// and biome canopy tinting so distant forests read as wooded rather than bare grass.
fn sample_surface_visual(s: CoarseSample, spec: &PlanetSpec, d: Vec3, step_blocks: f32) -> ([f32; 3], [f32; 3], bool, bool, bool) {
    let b1 = surface_block(s.primary, s.height, s.temp, spec.sea_level);
    let mut col = b1.coarse_color();
    let mut side = b1.coarse_side_color();
    let mut emissive = b1.coarse_emissive();
    if s.second_share > 0.0 {
        let b2 = surface_block(s.secondary, s.height, s.temp, spec.sea_level);
        col = mix3(col, b2.coarse_color(), s.second_share);
        side = mix3(side, b2.coarse_side_color(), s.second_share);
        emissive |= b2.coarse_emissive();
    }
    if s.height < spec.sea_level {
        let depth = (spec.sea_level - s.height) as f32;
        let wcol = blend_water_over_seabed(col, depth);
        return (wcol, wcol, true, false, false);
    }
    let soil_ok = s.height > spec.sea_level + 1 && b1.def().soil;
    if soil_ok {
        let (dens, leaf_col, _, _, _) = canopy_info(s.primary);
        if dens > 0.0 {
            // Coherent clump modulation so forests have wooded groves and clearings.
            let p = d * (spec.r_sea / 26.0);
            let clump = 0.5 + 0.5 * (p.x.sin() * p.y.cos() + p.z.sin() * (p.x * 0.7).cos()).clamp(-1.0, 1.0);
            // Each tree crown covers ~19 tiles; blend more strongly on coarser patches where 3D crowns drop out.
            let cover = (1.0 - (1.0 - dens).powi(19)).clamp(0.0, 0.55);
            let coarse_boost = ((step_blocks - 2.0) / 14.0).clamp(0.0, 1.0);
            let tint = cover * (0.45 + 0.55 * coarse_boost) * (0.65 + 0.55 * clump);
            col = mix3(col, leaf_col, tint.clamp(0.0, 0.72));
        }
    }
    (col, side, false, emissive, soil_ok)
}

/// Sample the far-terrain sRGB colour, surface layer height, and water flag at
/// sphere direction `d` for held map rendering.
pub fn sample_map_color(clim: &ClimateGen, spec: &PlanetSpec, d: Vec3, step_blocks: f32) -> ([u8; 3], i32, bool) {
    let s = clim.sample_coarse4([d, d, d, d])[0];
    let (col, _, is_water, _, _) = sample_surface_visual(s, spec, d, step_blocks);
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    ([to_u8(col[0]), to_u8(col[1]), to_u8(col[2])], s.height, is_water)
}

/// Evaluate exact unit sphere direction for grid coordinate `(r, c)` directly from
/// the icosahedron face corners (matching `Lattice::position`), so every child vertex
/// `(2r, 2c)` hits the exact same sphere point as parent vertex `(r, c)`.
fn patch_dir(lat: &Lattice, key: PatchKey, r: usize, c: usize) -> Vec3 {
    let fc = lat.face_corners(key.face as usize);
    let side = (1u32 << key.depth) as f64;
    let inv_s = 1.0 / PATCH_STEPS as f64;
    let cc = key.corner_coords();
    let wb = r as f64 * inv_s;
    let wc = c as f64 * inv_s;
    let wa = 1.0 - wb - wc;
    let fi = (cc[0].0 as f64 * wa + cc[1].0 as f64 * wb + cc[2].0 as f64 * wc) / side;
    let fj = (cc[0].1 as f64 * wa + cc[1].1 as f64 * wb + cc[2].1 as f64 * wc) / side;
    let fk = (1.0 - fi - fj).max(0.0);
    (fc[0] * fk + fc[1] * fi + fc[2] * fj).normalize().as_vec3()
}

struct GridData {
    dirs: [Vec3; SURFACE_VERTS],
    radii: [f32; SURFACE_VERTS],
    heights: [i32; SURFACE_VERTS],
    colors: [[f32; 3]; SURFACE_VERTS],
    side_colors: [[f32; 3]; SURFACE_VERTS],
    water: [bool; SURFACE_VERTS],
    emissive: [bool; SURFACE_VERTS],
    soil_ok: [bool; SURFACE_VERTS],
    biomes: [Biome; SURFACE_VERTS],
}

fn sample_patch_grid(lat: &Lattice, key: PatchKey, bounds: &PatchBounds, clim: &ClimateGen, spec: &PlanetSpec) -> GridData {
    let mut dirs = [Vec3::Y; SURFACE_VERTS];
    for r in 0..=PATCH_STEPS {
        for c in 0..=(PATCH_STEPS - r) {
            dirs[grid_idx(r, c)] = patch_dir(lat, key, r, c);
        }
    }
    let mut radii = [0.0f32; SURFACE_VERTS];
    let mut heights = [0i32; SURFACE_VERTS];
    let mut colors = [[0.0f32; 3]; SURFACE_VERTS];
    let mut side_colors = [[0.0f32; 3]; SURFACE_VERTS];
    let mut water = [false; SURFACE_VERTS];
    let mut emissive = [false; SURFACE_VERTS];
    let mut soil_ok = [false; SURFACE_VERTS];
    let mut biomes = [crate::defs::biomes::MEADOW; SURFACE_VERTS];

    let step_blocks = bounds.edge_blocks / PATCH_STEPS as f32;
    let sea_r = spec.radius(spec.sea_level as f32 + 0.88) - 0.05;
    // Slight inward radial bias prevents z-fighting on the 0.5-block boundary overlap with loaded hexes.
    let land_bias = 0.14f32;

    let mut idx = 0;
    while idx < SURFACE_VERTS {
        let mut ds = [Vec3::Y; 4];
        let count = (SURFACE_VERTS - idx).min(4);
        ds[..count].copy_from_slice(&dirs[idx..idx + count]);
        let samples = clim.sample_coarse4(ds);
        for (lane, &s) in samples.iter().enumerate().take(count) {
            let k = idx + lane;
            let (col, side, is_water, is_emissive, is_soil) = sample_surface_visual(s, spec, dirs[k], step_blocks);
            heights[k] = s.height;
            biomes[k] = s.primary;
            colors[k] = col;
            side_colors[k] = side;
            water[k] = is_water;
            emissive[k] = is_emissive;
            soil_ok[k] = is_soil;
            radii[k] = if is_water {
                sea_r
            } else {
                spec.layer_radius(s.height + 1) - land_bias
            };
        }
        idx += 4;
    }
    GridData { dirs, radii, heights, colors, side_colors, water, emissive, soil_ok, biomes }
}

/// Apply saved player edits (tall towers or deep pits) to the nearest grid vertices in this patch.
fn apply_edits(key: PatchKey, lat: &Lattice, spec: &PlanetSpec, edits: &CoarseEdits, g: &mut GridData) {
    let face_edits = &edits.faces[key.face as usize];
    if face_edits.is_empty() {
        return;
    }
    let scale = lat.n / (1usize << key.depth);
    let (i0, j0) = (key.ui as usize * scale, key.uj as usize * scale);
    let step = scale as f32 / PATCH_STEPS as f32;
    let sea_r = spec.radius(spec.sea_level as f32 + 0.88) - 0.05;

    for e in face_edits {
        let (ei, ej) = (e.i as usize, e.j as usize);
        if ei < i0 || ej < j0 || ei > i0 + scale || ej > j0 + scale {
            continue;
        }
        let (fr, fc) = if !key.down {
            let di = ei - i0;
            let dj = ej - j0;
            if di + dj > scale {
                continue;
            }
            (di as f32 / step, dj as f32 / step)
        } else {
            let di = (i0 + scale) - ei;
            let dj = (j0 + scale) - ej;
            if di + dj > scale {
                continue;
            }
            (di as f32 / step, dj as f32 / step)
        };
        let r = (fr.round() as usize).min(PATCH_STEPS);
        let c = (fc.round() as usize).min(PATCH_STEPS - r);
        let k = grid_idx(r, c);
        let h_gen = g.heights[k];
        if let Some((top_k, blk)) = e.top_solid
            && top_k as i32 > h_gen
        {
            g.heights[k] = top_k as i32;
            g.radii[k] = spec.layer_radius(top_k as i32 + 1) - 0.14;
            g.colors[k] = blk.coarse_color();
            g.side_colors[k] = blk.coarse_side_color();
            g.water[k] = false;
            g.emissive[k] = blk.coarse_emissive();
            g.soil_ok[k] = false;
        } else if let Some(air_k) = e.min_air
            && (air_k as i32) <= h_gen
        {
            let pit_h = (air_k as i32 - 1).max(0);
            g.heights[k] = pit_h;
            g.water[k] = pit_h < spec.sea_level;
            g.radii[k] = if g.water[k] { sea_r } else { spec.layer_radius(pit_h + 1) - 0.14 };
            let c = if g.water[k] {
                blend_water_over_seabed(crate::defs::blocks::STONE.coarse_color(), (spec.sea_level - pit_h) as f32)
            } else {
                crate::defs::blocks::STONE.coarse_color()
            };
            g.colors[k] = c;
            g.side_colors[k] = c;
            g.soil_ok[k] = false;
        }
    }
}

/// Compute area-weighted smooth normals across the patch surface.
fn compute_normals(g: &GridData) -> [Vec3; SURFACE_VERTS] {
    let mut acc = [Vec3::ZERO; SURFACE_VERTS];
    for r in 0..PATCH_STEPS {
        let cols = PATCH_STEPS - r;
        for c in 0..cols {
            let i0 = grid_idx(r, c);
            let i1 = grid_idx(r + 1, c);
            let i2 = grid_idx(r, c + 1);
            let p0 = g.dirs[i0] * g.radii[i0];
            let p1 = g.dirs[i1] * g.radii[i1];
            let p2 = g.dirs[i2] * g.radii[i2];
            let n = (p1 - p0).cross(p2 - p0);
            acc[i0] += n;
            acc[i1] += n;
            acc[i2] += n;
            if c + 1 < cols {
                let i3 = grid_idx(r + 1, c + 1);
                let p3 = g.dirs[i3] * g.radii[i3];
                let n2 = (p3 - p1).cross(p2 - p1);
                acc[i1] += n2;
                acc[i3] += n2;
                acc[i2] += n2;
            }
        }
    }
    std::array::from_fn(|k| {
        if g.water[k] {
            g.dirs[k]
        } else {
            acc[k].normalize_or(g.dirs[k])
        }
    })
}

/// Radial delta `parent_r - own_r` so odd vertices morph smoothly onto the parent grid at `morph = 1`.
fn compute_morph_dr(radii: &[f32; SURFACE_VERTS]) -> [f32; SURFACE_VERTS] {
    let mut dr = [0.0f32; SURFACE_VERTS];
    for r in 0..=PATCH_STEPS {
        for c in 0..=(PATCH_STEPS - r) {
            let k = grid_idx(r, c);
            let parent_r = match (r & 1, c & 1) {
                (0, 0) => radii[k],
                (1, 0) => 0.5 * (radii[grid_idx(r - 1, c)] + radii[grid_idx(r + 1, c)]),
                (0, 1) => 0.5 * (radii[grid_idx(r, c - 1)] + radii[grid_idx(r, c + 1)]),
                _ => 0.5 * (radii[grid_idx(r + 1, c - 1)] + radii[grid_idx(r - 1, c + 1)]),
            };
            dr[k] = parent_r - radii[k];
        }
    }
    dr
}

/// Emit tall landmark pyramids for above-ground structures (Hexfolk courts,
/// watchcairns, sun spires, and shallow wrecks) so they stay visible across
/// coarse distant terrain.
fn emit_structure_marks(
    key: PatchKey,
    q: &crate::world::structures::LandmarkQuery<'_>,
    bounds: &PatchBounds,
    verts: &mut Vec<CoarseVertex>,
) -> usize {
    let step = bounds.edge_blocks / PATCH_STEPS as f32;
    if step > 11.0 {
        return 0;
    }
    let div = 1usize << key.depth;
    if div == 0 || q.lat.n < div {
        return 0;
    }
    let scale = q.lat.n / div;
    let i0 = key.ui as usize * scale;
    let j0 = key.uj as usize * scale;
    let i1 = (i0 + scale).min(q.lat.n);
    let j1 = (j0 + scale).min(q.lat.n);
    let mut emitted = 0usize;
    crate::world::structures::landmarks_in_box(
        q,
        key.face,
        (i0 as u32, i1 as u32),
        (j0 as u32, j1 as u32),
        Some((i0 as u32, j0 as u32, scale as u32, key.down)),
        |pt, floor, kind| {
            if emitted >= MAX_CROWNS {
                return;
            }
            let up = q.lat.position(pt).as_vec3();
            let (e1, e2) = crate::planet::tangent_frame(up);
            let (base_col, tip_col, height, width, emissive) = match kind {
                crate::world::structures::LandmarkKind::Court => (
                    [0.92, 0.56, 0.18],
                    [1.00, 0.90, 0.48],
                    (17.0 + step * 0.35).min(21.0),
                    (1.6 + step * 0.10).min(2.6),
                    true,
                ),
                crate::world::structures::LandmarkKind::Tower => (
                    [0.07, 0.44, 0.98],
                    [0.19, 0.97, 1.00],
                    (15.0 + step * 0.30).min(18.5),
                    (1.4 + step * 0.08).min(2.2),
                    true,
                ),
                crate::world::structures::LandmarkKind::SunSpire => (
                    [0.86, 0.08, 0.32],
                    [1.00, 0.34, 0.63],
                    (15.0 + step * 0.30).min(18.5),
                    (1.4 + step * 0.08).min(2.2),
                    true,
                ),
                crate::world::structures::LandmarkKind::Wreck => (
                    [0.64, 0.44, 0.24],
                    [0.95, 0.88, 0.66],
                    (9.0 + step * 0.15).min(11.0),
                    (1.1 + step * 0.06).min(1.7),
                    false,
                ),
            };
            let base_r = q.spec.layer_radius((floor + 1).clamp(1, q.spec.layers - 1));
            let tip_r = q.spec.layer_radius((floor + height.round() as i32).min(q.spec.layers - 1));
            let base_c = up * base_r;
            let tip = up * tip_r;
            let offsets = [e1 * width, e2 * width, -e1 * width, -e2 * width];
            for off in offsets {
                let n = (off.normalize() * 0.70 + up * 0.70).normalize();
                verts.push(CoarseVertex {
                    pos: (base_c + off).to_array(),
                    normal_flags: pack_normal_flags(n, key.depth, false, emissive, false, true),
                    color: pack_color(base_col, 0.95),
                    morph_dr: 0.0,
                });
            }
            verts.push(CoarseVertex {
                pos: tip.to_array(),
                normal_flags: pack_normal_flags(up, key.depth, false, emissive, false, true),
                color: pack_color(tip_col, 1.0),
                morph_dr: 0.0,
            });
            emitted += 1;
        },
    );
    emitted
}

/// Emit sparse low-poly 3D canopy pyramids for forested patches near the full-detail ring.
fn emit_forest_crowns(key: PatchKey, bounds: &PatchBounds, spec: &PlanetSpec, seed: u64, g: &GridData, limit: usize, verts: &mut Vec<CoarseVertex>) -> usize {
    let step = bounds.edge_blocks / PATCH_STEPS as f32;
    if step > 8.5 || limit == 0 {
        return 0;
    }
    let mut crowns = 0usize;
    let cell_area = step * step;
    // Scale crown size slightly with step so trees remain readable at mid range.
    let width = (1.9 + step * 0.22).min(3.4);
    for r in 1..PATCH_STEPS {
        for c in 1..(PATCH_STEPS - r) {
            if crowns >= limit {
                return crowns;
            }
            let k = grid_idx(r, c);
            if !g.soil_ok[k] {
                continue;
            }
            let (dens, leaf_col, avg_tall, leaf_glow, is_spire) = canopy_info(g.biomes[k]);
            if dens <= 0.0 {
                continue;
            }
            let p_tree = (1.0 - (1.0 - dens).powf(cell_area * 0.45)).clamp(0.0, 0.35);
            let h = hash01((key.face as i64) * 1_000_003 + (key.ui as i64) * 4099 + r as i64, (key.uj as i64) * 4099 + c as i64, key.depth as i64, seed ^ 0xF02E_5711);
            if h >= p_tree {
                continue;
            }
            let up = g.dirs[k];
            let (e1, e2) = crate::planet::tangent_frame(up);
            let cw = if is_spire { width * 0.85 } else { width * 1.2 };
            let ch = if is_spire { avg_tall + 2.0 } else { (avg_tall * 0.72).max(2.5) };
            let base_r = g.radii[k] + 0.5;
            let tip_r = spec.layer_radius((g.heights[k] + ch.round() as i32).min(spec.layers - 1));
            let base_c = up * base_r;
            let tip = up * tip_r;
            let dark = [leaf_col[0] * 0.78, leaf_col[1] * 0.78, leaf_col[2] * 0.78];
            let bright = [(leaf_col[0] * 1.06).min(1.0), (leaf_col[1] * 1.06).min(1.0), (leaf_col[2] * 1.06).min(1.0)];
            let offsets = [e1 * cw, e2 * cw, -e1 * cw, -e2 * cw];
            for off in offsets {
                let n = (off.normalize() * 0.65 + up * 0.75).normalize();
                verts.push(CoarseVertex {
                    pos: (base_c + off).to_array(),
                    normal_flags: pack_normal_flags(n, key.depth, false, leaf_glow, false, true),
                    color: pack_color(dark, 0.85),
                    morph_dr: 0.0,
                });
            }
            verts.push(CoarseVertex {
                pos: tip.to_array(),
                normal_flags: pack_normal_flags(up, key.depth, false, leaf_glow, false, true),
                color: pack_color(bright, 1.0),
                morph_dr: 0.0,
            });
            crowns += 1;
        }
    }
    crowns
}

/// Build one coarse terrain patch mesh from scratch (deterministic, thread-safe).
pub fn build_patch(
    key: PatchKey,
    lat: &Lattice,
    spec: &PlanetSpec,
    clim: &ClimateGen,
    seed: u64,
    gen_version: u32,
    edits: &CoarseEdits,
) -> BuiltPatch {
    let t0 = std::time::Instant::now();
    let bounds = key.bounds(lat, spec);
    let mut g = sample_patch_grid(lat, key, &bounds, clim, spec);
    apply_edits(key, lat, spec, edits, &mut g);
    let normals = compute_normals(&g);
    let morph_dr = compute_morph_dr(&g.radii);

    // Blend steep land slopes toward the surface block's side colour (e.g. brown dirt on grassy hills)
    // so terraced hillsides match full-detail hex walls across the handover boundary.
    for (k, &n) in normals.iter().enumerate() {
        if !g.water[k] {
            let cos_s = n.dot(g.dirs[k]).clamp(0.0, 1.0);
            let sin_s = (1.0 - cos_s * cos_s).max(0.0).sqrt();
            let cliff = ((sin_s - 0.14) * 1.15).clamp(0.0, 0.76);
            if cliff > 0.0 {
                g.colors[k] = mix3(g.colors[k], g.side_colors[k], cliff);
            }
        }
    }

    let mut verts = Vec::with_capacity(MAX_PATCH_VERTS);
    // 1. Surface vertices
    for k in 0..SURFACE_VERTS {
        let p = g.dirs[k] * g.radii[k];
        verts.push(CoarseVertex {
            pos: p.to_array(),
            normal_flags: pack_normal_flags(normals[k], key.depth, g.water[k], g.emissive[k], false, false),
            color: pack_color(g.colors[k], 1.0),
            morph_dr: morph_dr[k],
        });
    }
    // 2. Skirt vertices dropping down along the 3 perimeter edges to seal LOD seams & cliffs.
    let skirt_drop = (bounds.edge_blocks * 0.14).clamp(10.0, 44.0);
    for k in edge_ring_indices() {
        let p = g.dirs[k] * (g.radii[k] - skirt_drop).max(1.0);
        let sc = g.side_colors[k];
        let col = [sc[0] * 0.88, sc[1] * 0.88, sc[2] * 0.88];
        verts.push(CoarseVertex {
            pos: p.to_array(),
            normal_flags: pack_normal_flags(normals[k], key.depth, g.water[k], g.emissive[k], true, false),
            color: pack_color(col, 0.9),
            morph_dr: morph_dr[k],
        });
    }
    // 3. Far-terrain landmark beacons for courts & above-ground structures, plus forest crowns.
    let lq = crate::world::structures::LandmarkQuery { lat, clim, spec, seed, gen_version };
    let marks = emit_structure_marks(key, &lq, &bounds, &mut verts);
    let crowns = marks + emit_forest_crowns(key, &bounds, spec, seed, &g, MAX_CROWNS - marks, &mut verts);
    let index_count = ((BASE_TRIS + crowns * 4) * 3) as u32;
    let build_ms = t0.elapsed().as_secs_f32() * 1000.0;
    BuiltPatch {
        key,
        edit_rev: edits.rev,
        verts,
        index_count,
        bounds,
        build_ms,
    }
}
