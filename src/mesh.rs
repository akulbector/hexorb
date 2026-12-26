//! Chunk meshing. A chunk is one group of tile columns and CL layers. Every
//! block is a hexagonal (or pentagonal) prism between two layer radii. All
//! faces are written as quads so one shared index buffer serves every mesh:
//! a hexagon top is two quads, a pentagon top is one quad and one triangle
//! written as a quad with a repeated corner.

use crate::planet::{self, LAYER_RADII, LAYERS};
use crate::defs::looks::Material;
use crate::world::{fluid_surface, is_fluid, is_lava, is_water, Block, World, AIR};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::sync::LazyLock;

/// Layers per chunk.
pub const CL: i32 = 16;
pub const CHUNKS_Y: i32 = LAYERS / CL;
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
    /// bits 0-7 block, 8-9 face kind, 10-11 ambient occlusion,
    /// 12-19 u and 20-27 v (0..255 maps to 0..1)
    pub data: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ChunkKey {
    pub group: u32,
    pub cy: u8,
}

impl ChunkKey {
    pub fn id(&self) -> usize {
        self.group as usize * CHUNKS_Y as usize + self.cy as usize
    }
    pub fn from_id(id: usize) -> ChunkKey {
        ChunkKey { group: (id / CHUNKS_Y as usize) as u32, cy: (id % CHUNKS_Y as usize) as u8 }
    }
    pub fn of_cell(world: &World, t: u32, k: i32) -> Option<ChunkKey> {
        if !(0..LAYERS).contains(&k) || t == planet::NONE {
            return None;
        }
        Some(ChunkKey { group: world.grid.group_of[t as usize], cy: (k / CL) as u8 })
    }
}

pub fn chunk_count(world: &World) -> usize {
    world.grid.groups.len() * CHUNKS_Y as usize
}

pub struct MeshData {
    pub opaque: Vec<Vertex>,
    pub water: Vec<Vertex>,
    pub center: Vec3,
    pub radius: f32,
    pub max_r: f32,
    pub ang_r: f32,
}

fn face_visible(b: Block, nb: Block) -> bool {
    if is_water(b) {
        !is_water(nb) && !nb.is_opaque()
    } else if is_lava(b) {
        !is_lava(nb) && !nb.is_opaque()
    } else {
        !nb.is_opaque()
    }
}

#[inline]
fn tight_bounds(opaque: &[Vertex], water: &[Vertex]) -> (Vec3, f32, f32, f32) {
    let mut mn = Vec3::splat(f32::MAX);
    let mut mx = Vec3::splat(f32::MIN);
    let mut max_r2 = 0.0f32;
    for v in opaque.iter().chain(water.iter()) {
        let p = Vec3::from(v.pos);
        mn = mn.min(p);
        mx = mx.max(p);
        max_r2 = max_r2.max(p.length_squared());
    }
    let center = (mn + mx) * 0.5;
    let dir = center.normalize_or(Vec3::Y);
    let mut r2 = 0.0f32;
    let mut min_dot = 1.0f32;
    for v in opaque.iter().chain(water.iter()) {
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
fn vert_packed(p: Vec3, uv_packed: u32, m: Material, kind: u32, ao: u32) -> Vertex {
    Vertex { pos: p.to_array(), data: m as u32 | (kind << 8) | (ao << 10) | uv_packed }
}

pub fn chunk_is_sealed_deep(world: &World, key: ChunkKey) -> bool {
    let gi = key.group as usize;
    let k_top = (key.cy as i32 + 1) * CL;
    let floor = world.group_min_surface[gi] as i32 - SURFACE_CAVE_MARGIN;
    k_top <= floor
}

pub fn mesh_chunk_mode(world: &World, key: ChunkKey, mode: MeshMode) -> MeshData {
    let mut out = MeshData {
        opaque: Vec::new(),
        water: Vec::new(),
        center: Vec3::ZERO,
        radius: 0.0,
        max_r: 0.0,
        ang_r: 0.0,
    };
    if mode == MeshMode::Surface && chunk_is_sealed_deep(world, key) {
        return out;
    }
    let tiles = &world.grid.groups[key.group as usize];
    let k0 = key.cy as i32 * CL;
    let k1 = k0 + CL;
    let lay = LAYERS as usize;
    let cells = &world.cells;
    let any = tiles.iter().any(|&t| {
        let base = t as usize * lay + k0 as usize;
        cells[base..base + CL as usize].iter().any(|v| v.block() != AIR)
    });
    if !any {
        return out;
    }
    let g = &world.grid;
    let radii = &*LAYER_RADII;
    let hex_uv = &*HEX_UV_PACKED;
    let pent_uv = &*PENT_UV_PACKED;
    let surface_only = mode == MeshMode::Surface;
    let op = |t: u32, k: i32| -> u32 {
        if k < 0 {
            1
        } else if k >= LAYERS {
            0
        } else {
            cells[t as usize * lay + k as usize].block().is_opaque() as u32
        }
    };
    for &t in tiles {
        let k_start = if surface_only {
            let floor = (world.min_nbr_height[t as usize] as i32 - SURFACE_CAVE_MARGIN).max(0);
            if floor >= k1 {
                continue;
            }
            k0.max(floor)
        } else {
            k0
        };
        let n = g.sides[t as usize] as usize;
        let cs = &g.corners[t as usize];
        let nb = &g.nbr[t as usize];
        let uv_tab: &[u32] = if n == 6 { hex_uv } else { pent_uv };
        let t_base = t as usize * lay;
        let col = &cells[t_base..t_base + lay];
        for k in k_start..k1 {
            let cell = col[k as usize];
            let b = cell.block();
            if b == AIR {
                continue;
            }
            let fluid = is_fluid(b);
            let m = b.material();
            let top_h = if fluid { fluid_surface(world, t, k, cell) } else { 1.0 };
            let rb = radii[k as usize];
            let rt = if fluid && top_h != 1.0 {
                planet::radius(k as f32 + top_h)
            } else {
                radii[k as usize + 1]
            };
            let target = if is_water(b) { &mut out.water } else { &mut out.opaque };
            let ao_ok = !fluid;
            // top
            let above = if k + 1 < LAYERS { col[k as usize + 1].block() } else { AIR };
            if face_visible(b, above) || (fluid && top_h < 1.0 && !above.is_opaque()) {
                let mut v = [Vertex::zeroed(); 6];
                if ao_ok && k + 1 < LAYERS {
                    let kp1 = (k + 1) as usize;
                    let mut nb_op = [0u32; 6];
                    for i in 0..n {
                        nb_op[i] = cells[nb[i] as usize * lay + kp1].block().is_opaque() as u32;
                    }
                    for i in 0..n {
                        let a1 = nb_op[(i + n - 1) % n];
                        let a2 = nb_op[i];
                        let ao = 3 - a1 - a2 - (a1 & a2);
                        v[i] = vert_packed(cs[i] * rt, uv_tab[i], m, 0, ao);
                    }
                } else {
                    for i in 0..n {
                        v[i] = vert_packed(cs[i] * rt, uv_tab[i], m, 0, 3);
                    }
                }
                emit_polygon_ccw(target, &v[..n], true);
            }
            // bottom
            if k > 0 {
                let below = col[k as usize - 1].block();
                if face_visible(b, below) {
                    let mut v = [Vertex::zeroed(); 6];
                    for i in 0..n {
                        v[i] = vert_packed(cs[i] * rb, uv_tab[i], m, 1, 2);
                    }
                    emit_polygon_ccw(target, &v[..n], false);
                }
            }
            // sides
            let v_top_packed = if fluid && top_h != 1.0 {
                ((top_h.clamp(0.0, 1.0) * 255.0).round() as u32) << 20
            } else {
                255u32 << 20
            };
            for i in 0..n {
                let other = nb[i];
                let nbb = cells[other as usize * lay + k as usize].block();
                if !face_visible(b, nbb) {
                    continue;
                }
                let j = if i + 1 < n { i + 1 } else { 0 };
                let (ao_bl, ao_br, ao_tr, ao_tl) = if ao_ok {
                    let left = nb[if i == 0 { n - 1 } else { i - 1 }];
                    let right = nb[j];
                    let up = op(other, k + 1);
                    let dn = op(other, k - 1);
                    let l = cells[left as usize * lay + k as usize].block().is_opaque() as u32;
                    let r = cells[right as usize * lay + k as usize].block().is_opaque() as u32;
                    let f = |a: u32, c: u32| 3 - a - c - (a & c);
                    (f(dn, l), f(dn, r), f(up, r), f(up, l))
                } else {
                    (3, 3, 3, 3)
                };
                let mut q = [
                    vert_packed(cs[i] * rb, 0, m, 2, ao_bl),
                    vert_packed(cs[j] * rb, 255 << 12, m, 2, ao_br),
                    vert_packed(cs[j] * rt, (255 << 12) | v_top_packed, m, 2, ao_tr),
                    vert_packed(cs[i] * rt, v_top_packed, m, 2, ao_tl),
                ];
                if ao_bl + ao_tr < ao_br + ao_tl {
                    q.rotate_left(1);
                }
                target.extend_from_slice(&q);
            }
        }
    }
    if !out.opaque.is_empty() || !out.water.is_empty() {
        let (c, r, max_r, ang_r) = tight_bounds(&out.opaque, &out.water);
        out.center = c;
        out.radius = r;
        out.max_r = max_r;
        out.ang_r = ang_r;
    }
    out
}

#[inline]
pub fn vert(p: Vec3, uv: [f32; 2], m: Material, kind: u32, ao: u32) -> Vertex {
    let u = (uv[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let v = (uv[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    Vertex { pos: p.to_array(), data: m as u32 | (kind << 8) | (ao << 10) | (u << 12) | (v << 20) }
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

/// Write a pentagon or hexagon as quads facing up (or down).
/// Tile corners are pre-sorted CCW seen from outside.
#[inline]
fn emit_polygon_ccw(out: &mut Vec<Vertex>, v: &[Vertex], up: bool) {
    let n = v.len();
    if up {
        out.extend_from_slice(&[v[0], v[1], v[2], v[3]]);
        if n == 6 {
            out.extend_from_slice(&[v[0], v[3], v[4], v[5]]);
        } else {
            out.extend_from_slice(&[v[0], v[3], v[4], v[4]]);
        }
    } else {
        out.extend_from_slice(&[v[3], v[2], v[1], v[0]]);
        if n == 6 {
            out.extend_from_slice(&[v[5], v[4], v[3], v[0]]);
        } else {
            out.extend_from_slice(&[v[4], v[4], v[3], v[0]]);
        }
    }
}

/// Mesh many chunks on a bounded number of worker threads with explicit modes.
pub fn mesh_many_modes(world: &World, jobs: &[(ChunkKey, MeshMode)], threads: usize) -> Vec<(ChunkKey, MeshData)> {
    if jobs.is_empty() {
        return Vec::new();
    }
    let per = jobs.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = jobs
            .chunks(per)
            .map(|part| s.spawn(move || part.iter().map(|&(k, m)| (k, mesh_chunk_mode(world, k, m))).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// Line segments outlining the prism of cell (t, k), pushed out slightly.
pub fn cell_outline_into(world: &World, t: u32, k: i32, pts: &mut Vec<[f32; 3]>) {
    pts.clear();
    let g = &world.grid;
    let n = g.sides(t);
    let c = g.centers[t as usize] * planet::radius(k as f32 + 0.5);
    let at = |i: usize, y: f32| {
        let p = g.corners[t as usize][i] * planet::radius(y);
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
    let cs = &g.corners[t as usize];
    let id = CRACK_ID + stage.min(DIG_STAGES - 1);
    let c = g.centers[t as usize] * planet::radius(k as f32 + 0.5);
    let at = |i: usize, y: f32| c + (cs[i] * planet::radius(y) - c) * 1.004;
    let uv_tab: &[u32] = if n == 6 { &*HEX_UV_PACKED } else { &*PENT_UV_PACKED };
    let (b0, b1) = (k as f32, k as f32 + 1.0);
    if !world.get(t, k + 1).is_opaque() {
        let v: Vec<Vertex> = (0..n).map(|i| vert_packed(at(i, b1), uv_tab[i], id, 0, 3)).collect();
        emit_polygon_ccw(out, &v, true);
    }
    if !world.get(t, k - 1).is_opaque() {
        let v: Vec<Vertex> = (0..n).map(|i| vert_packed(at(i, b0), uv_tab[i], id, 1, 3)).collect();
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
