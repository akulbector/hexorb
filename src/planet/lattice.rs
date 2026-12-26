//! The triangle lattice on the icosahedron, worked out point by point.
//!
//! Each of the 20 faces is split into `n` x `n` small triangles. A lattice
//! point in face `f` has coordinates `(i, j)` with weights `n - i - j`, `i`
//! and `j` on the face's three corners. Points on face edges and corners
//! belong to several faces; the first face (in face order) that holds a
//! point owns it.
//!
//! Points have two numbers:
//! - The legacy number is the order in which a face-by-face sweep first
//!   meets each point. Terrain hashes use it, so worlds stay the same.
//! - The tile id groups points into regions: square blocks of
//!   `REGION_STEPS` x `REGION_STEPS` lattice steps inside one face, so a
//!   region's tiles have neighbouring ids and can be stored together.

use glam::DVec3;

/// Lattice steps along each side of a region.
pub const REGION_STEPS: usize = 40;
/// Tile id slots per region; some slots of regions along face edges are unused.
pub const SLOTS: usize = (REGION_STEPS + 1) * (REGION_STEPS + 1);

/// A lattice point given in one face's coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pt {
    pub f: u8,
    pub i: u32,
    pub j: u32,
}

/// One small triangle: its number in the face-by-face sweep and its corners.
#[derive(Clone, Copy)]
pub struct Tri {
    pub index: u64,
    pub pts: [Pt; 3],
}

pub struct Lattice {
    pub n: usize,
    /// regions along each face side
    pub m: usize,
    /// regions per face
    pub per_face: usize,
    verts: [DVec3; 12],
    faces: [[usize; 3]; 20],
    /// face corners sorted by vertex number, and the weight slot of each
    sorted: [[(usize, usize); 3]; 20],
    vert_faces: [[u8; 5]; 12],
    vert_owner: [u8; 12],
    edge_owner: [[u8; 12]; 12],
    /// legacy number of the first point each face owns
    base: [u32; 21],
    /// which corners (slots 0, 1, 2) and edges each face owns: edge 0 is
    /// i = 0, edge 1 is j = 0, edge 2 is i + j = n
    owns_corner: [[bool; 3]; 20],
    owns_edge: [[bool; 3]; 20],
    /// block coordinates of each region in a face
    blocks: Vec<(u16, u16)>,
}

fn icosahedron() -> ([DVec3; 12], [[usize; 3]; 20]) {
    let p = (1.0 + 5f64.sqrt()) / 2.0;
    let mut v = Vec::new();
    for &a in &[-1.0, 1.0] {
        for &b in &[-p, p] {
            v.push(DVec3::new(0.0, a, b));
            v.push(DVec3::new(a, b, 0.0));
            v.push(DVec3::new(b, 0.0, a));
        }
    }
    let mut verts = [DVec3::ZERO; 12];
    for (o, x) in verts.iter_mut().zip(&v) {
        *o = x.normalize();
    }
    let edge = verts.iter().skip(1).map(|x| (*x - verts[0]).length()).fold(f64::MAX, f64::min);
    let close = |a: usize, b: usize| ((verts[a] - verts[b]).length() - edge).abs() < 1e-6;
    let mut faces = [[0usize; 3]; 20];
    let mut nf = 0;
    for a in 0..12 {
        for b in a + 1..12 {
            for c in b + 1..12 {
                if close(a, b) && close(b, c) && close(a, c) {
                    let nrm = (verts[b] - verts[a]).cross(verts[c] - verts[a]);
                    faces[nf] = if nrm.dot(verts[a] + verts[b] + verts[c]) > 0.0 { [a, b, c] } else { [a, c, b] };
                    nf += 1;
                }
            }
        }
    }
    assert_eq!(nf, 20);
    (verts, faces)
}

/// The two face corners with weight on a point that lies on a face edge.
fn edge_pairs(fc: [usize; 3], w: [u32; 3]) -> [(usize, u32); 2] {
    let mut out = [(0, 0); 2];
    let mut k = 0;
    for s in 0..3 {
        if w[s] > 0 && k < 2 {
            out[k] = (fc[s], w[s]);
            k += 1;
        }
    }
    out
}

impl Lattice {
    pub fn new(n: usize) -> Lattice {
        assert!(n >= 2 && n.is_multiple_of(REGION_STEPS), "subdivisions must be a multiple of {REGION_STEPS}");
        let (verts, faces) = icosahedron();
        let mut sorted = [[(0usize, 0usize); 3]; 20];
        let mut vert_faces = [[u8::MAX; 5]; 12];
        let mut vert_owner = [u8::MAX; 12];
        let mut edge_owner = [[u8::MAX; 12]; 12];
        let mut owns_corner = [[false; 3]; 20];
        let mut owns_edge = [[false; 3]; 20];
        let mut base = [0u32; 21];
        for (f, fc) in faces.iter().enumerate() {
            let mut s = [(fc[0], 0), (fc[1], 1), (fc[2], 2)];
            s.sort_unstable_by_key(|&(v, _)| v);
            sorted[f] = s;
            for (slot, &v) in fc.iter().enumerate() {
                let free = vert_faces[v].iter().position(|&x| x == u8::MAX).expect("five faces per vertex");
                vert_faces[v][free] = f as u8;
                if vert_owner[v] == u8::MAX {
                    vert_owner[v] = f as u8;
                    owns_corner[f][slot] = true;
                }
            }
            // edge e joins the two corners other than the one with zero weight on it
            for (e, (a, b)) in [(fc[0], fc[2]), (fc[0], fc[1]), (fc[1], fc[2])].into_iter().enumerate() {
                let (a, b) = (a.min(b), a.max(b));
                if edge_owner[a][b] == u8::MAX {
                    edge_owner[a][b] = f as u8;
                    owns_edge[f][e] = true;
                }
            }
        }
        let m = n / REGION_STEPS;
        let mut lat = Lattice {
            n,
            m,
            per_face: m * (m + 1) / 2,
            verts,
            faces,
            sorted,
            vert_faces,
            vert_owner,
            edge_owner,
            base,
            owns_corner,
            owns_edge,
            blocks: Vec::new(),
        };
        for f in 0..20 {
            base[f + 1] = base[f] + lat.rows_before(f, n + 1);
        }
        lat.base = base;
        for bi in 0..m {
            for bj in 0..m - bi {
                lat.blocks.push((bi as u16, bj as u16));
            }
        }
        lat
    }

    #[cfg(test)]
    pub fn point_count(&self) -> usize {
        10 * self.n * self.n + 2
    }

    pub fn region_count(&self) -> usize {
        20 * self.per_face
    }

    /// Middle direction of a region and the angle from it to the region's
    /// farthest tile, computed directly from the region's 3 or 4 corner points.
    pub fn region_extent(&self, region: usize) -> (DVec3, f64) {
        let (f, bi, bj) = self.region_block(region);
        let fc = self.face_corners(f as usize);
        let inv_m = 1.0 / self.m as f64;
        let corner = |ci: usize, cj: usize| {
            let fi = ci as f64 * inv_m;
            let fj = cj as f64 * inv_m;
            let fk = (1.0 - fi - fj).max(0.0);
            (fc[0] * fk + fc[1] * fi + fc[2] * fj).normalize()
        };
        let p0 = corner(bi, bj);
        let p1 = corner(bi + 1, bj);
        let p2 = corner(bi, bj + 1);
        let (mid, far) = if bi + bj + 1 < self.m {
            let p3 = corner(bi + 1, bj + 1);
            let mid = (p0 + p1 + p2 + p3).normalize_or(DVec3::Y);
            let far = p0.angle_between(mid).max(p1.angle_between(mid)).max(p2.angle_between(mid)).max(p3.angle_between(mid));
            (mid, far)
        } else {
            let mid = (p0 + p1 + p2).normalize_or(DVec3::Y);
            let far = p0.angle_between(mid).max(p1.angle_between(mid)).max(p2.angle_between(mid));
            (mid, far)
        };
        // Small safety pad for spherical curvature across the region.
        let pad = std::f64::consts::PI / (2.0 * self.n as f64) * 2.0;
        (mid, far + pad)
    }

    /// The same point in the coordinates of the face that owns it.
    pub fn canonical(&self, p: Pt) -> Pt {
        let n = self.n as u32;
        let w = [n - p.i - p.j, p.i, p.j];
        if w.iter().all(|&x| x > 0) {
            return p;
        }
        let fc = self.faces[p.f as usize];
        if let Some(slot) = w.iter().position(|&x| x == n) {
            let v = fc[slot];
            return self.in_face(self.vert_owner[v], &[(v, n)]).expect("owner face holds its corner");
        }
        let (a, b) = if w[0] == 0 {
            ((fc[1], w[1]), (fc[2], w[2]))
        } else if w[1] == 0 {
            ((fc[0], w[0]), (fc[2], w[2]))
        } else {
            ((fc[0], w[0]), (fc[1], w[1]))
        };
        let owner = self.edge_owner[a.0.min(b.0)][a.0.max(b.0)];
        self.in_face(owner, &[a, b]).expect("owner face holds its edge")
    }

    /// A point given as weights on icosahedron vertices, in face `f`'s
    /// coordinates, if all those vertices are corners of `f`.
    fn in_face(&self, f: u8, weights: &[(usize, u32)]) -> Option<Pt> {
        let fc = self.faces[f as usize];
        let mut w = [0u32; 3];
        for &(v, x) in weights {
            w[fc.iter().position(|&c| c == v)?] = x;
        }
        Some(Pt { f, i: w[1], j: w[2] })
    }

    /// Every face holding the point, with the point in its coordinates.
    pub fn faces_holding(&self, p: Pt) -> ([Pt; 5], usize) {
        let n = self.n as u32;
        let w = [n - p.i - p.j, p.i, p.j];
        let fc = self.faces[p.f as usize];
        let mut out = [p; 5];
        if w.iter().all(|&x| x > 0) {
            return (out, 1);
        }
        if let Some(slot) = w.iter().position(|&x| x == n) {
            let v = fc[slot];
            for (o, &g) in out.iter_mut().zip(&self.vert_faces[v]) {
                *o = self.in_face(g, &[(v, n)]).expect("vertex face");
            }
            return (out, 5);
        }
        let pairs = edge_pairs(fc, w);
        let mut k = 0;
        for g in 0..20u8 {
            if let Some(q) = self.in_face(g, &pairs) {
                out[k] = q;
                k += 1;
            }
        }
        (out, k)
    }

    /// Points the owning face meets before row `rows` in the sweep.
    fn rows_before(&self, f: usize, rows: usize) -> u32 {
        if rows == 0 {
            return 0;
        }
        let n = self.n as u32;
        let (c, e) = (self.owns_corner[f], self.owns_edge[f]);
        let row0 = c[0] as u32 + c[2] as u32 + (n - 1) * e[0] as u32;
        let mid = (rows.min(self.n) - 1) as u32;
        let mut total = row0 + mid * (e[1] as u32 + e[2] as u32) + mid * (n - 1) - mid * (mid + 1) / 2;
        if rows > self.n {
            total += c[1] as u32;
        }
        total
    }

    /// Legacy number of a point given in its owning face's coordinates.
    pub fn legacy(&self, p: Pt) -> u32 {
        let f = p.f as usize;
        let n = self.n as u32;
        let (c, e) = (self.owns_corner[f], self.owns_edge[f]);
        let (i, j) = (p.i, p.j);
        let in_row = if i == 0 {
            if j == 0 { 0 } else { c[0] as u32 + (j.min(n) - 1).min(n - 1) * e[0] as u32 }
        } else if i == n || j == 0 {
            0
        } else {
            e[1] as u32 + (j - 1)
        };
        self.base[f] + self.rows_before(f, i as usize) + in_row
    }

    /// The point with a legacy number.
    pub fn point_of_legacy(&self, id: u32) -> Option<Pt> {
        let f = (0..20).rev().find(|&f| self.base[f] <= id)?;
        if id >= self.base[20] {
            return None;
        }
        let n = self.n as u32;
        let (c, e) = (self.owns_corner[f], self.owns_edge[f]);
        let off = id - self.base[f];
        let pt = |i, j| Some(Pt { f: f as u8, i, j });
        if off < self.rows_before(f, 1) {
            if c[0] && off == 0 {
                return pt(0, 0);
            }
            let rest = off - c[0] as u32;
            return if e[0] && rest < n - 1 { pt(0, rest + 1) } else { pt(0, n) };
        }
        // the first row r whose end is past `off`
        let (mut lo, mut hi) = (1usize, self.n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.rows_before(f, mid + 1) > off { hi = mid } else { lo = mid + 1 }
        }
        let r = lo as u32;
        if r == n {
            return pt(n, 0);
        }
        let o = off - self.rows_before(f, lo);
        if e[1] && o == 0 {
            return pt(r, 0);
        }
        let o = o - e[1] as u32;
        if o < n - r - 1 { pt(r, o + 1) } else { pt(r, n - r) }
    }

    fn block_of(&self, i: u32, j: u32) -> (usize, usize) {
        let r = REGION_STEPS as u32;
        let bi = (i / r).min(self.m as u32 - 1) as usize;
        let mut bj = (j / r).min(self.m as u32 - 1) as usize;
        if bi + bj >= self.m {
            bj -= 1;
        }
        (bi, bj)
    }

    /// Tile id of a point given in its owning face's coordinates.
    pub fn tile_id(&self, p: Pt) -> u32 {
        let (bi, bj) = self.block_of(p.i, p.j);
        let tri = bi * self.m - bi * bi.saturating_sub(1) / 2 + bj;
        let region = p.f as usize * self.per_face + tri;
        let local = (p.i as usize - bi * REGION_STEPS) * (REGION_STEPS + 1) + (p.j as usize - bj * REGION_STEPS);
        (region * SLOTS + local) as u32
    }

    /// Region and face block of a region number.
    pub fn region_block(&self, region: usize) -> (u8, usize, usize) {
        let (bi, bj) = self.blocks[region % self.per_face];
        ((region / self.per_face) as u8, bi as usize, bj as usize)
    }

    /// The point with a tile id, or None for an unused slot.
    pub fn point_of_tile(&self, id: u32) -> Option<Pt> {
        let (region, local) = (id as usize / SLOTS, id as usize % SLOTS);
        if region >= self.region_count() {
            return None;
        }
        let (f, bi, bj) = self.region_block(region);
        let i = (bi * REGION_STEPS + local / (REGION_STEPS + 1)) as u32;
        let j = (bj * REGION_STEPS + local % (REGION_STEPS + 1)) as u32;
        if i + j > self.n as u32 {
            return None;
        }
        let p = Pt { f, i, j };
        (self.canonical(p) == p && self.tile_id(p) == id).then_some(p)
    }

    /// Unit direction to a point given in its owning face's coordinates,
    /// computed in the same order as the original whole-planet sweep so
    /// that every float comes out the same.
    pub fn position(&self, p: Pt) -> DVec3 {
        let n = self.n as u32;
        let w = [n - p.i - p.j, p.i, p.j];
        let inv_n = 1.0 / self.n as f64;
        let fc = self.faces[p.f as usize];
        if w.iter().all(|&x| x > 0) {
            let s = self.sorted[p.f as usize];
            let v = self.verts[s[0].0] * w[s[0].1] as f64 + self.verts[s[1].0] * w[s[1].1] as f64 + self.verts[s[2].0] * w[s[2].1] as f64;
            return (v * inv_n).normalize();
        }
        if let Some(slot) = w.iter().position(|&x| x == n) {
            return self.verts[fc[slot]].normalize();
        }
        let mut on = edge_pairs(fc, w);
        on.sort_unstable_by_key(|&(v, _)| v);
        let v = self.verts[on[0].0] * on[0].1 as f64 + self.verts[on[1].0] * on[1].1 as f64;
        (v * inv_n).normalize()
    }

    /// The small triangles that have point `p` (in any face's coordinates)
    /// as a corner, in sweep order.
    pub fn triangles_around(&self, p: Pt) -> ([Tri; 6], usize) {
        let blank = Tri { index: 0, pts: [p; 3] };
        let mut out = [blank; 6];
        let mut k = 0;
        let n = self.n as i64;
        let (faces, nf) = self.faces_holding(p);
        for q in &faces[..nf] {
            let (i, j) = (q.i as i64, q.j as i64);
            let at = |a: i64, b: i64| Pt { f: q.f, i: a as u32, j: b as u32 };
            for (up, a, b) in [(true, i, j), (true, i - 1, j), (true, i, j - 1), (false, i - 1, j), (false, i - 1, j - 1), (false, i, j - 1)] {
                let fits = a >= 0 && b >= 0 && if up { a + b < n } else { a + b + 2 <= n };
                if !fits {
                    continue;
                }
                let pts = if up { [at(a, b), at(a + 1, b), at(a, b + 1)] } else { [at(a + 1, b), at(a + 1, b + 1), at(a, b + 1)] };
                let index = q.f as i64 * n * n + 2 * n * a - a * a + 2 * b + (!up) as i64;
                out[k] = Tri { index: index as u64, pts };
                k += 1;
            }
        }
        out[..k].sort_unstable_by_key(|t| t.index);
        (out, k)
    }

    /// Tile id of icosahedron vertex `v`, one of the twelve pentagons.
    #[cfg(test)]
    pub fn corner_tile(&self, v: usize) -> u32 {
        let p = self.in_face(self.vert_owner[v], &[(v, self.n as u32)]).expect("owner face holds its corner");
        self.tile_id(p)
    }

    /// Centre direction of face `f`, for finding which face a direction is on.
    pub fn face_corners(&self, f: usize) -> [DVec3; 3] {
        let fc = self.faces[f];
        [self.verts[fc[0]], self.verts[fc[1]], self.verts[fc[2]]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_numbers_and_tile_ids_round_trip() {
        let lat = Lattice::new(40);
        let mut seen = std::collections::HashSet::new();
        for id in 0..lat.point_count() as u32 {
            let p = lat.point_of_legacy(id).unwrap();
            assert_eq!(lat.canonical(p), p, "legacy {id} gives a point its face does not own");
            assert_eq!(lat.legacy(p), id);
            let t = lat.tile_id(p);
            assert!(seen.insert(t), "two points share tile id {t}");
            assert_eq!(lat.point_of_tile(t), Some(p));
        }
        let valid = (0..(lat.region_count() * SLOTS) as u32).filter(|&t| lat.point_of_tile(t).is_some()).count();
        assert_eq!(valid, lat.point_count());
    }
}
