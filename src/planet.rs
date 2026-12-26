//! Planet geometry: a sphere tiled by hexagons and 12 pentagons.
//!
//! The tiling is the dual of an icosahedron whose 20 faces are each split
//! into freq x freq small triangles. Every vertex of that triangle mesh
//! becomes the centre of one tile. The 12 original icosahedron vertices have
//! 5 neighbours and become pentagons; all other vertices have 6 and become
//! hexagons. The corners of a tile are the centroids of the small triangles
//! around its centre vertex.
//!
//! Each tile is a column of `layers` blocks. Layer radii grow geometrically, so
//! a block is as thick as it is wide at every depth.

use glam::{DVec3, Vec3};

/// Sea-level radius of the planet with 160 subdivisions, chosen so that
/// neighbouring tile centres are about 1 unit apart there:
/// tile count * (sqrt(3)/2) = 4 pi R^2. Other sizes scale it linearly.
const DEFAULT_R_SEA: f32 = 132.825;
const DEFAULT_FREQ: usize = 160;
/// How far out the orbit view looks from, in sea radii, on a planet whose
/// top layer is as far out as the default planet's.
const ORBIT_RADII: f32 = 3.4;
/// Tiles grouped together into one mesh column (in triangle-grid steps).
pub const GROUP_SIZE: usize = 20;
const LOOKUP_BINS: usize = 32;

/// A planet size offered when a world is created.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetSize {
    pub name: &'static str,
    /// subdivisions along each icosahedron edge
    pub freq: usize,
}

/// Every size a new world can have, smallest first. Saves store `freq`, so
/// a row's `freq` never changes; add new sizes as new rows.
pub const SIZES: &[PlanetSize] = &[
    PlanetSize { name: "Small", freq: 40 },
    PlanetSize::STANDARD,
    PlanetSize { name: "Large", freq: 640 },
    PlanetSize { name: "Huge", freq: 2560 },
];

impl PlanetSize {
    pub const STANDARD: PlanetSize = PlanetSize { name: "Standard", freq: DEFAULT_FREQ };

    pub fn by_name(name: &str) -> Option<PlanetSize> {
        SIZES.iter().copied().find(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn spec(self) -> PlanetSpec {
        PlanetSpec::new(self.freq)
    }
}

/// The size and shape of one planet, fixed when its world is created.
/// Everything else about the tiling (tile count, radii, circumference) is
/// derived from these numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanetSpec {
    /// subdivisions along each icosahedron edge
    pub freq: usize,
    /// layers in every column
    pub layers: i32,
    /// layer of the sea surface
    pub sea_level: i32,
    /// radius of the sea-level layer, in blocks
    pub r_sea: f32,
    /// ratio between the radii of consecutive layers
    pub q: f32,
    /// radius of layer boundary 0
    r0: f32,
    radii: Vec<f32>,
    radii_half: Vec<f32>,
    orbit_distance: f32,
}

/// How far out the top layer is, in sea radii, on a planet of sea radius
/// `r_sea` with `layers` layers and the sea at `sea_level`.
fn top_ratio(r_sea: f32, layers: i32, sea_level: i32) -> f32 {
    (1.0 + 1.0 / r_sea).powf((layers - sea_level) as f32)
}

impl PlanetSpec {
    pub fn new(freq: usize) -> PlanetSpec {
        let layers = 128;
        let sea_level = 96;
        let r_sea = DEFAULT_R_SEA * (freq as f32 / DEFAULT_FREQ as f32);
        let q = 1.0 + 1.0 / r_sea;
        // f32 powi gives different results when the compiler folds it, so
        // build q^sea_level in f64, where every way of computing it rounds
        // to the same f32.
        let below = (0..sea_level).fold(1.0f64, |p, _| p * q as f64);
        let r0 = (r_sea as f64 / below) as f32;
        let radii = (0..=layers).map(|k| r0 * q.powf(k as f32)).collect();
        let radii_half = (0..layers).map(|k| r0 * q.powf(k as f32 + 0.5)).collect();
        // Small planets have tall layers, so look from farther out to see
        // all of the top layer.
        let top = top_ratio(r_sea, layers, sea_level) / top_ratio(DEFAULT_R_SEA, layers, sea_level);
        let orbit_distance = r_sea * ORBIT_RADII * top.max(1.0);
        PlanetSpec { freq, layers, sea_level, r_sea, q, r0, radii, radii_half, orbit_distance }
    }

    /// The planet every world had before sizes could be chosen.
    pub fn default_size() -> PlanetSpec {
        PlanetSpec::new(DEFAULT_FREQ)
    }

    pub fn tile_count(&self) -> usize {
        10 * self.freq * self.freq + 2
    }

    pub fn cell_count(&self) -> usize {
        self.tile_count() * self.layers as usize
    }

    /// Blocks around the equator at sea level.
    pub fn circumference(&self) -> f32 {
        self.r_sea * std::f32::consts::TAU
    }

    /// How much larger than the default planet this one is across. Sizes
    /// that stay the same in blocks on every planet multiply by it, which
    /// leaves the default planet unchanged.
    pub fn scale(&self) -> f32 {
        self.r_sea / DEFAULT_R_SEA
    }

    /// Distance from the centre to the orbit view's camera.
    pub fn orbit_distance(&self) -> f32 {
        self.orbit_distance
    }

    /// Whether a whole world of this size fits in memory at once.
    pub fn fits_whole(&self) -> bool {
        self.freq <= DEFAULT_FREQ
    }

    pub fn r0(&self) -> f32 {
        self.r0
    }

    /// Radius at integer layer boundary k (fast table lookup for 0..=layers).
    #[inline]
    pub fn layer_radius(&self, k: i32) -> f32 {
        if (0..=self.layers).contains(&k) {
            self.radii[k as usize]
        } else {
            self.radius(k as f32)
        }
    }

    /// Radius at the middle of layer k, for 0..layers.
    #[inline]
    pub fn mid_radius(&self, k: usize) -> f32 {
        self.radii_half[k]
    }

    /// Radius at continuous layer coordinate y.
    #[inline]
    pub fn radius(&self, y: f32) -> f32 {
        self.r0() * self.q.powf(y)
    }

    /// Continuous layer coordinate for a radius.
    pub fn layer_of_radius(&self, r: f32) -> f32 {
        (r.max(1e-3) / self.r0()).ln() / self.q.ln()
    }

    /// Distance in blocks along the sea surface between two directions.
    #[inline]
    pub fn blocks_between(&self, a: Vec3, b: Vec3) -> f32 {
        a.angle_between(b) * self.r_sea
    }

    /// Angle in radians that `blocks` blocks span along the sea surface.
    #[inline]
    pub fn angle(&self, blocks: f32) -> f32 {
        blocks / self.r_sea
    }
}

pub const NONE: u32 = u32::MAX;

pub struct Grid {
    pub spec: PlanetSpec,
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

struct TriMesh {
    pos: Vec<DVec3>,
    owner: Vec<(u8, u16, u16)>,
    tris: Vec<[u32; 3]>,
}

fn subdivide_icosahedron(n: usize) -> TriMesh {
    let count = 10 * n * n + 2;
    let (iv, faces) = icosahedron();
    let inv_n = 1.0 / n as f64;
    // Direct lookup tables for the 12 corners and 30 shared edges; interior
    // face vertices (96.3% of all tiles) are unique and bypass any lookup.
    let mut corner_id = [NONE; 12];
    let mut edge_id = vec![NONE; 12 * 12 * (n + 1)];
    let mut pos: Vec<DVec3> = Vec::with_capacity(count);
    let mut owner: Vec<(u8, u16, u16)> = Vec::with_capacity(count);
    let mut tris: Vec<[u32; 3]> = Vec::with_capacity(20 * n * n);
    let mut local = vec![0u32; (n + 1) * (n + 1)];

    for (fi, f) in faces.iter().enumerate() {
        let (v0, v1, v2) = (f[0], f[1], f[2]);
        let mut f_ord = [(v0, 0u8), (v1, 1u8), (v2, 2u8)];
        f_ord.sort_unstable_by_key(|&(v, _)| v);
        let fp = [iv[f_ord[0].0], iv[f_ord[1].0], iv[f_ord[2].0]];
        let fw_idx = [f_ord[0].1, f_ord[1].1, f_ord[2].1];

        for i in 0..=n {
            let row = i * (n + 1);
            let max_j = n - i;
            for j in 0..=max_j {
                let (w0, w1, w2) = (max_j - j, i, j);
                let id = if w0 > 0 && w1 > 0 && w2 > 0 {
                    let ws = [w0 as f64, w1 as f64, w2 as f64];
                    let p = fp[0] * ws[fw_idx[0] as usize] + fp[1] * ws[fw_idx[1] as usize] + fp[2] * ws[fw_idx[2] as usize];
                    let id = pos.len() as u32;
                    pos.push((p * inv_n).normalize());
                    owner.push((fi as u8, i as u16, j as u16));
                    id
                } else if w0 == n || w1 == n || w2 == n {
                    let vc = if w0 == n { v0 } else if w1 == n { v1 } else { v2 };
                    let slot = &mut corner_id[vc];
                    if *slot == NONE {
                        let id = pos.len() as u32;
                        pos.push(iv[vc].normalize());
                        owner.push((fi as u8, i as u16, j as u16));
                        *slot = id;
                    }
                    *slot
                } else {
                    let (va, wa, vb, wb) = if w0 == 0 { (v1, w1, v2, w2) } else if w1 == 0 { (v0, w0, v2, w2) } else { (v0, w0, v1, w1) };
                    let (va, wa, vb, wb) = if va < vb { (va, wa, vb, wb) } else { (vb, wb, va, wa) };
                    let slot = &mut edge_id[(va * 12 + vb) * (n + 1) + wa];
                    if *slot == NONE {
                        let p = iv[va] * wa as f64 + iv[vb] * wb as f64;
                        let id = pos.len() as u32;
                        pos.push((p * inv_n).normalize());
                        owner.push((fi as u8, i as u16, j as u16));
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
    assert_eq!(pos.len(), count);
    TriMesh { pos, owner, tris }
}

fn compute_tri_centers(pos: &[DVec3], tris: &[[u32; 3]], threads: usize) -> Vec<Vec3> {
    let mut tri_center = vec![Vec3::ZERO; tris.len()];
    let per = tris.len().div_ceil(threads);
    let fill = |t_chunk: &[[u32; 3]], tc_chunk: &mut [Vec3]| {
        for (t, tc) in t_chunk.iter().zip(tc_chunk.iter_mut()) {
            *tc = (pos[t[0] as usize] + pos[t[1] as usize] + pos[t[2] as usize]).normalize().as_vec3();
        }
    };
    let mut pairs = tris.chunks(per).zip(tri_center.chunks_mut(per));
    let first = pairs.next();
    std::thread::scope(|s| {
        for (t_chunk, tc_chunk) in pairs {
            s.spawn(move || fill(t_chunk, tc_chunk));
        }
        if let Some((t_chunk, tc_chunk)) = first {
            fill(t_chunk, tc_chunk);
        }
    });
    tri_center
}

struct TileSource<'a> {
    pos: &'a [DVec3],
    incident: &'a [[u32; 6]],
    inc_len: &'a [u8],
    tri_center: &'a [Vec3],
    tris: &'a [[u32; 3]],
}

fn fill_tile_slice(src: &TileSource<'_>, base: usize, c_ch: &mut [Vec3], co_ch: &mut [[Vec3; 6]], n_ch: &mut [[u32; 6]], s_ch: &mut [u8]) {
    for idx in 0..c_ch.len() {
        let v = base + idx;
        let c = src.pos[v].as_vec3();
        let (e1, e2) = tangent_frame(c);
        let k = src.inc_len[v] as usize;
        debug_assert!(k == 5 || k == 6, "vertex with {k} triangles");
        let mut inc = src.incident[v];
        let mut angs = [0.0f32; 6];
        for i in 0..k {
            let p = src.tri_center[inc[i] as usize];
            angs[i] = p.dot(e2).atan2(p.dot(e1));
        }
        for i in 1..k {
            let (key_t, key_a) = (inc[i], angs[i]);
            let mut j = i;
            while j > 0 && angs[j - 1] > key_a {
                inc[j] = inc[j - 1];
                angs[j] = angs[j - 1];
                j -= 1;
            }
            (inc[j], angs[j]) = (key_t, key_a);
        }
        let mut cs = [Vec3::ZERO; 6];
        let mut ns = [NONE; 6];
        for i in 0..k {
            cs[i] = src.tri_center[inc[i] as usize];
            let ta = src.tris[inc[i] as usize];
            let tb = src.tris[inc[if i + 1 < k { i + 1 } else { 0 }] as usize];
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
        (c_ch[idx], co_ch[idx], n_ch[idx], s_ch[idx]) = (c, cs, ns, k as u8);
    }
}

struct TileGeometry {
    centers: Vec<Vec3>,
    corners: Vec<[Vec3; 6]>,
    nbr: Vec<[u32; 6]>,
    sides: Vec<u8>,
}

fn build_tile_geometry(pos: &[DVec3], tris: &[[u32; 3]], tri_center: &[Vec3], threads: usize) -> TileGeometry {
    let count = pos.len();
    let mut incident = vec![[0u32; 6]; count];
    let mut inc_len = vec![0u8; count];
    for (ti, t) in tris.iter().enumerate() {
        for &v in t {
            let vi = v as usize;
            let idx = inc_len[vi] as usize;
            incident[vi][idx] = ti as u32;
            inc_len[vi] = (idx + 1) as u8;
        }
    }
    let src = TileSource { pos, incident: &incident, inc_len: &inc_len, tri_center, tris };
    let mut centers = vec![Vec3::ZERO; count];
    let mut corners = vec![[Vec3::ZERO; 6]; count];
    let mut nbr = vec![[NONE; 6]; count];
    let mut sides = vec![0u8; count];
    let per = count.div_ceil(threads);
    let mut iter = centers.chunks_mut(per).zip(corners.chunks_mut(per)).zip(nbr.chunks_mut(per)).zip(sides.chunks_mut(per)).enumerate();
    let first = iter.next();
    std::thread::scope(|s| {
        for (ti, (((c_ch, co_ch), n_ch), s_ch)) in iter {
            let src = &src;
            s.spawn(move || fill_tile_slice(src, ti * per, c_ch, co_ch, n_ch, s_ch));
        }
        if let Some((ti, (((c_ch, co_ch), n_ch), s_ch))) = first {
            fill_tile_slice(&src, ti * per, c_ch, co_ch, n_ch, s_ch);
        }
    });
    TileGeometry { centers, corners, nbr, sides }
}

fn build_groups_and_lookup(n: usize, centers: &[Vec3], owner: &[(u8, u16, u16)]) -> (Vec<u32>, Vec<Vec<u32>>, Vec<Vec3>, Vec<u32>) {
    let count = centers.len();
    let bins = n / GROUP_SIZE + 1;
    let mut group_table = vec![NONE; 20 * bins * bins];
    let mut group_of = vec![0u32; count];
    let mut groups: Vec<Vec<u32>> = Vec::with_capacity(860);
    for (v, &(f, i, j)) in owner.iter().enumerate() {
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
        .map(|tiles| tiles.iter().fold(Vec3::ZERO, |acc, &t| acc + centers[t as usize]).normalize_or(Vec3::Y))
        .collect();
    (group_of, groups, group_dirs, lookup)
}

impl Grid {
    pub fn new(spec: PlanetSpec) -> Grid {
        let mesh = subdivide_icosahedron(spec.freq);
        let threads = 4usize;
        let tri_center = compute_tri_centers(&mesh.pos, &mesh.tris, threads);
        let geom = build_tile_geometry(&mesh.pos, &mesh.tris, &tri_center, threads);
        let owner = mesh.owner;
        drop(mesh.pos);
        drop(mesh.tris);
        drop(tri_center);
        let (group_of, groups, group_dirs, lookup) = build_groups_and_lookup(spec.freq, &geom.centers, &owner);
        Grid {
            spec,
            centers: geom.centers,
            corners: geom.corners,
            nbr: geom.nbr,
            sides: geom.sides,
            group_of,
            groups,
            group_dirs,
            lookup,
        }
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
/// in block units (1 unit = one tile spacing) on a planet of sea radius `r_sea`.
#[inline]
pub fn project(r_sea: f32, up: Vec3, e1: Vec3, e2: Vec3, d: Vec3) -> glam::Vec2 {
    let q = d / d.dot(up).max(1e-4);
    glam::Vec2::new(q.dot(e1), q.dot(e2)) * r_sea
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tile count, twelve pentagons, neighbours on both sides of every
    /// edge sharing its two corners, unit spacing, and every tile found
    /// again from its own centre.
    fn check_grid(spec: PlanetSpec) {
        let g = Grid::new(spec);
        let tile_count = g.spec.tile_count();
        let r_sea = g.spec.r_sea;
        assert_eq!(g.centers.len(), tile_count);
        let pent = (0..tile_count as u32).filter(|&t| g.is_pentagon(t)).count();
        assert_eq!(pent, 12);
        let hex = (0..tile_count as u32).filter(|&t| g.sides(t) == 6).count();
        assert_eq!(hex + pent, tile_count);
        let mut dist_sum = 0.0f64;
        let mut dist_n = 0;
        for t in 0..tile_count as u32 {
            let ns = g.neighbors(t);
            for (k, &n) in ns.iter().enumerate() {
                assert_ne!(n, t);
                assert!(g.neighbors(n).contains(&t), "tile {t} -> {n} not reciprocal");
                let a = g.corners[t as usize][k];
                let b = g.corners[t as usize][(k + 1) % ns.len()];
                let nk = g.neighbors(n).iter().position(|&x| x == t).unwrap();
                let c = g.corners[n as usize][nk];
                let d = g.corners[n as usize][(nk + 1) % g.sides(n)];
                assert!((a - d).length() < 1e-5 && (b - c).length() < 1e-5, "edge mismatch {t} {n}");
                dist_sum += ((g.centers[t as usize] - g.centers[n as usize]).length() * r_sea) as f64;
                dist_n += 1;
            }
            assert_eq!(g.locate(g.centers[t as usize]), t);
        }
        let mean = dist_sum / dist_n as f64;
        assert!((mean - 1.0).abs() < 0.06, "mean spacing {mean}");
        let total: usize = g.groups.iter().map(|x| x.len()).sum();
        assert_eq!(total, tile_count);
    }

    #[test]
    fn small_and_standard_grids_are_sound() {
        check_grid(PlanetSize::by_name("Small").unwrap().spec());
        check_grid(PlanetSpec::default_size());
    }

    #[test]
    fn sizes_grow_and_keep_blocks_one_unit_wide() {
        let around: Vec<f32> = SIZES.iter().map(|s| s.spec().circumference()).collect();
        assert!(around.windows(2).all(|w| w[1] > w[0] * 2.0), "{around:?}");
        assert!((200.0..220.0).contains(&around[0]), "{around:?}");
        assert!((834.0..836.0).contains(&around[1]), "{around:?}");
        assert!(around[3] > 13_000.0, "{around:?}");
        assert_eq!(PlanetSize::STANDARD.spec(), PlanetSpec::default_size());
        assert_eq!(PlanetSize::by_name("huge").unwrap().spec().tile_count(), 65_536_002);
    }

    #[test]
    fn the_orbit_view_sees_the_top_layer_of_every_size() {
        let d = PlanetSpec::default_size();
        assert_eq!(d.orbit_distance(), d.r_sea * ORBIT_RADII);
        assert_eq!(d.scale(), 1.0);
        for s in SIZES {
            let spec = s.spec();
            assert!(spec.orbit_distance() > spec.layer_radius(spec.layers) * 2.0, "{}", s.name);
        }
    }
}
