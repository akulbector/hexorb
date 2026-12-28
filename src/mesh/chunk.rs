//! Meshing the cells of one chunk.

use crate::world;
use super::light::{self as vl, corner, occlusion};
use super::*;
use crate::world::light::{Light, OPEN_SKY};
use crate::world::Region;

mod canvas;
mod compost;
mod decor;
mod display;
mod kinchest;
mod parts;
mod rail;
mod sign;
pub use display::frame_board;

/// Light and see-through flag of a cell.
type Seen = (Light, bool);

/// What one cell's faces need to know about the cells around it: for its
/// own column and each side neighbour, the cells one layer below, level
/// with and one layer above it.
struct Around {
    own: [Seen; 3],
    side: [[Seen; 3]; 6],
}

struct CellMeshCtx<'a> {
    world: &'a World,
    reg_id: usize,
    reg: &'a Region,
    layers: i32,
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
        if Grid::region_of(t) == self.reg_id {
            self.reg.cells.get(t as usize % planet::SLOTS, k as usize).block()
        } else {
            self.world.get(t, k)
        }
    }

    #[inline(always)]
    fn seen(&self, t: u32, k: i32) -> Seen {
        let open = !self.get_fast(t, k).is_opaque();
        let light = if k >= self.layers {
            OPEN_SKY
        } else if k >= 0 && t != planet::NONE && Grid::region_of(t) == self.reg_id {
            self.reg.light.get(t as usize % planet::SLOTS, k as usize)
        } else {
            self.world.light(t, k)
        };
        (light, open)
    }

    fn around(&self) -> Around {
        let col = |t: u32| [self.seen(t, self.k - 1), self.seen(t, self.k), self.seen(t, self.k + 1)];
        let mut side = [[(0, false); 3]; 6];
        for (i, s) in side.iter_mut().enumerate().take(self.n) {
            *s = col(self.nb[i]);
        }
        Around { own: col(self.t), side }
    }

    #[inline]
    fn own_light(&self) -> u32 {
        vl::flat(self.seen(self.t, self.k).0)
    }
}

/// A top (`row` 2) or bottom (`row` 0) face: corner i touches the columns
/// across edges i - 1 and i.
fn emit_cap(c: &CellMeshCtx<'_>, a: &Around, row: usize, target: &mut Vec<Vertex>) {
    let up = row == 2;
    let (r, kind) = if up { (c.rt, 0) } else { (c.rb, 1) };
    let mut v = [Vertex::zeroed(); 6];
    for (i, slot) in v.iter_mut().enumerate().take(c.n) {
        let (l, rr) = (a.side[(i + c.n - 1) % c.n][row], a.side[i][row]);
        let ao = if c.ao_ok { occlusion(!l.1, !rr.1, false) } else { 3 };
        *slot = vert_packed(c.cs[i] * r, c.uv_tab[i], c.m, kind, ao, corner(a.own[row].0, [l, rr], None));
    }
    emit_polygon_ccw(target, &v[..c.n], up);
}

/// The side faces whose neighbour is see-through. Corner i of face i
/// touches the column across edge i - 1, corner i + 1 the one across edge i + 1.
fn emit_side_faces(c: &CellMeshCtx<'_>, a: &Around, v_top_packed: u32, target: &mut Vec<Vertex>) {
    for i in 0..c.n {
        let nbb = c.get_fast(c.nb[i], c.k);
        if !face_visible(c.b, nbb) {
            continue;
        }
        let j = if i + 1 < c.n { i + 1 } else { 0 };
        let (other, left, right) = (&a.side[i], &a.side[(i + c.n - 1) % c.n], &a.side[j]);
        let vertex = |p: Vec3, uv: u32, beside: &[Seen; 3], row: usize| {
            let (along, by, diag) = (other[row], beside[1], beside[row]);
            let ao = if c.ao_ok { occlusion(!along.1, !by.1, !diag.1) } else { 3 };
            vert_packed(p, uv, c.m, 2, ao, corner(other[1].0, [along, by], Some(diag)))
        };
        let mut q = [
            vertex(c.cs[i] * c.rb, 0, left, 0),
            vertex(c.cs[j] * c.rb, 255 << 12, right, 0),
            vertex(c.cs[j] * c.rt, (255 << 12) | v_top_packed, right, 2),
            vertex(c.cs[i] * c.rt, v_top_packed, left, 2),
        ];
        let ao = |v: &Vertex| (v.data >> 10) & 3;
        if ao(&q[0]) + ao(&q[2]) < ao(&q[1]) + ao(&q[3]) {
            q.rotate_left(1);
        }
        target.extend_from_slice(&q);
    }
}

fn emit_library(c: &CellMeshCtx<'_>, stand: bool, out: &mut Vec<Vertex>) {
    use crate::world::{BRICK, CHALKSTONE, PLANKS, SUN_TILE, TIDE_TILE};
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let size = c.rt - c.rb;
    let base = up * c.rb;
    let mut piece = |offset: Vec3, half: [Vec3; 3], block: Block| {
        push_cube(out, base + offset * size, half.map(|v| v * size), block.material());
    };
    if stand {
        piece(up*0.08, [x*0.29, up*0.08, z*0.24], PLANKS);
        piece(up*0.45, [x*0.105, up*0.36, z*0.105], crate::world::LOG);
        piece(up*0.74, [x*0.4, up*0.055, z*0.28], PLANKS);
        for sign in [-1., 1.] {
            let along = (x*sign + up*0.22).normalize();
            let normal = (up - x*(sign*0.22)).normalize();
            let centre = up*0.81 + along*0.17;
            piece(centre, [along*0.18, normal*0.025, z*0.235], BRICK);
            piece(centre+normal*0.04, [along*0.16, normal*0.03, z*0.21], CHALKSTONE);
            for j in -1..=1 {
                piece(centre+normal*0.074+z*(j as f32*0.08), [along*0.11, normal*0.006, z*0.009], crate::world::BASALT);
            }
        }
    } else {
        for y in [0.045, 0.5, 0.955] {
            piece(up*y, [x*0.39, up*0.045, z*0.26], PLANKS);
        }
        for side in [-1., 1.] {
            piece(x*(0.36*side)+up*0.5, [x*0.03, up*0.42, z*0.255], PLANKS);
        }
        let covers = [TIDE_TILE, BRICK, SUN_TILE, crate::world::RED_SAND, CHALKSTONE];
        for row in 0..2 {
            for i in 0..6 {
                let h = 0.135 + 0.017 * ((i+row*2)%3) as f32;
                let p = x*(i as f32-2.5)*0.108 + up*(0.09+0.455*row as f32+h);
                piece(p, [x*0.05, up*h, z*0.22], covers[(i+row*3)%covers.len()]);
                piece(p+up*0.07, [x*0.051, up*0.012, z*0.224], PLANKS);
            }
        }
    }
    for vertex in &mut out[start..] { vertex.light = c.own_light(); }
}

fn emit_bench(c:&CellMeshCtx<'_>, display:Block,out:&mut Vec<Vertex>) {
    let start=out.len();
    let up=c.world.grid.center(c.t);
    let (x,z)=planet::tangent_frame(up);
    let size=c.rt-c.rb;
    let base=up*c.rb;
    for i in 0..3 {
        let (a,b)=(std::f32::consts::TAU*i as f32/3.).sin_cos();
        let along=(x*a+z*b)*size;
        let across=(z*a-x*b)*size;
        push_cube(out,base+along*0.28+up*size*0.33,[along*0.06,up*size*0.33,across*0.06],crate::world::PLANKS.material());
        push_cube(out,base+up*size*(0.68+0.002*i as f32),[along*0.39,up*size*0.065,across*0.228],c.m);
        push_cube(out,base+along*0.17+up*size*0.865,[along*0.08,up*size*0.12,across*0.074],display.material());
    }
    for v in &mut out[start..] {v.light=c.own_light();}
}

/// A broken spar joins the next section at the midpoint between cells.
/// A removed section leaves two clean ends instead of floating rails.
fn emit_spar(c: &CellMeshCtx<'_>, out: &mut Vec<Vertex>) {
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    let end = |dy| {
        let other = std::iter::once(c.t).chain(c.nb[..c.n].iter().copied())
            .find(|&t| c.world.voxel(t, c.k + dy) == crate::world::Voxel::new(c.b, 1))
            .unwrap_or(c.t);
        (up + c.world.grid.center(other)).normalize() * if dy > 0 { c.rt } else { c.rb }
    };
    let (a, b) = (end(-1), end(1));
    let axis = (b - a).normalize();
    let (x, z) = planet::tangent_frame(axis);
    let start = out.len();
    push_cube(out, (a + b) * 0.5, [x * s * 0.115, (b - a) * 0.54, z * s * 0.115], c.m);
    for v in &mut out[start..] { v.light = c.own_light(); }
}

fn emit_rail(c: &CellMeshCtx<'_>, closed: bool, out: &mut Vec<Vertex>) {
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let center = up * (c.rb + s * 0.8);
    if c.b == crate::world::SHUTTER {
        let face = c.nb[..c.n].iter().find(|&&n| !c.world.get(n,c.k).is_solid())
            .map_or(x,|&n| (c.world.grid.center(n)-up).normalize());
        let side = face.cross(up).normalize();
        let mid=up*(c.rb+s);
        for sign in [-1.,1.] {
            let (offset,span)=if closed {(0.22,0.22)}else{(0.43,0.045)};
            push_cube(out,mid+side*sign*s*offset,[side*s*span,up*s,face*s*0.07],c.m);
        }
        for v in &mut out[first..] {v.light=c.own_light();}
        return;
    }
    if closed {
        push_cube(out, center, [x * s * 0.12, up * s * 0.8, z * s * 0.12], c.m);
    }
    for &n in &c.nb[..c.n] {
        if !c.world.get(n, c.k).def().rail {
            continue;
        }
        let delta = (c.world.grid.center(n) - up) * c.rb;
        let side = delta.cross(up).normalize() * s * 0.07;
        if closed {
            for h in [-0.28, 0.51] {
                push_cube(out, center + delta * 0.25 + up * s * h, [delta * 0.26, up * s * 0.09, side], c.m);
            }
        } else {
            push_cube(out, center + delta * 0.48, [delta * 0.05, up * s * 0.8, side], c.m);
        }
    }
    let light = c.own_light();
    for v in &mut out[first..] {
        v.light = light;
    }
}

/// A beacon lamp takes its colour from the post beneath it.
fn lamp_on(post: Block) -> Material {
    use crate::{defs::looks, world};
    match post {
        world::FENCE => looks::SHARD_GLOW,
        world::PRISM_CRYSTAL => looks::HEART_WORN,
        _ => world::LAMP.material(),
    }
}

/// A full hive is drawn golden; any other block keeps its own look.
fn hive_look(b: Block, state: u8) -> Material {
    use crate::defs::{creatures, looks};
    match b {
        crate::world::WILD_HIVE if state >= creatures::HONEY_FULL => looks::HIVE_FULL,
        crate::world::HIVE_BOX if state >= creatures::HONEY_FULL => looks::BOX_FULL,
        _ => b.material(),
    }
}

#[test]
fn beacon_posts_give_three_distinct_lights() {
    use crate::world::*;
    let gold = lamp_on(STONE);
    let blue = lamp_on(FENCE);
    let rose = lamp_on(PRISM_CRYSTAL);
    assert!(gold != blue && gold != rose && blue != rose);
}

/// A fixture's stem and head, standing in the middle of the cell or, when
/// it hangs on a side, near that side and a little higher. One hanging
/// from above has its stem at the top of the cell and its head below it.
fn emit_fixture(c: &CellMeshCtx<'_>, f: &crate::defs::blocks::Fixture, state: u8, out: &mut Vec<Vertex>) {
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    if state == crate::defs::blocks::HANG {
        let ((sw, sh), (hw, hh)) = (f.stem, f.head);
        push_cube(out, up * (c.rt - s * sh), [x * s * sw, up * s * sh, z * s * sw], f.stem_look.material());
        push_cube(out, up * (c.rt - s * (2. * sh + hh)), [x * s * hw, up * s * hh, z * s * hw], c.m);
        let light = c.own_light();
        for v in &mut out[first..] {
            v.light = light;
        }
        return;
    }
    let side = (state as usize).checked_sub(1).and_then(|i| c.nb[..c.n].get(i));
    let (shift, lift) = side.map_or((Vec3::ZERO, 0.), |&n| ((c.world.grid.center(n) - up) * c.rb * 0.36, 0.22));
    let foot = up * (c.rb + s * lift) + shift;
    let ((sw, sh), (hw, hh)) = (f.stem, f.head);
    push_cube(out, foot + up * s * sh, [x * s * sw, up * s * sh, z * s * sw], f.stem_look.material());
    let head = if c.b == crate::world::LANTERN && c.k >= 2 && c.get_fast(c.t, c.k - 1) == crate::world::LAMP {
        match lamp_on(c.get_fast(c.t, c.k - 2)) {
            crate::defs::looks::SHARD_GLOW => (0.48, 0.13, crate::defs::looks::SHARD_GLOW),
            crate::defs::looks::HEART_WORN => (0.18, 0.35, crate::defs::looks::HEART_WORN),
            _ => (hw, hh, c.m),
        }
    } else { (hw, hh, c.m) };
    let (hw, hh, colour) = head;
    push_cube(out, foot + up * s * (2. * sh + hh), [x * s * hw, up * s * hh, z * s * hw], colour);
    let light = c.own_light();
    for v in &mut out[first..] {
        v.light = light;
    }
}

/// A wall ladder (aligned to edge `state - 1` of the hexagon or pentagon)
/// or a hanging rope (centred or hugging an edge).
fn emit_climb(c: &CellMeshCtx<'_>, kind: crate::defs::blocks::Climb, state: u8, out: &mut Vec<Vertex>) {
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    let mid_r = (c.rb + c.rt) * 0.5;
    match kind {
        crate::defs::blocks::Climb::Wall => {
            let i = state.saturating_sub(1) as usize % c.n;
            let j = (i + 1) % c.n;
            let ca = c.cs[i];
            let cb = c.cs[j];
            let edge_mid = ((ca + cb) * 0.5).normalize();
            let inward = (up - edge_mid).normalize_or_zero();
            let along = (cb - ca).normalize_or_zero();
            let edge_len = (cb - ca).length() * mid_r;
            let depth = inward * (s * 0.045);
            let rail_w = along * (edge_len * 0.065);
            let face_center = up.lerp(edge_mid, 0.90).normalize() * mid_r;
            // Two vertical side rails along the wall edge.
            for side in [-0.30, 0.30] {
                let p = face_center + along * (edge_len * side);
                push_cube(out, p, [rail_w, up * (s * 0.5), depth], crate::world::LOG.material());
            }
            // Four horizontal rungs spanning between the rails.
            let rung_w = along * (edge_len * 0.34);
            let rung_h = up * (s * 0.045);
            for frac in [0.14, 0.38, 0.62, 0.86] {
                let r = c.rb + s * frac;
                let p = up.lerp(edge_mid, 0.90).normalize() * r;
                push_cube(out, p, [rung_w, rung_h, depth * 1.15], c.m);
            }
        }
        crate::defs::blocks::Climb::Hang => {
            let (x, z) = planet::tangent_frame(up);
            let axis_dir = if state >= 1 {
                let i = (state as usize - 1) % c.n;
                let j = (i + 1) % c.n;
                let edge_mid = ((c.cs[i] + c.cs[j]) * 0.5).normalize();
                up.lerp(edge_mid, 0.78).normalize()
            } else {
                up
            };
            push_cube(out, axis_dir * mid_r, [x * (s * 0.065), up * (s * 0.5), z * (s * 0.065)], c.m);
            for frac in [0.22, 0.50, 0.78] {
                let r = c.rb + s * frac;
                push_cube(out, axis_dir * r, [x * (s * 0.105), up * (s * 0.055), z * (s * 0.105)], crate::world::LOG.material());
            }
        }
        crate::defs::blocks::Climb::Pole => {
            // a post up the middle with a rope lashing near its top
            let (x, z) = planet::tangent_frame(up);
            push_cube(out, up * mid_r, [x * (s * 0.11), up * (s * 0.5), z * (s * 0.11)], c.m);
            push_cube(out, up * (c.rb + s * 0.8), [x * (s * 0.13), up * (s * 0.05), z * (s * 0.13)], crate::world::ROPE.material());
        }
    }
    let light = c.own_light();
    for v in &mut out[first..] {
        v.light = light;
    }
}

/// Half-height slab: state 0 lower [0, 0.5], 1 upper [0.5, 1], 2 full [0, 1].
fn emit_half(c: &CellMeshCtx<'_>, state: u8, spec: &crate::planet::PlanetSpec, target: &mut Vec<Vertex>) {
    let (rb, rt, v_scale): (f32, f32, f32) = match state {
        0 => (c.rb, spec.radius(c.k as f32 + 0.5), 0.5),
        1 => (spec.radius(c.k as f32 + 0.5), c.rt, 0.5),
        _ => (c.rb, c.rt, 1.0),
    };
    let sub = CellMeshCtx { rb, rt, ..*c };
    let a = sub.around();
    emit_cap(&sub, &a, 2, target);
    emit_cap(&sub, &a, 0, target);
    let v_top = ((v_scale * 255.0).round() as u32) << 20;
    emit_side_faces(&sub, &a, v_top, target);
}

/// Two-tier hex/pentagon step: lower half covers the whole footprint, upper
/// half rises on the back half opposite front edge `state`.
fn emit_step(c: &CellMeshCtx<'_>, state: u8, spec: &crate::planet::PlanetSpec, target: &mut Vec<Vertex>) {
    let rm = spec.radius(c.k as f32 + 0.5);
    let lower = CellMeshCtx { rt: rm, ..*c };
    let a = lower.around();
    emit_cap(&lower, &a, 2, target);
    emit_cap(&lower, &a, 0, target);
    emit_side_faces(&lower, &a, 128u32 << 20, target);
    // Upper raised half: trapezoid on hexagons, 5-gon on pentagons.
    let f = state as usize % c.n;
    let mut ring = [Vec3::ZERO; 5];
    let rn = if c.n == 6 {
        ring[0] = c.cs[(f + 2) % 6];
        ring[1] = c.cs[(f + 3) % 6];
        ring[2] = c.cs[(f + 4) % 6];
        ring[3] = c.cs[(f + 5) % 6];
        4
    } else {
        ring[0] = ((c.cs[(f + 1) % 5] + c.cs[(f + 2) % 5]) * 0.5).normalize();
        ring[1] = c.cs[(f + 2) % 5];
        ring[2] = c.cs[(f + 3) % 5];
        ring[3] = c.cs[(f + 4) % 5];
        ring[4] = ((c.cs[(f + 4) % 5] + c.cs[f]) * 0.5).normalize();
        5
    };
    let top_light = vl::flat(a.own[2].0);
    let mut top_v = [Vertex::zeroed(); 5];
    for i in 0..rn {
        let uv = c.uv_tab[i.min(c.n - 1)];
        top_v[i] = vert_packed(ring[i] * c.rt, uv, c.m, 0, 3, top_light);
    }
    emit_polygon_ccw(target, &top_v[..rn], true);
    let side_light = vl::flat(a.own[1].0.max(a.own[2].0));
    let v_top = 128u32 << 20;
    for i in 0..rn {
        let j = (i + 1) % rn;
        target.extend_from_slice(&[
            vert_packed(ring[i] * rm, 0, c.m, 2, 3, side_light),
            vert_packed(ring[j] * rm, 255 << 12, c.m, 2, 3, side_light),
            vert_packed(ring[j] * c.rt, (255 << 12) | v_top, c.m, 2, 3, side_light),
            vert_packed(ring[i] * c.rt, v_top, c.m, 2, 3, side_light),
        ]);
    }
}

/// Horizontal hinged hexagonal hatch: state 0 lies flush across the top of
/// the cell as a walkable floor lid; state 1 folds upright against edge 0.
fn emit_hatch(c: &CellMeshCtx<'_>, state: u8, spec: &crate::planet::PlanetSpec, target: &mut Vec<Vertex>) {
    let first = target.len();
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    if state == 0 {
        let rb = spec.radius(c.k as f32 + 0.78);
        let sub = CellMeshCtx { rb, ..*c };
        let a = sub.around();
        emit_cap(&sub, &a, 2, target);
        emit_cap(&sub, &a, 0, target);
        emit_side_faces(&sub, &a, 56u32 << 20, target);
        if !c.b.def().gate {
            return;
        }
        // Small latch handle on the closed lid.
        let (x, z) = planet::tangent_frame(up);
        let latch_pos = up * (c.rt + s * 0.025);
        let latch_start = target.len();
        push_cube(target, latch_pos, [x * (s * 0.14), up * (s * 0.025), z * (s * 0.06)], crate::defs::looks::IRON_WORN);
        let top_l = vl::flat(a.own[2].0);
        for v in &mut target[latch_start..] {
            v.light = top_l;
        }
        return;
    }
    // Open: lid folded vertically against edge 0, leaving the shaft clear.
    let ca = c.cs[0];
    let cb = c.cs[1];
    let mid_r = (c.rb + c.rt) * 0.5;
    let edge_mid = ((ca + cb) * 0.5).normalize();
    let inward = (up - edge_mid).normalize_or_zero();
    let along = (cb - ca).normalize_or_zero();
    let edge_len = (cb - ca).length() * mid_r;
    let panel = up.lerp(edge_mid, 0.84).normalize() * mid_r;
    push_cube(target, panel, [along * (edge_len * 0.44), up * (s * 0.48), inward * (s * 0.08)], c.m);
    let light = c.own_light();
    for v in &mut target[first..] {
        v.light = light;
    }
}

/// Dyeable base marker post: wooden pole with a bright coloured beacon head.
fn emit_marker(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    use crate::defs::looks::{CREAM, HEART_WORN, LICHEN, SEAM_GLOW, SHARD_GLOW, STILT_THROAT};
    const HEAD_MATS: [Material; 6] = [CREAM, SEAM_GLOW, SHARD_GLOW, HEART_WORN, LICHEN, STILT_THROAT];
    let first = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let base = up * c.rb;
    // Foot collar, pole, and dyed glowing beacon head.
    push_cube(out, base + up * (s * 0.08), [x * (s * 0.16), up * (s * 0.08), z * (s * 0.16)], crate::world::PLANKS.material());
    push_cube(out, base + up * (s * 0.45), [x * (s * 0.07), up * (s * 0.45), z * (s * 0.07)], crate::world::LOG.material());
    let head_m = HEAD_MATS[(state as usize) % HEAD_MATS.len()];
    push_cube(out, base + up * (s * 0.90), [x * (s * 0.21), up * (s * 0.16), z * (s * 0.21)], head_m);
    let light = c.own_light();
    for v in &mut out[first..] {
        v.light = light;
    }
}

fn emit_egg(c: &CellMeshCtx<'_>, out: &mut Vec<Vertex>) {
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let (x, z) = planet::tangent_frame(up);
    let s = c.rt - c.rb;
    let base = up * c.rb;
    push_cube(out, base + (x * 0.14 + z * 0.08 + up * 0.16) * s, [x * 0.11 * s, up * 0.16 * s, z * 0.11 * s], c.m);
    push_cube(out, base + (-x * 0.14 - z * 0.09 + up * 0.14) * s, [x * 0.10 * s, up * 0.14 * s, z * 0.10 * s], c.m);
    for v in &mut out[start..] {
        v.light = c.own_light();
    }
}

fn emit_plant(c: &CellMeshCtx<'_>, target: &mut Vec<Vertex>) {
    let v = c.world.voxel(c.t, c.k);
    let height = if matches!(v.block(), crate::world::KELP | crate::world::LANTERN_VINE) {
        1.0
    } else if matches!(v.block().def().tick, Some((_, _, crate::defs::Tick::Grow { .. }))) {
        0.24 + 0.24 * v.state().min(3) as f32
    } else {
        0.88
    };
    // Inset slightly toward column centre so diagonal cards fit cleanly inside the hex.
    emit_cross(c, c.m, 0.82, c.rb, c.rb + (c.rt - c.rb) * height, target);
}

/// Two crossed cards of material `m` from radius `bottom` to `top`, as wide
/// as the cell's corners pulled `reach` of the way out from its centre.
fn emit_cross(c: &CellMeshCtx<'_>, m: Material, reach: f32, bottom: f32, top: f32, target: &mut Vec<Vertex>) {
    let ctr = c.world.grid.center(c.t);
    let light = c.own_light();
    let pairs: [(usize, usize); 2] = if c.n == 6 { [(0, 3), (1, 4)] } else { [(0, 2), (1, 3)] };
    for (ia, ib) in pairs {
        let da = ctr.lerp(c.cs[ia], reach).normalize();
        let db = ctr.lerp(c.cs[ib], reach).normalize();
        let (p0, p1, p2, p3) = (da * bottom, db * bottom, db * top, da * top);
        // Front and back quads so the cross plant is visible from both sides with backface culling.
        target.extend_from_slice(&[
            vert_packed(p0, 0, m, 3, 3, light),
            vert_packed(p1, 255 << 12, m, 3, 3, light),
            vert_packed(p2, (255 << 12) | (255 << 20), m, 3, 3, light),
            vert_packed(p3, 255 << 20, m, 3, 3, light),
            vert_packed(p1, 0, m, 3, 3, light),
            vert_packed(p0, 255 << 12, m, 3, 3, light),
            vert_packed(p3, (255 << 12) | (255 << 20), m, 3, 3, light),
            vert_packed(p2, 255 << 20, m, 3, 3, light),
        ]);
    }
}

/// The faces of one prism cell that something see-through can look at.
fn emit_prism(c: &CellMeshCtx<'_>, fluid_top: Option<f32>, target: &mut Vec<Vertex>) {
    let k = c.k as usize;
    let above = c.get_fast(c.t, c.k + 1);
    let top = face_visible(c.b, above) || (fluid_top.is_some_and(|h| h < 1.0) && !above.is_opaque());
    let bottom = k > 0 && face_visible(c.b, c.get_fast(c.t, c.k - 1));
    let sides = (0..c.n).any(|i| face_visible(c.b, c.get_fast(c.nb[i], c.k)));
    if !(top || bottom || sides) {
        return;
    }
    let a = c.around();
    if top {
        emit_cap(c, &a, 2, target);
    }
    if bottom {
        emit_cap(c, &a, 0, target);
    }
    if sides {
        let v_top = match fluid_top {
            Some(h) if h != 1.0 => ((h.clamp(0.0, 1.0) * 255.0).round() as u32) << 20,
            _ => 255u32 << 20,
        };
        emit_side_faces(c, &a, v_top, target);
    }
}

pub fn mesh_chunk_mode(world: &World, key: ChunkKey, mode: MeshMode) -> MeshData {
    let mut out = MeshData { opaque: Vec::new(), water: Vec::new(), cutout: Vec::new(), near: mode == MeshMode::Full, casts_shadow: false, center: Vec3::ZERO, radius: 0.0, max_r: 0.0, ang_r: 0.0 };
    if mode == MeshMode::Surface && chunk_is_sealed_deep(world, key) {
        return out;
    }
    let tiles = world.grid.group_tiles(key.group);
    let (k0, k1) = (key.cy as i32 * CL, key.cy as i32 * CL + CL);
    let reg_id = key.group as usize / planet::GROUPS_PER_REGION;
    let Some(reg) = world.region(reg_id) else {
        return out;
    };
    let any = tiles.iter().any(|&t| reg.cells.has_non_air(t as usize % planet::SLOTS, k0 as usize, k1 as usize));
    if !any {
        return out;
    }
    let (g, spec) = (&world.grid, world.spec());
    for &t in tiles {
        let tslot = t as usize % planet::SLOTS;
        let k_start = if mode == MeshMode::Surface {
            let floor = (reg.min_nbr_height[tslot] as i32 - SURFACE_CAVE_MARGIN).max(0);
            if floor >= k1 {
                continue;
            }
            k0.max(floor)
        } else {
            k0
        };
        if !reg.cells.has_non_air(tslot, k_start as usize, k1 as usize) {
            continue;
        }
        let geo = g.tile(t);
        let n = geo.sides as usize;
        let uv_tab: &[u32] = if n == 6 { &*HEX_UV_PACKED } else { &*PENT_UV_PACKED };
        for k in k_start..k1 {
            let cell = reg.cells.get(tslot, k as usize);
            let b = cell.block();
            if b == AIR {
                continue;
            }
            let fluid_top = is_fluid(b).then(|| fluid_surface(world, t, k, cell));
            let rb = spec.layer_radius(k);
            let rt = match fluid_top {
                Some(h) if h != 1.0 => spec.radius(k as f32 + h),
                _ => spec.layer_radius(k + 1),
            };
            let m = if b == crate::world::LAMP && k > 0 {
                lamp_on(reg.cells.get(tslot, k as usize - 1).block())
            } else {
                hive_look(b, cell.state())
            };
            let ctx = CellMeshCtx { world, reg_id, reg, layers: spec.layers, cs: &geo.corners, nb: &geo.nbr, n, uv_tab, t, k, b, m, rb, rt, ao_ok: fluid_top.is_none() };
            if matches!(b, world::ROOF_FANG | world::FLOOR_FANG) {
                let (base, tip) = if b == world::ROOF_FANG { (rt, rb) } else { (rb, rt) };
                let dir = world.grid.center(t);
                let light = ctx.own_light();
                for j in 0..n {
                    let a = dir.lerp(ctx.cs[j], 0.55).normalize();
                    let b = dir.lerp(ctx.cs[(j+1)%n], 0.55).normalize();
                    let q = [a*base, b*base, dir.lerp(b,0.05)*tip, dir.lerp(a,0.05)*tip];
                    emit_quad(&mut out.opaque, q.map(|p| vert_packed(p,0,world::LIME_SHELF.material(),2,3,light)), a+b-dir*2.);
                }
                continue;
            }
            if b.def().display == Some(crate::defs::blocks::Display::Pot) {
                display::emit_pot(&ctx, cell.state(), &mut out.opaque, &mut out.cutout);
                continue;
            }
            let target = if b.def().translucent {
                &mut out.water
            } else if b.is_plant() {
                &mut out.cutout
            } else {
                &mut out.opaque
            };
            if let Some(sig) = b.def().signal {
                parts::emit_part(&ctx, sig, cell.state(), fluid_top, target);
            } else if b == crate::world::SIGN {
                sign::emit(&ctx, cell.state(), target);
            } else if b.def().display == Some(crate::defs::blocks::Display::Frame) {
                display::emit_frame(&ctx, cell.state(), target);
            } else if b.def().display == Some(crate::defs::blocks::Display::Stand) {
                display::emit_stand(&ctx, cell.state(), target);
            } else if crate::defs::blocks::is_kinchest(b) {
                kinchest::emit(&ctx, b, cell.state(), fluid_top, target);
            } else if b == crate::world::COMPOST_BIN {
                compost::emit_bin(&ctx, cell.state(), target);
            } else if b.def().canvas > 0 {
                canvas::emit(&ctx, cell.state(), target);
            } else if b.def().cooks {
                canvas::emit_firering(&ctx, target);
            } else if let Some(d) = b.def().decor {
                decor::emit(&ctx, d, cell.state(), spec, target);
            } else if b.def().shape == crate::defs::blocks::Shape::Pane {
                decor::emit_pane(&ctx, cell.state(), target);
            } else if let Some(f) = &b.def().fixture {
                emit_fixture(&ctx, f, cell.state(), target);
            } else if b.def().marker {
                emit_marker(&ctx, cell.state(), target);
            } else if let Some(kind) = b.def().climb {
                emit_climb(&ctx, kind, cell.state(), target);
            } else if b.def().books_only {
                emit_library(&ctx, b.def().storage == 1, target);
            } else if let Some(display)=b.def().tray {
                emit_bench(&ctx,display,target);
            } else if b == crate::world::FENCE && cell.state() == 1 {
                emit_spar(&ctx, target);
            } else if b.def().rail {
                emit_rail(&ctx, cell.closed_rail(), target);
            } else if b == crate::world::TURTLE_EGG {
                emit_egg(&ctx, target);
            } else if b.is_plant() {
                emit_plant(&ctx, target);
            } else if b.def().shape == crate::defs::blocks::Shape::Half {
                emit_half(&ctx, cell.state(), spec, target);
            } else if b.def().shape == crate::defs::blocks::Shape::Step {
                emit_step(&ctx, cell.state(), spec, target);
            } else if b.def().shape == crate::defs::blocks::Shape::Hatch {
                // a rigplank is always a closed lid; its state is its reach
                emit_hatch(&ctx, if b.def().gate { cell.state() } else { 0 }, spec, target);
            } else {
                emit_prism(&ctx, fluid_top, target);
            }
        }
    }
    if !out.opaque.is_empty() || !out.water.is_empty() || !out.cutout.is_empty() {
        out.casts_shadow = out.opaque.iter().any(|v| (v.light & 255) > 0);
        let (c, r, max_r, ang_r) = tight_bounds([&out.opaque, &out.water, &out.cutout]);
        (out.center, out.radius, out.max_r, out.ang_r) = (c, r, max_r, ang_r);
    }
    out
}
