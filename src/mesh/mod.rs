//! Chunk meshing. A chunk is one group of tile columns and CL layers. Every
//! block is a hexagonal (or pentagonal) prism between two layer radii. All
//! faces are written as quads so one shared index buffer serves every mesh:
//! a hexagon top is two quads, a pentagon top is one quad and one triangle
//! written as a quad with a repeated corner.

use crate::planet::{self, Grid};
use crate::defs::looks::Material;
use crate::world::{fluid_surface, is_fluid, Block, World, AIR};

mod chunk;
pub mod light;
pub use chunk::{frame_board, mesh_chunk_mode};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::sync::LazyLock;

/// Layers per chunk.
pub const CL: i32 = 16;
/// Room for chunk ids per column of tiles: columns have at most
/// `MAX_CHUNKS_Y * CL` layers, so a chunk id never depends on the layer count.
pub const MAX_CHUNKS_Y: usize = 16;
/// Margin below minimum neighbor surface height kept in `MeshMode::Surface`.
pub const SURFACE_CAVE_MARGIN: i32 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeshMode {
    Full,
    Surface,
}

static HEX_UV_PACKED: LazyLock<[u32; 6]> = LazyLock::new(|| {
    let mut a = [0u32; 6];
    for (i, slot) in a.iter_mut().enumerate() {
        let ang = i as f32 / 6.0 * std::f32::consts::TAU;
        let u = ((0.5 + 0.5 * ang.cos()).clamp(0.0, 1.0) * 255.0).round() as u32;
        let v = ((0.5 + 0.5 * ang.sin()).clamp(0.0, 1.0) * 255.0).round() as u32;
        *slot = (u << 12) | (v << 20);
    }
    a
});

static PENT_UV_PACKED: LazyLock<[u32; 5]> = LazyLock::new(|| {
    let mut a = [0u32; 5];
    for (i, slot) in a.iter_mut().enumerate() {
        let ang = i as f32 / 5.0 * std::f32::consts::TAU;
        let u = ((0.5 + 0.5 * ang.cos()).clamp(0.0, 1.0) * 255.0).round() as u32;
        let v = ((0.5 + 0.5 * ang.sin()).clamp(0.0, 1.0) * 255.0).round() as u32;
        *slot = (u << 12) | (v << 20);
    }
    a
});

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    /// bits 0-7 material low 8 bits (bit 29 is material bit 8), 8-9 face kind,
    /// 10-11 ambient occlusion, 12-19 u, 20-27 v (0..255 maps to 0..1), 28 boon shimmer
    pub data: u32,
    /// sky light in bits 0-7 and block light in bits 8-15, 0..255 for
    /// light 0..15 (see `light::flat`)
    pub light: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ChunkKey {
    pub group: u32,
    pub cy: u8,
}

impl ChunkKey {
    pub fn id(&self) -> usize {
        self.group as usize * MAX_CHUNKS_Y + self.cy as usize
    }
    pub fn of_cell(world: &World, t: u32, k: i32) -> Option<ChunkKey> {
        if !(0..world.spec().layers).contains(&k) || t == planet::NONE {
            return None;
        }
        Some(ChunkKey { group: Grid::group_of(t), cy: (k / CL) as u8 })
    }
}

/// One more than the largest chunk id of `world`.
pub fn chunk_count(world: &World) -> usize {
    world.grid.group_count() * MAX_CHUNKS_Y
}

/// Every chunk of the loaded regions of `world`, in id order.
pub fn chunk_keys(world: &World) -> impl Iterator<Item = ChunkKey> + '_ {
    world.loaded_regions().flat_map(|r| region_chunk_keys(world, r))
}

/// Every chunk of region `r`, in id order.
pub fn region_chunk_keys(world: &World, r: usize) -> impl Iterator<Item = ChunkKey> + '_ {
    let cy_count = world.chunks_y() as u8;
    let first = (r * planet::GROUPS_PER_REGION) as u32;
    (first..first + planet::GROUPS_PER_REGION as u32).flat_map(move |group| (0..cy_count).map(move |cy| ChunkKey { group, cy }))
}

pub struct MeshData {
    pub opaque: Vec<Vertex>,
    pub water: Vec<Vertex>,
    /// plant cards, drawn with a shader that cuts out their gaps; kept
    /// apart so the shader for every other block has no `discard`, which
    /// lets the GPU skip hidden fragments
    pub cutout: Vec<Vertex>,
    /// meshed in full detail, so near enough to the camera that its
    /// see-through quads may need sorting
    pub near: bool,
    /// whether any opaque vertex receives sky light (underground-only chunks
    /// with zero sky light cannot cast sun or moon shadows)
    pub casts_shadow: bool,
    pub center: Vec3,
    pub radius: f32,
    pub max_r: f32,
    pub ang_r: f32,
}

/// Whether a face of `b` toward `nb` can be seen: not when `nb` hides it,
/// and not between two cells of the same fluid or see-through block.
fn face_visible(b: Block, nb: Block) -> bool {
    if crate::world::is_water(b) && nb.def().submerged {
        return false;
    }
    !nb.is_opaque() && !(nb == b && (is_fluid(b) || b.def().translucent))
}

#[inline]
fn tight_bounds(parts: [&[Vertex]; 3]) -> (Vec3, f32, f32, f32) {
    let mut mn = Vec3::splat(f32::MAX);
    let mut mx = Vec3::splat(f32::MIN);
    let mut max_r2 = 0.0f32;
    for v in parts.iter().flat_map(|p| p.iter()) {
        let p = Vec3::from(v.pos);
        mn = mn.min(p);
        mx = mx.max(p);
        max_r2 = max_r2.max(p.length_squared());
    }
    let center = (mn + mx) * 0.5;
    let dir = center.normalize_or(Vec3::Y);
    let mut r2 = 0.0f32;
    let mut min_dot = 1.0f32;
    for v in parts.iter().flat_map(|p| p.iter()) {
        let p = Vec3::from(v.pos);
        let d = p - center;
        r2 = r2.max(d.length_squared());
        let len = p.length();
        if len > 1e-4 {
            min_dot = min_dot.min(p.dot(dir) / len);
        }
    }
    let ang_r = min_dot.clamp(-1.0, 1.0).acos() + 0.005;
    (center, r2.sqrt() + 0.05, max_r2.sqrt() + 0.05, ang_r)
}

#[inline]
fn vert_packed(p: Vec3, uv_packed: u32, m: Material, kind: u32, ao: u32, light: u32) -> Vertex {
    Vertex { pos: p.to_array(), data: crate::defs::looks::pack_material(m) | (kind << 8) | (ao << 10) | uv_packed, light }
}

pub fn chunk_is_sealed_deep(world: &World, key: ChunkKey) -> bool {
    let k_top = (key.cy as i32 + 1) * CL;
    let floor = world.group_min_surface(key.group) as i32 - SURFACE_CAVE_MARGIN;
    k_top <= floor
}

#[inline]
pub fn vert(p: Vec3, uv: [f32; 2], m: Material, kind: u32, ao: u32) -> Vertex {
    let u = (uv[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let v = (uv[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    Vertex { pos: p.to_array(), data: crate::defs::looks::pack_material(m) | (kind << 8) | (ao << 10) | (u << 12) | (v << 20), light: light::OPEN }
}

/// Write a quad, flipping it if needed so it faces `outward`, and turning
/// the diagonal so ambient occlusion interpolates evenly.
pub fn emit_quad(out: &mut Vec<Vertex>, mut q: [Vertex; 4], outward: Vec3) {
    let p = |v: &Vertex| Vec3::from(v.pos);
    if (p(&q[1]) - p(&q[0])).cross(p(&q[2]) - p(&q[0])).dot(outward) < 0.0 {
        q.swap(1, 3);
    }
    let ao = |v: &Vertex| (v.data >> 10) & 3;
    if ao(&q[0]) + ao(&q[2]) < ao(&q[1]) + ao(&q[3]) {
        q.rotate_left(1);
    }
    out.extend_from_slice(&q);
}

/// Write a 4-, 5-, or 6-sided convex polygon as quads facing up (or down).
/// Tile corners are pre-sorted CCW seen from outside.
#[inline]
fn emit_polygon_ccw(out: &mut Vec<Vertex>, v: &[Vertex], up: bool) {
    let n = v.len();
    if up {
        out.extend_from_slice(&[v[0], v[1], v[2], v[3]]);
        if n == 6 {
            out.extend_from_slice(&[v[0], v[3], v[4], v[5]]);
        } else if n == 5 {
            out.extend_from_slice(&[v[0], v[3], v[4], v[4]]);
        }
    } else {
        out.extend_from_slice(&[v[3], v[2], v[1], v[0]]);
        if n == 6 {
            out.extend_from_slice(&[v[5], v[4], v[3], v[0]]);
        } else if n == 5 {
            out.extend_from_slice(&[v[4], v[4], v[3], v[0]]);
        }
    }
}

/// Mesh many chunks using the calling thread plus at most `extra_workers` scoped worker threads.
pub fn mesh_many_modes(world: &World, jobs: &[(ChunkKey, MeshMode)], total_threads: usize) -> Vec<(ChunkKey, MeshData)> {
    if jobs.is_empty() {
        return Vec::new();
    }
    let threads = total_threads.max(1).min(jobs.len());
    if threads == 1 {
        return jobs.iter().map(|&(k, m)| (k, mesh_chunk_mode(world, k, m))).collect();
    }
    let per = jobs.len().div_ceil(threads).max(1);
    let mut parts = jobs.chunks(per);
    let first = parts.next().unwrap_or(&[]);
    std::thread::scope(|s| {
        let handles: Vec<_> = parts
            .map(|part| s.spawn(move || part.iter().map(|&(k, m)| (k, mesh_chunk_mode(world, k, m))).collect::<Vec<_>>()))
            .collect();
        let mut out: Vec<(ChunkKey, MeshData)> = first.iter().map(|&(k, m)| (k, mesh_chunk_mode(world, k, m))).collect();
        for h in handles {
            out.extend(h.join().unwrap());
        }
        out
    })
}

/// Line segments outlining the prism of cell (t, k), pushed out slightly.
pub fn cell_outline_into(world: &World, t: u32, k: i32, pts: &mut Vec<[f32; 3]>) {
    pts.clear();
    let g = &world.grid;
    let n = g.sides(t);
    let c = g.center(t) * g.spec.radius(k as f32 + 0.5);
    let corners = g.corners(t);
    let at = |i: usize, y: f32| {
        let p = corners[i] * g.spec.radius(y);
        (c + (p - c) * 1.01).to_array()
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let (b0, b1) = (k as f32, k as f32 + 1.0);
        pts.push(at(i, b0));
        pts.push(at(j, b0));
        pts.push(at(i, b1));
        pts.push(at(j, b1));
        pts.push(at(i, b0));
        pts.push(at(i, b1));
    }
}

/// Number of damage stages drawn on a block being dug.
pub const DIG_STAGES: u8 = 10;
/// Block id the crack overlay uses for stage 0; stage s is CRACK_ID + s.
pub const CRACK_ID: Material = crate::defs::looks::CRACK_MATERIAL_BASE as Material;

/// Damage stage 0..DIG_STAGES-1 for dig progress 0..1.
pub fn dig_stage(progress: f32) -> u8 {
    ((progress.clamp(0.0, 1.0) * DIG_STAGES as f32) as u8).min(DIG_STAGES - 1)
}

/// Quads covering the visible faces of cell (t, k), pushed out slightly from
/// the prism, for drawing dig damage at `stage`.
pub fn cell_crack_into(world: &World, t: u32, k: i32, stage: u8, out: &mut Vec<Vertex>) {
    out.clear();
    let g = &world.grid;
    let n = g.sides(t);
    let cs = g.corners(t);
    let id = CRACK_ID + stage.min(DIG_STAGES - 1) as Material;
    let c = g.center(t) * g.spec.radius(k as f32 + 0.5);
    let at = |i: usize, y: f32| c + (cs[i] * g.spec.radius(y) - c) * 1.004;
    let uv_tab: &[u32] = if n == 6 { &*HEX_UV_PACKED } else { &*PENT_UV_PACKED };
    let (b0, b1) = (k as f32, k as f32 + 1.0);
    if !world.get(t, k + 1).is_opaque() {
        let v: Vec<Vertex> = (0..n).map(|i| vert_packed(at(i, b1), uv_tab[i], id, 0, 3, 0)).collect();
        emit_polygon_ccw(out, &v, true);
    }
    if !world.get(t, k - 1).is_opaque() {
        let v: Vec<Vertex> = (0..n).map(|i| vert_packed(at(i, b0), uv_tab[i], id, 1, 3, 0)).collect();
        emit_polygon_ccw(out, &v, false);
    }
    for i in 0..n {
        if world.get(g.neighbors(t)[i], k).is_opaque() {
            continue;
        }
        let j = (i + 1) % n;
        out.extend_from_slice(&[
            vert(at(i, b0), [0.0, 0.0], id, 2, 3),
            vert(at(j, b0), [1.0, 0.0], id, 2, 3),
            vert(at(j, b1), [1.0, 1.0], id, 2, 3),
            vert(at(i, b1), [0.0, 1.0], id, 2, 3),
        ]);
    }
}

/// An oriented box from a centre and three half-axis vectors, drawn with material `id`.
/// When `shade_faces` is true, the top and bottom faces of axis 1 use face kinds 0 and 1.
pub fn push_box(out: &mut Vec<Vertex>, c: Vec3, a: [Vec3; 3], id: Material, shade_faces: bool) {
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let n = a[axis] * sign;
            let u = a[(axis + 1) % 3];
            let v = a[(axis + 2) % 3];
            let fc = c + n;
            let kind = if shade_faces && axis == 1 {
                if sign > 0.0 { 0 } else { 1 }
            } else {
                2
            };
            let q = [
                vert(fc - u - v, [0.0, 0.0], id, kind, 3),
                vert(fc + u - v, [1.0, 0.0], id, kind, 3),
                vert(fc + u + v, [1.0, 1.0], id, kind, 3),
                vert(fc - u + v, [0.0, 1.0], id, kind, 3),
            ];
            emit_quad(out, q, n);
        }
    }
}

/// An oriented cube with uniform side-face shading (used for drops, projectiles and particles).
pub fn push_cube(out: &mut Vec<Vertex>, c: Vec3, a: [Vec3; 3], id: Material) {
    push_box(out, c, a, id, false);
}

/// One glyph of `crate::text`, its top left corner at `origin`; `x` and
/// `y` are the size of one glyph pixel across and up.
pub fn letter(out: &mut Vec<Vertex>, ch: char, origin: Vec3, x: Vec3, y: Vec3, front: Vec3, m: Material) {
    for (row,bits) in crate::text::glyph(ch).into_iter().enumerate() {
        let mut col = 0;
        while col < 5 {
            let start = col;
            while col < 5 && bits & (16 >> col) != 0 { col += 1; }
            if col == start { col += 1; continue; }
            let a = origin - y*row as f32 + x*start as f32;
            let b = a + x*(col-start) as f32;
            emit_quad(out, [a,b,b-y,a-y].map(|p| vert(p,[0.;2],m,2,3)), front);
        }
    }
}

/// One line of pale text on a dark plate, centred on `mid` and facing
/// `front`; `x` and `y` are the size of one glyph pixel.
pub fn push_label(out: &mut Vec<Vertex>, text: &str, mid: Vec3, x: Vec3, y: Vec3, front: Vec3) {
    let n = text.chars().count() as f32;
    let depth = front * x.length() * 0.5;
    push_box(out, mid, [x * (n * 3.0 + 1.0), y * 5.0, depth], crate::world::BASALT.material(), false);
    for (j, ch) in text.chars().enumerate() {
        let origin = mid + depth * 1.2 + x * ((j as f32 - n * 0.5) * 6.0 + 0.5) + y * 3.5;
        letter(out, ch, origin, x, y, front, crate::world::SNOW.material());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::{Grid, PlanetSpec};
    use crate::world::{LAMP, STONE};

    /// The block light of every corner of the top face of cell (t, k), by
    /// corner position.
    fn top_corners(world: &World, t: u32, k: i32) -> Vec<(Vec3, u32, u32)> {
        let m = mesh_chunk_mode(world, ChunkKey::of_cell(world, t, k).unwrap(), MeshMode::Full);
        let r = world.spec().layer_radius(k + 1);
        world.grid.corners(t)[..world.grid.sides(t)]
            .iter()
            .map(|&c| {
                let at = c * r;
                let v = m.opaque.iter().find(|v| Vec3::from(v.pos).distance(at) < 1e-4 && (v.data >> 8) & 3 == 0).expect("top corner");
                (at, v.light >> 8, (v.data >> 10) & 3)
            })
            .collect()
    }

    #[test]
    fn corners_average_the_light_around_them_and_match_across_columns() {
        let mut world = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        let t = world.grid.locate(Vec3::new(0.2, 0.7, 0.6).normalize());
        let pocket = world.grid.ring(t, 2);
        for &p in &pocket {
            for k in 40..=41 {
                world.set_raw(p, k, AIR);
            }
        }
        world.set_raw(t, 40, LAMP);
        world.relight();
        let nb = world.grid.neighbors(t)[0];
        assert_eq!((world.block_light(nb, 40), world.block_light(pocket[pocket.len() - 1], 40)), (14, 13));
        let corners = top_corners(&world, nb, 39);
        // the two corners beside the lamp see it from two cells lit 14 (the lamp
        // itself is solid and adds nothing) and are darkened by it
        let beside: Vec<_> = corners.iter().filter(|c| world.grid.corners(t).iter().any(|&tc| (tc * world.spec().layer_radius(40)).distance(c.0) < 1e-4)).collect();
        assert_eq!(beside.len(), 2);
        assert!(beside.iter().all(|c| c.1 == 14 * 17 && c.2 == 2), "{beside:?}");
        assert!(corners.iter().all(|c| (13 * 17..=14 * 17).contains(&c.1)));
        // every corner a neighbouring floor face shares has the same light, so no step shows
        for other in world.grid.neighbors(nb) {
            if world.get(other, 40) != AIR {
                continue;
            }
            for (p, l, _) in top_corners(&world, other, 39) {
                if let Some(c) = corners.iter().find(|c| c.0.distance(p) < 1e-4) {
                    assert_eq!(c.1, l);
                }
            }
        }
        assert_eq!(world.get(t, 50), STONE);
        // the open surface is lit by the sky at full strength
        let m = mesh_chunk_mode(&world, ChunkKey::of_cell(&world, t, 50).unwrap(), MeshMode::Full);
        assert!(m.opaque.iter().filter(|v| (v.data >> 8) & 3 == 0 && Vec3::from(v.pos).length() > world.spec().layer_radius(51) - 1e-3).all(|v| v.light & 255 == 255));
    }

    #[test]
    fn a_plant_is_two_crossed_double_sided_cards_kept_apart_from_solid_blocks() {
        let mut pw = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        let t = pw.grid.locate(Vec3::new(0.2, 0.7, 0.6).normalize());
        pw.set_edit(t, 51, crate::world::TALL_GRASS);
        let pm = mesh_chunk_mode(&pw, ChunkKey::of_cell(&pw, t, 51).unwrap(), MeshMode::Full);
        let grass = |l: &[Vertex]| l.iter().filter(|v| crate::defs::looks::unpack_material(v.data) == crate::world::TALL_GRASS.0).copied().collect::<Vec<_>>();
        let plant_verts = grass(&pm.cutout);
        assert_eq!(plant_verts.len(), 16);
        assert!(grass(&pm.opaque).is_empty());
        assert!(plant_verts.iter().all(|v| ((v.data >> 8) & 3) == 3));
    }

    #[test]
    fn glass_is_blended_and_hides_only_the_faces_between_panes() {
        use crate::world::{GLASS, PITCH_TORCH};
        let mut w = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        let t = w.grid.locate(Vec3::new(0.2, 0.7, 0.6).normalize());
        let n = w.grid.neighbors(t)[0];
        let count = |w: &World, b: Block| {
            let m = mesh_chunk_mode(w, ChunkKey::of_cell(w, t, 51).unwrap(), MeshMode::Full);
            let of = |l: &[Vertex]| l.iter().filter(|v| crate::defs::looks::unpack_material(v.data) == b.0).count();
            (of(&m.opaque), of(&m.water))
        };
        w.set_edit(t, 51, GLASS);
        // six sides of 4 vertices and a top cap; the floor hides the bottom
        let (opaque, one) = count(&w, GLASS);
        assert_eq!(opaque, 0);
        w.set_edit(n, 51, GLASS);
        assert_eq!(count(&w, GLASS).1, 2 * (one - 4), "no faces between two panes");
        w.set_edit(n, 51, STONE);
        assert_eq!(count(&w, GLASS).1, one - 4);
        assert!(count(&w, STONE).0 > 0, "stone shows through glass");
        // a torch is a stem box and a head box in the opaque list
        w.set_edit(t, 51, crate::world::Voxel::new(PITCH_TORCH, 1));
        assert_eq!(count(&w, PITCH_TORCH), (6 * 4, 0));
        assert_eq!(count(&w, crate::world::LOG).0, 6 * 4);
    }

    #[test]
    fn building_blocks_mesh_on_hexagons_and_pentagons() {
        use crate::world::{BRICK_STEP, COFFER, CRATE, HATCH, LADDER, MARKER, PLANK_SLAB, ROPE, Voxel};
        let mut w = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        let hex = (0..w.grid.id_space() as u32).find(|&t| w.grid.is_tile(t) && w.grid.sides(t) == 6).unwrap();
        let pent = (0..w.grid.id_space() as u32).find(|&t| w.grid.is_tile(t) && w.grid.sides(t) == 5).unwrap();
        let samples = [
            (hex, 51, Voxel::new(CRATE, 0)),
            (hex, 52, Voxel::new(COFFER, 0)),
            (hex, 53, Voxel::new(LADDER, 0)),
            (hex, 54, Voxel::new(ROPE, 0)),
            (hex, 55, Voxel::new(PLANK_SLAB, 0)),
            (hex, 56, Voxel::new(PLANK_SLAB, 1)),
            (hex, 57, Voxel::new(PLANK_SLAB, 2)),
            (hex, 58, Voxel::new(BRICK_STEP, 2)),
            (hex, 59, Voxel::new(HATCH, 0)),
            (hex, 60, Voxel::new(HATCH, 1)),
            (hex, 61, Voxel::new(MARKER, 4)),
            (pent, 51, Voxel::new(BRICK_STEP, 3)),
            (pent, 52, Voxel::new(HATCH, 1)),
        ];
        for (t, k, v) in samples {
            w.set_edit(t, k, v);
        }
        for (t, k) in [(hex, 51), (hex, 58), (pent, 51)] {
            let m = mesh_chunk_mode(&w, ChunkKey::of_cell(&w, t, k).unwrap(), MeshMode::Full);
            assert!(!m.opaque.is_empty());
            assert_eq!(m.opaque.len() % 4, 0);
        }
    }
}
