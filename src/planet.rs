//! Planet geometry: a sphere tiled by hexagons and 12 pentagons.
//!
//! The tiling is the dual of an icosahedron whose 20 faces are each split
//! into FREQ x FREQ small triangles. Every vertex of that triangle mesh
//! becomes the centre of one tile. The 12 original icosahedron vertices have
//! 5 neighbours and become pentagons; all other vertices have 6 and become
//! hexagons. The corners of a tile are the centroids of the small triangles
//! around its centre vertex.
//!
//! Each tile is a column of LAYERS blocks. Layer radii grow geometrically, so
//! a block is as thick as it is wide at every depth.

use glam::{DVec3, Vec3};
use std::sync::LazyLock;

/// Subdivisions along each icosahedron edge.
pub const FREQ: usize = 160;
pub const TILE_COUNT: usize = 10 * FREQ * FREQ + 2;
pub const LAYERS: i32 = 128;
pub const SEA_LEVEL: i32 = 96;
/// Radius of the sea-level layer, chosen so that neighbouring tile centres
/// are about 1 unit apart there: TILE_COUNT * (sqrt(3)/2) = 4 pi R^2.
pub const R_SEA: f32 = 132.825;
/// Ratio between the radii of consecutive layers.
pub const Q: f32 = 1.0 + 1.0 / R_SEA;
/// Tiles grouped together into one mesh column (in triangle-grid steps).
pub const GROUP_SIZE: usize = 20;
const LOOKUP_BINS: usize = 32;

pub fn r0() -> f32 {
    R_SEA / Q.powi(SEA_LEVEL)
}

pub static LAYER_RADII: LazyLock<[f32; LAYERS as usize + 1]> = LazyLock::new(|| {
    let mut a = [0.0f32; LAYERS as usize + 1];
    let r = r0();
    for (k, slot) in a.iter_mut().enumerate() {
        *slot = r * Q.powf(k as f32);
    }
    a
});

pub static LAYER_RADII_HALF: LazyLock<[f32; LAYERS as usize]> = LazyLock::new(|| {
    let mut a = [0.0f32; LAYERS as usize];
    let r = r0();
    for (k, slot) in a.iter_mut().enumerate() {
        *slot = r * Q.powf(k as f32 + 0.5);
    }
    a
});

/// Radius at integer layer boundary k (fast table lookup for 0..=LAYERS).
#[inline]
pub fn layer_radius(k: i32) -> f32 {
    if (0..=LAYERS).contains(&k) {
        LAYER_RADII[k as usize]
    } else {
        radius(k as f32)
    }
}

/// Radius at continuous layer coordinate y.
#[inline]
pub fn radius(y: f32) -> f32 {
    r0() * Q.powf(y)
}

/// Continuous layer coordinate for a radius.
pub fn layer_of_radius(r: f32) -> f32 {
    (r.max(1e-3) / r0()).ln() / Q.ln()
}

pub const NONE: u32 = u32::MAX;

pub struct Grid {
    /// Unit vectors to tile centres.
    pub centers: Vec<Vec3>,
    /// Unit vectors to tile corners, counter-clockwise seen from outside.
    /// For pentagons, entry 5 repeats entry 4.
    pub corners: Vec<[Vec3; 6]>,
    /// nbr[t][k] is the tile across the edge from corner k to corner k+1.
    /// For pentagons, entry 5 is NONE.
    pub nbr: Vec<[u32; 6]>,
    pub sides: Vec<u8>,
    /// Mesh group of each tile, and the tiles of each group.
    pub group_of: Vec<u32>,
    pub groups: Vec<Vec<u32>>,
    /// Unit center direction of each mesh group.
    pub group_dirs: Vec<Vec3>,
    lookup: Vec<u32>,
}

fn icosahedron() -> (Vec<DVec3>, Vec<[usize; 3]>) {
    let p = (1.0 + 5f64.sqrt()) / 2.0;
    let mut v = Vec::new();
    for &a in &[-1.0, 1.0] {
        for &b in &[-p, p] {
            v.push(DVec3::new(0.0, a, b));
            v.push(DVec3::new(a, b, 0.0));
            v.push(DVec3::new(b, 0.0, a));
        }
    }
    let v: Vec<DVec3> = v.into_iter().map(|x| x.normalize()).collect();
    let edge = v
        .iter()
        .skip(1)
        .map(|x| (*x - v[0]).length())
        .fold(f64::MAX, f64::min);
    let close = |a: usize, b: usize| ((v[a] - v[b]).length() - edge).abs() < 1e-6;
    let mut faces = Vec::new();
    for a in 0..12 {
        for b in a + 1..12 {
            for c in b + 1..12 {
                if close(a, b) && close(b, c) && close(a, c) {
                    let n = (v[b] - v[a]).cross(v[c] - v[a]);
                    if n.dot(v[a] + v[b] + v[c]) > 0.0 {
                        faces.push([a, b, c]);
                    } else {
                        faces.push([a, c, b]);
                    }
                }
            }
        }
    }
    assert_eq!(faces.len(), 20);
    (v, faces)
}

fn cube_bin(d: Vec3) -> usize {
    let a = d.abs();
    let (f, u, v, m) = if a.x >= a.y && a.x >= a.z {
        (if d.x > 0.0 { 0 } else { 1 }, d.y, d.z, a.x)
    } else if a.y >= a.z {
        (if d.y > 0.0 { 2 } else { 3 }, d.x, d.z, a.y)
    } else {
        (if d.z > 0.0 { 4 } else { 5 }, d.x, d.y, a.z)
    };
    let n = LOOKUP_BINS as f32;
    let bu = (((u / m) * 0.5 + 0.5) * n).clamp(0.0, n - 1.0) as usize;
    let bv = (((v / m) * 0.5 + 0.5) * n).clamp(0.0, n - 1.0) as usize;
    (f * LOOKUP_BINS + bv) * LOOKUP_BINS + bu
}

impl Grid {
    pub fn new() -> Grid {
        let n = FREQ;
        let (iv, faces) = icosahedron();
        let inv_n = 1.0 / n as f64;
        // Direct lookup tables for the 12 corners and 30 shared edges; interior
        // face vertices (96.3% of all tiles) are unique and bypass any lookup.
        let mut corner_id = [NONE; 12];
        let mut edge_id = vec![NONE; 12 * 12 * (n + 1)];
        let mut pos: Vec<DVec3> = Vec::with_capacity(TILE_COUNT);
        let mut owner: Vec<(u8, u8, u8)> = Vec::with_capacity(TILE_COUNT);
        let mut tris: Vec<[u32; 3]> = Vec::with_capacity(20 * n * n);
        let mut local = vec![0u32; (n + 1) * (n + 1)];

        for (fi, f) in faces.iter().enumerate() {
            let (v0, v1, v2) = (f[0], f[1], f[2]);
            let (p0, p1, p2) = (iv[v0], iv[v1], iv[v2]);
            // Sort face vertex order once so interior sum matches sorted key order.
            let mut f_ord = [(v0, 0u8), (v1, 1u8), (v2, 2u8)];
            f_ord.sort_unstable_by_key(|&(v, _)| v);
            let fp = [iv[f_ord[0].0], iv[f_ord[1].0], iv[f_ord[2].0]];
            let fw_idx = [f_ord[0].1, f_ord[1].1, f_ord[2].1];

            for i in 0..=n {
                let row = i * (n + 1);
                let max_j = n - i;
                for j in 0..=max_j {
                    let w0 = max_j - j;
                    let w1 = i;
                    let w2 = j;
                    let id = if w0 > 0 && w1 > 0 && w2 > 0 {
                        let ws = [w0 as f64, w1 as f64, w2 as f64];
                        let p = fp[0] * ws[fw_idx[0] as usize]
                            + fp[1] * ws[fw_idx[1] as usize]
                            + fp[2] * ws[fw_idx[2] as usize];
                        let id = pos.len() as u32;
                        pos.push((p * inv_n).normalize());
                        owner.push((fi as u8, i as u8, j as u8));
                        id
                    } else if w0 == n {
                        let slot = &mut corner_id[v0];
                        if *slot == NONE {
                            let id = pos.len() as u32;
                            pos.push(p0.normalize());
                            owner.push((fi as u8, i as u8, j as u8));
                            *slot = id;
                        }
                        *slot
                    } else if w1 == n {
                        let slot = &mut corner_id[v1];
                        if *slot == NONE {
                            let id = pos.len() as u32;
                            pos.push(p1.normalize());
                            owner.push((fi as u8, i as u8, j as u8));
                            *slot = id;
                        }
                        *slot
                    } else if w2 == n {
                        let slot = &mut corner_id[v2];
                        if *slot == NONE {
                            let id = pos.len() as u32;
                            pos.push(p2.normalize());
                            owner.push((fi as u8, i as u8, j as u8));
                            *slot = id;
                        }
                        *slot
                    } else {
                        let (va, wa, vb, wb) = if w0 == 0 {
                            (v1, w1, v2, w2)
                        } else if w1 == 0 {
                            (v0, w0, v2, w2)
                        } else {
                            (v0, w0, v1, w1)
                        };
                        let (va, wa, vb, wb) = if va < vb { (va, wa, vb, wb) } else { (vb, wb, va, wa) };
                        let eidx = (va * 12 + vb) * (n + 1) + wa;
                        let slot = &mut edge_id[eidx];
                        if *slot == NONE {
                            let p = iv[va] * wa as f64 + iv[vb] * wb as f64;
                            let id = pos.len() as u32;
                            pos.push((p * inv_n).normalize());
                            owner.push((fi as u8, i as u8, j as u8));
                            *slot = id;
                        }
                        *slot
                    };
                    local[row + j] = id;
                }
            }
            let at = |i: usize, j: usize| local[i * (n + 1) + j];
            for i in 0..n {
                for j in 0..(n - i) {
                    tris.push([at(i, j), at(i + 1, j), at(i, j + 1)]);
                    if i + j + 2 <= n {
                        tris.push([at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
                    }
                }
            }
        }
        drop(edge_id);
        drop(local);
        assert_eq!(pos.len(), TILE_COUNT);
        let count = pos.len();
        let mut incident: Vec<[u32; 6]> = vec![[0u32; 6]; count];
        let mut inc_len: Vec<u8> = vec![0u8; count];
        for (ti, t) in tris.iter().enumerate() {
            for &v in t {
                let vi = v as usize;
                let idx = inc_len[vi] as usize;
                incident[vi][idx] = ti as u32;
                inc_len[vi] = (idx + 1) as u8;
            }
        }

        let threads = 4usize;
        let mut tri_center: Vec<Vec3> = vec![Vec3::ZERO; tris.len()];
        {
            let pos_ref = &pos;
            let per = tris.len().div_ceil(threads);
            let mut pairs = tris.chunks(per).zip(tri_center.chunks_mut(per));
            let first = pairs.next();
            std::thread::scope(|s| {
                for (t_chunk, tc_chunk) in pairs {
                    s.spawn(move || {
                        for (t, tc) in t_chunk.iter().zip(tc_chunk.iter_mut()) {
                            *tc = (pos_ref[t[0] as usize] + pos_ref[t[1] as usize] + pos_ref[t[2] as usize]).normalize().as_vec3();
                        }
                    });
                }
                if let Some((t_chunk, tc_chunk)) = first {
                    for (t, tc) in t_chunk.iter().zip(tc_chunk.iter_mut()) {
                        *tc = (pos_ref[t[0] as usize] + pos_ref[t[1] as usize] + pos_ref[t[2] as usize]).normalize().as_vec3();
                    }
                }
            });
        }

        let mut centers = vec![Vec3::ZERO; count];
        let mut corners = vec![[Vec3::ZERO; 6]; count];
        let mut nbr = vec![[NONE; 6]; count];
        let mut sides = vec![0u8; count];
        {
            let pos_ref = &pos;
            let inc_ref = &incident;
            let ilen_ref = &inc_len;
            let tc_ref = &tri_center;
            let tris_ref = &tris;
            let per = count.div_ceil(threads);
            let work = |ti: usize, c_ch: &mut [Vec3], co_ch: &mut [[Vec3; 6]], n_ch: &mut [[u32; 6]], s_ch: &mut [u8]| {
                let base = ti * per;
                for idx in 0..c_ch.len() {
                    let v = base + idx;
                    let c = pos_ref[v].as_vec3();
                    let helper = if c.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
                    let e1 = helper.cross(c).normalize();
                    let e2 = c.cross(e1);
                    let k = ilen_ref[v] as usize;
                    debug_assert!(k == 5 || k == 6, "vertex with {k} triangles");
                    let mut inc = inc_ref[v];
                    let mut angs = [0.0f32; 6];
                    for i in 0..k {
                        let p = tc_ref[inc[i] as usize];
                        angs[i] = p.dot(e2).atan2(p.dot(e1));
                    }
                    // insertion sort 5 or 6 elements
                    for i in 1..k {
                        let key_t = inc[i];
                        let key_a = angs[i];
                        let mut j = i;
                        while j > 0 && angs[j - 1] > key_a {
                            inc[j] = inc[j - 1];
                            angs[j] = angs[j - 1];
                            j -= 1;
                        }
                        inc[j] = key_t;
                        angs[j] = key_a;
                    }
                    let mut cs = [Vec3::ZERO; 6];
                    let mut ns = [NONE; 6];
                    for i in 0..k {
                        cs[i] = tc_ref[inc[i] as usize];
                        let ta = tris_ref[inc[i] as usize];
                        let tb = tris_ref[inc[if i + 1 < k { i + 1 } else { 0 }] as usize];
                        for &a in &ta {
                            if a as usize != v && (tb[0] == a || tb[1] == a || tb[2] == a) {
                                ns[i] = a;
                                break;
                            }
                        }
                        debug_assert!(ns[i] != NONE);
                    }
                    if k == 5 {
                        cs[5] = cs[4];
                    }
                    c_ch[idx] = c;
                    co_ch[idx] = cs;
                    n_ch[idx] = ns;
                    s_ch[idx] = k as u8;
                }
            };
            let mut iter = centers
                .chunks_mut(per)
                .zip(corners.chunks_mut(per))
                .zip(nbr.chunks_mut(per))
                .zip(sides.chunks_mut(per))
                .enumerate();
            let first = iter.next();
            std::thread::scope(|s| {
                for (ti, (((c_ch, co_ch), n_ch), s_ch)) in iter {
                    s.spawn(move || work(ti, c_ch, co_ch, n_ch, s_ch));
                }
                if let Some((ti, (((c_ch, co_ch), n_ch), s_ch))) = first {
                    work(ti, c_ch, co_ch, n_ch, s_ch);
                }
            });
        }
        drop(pos);
        drop(tris);
        drop(incident);
        drop(inc_len);
        drop(tri_center);

        // mesh groups (flat table preserves exact first-seen group ID order)
        let bins = n / GROUP_SIZE + 1;
        let mut group_table = vec![NONE; 20 * bins * bins];
        let mut group_of = vec![0u32; count];
        let mut groups: Vec<Vec<u32>> = Vec::with_capacity(860);
        for v in 0..count {
            let (f, i, j) = owner[v];
            let gi = (f as usize * bins + (i as usize / GROUP_SIZE)) * bins + (j as usize / GROUP_SIZE);
            let mut g = group_table[gi];
            if g == NONE {
                g = groups.len() as u32;
                group_table[gi] = g;
                groups.push(Vec::with_capacity(400));
            }
            group_of[v] = g;
            groups[g as usize].push(v as u32);
        }
        drop(owner);
        drop(group_table);

        let mut lookup = vec![NONE; 6 * LOOKUP_BINS * LOOKUP_BINS];
        for (v, c) in centers.iter().enumerate() {
            let b = cube_bin(*c);
            if lookup[b] == NONE {
                lookup[b] = v as u32;
            }
        }
        for l in lookup.iter_mut() {
            if *l == NONE {
                *l = 0;
            }
        }
        let group_dirs: Vec<Vec3> = groups
            .iter()
            .map(|tiles| {
                let mut c = Vec3::ZERO;
                for &t in tiles {
                    c += centers[t as usize];
                }
                c.normalize_or(Vec3::Y)
            })
            .collect();
        Grid { centers, corners, nbr, sides, group_of, groups, group_dirs, lookup }
    }

    #[inline]
    pub fn sides(&self, t: u32) -> usize {
        self.sides[t as usize] as usize
    }

    pub fn is_pentagon(&self, t: u32) -> bool {
        self.sides[t as usize] == 5
    }

    #[inline]
    pub fn neighbors(&self, t: u32) -> &[u32] {
        &self.nbr[t as usize][..self.sides(t)]
    }

    /// Tile containing direction `p`, walking from tile `start`.
    pub fn locate_from(&self, p: Vec3, start: u32) -> u32 {
        let mut t = start;
        for _ in 0..4096 {
            let c = &self.corners[t as usize];
            let n = self.sides(t);
            let mut best = 0.0;
            let mut bi = usize::MAX;
            for k in 0..n {
                let s = p.dot(c[k].cross(c[(k + 1) % n]));
                if s < best {
                    best = s;
                    bi = k;
                }
            }
            if bi == usize::MAX {
                return t;
            }
            t = self.nbr[t as usize][bi];
        }
        t
    }

    /// Tile containing direction `p`.
    pub fn locate(&self, p: Vec3) -> u32 {
        let d = p.normalize_or(Vec3::Y);
        self.locate_from(d, self.lookup[cube_bin(d)])
    }

    /// Tiles within `rings` steps of `t`, including `t`.
    pub fn ring(&self, t: u32, rings: usize) -> Vec<u32> {
        let cap = 1 + 3 * rings * (rings + 1);
        let mut out = Vec::with_capacity(cap);
        out.push(t);
        let mut start = 0usize;
        for _ in 0..rings {
            let end = out.len();
            for idx in start..end {
                let f = out[idx];
                for &nb in self.neighbors(f) {
                    if !out.contains(&nb) {
                        out.push(nb);
                    }
                }
            }
            start = end;
        }
        out
    }
}

/// An orthonormal tangent frame at unit direction `up`.
pub fn tangent_frame(up: Vec3) -> (Vec3, Vec3) {
    let helper = if up.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let e1 = helper.cross(up).normalize();
    let e2 = up.cross(e1);
    (e1, e2)
}

/// Gnomonic projection of unit direction `d` onto the plane tangent at `up`,
/// in block units (1 unit = one tile spacing).
#[inline]
pub fn project(up: Vec3, e1: Vec3, e2: Vec3, d: Vec3) -> glam::Vec2 {
    let q = d / d.dot(up).max(1e-4);
    glam::Vec2::new(q.dot(e1), q.dot(e2)) * R_SEA
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_reciprocal_and_twelve_pentagons() {
        let g = Grid::new();
        assert_eq!(g.centers.len(), TILE_COUNT);
        let pent = (0..TILE_COUNT as u32).filter(|&t| g.is_pentagon(t)).count();
        assert_eq!(pent, 12);
        let hex = (0..TILE_COUNT as u32).filter(|&t| g.sides(t) == 6).count();
        assert_eq!(hex + pent, TILE_COUNT);
        let mut dist_sum = 0.0f64;
        let mut dist_n = 0;
        for t in 0..TILE_COUNT as u32 {
            let ns = g.neighbors(t);
            for (k, &n) in ns.iter().enumerate() {
                assert_ne!(n, t);
                assert!(g.neighbors(n).contains(&t), "tile {t} -> {n} not reciprocal");
                // the shared edge must use the same two corners
                let a = g.corners[t as usize][k];
                let b = g.corners[t as usize][(k + 1) % ns.len()];
                let nk = g.neighbors(n).iter().position(|&x| x == t).unwrap();
                let c = g.corners[n as usize][nk];
                let d = g.corners[n as usize][(nk + 1) % g.sides(n)];
                assert!((a - d).length() < 1e-5 && (b - c).length() < 1e-5, "edge mismatch {t} {n}");
                dist_sum += ((g.centers[t as usize] - g.centers[n as usize]).length() * R_SEA) as f64;
                dist_n += 1;
            }
            // locate finds each tile from its own centre
            assert_eq!(g.locate(g.centers[t as usize]), t);
        }
        let mean = dist_sum / dist_n as f64;
        assert!((mean - 1.0).abs() < 0.06, "mean spacing {mean}");
    }

    #[test]
    fn groups_cover_all_tiles() {
        let g = Grid::new();
        let total: usize = g.groups.iter().map(|x| x.len()).sum();
        assert_eq!(total, TILE_COUNT);
    }
}
