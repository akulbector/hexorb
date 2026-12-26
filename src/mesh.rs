//! Chunk meshing. A chunk is one group of tile columns and CL layers. Every
//! block is a hexagonal (or pentagonal) prism between two layer radii. All
//! faces are written as quads so one shared index buffer serves every mesh:
//! a hexagon top is two quads, a pentagon top is one quad and one triangle
//! written as a quad with a repeated corner.

use crate::planet::{self, Grid};
use crate::defs::looks::Material;
use crate::world::{fluid_surface, is_fluid, is_lava, is_water, Block, World, AIR};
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
    /// bits 0-7 block, 8-9 face kind, 10-11 ambient occlusion,
    /// 12-19 u, 20-27 v (0..255 maps to 0..1),
    /// 28-29 sky occlusion (0 open sky .. 3 deep cave),
    /// 30-31 nearby block light (0 none .. 3 bright lamp/lava)
    pub data: u32,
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
    pub fn from_id(id: usize) -> ChunkKey {
        ChunkKey { group: (id / MAX_CHUNKS_Y) as u32, cy: (id % MAX_CHUNKS_Y) as u8 }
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
fn vert_packed(p: Vec3, uv_packed: u32, m: Material, kind: u32, ao: u32, light: u32) -> Vertex {
    Vertex { pos: p.to_array(), data: m as u32 | (kind << 8) | (ao << 10) | uv_packed | light }
}

/// Pack sky occlusion (0 open sky .. 3 deep cave) and local block light (0..3)
/// into the top four bits of `Vertex.data`.
#[inline]
fn pack_light(sky_occ: u32, block_light: u32) -> u32 {
    ((sky_occ & 3) << 28) | ((block_light & 3) << 30)
}

#[inline]
fn has_solid_roof(world: &World, t: u32, k: i32) -> bool {
    let Some(col) = world.column(t) else {
        return true;
    };
    let start = (k + 1).max(0) as usize;
    for v in col.iter().skip(start) {
        let b = v.block();
        if b.is_opaque() && b.def().spawn_on {
            return true;
        }
    }
    false
}

/// Sky occlusion for an air/fluid cell `(t, k)` in front of a face:
/// 0 = open sky, 1 = cave mouth / overhang, 2 = shallow cave, 3 = deep cave.
#[inline]
pub fn cell_sky_occ(world: &World, t: u32, k: i32) -> u32 {
    if k >= world.spec().layers - 1 {
        return 0;
    }
    let h = world.height(t) as i32;
    if k >= h && !world.group_edited(Grid::group_of(t)) {
        return 0;
    }
    if !has_solid_roof(world, t, k) {
        return 0;
    }
    for nb in world.grid.neighbors(t) {
        let nh = world.height(nb) as i32;
        if (k + 1 >= nh && !world.group_edited(Grid::group_of(nb))) || !has_solid_roof(world, nb, k + 1) {
            return 1;
        }
    }
    if k >= h - 3 { 2 } else { 3 }
}

/// Collect light-emitting cells (lamps, lava) near chunk `key` so faces in
/// caves and around lamps receive smooth local lighting.
fn collect_chunk_lights(world: &World, key: ChunkKey, mode: MeshMode) -> Vec<(Vec3, f32)> {
    let mut lights = Vec::new();
    let tiles = world.grid.group_tiles(key.group);
    if tiles.is_empty() {
        return lights;
    }
    let (k0, k1) = (key.cy as i32 * CL, key.cy as i32 * CL + CL);
    let mid_r = world.spec().radius((k0 + k1) as f32 * 0.5);
    let center = world.grid.center(tiles[0]) * mid_r;
    // Edited light blocks (e.g. placed lamps or poured lava) from anywhere nearby.
    if world.has_light_edits {
        for (&idx, &vox) in &world.edits {
            let b = vox.block();
            let strength = b.def().light;
            if strength == 0 {
                continue;
            }
            let (lt, lk) = world.cell_of(idx);
            if lk < k0 - 12 || lk > k1 + 12 {
                continue;
            }
            let pos = world.grid.center(lt) * world.spec().radius(lk as f32 + 0.5);
            if pos.distance_squared(center) <= 28.0 * 28.0 {
                lights.push((pos, strength as f32));
            }
        }
    }
    // In full-meshed chunks (near the player / caves), also pick up generated light blocks like lava pools.
    if mode == MeshMode::Full {
        let scan0 = (k0 - 6).max(0) as usize;
        let scan1 = (k1 + 6).min(world.spec().layers) as usize;
        for &t in tiles {
            let Some(col) = world.column(t) else { continue };
            for (k, vox) in col[scan0..scan1].iter().enumerate() {
                let strength = vox.block().def().light;
                if strength > 0 {
                    let pos = world.grid.center(t) * world.spec().radius((scan0 + k) as f32 + 0.5);
                    lights.push((pos, strength as f32));
                }
            }
        }
    }
    lights
}

#[inline]
fn local_light_level(world: &World, lights: &[(Vec3, f32)], t: u32, k: i32) -> u32 {
    if lights.is_empty() {
        return 0;
    }
    let p = world.grid.center(t) * world.spec().radius(k as f32 + 0.5);
    let mut best = 0.0f32;
    for &(lp, strength) in lights {
        let d = p.distance(lp);
        let reach = strength * 0.8;
        if d < reach {
            best = best.max(1.0 - d / reach);
        }
    }
    if best >= 0.65 {
        3
    } else if best >= 0.35 {
        2
    } else if best > 0.08 {
        1
    } else {
        0
    }
}

pub fn chunk_is_sealed_deep(world: &World, key: ChunkKey) -> bool {
    let k_top = (key.cy as i32 + 1) * CL;
    let floor = world.group_min_surface(key.group) as i32 - SURFACE_CAVE_MARGIN;
    k_top <= floor
}

struct CellMeshCtx<'a> {
    world: &'a World,
    reg_id: usize,
    reg: &'a crate::world::Region,
    layers: i32,
    lights: &'a [(Vec3, f32)],
    cs: &'a [Vec3; 6],
    nb: &'a [u32; 6],
    n: usize,
    uv_tab: &'a [u32],
    t: u32,
    k: i32,
    b: Block,
    m: Material,
    rb: f32,
    rt: f32,
    ao_ok: bool,
}

impl CellMeshCtx<'_> {
    #[inline(always)]
    fn get_fast(&self, t: u32, k: i32) -> Block {
        if k < 0 {
            return crate::world::BEDROCK;
        }
        if k >= self.layers || t == planet::NONE {
            return AIR;
        }
        let r = Grid::region_of(t);
        if r == self.reg_id {
            self.reg.cells[(t as usize % planet::SLOTS) * self.layers as usize + k as usize].block()
        } else {
            self.world.get(t, k)
        }
    }

    #[inline(always)]
    fn opaque_fast(&self, t: u32, k: i32) -> u32 {
        self.get_fast(t, k).is_opaque() as u32
    }
}

#[inline(always)]
fn emit_top_face(c: &CellMeshCtx<'_>, target: &mut Vec<Vertex>) {
    let lay = c.world.spec().layers as usize;
    let light = pack_light(cell_sky_occ(c.world, c.t, c.k + 1), local_light_level(c.world, c.lights, c.t, c.k + 1));
    let mut v = [Vertex::zeroed(); 6];
    if c.ao_ok && c.k + 1 < lay as i32 {
        let kp1 = (c.k + 1) as usize;
        let mut nb_op = [0u32; 6];
        for (i, slot) in nb_op.iter_mut().enumerate().take(c.n) {
            *slot = c.opaque_fast(c.nb[i], kp1 as i32);
        }
        for i in 0..c.n {
            let a1 = nb_op[(i + c.n - 1) % c.n];
            let a2 = nb_op[i];
            let ao = 3 - a1 - a2 - (a1 & a2);
            v[i] = vert_packed(c.cs[i] * c.rt, c.uv_tab[i], c.m, 0, ao, light);
        }
    } else {
        for (i, slot) in v.iter_mut().enumerate().take(c.n) {
            *slot = vert_packed(c.cs[i] * c.rt, c.uv_tab[i], c.m, 0, 3, light);
        }
    }
    emit_polygon_ccw(target, &v[..c.n], true);
}

#[inline(always)]
fn emit_rail(c:&CellMeshCtx<'_>,closed:bool,out:&mut Vec<Vertex>){
    let up=c.world.grid.center(c.t);
    let (x,z)=planet::tangent_frame(up);
    let s=c.rt-c.rb;
    let center=up*(c.rb+s*0.8);
    if closed {
        push_cube(out,center,[x*s*0.12,up*s*0.8,z*s*0.12],c.m);
    }
    for &n in &c.nb[..c.n] {
        if !c.world.get(n,c.k).def().rail {continue;}
        let delta=(c.world.grid.center(n)-up)*c.rb;
        let side=delta.cross(up).normalize()*s*0.07;
        if closed {
            for h in [-0.28,0.51] {push_cube(out,center+delta*0.25+up*s*h,[delta*0.26,up*s*0.09,side],c.m);}
        } else {
            push_cube(out,center+delta*0.48,[delta*0.05,up*s*0.8,side],c.m);
        }
    }
}

fn emit_plant(c: &CellMeshCtx<'_>, target: &mut Vec<Vertex>) {
    let ctr = c.world.grid.center(c.t);
    let light = pack_light(cell_sky_occ(c.world, c.t, c.k), local_light_level(c.world, c.lights, c.t, c.k));
    let pairs: [(usize, usize); 2] = if c.n == 6 { [(0, 3), (1, 4)] } else { [(0, 2), (1, 3)] };
    let v = c.world.voxel(c.t,c.k);
    let height = if matches!(v.block().def().tick, Some((_,_,crate::defs::Tick::Grow{..}))) {
        0.24 + 0.24 * v.state().min(3) as f32
    } else { 0.88 };
    let rt = c.rb + (c.rt - c.rb) * height;
    for (ia, ib) in pairs {
        // Inset slightly toward column centre so diagonal cards fit cleanly inside the hex.
        let da = ctr.lerp(c.cs[ia], 0.82).normalize();
        let db = ctr.lerp(c.cs[ib], 0.82).normalize();
        let p0 = da * c.rb;
        let p1 = db * c.rb;
        let p2 = db * rt;
        let p3 = da * rt;
        // Front and back quads so the cross plant is visible from both sides with backface culling.
        target.extend_from_slice(&[
            vert_packed(p0, 0, c.m, 3, 3, light),
            vert_packed(p1, 255 << 12, c.m, 3, 3, light),
            vert_packed(p2, (255 << 12) | (255 << 20), c.m, 3, 3, light),
            vert_packed(p3, 255 << 20, c.m, 3, 3, light),
            vert_packed(p1, 0, c.m, 3, 3, light),
            vert_packed(p0, 255 << 12, c.m, 3, 3, light),
            vert_packed(p3, (255 << 12) | (255 << 20), c.m, 3, 3, light),
            vert_packed(p2, 255 << 20, c.m, 3, 3, light),
        ]);
    }
}

#[inline(always)]
fn emit_side_faces(c: &CellMeshCtx<'_>, v_top_packed: u32, target: &mut Vec<Vertex>) {
    for i in 0..c.n {
        let other = c.nb[i];
        let nbb = c.get_fast(other, c.k);
        if !face_visible(c.b, nbb) {
            continue;
        }
        let light = pack_light(cell_sky_occ(c.world, other, c.k), local_light_level(c.world, c.lights, other, c.k));
        let j = if i + 1 < c.n { i + 1 } else { 0 };
        let (ao_bl, ao_br, ao_tr, ao_tl) = if c.ao_ok {
            let left = c.nb[if i == 0 { c.n - 1 } else { i - 1 }];
            let right = c.nb[j];
            let up = c.opaque_fast(other, c.k + 1);
            let dn = c.opaque_fast(other, c.k - 1);
            let l = c.opaque_fast(left, c.k);
            let r = c.opaque_fast(right, c.k);
            let f = |a: u32, b: u32| 3 - a - b - (a & b);
            (f(dn, l), f(dn, r), f(up, r), f(up, l))
        } else {
            (3, 3, 3, 3)
        };
        let mut q = [
            vert_packed(c.cs[i] * c.rb, 0, c.m, 2, ao_bl, light),
            vert_packed(c.cs[j] * c.rb, 255 << 12, c.m, 2, ao_br, light),
            vert_packed(c.cs[j] * c.rt, (255 << 12) | v_top_packed, c.m, 2, ao_tr, light),
            vert_packed(c.cs[i] * c.rt, v_top_packed, c.m, 2, ao_tl, light),
        ];
        if ao_bl + ao_tr < ao_br + ao_tl {
            q.rotate_left(1);
        }
        target.extend_from_slice(&q);
    }
}

pub fn mesh_chunk_mode(world: &World, key: ChunkKey, mode: MeshMode) -> MeshData {
    let mut out = MeshData { opaque: Vec::new(), water: Vec::new(), center: Vec3::ZERO, radius: 0.0, max_r: 0.0, ang_r: 0.0 };
    if mode == MeshMode::Surface && chunk_is_sealed_deep(world, key) {
        return out;
    }
    let tiles = world.grid.group_tiles(key.group);
    let (k0, k1) = (key.cy as i32 * CL, key.cy as i32 * CL + CL);
    let any = tiles.iter().any(|&t| world.column(t).is_some_and(|c| c[k0 as usize..k1 as usize].iter().any(|v| v.block() != AIR)));
    if !any {
        return out;
    }
    let reg_id = key.group as usize / planet::GROUPS_PER_REGION;
    let Some(reg) = world.region(reg_id) else {
        return out;
    };
    let (g, spec, hex_uv, pent_uv) = (&world.grid, world.spec(), &*HEX_UV_PACKED, &*PENT_UV_PACKED);
    let surface_only = mode == MeshMode::Surface;
    let lights = collect_chunk_lights(world, key, mode);
    let lay = spec.layers as usize;
    for &t in tiles {
        let tslot = t as usize % planet::SLOTS;
        let k_start = if surface_only {
            let floor = (reg.min_nbr_height[tslot] as i32 - SURFACE_CAVE_MARGIN).max(0);
            if floor >= k1 {
                continue;
            }
            k0.max(floor)
        } else {
            k0
        };
        let geo = g.tile(t);
        let n = geo.sides as usize;
        let (cs, nb) = (&geo.corners, &geo.nbr);
        let uv_tab: &[u32] = if n == 6 { hex_uv } else { pent_uv };
        let col = &reg.cells[tslot * lay..(tslot + 1) * lay];
        for k in k_start..k1 {
            let cell = col[k as usize];
            let b = cell.block();
            if b == AIR {
                continue;
            }
            let fluid = is_fluid(b);
            let m = b.material();
            let top_h = if fluid { fluid_surface(world, t, k, cell) } else { 1.0 };
            let rb = spec.layer_radius(k);
            let rt = if fluid && top_h != 1.0 { spec.radius(k as f32 + top_h) } else { spec.layer_radius(k + 1) };
            let target = if is_water(b) { &mut out.water } else { &mut out.opaque };
            let ctx = CellMeshCtx { world, reg_id, reg, layers: spec.layers, lights: &lights, cs, nb, n, uv_tab, t, k, b, m, rb, rt, ao_ok: !fluid };
            if b.def().rail {
                emit_rail(&ctx,cell.closed_rail(),target);
                continue;
            }
            if b.is_plant() {
                emit_plant(&ctx, target);
                continue;
            }
            let above = if k + 1 < spec.layers { col[k as usize + 1].block() } else { AIR };
            if face_visible(b, above) || (fluid && top_h < 1.0 && !above.is_opaque()) {
                emit_top_face(&ctx, target);
            }
            if k > 0 && face_visible(b, col[k as usize - 1].block()) {
                let bot_light = pack_light(cell_sky_occ(world, t, k - 1), local_light_level(world, &lights, t, k - 1));
                let mut v = [Vertex::zeroed(); 6];
                for i in 0..n {
                    v[i] = vert_packed(cs[i] * rb, uv_tab[i], m, 1, 2, bot_light);
                }
                emit_polygon_ccw(target, &v[..n], false);
            }
            let v_top = if fluid && top_h != 1.0 { ((top_h.clamp(0.0, 1.0) * 255.0).round() as u32) << 20 } else { 255u32 << 20 };
            emit_side_faces(&ctx, v_top, target);
        }
    }
    if !out.opaque.is_empty() || !out.water.is_empty() {
        let (c, r, max_r, ang_r) = tight_bounds(&out.opaque, &out.water);
        (out.center, out.radius, out.max_r, out.ang_r) = (c, r, max_r, ang_r);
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
    let id = CRACK_ID + stage.min(DIG_STAGES - 1);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;
    use crate::world::{LAMP, STONE};

    #[test]
    fn sky_occlusion_and_lamp_light_pack_into_vertices() {
        let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = world.grid.locate(Vec3::new(0.2, 0.7, 0.6).normalize());
        // Open sky above the surface has zero occlusion
        assert_eq!(cell_sky_occ(&world, t, 51), 0);
        // Carve a deep cave pocket 12 layers below the stone surface
        let mut pocket = vec![t];
        pocket.extend_from_slice(&world.grid.neighbors(t));
        for nb in pocket {
            for k in 36..=39 {
                world.set_edit(nb, k, AIR);
            }
        }
        assert_eq!(cell_sky_occ(&world, t, 37), 3);
        let key = ChunkKey::of_cell(&world, t, 37).unwrap();
        let unlit = mesh_chunk_mode(&world, key, MeshMode::Full);
        assert!(!unlit.opaque.is_empty());
        assert!(unlit.opaque.iter().all(|v| (v.data >> 30) == 0), "no lamp yet");
        assert!(unlit.opaque.iter().any(|v| ((v.data >> 28) & 3) == 3), "deep cave faces must be sky-occluded");
        // Placing a lamp lights nearby cave faces
        world.set_edit(t, 37, LAMP);
        let lit = mesh_chunk_mode(&world, key, MeshMode::Full);
        assert!(lit.opaque.iter().any(|v| (v.data >> 30) >= 2), "lamp must illuminate cave walls");
        // Make sure stone roof above stays solid
        assert_eq!(world.get(t, 50), STONE);
        // A plant block emits four crossed quads (two double-sided cards) with face kind 3
        let mut pw = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        pw.set_edit(t, 51, crate::world::TALL_GRASS);
        let pkey = ChunkKey::of_cell(&pw, t, 51).unwrap();
        let pm = mesh_chunk_mode(&pw, pkey, MeshMode::Full);
        let plant_verts: Vec<_> = pm.opaque.iter().filter(|v| (v.data & 255) as u16 == crate::world::TALL_GRASS.0).collect();
        assert_eq!(plant_verts.len(), 16);
        assert!(plant_verts.iter().all(|v| ((v.data >> 8) & 3) == 3));
    }
}
