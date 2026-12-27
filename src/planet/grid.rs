//! Tile geometry, computed region by region on demand.

use super::lattice::{Lattice, Pt, Tri, REGION_STEPS, SLOTS};
use super::{tangent_frame, PlanetSpec, NONE};
use glam::{DMat3, DVec3, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

/// Mesh groups per region: the region's four quarters.
pub const GROUPS_PER_REGION: usize = 4;

/// Where one tile is and which tiles touch it.
#[derive(Clone, Copy)]
pub struct TileGeo {
    pub center: Vec3,
    /// corners counter-clockwise seen from outside; a pentagon repeats corner 4
    pub corners: [Vec3; 6],
    /// nbr[k] is across the edge from corner k to corner k + 1; NONE past `sides`
    pub nbr: [u32; 6],
    pub sides: u8,
    /// the tile's number in the original whole-planet sweep, which terrain hashes use
    pub legacy: u32,
}

/// The neighbours of a tile, by value.
#[derive(Clone, Copy)]
pub struct Nbrs {
    ids: [u32; 6],
    n: u8,
}

impl std::ops::Deref for Nbrs {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        &self.ids[..self.n as usize]
    }
}

impl Nbrs {
    pub fn of(g: &TileGeo) -> Nbrs {
        Nbrs { ids: g.nbr, n: g.sides }
    }
}

impl IntoIterator for Nbrs {
    type Item = u32;
    type IntoIter = std::iter::Take<std::array::IntoIter<u32, 6>>;
    fn into_iter(self) -> Self::IntoIter {
        self.ids.into_iter().take(self.n as usize)
    }
}

/// Compact stored tile inside `RegionGeo`: 56 bytes instead of 116 bytes
/// because corners are shared across the three tiles meeting at each dual vertex.
#[derive(Clone, Copy)]
struct PackedTile {
    center: Vec3,
    nbr: [u32; 6],
    corners: [u16; 6],
    legacy: u32,
    sides: u8,
}

/// Geometry of every tile in one region, by slot.
pub struct RegionGeo {
    pub region: usize,
    pub tiles: Vec<u32>,
    slot_idx: [u16; SLOTS],
    geo: Vec<PackedTile>,
    corners: Vec<Vec3>,
    groups: [Vec<u32>; GROUPS_PER_REGION],
    group_dirs: [Vec3; GROUPS_PER_REGION],
}

const UNUSED: TileGeo = TileGeo { center: Vec3::ZERO, corners: [Vec3::ZERO; 6], nbr: [NONE; 6], sides: 0, legacy: NONE };

/// Which quarter of its region a slot is in.
fn quarter(local: usize) -> usize {
    let half = REGION_STEPS / 2;
    let (li, lj) = (local / (REGION_STEPS + 1), local % (REGION_STEPS + 1));
    (li / half).min(1) * 2 + (lj / half).min(1)
}

fn tri_center(lat: &Lattice, t: &Tri) -> Vec3 {
    let p = |q: Pt| lat.position(lat.canonical(q));
    (p(t.pts[0]) + p(t.pts[1]) + p(t.pts[2])).normalize().as_vec3()
}

/// Geometry of the tile at point `p` (in its owning face's coordinates),
/// with the same float operations as the original whole-planet build.
pub fn tile_geo(lat: &Lattice, p: Pt) -> TileGeo {
    let center = lat.position(p).as_vec3();
    let (e1, e2) = tangent_frame(center);
    let (mut tris, k) = lat.triangles_around(p);
    let mut cs = [Vec3::ZERO; 6];
    let mut angs = [0.0f32; 6];
    for i in 0..k {
        cs[i] = tri_center(lat, &tris[i]);
        angs[i] = cs[i].dot(e2).atan2(cs[i].dot(e1));
    }
    for i in 1..k {
        let (kt, kc, ka) = (tris[i], cs[i], angs[i]);
        let mut j = i;
        while j > 0 && angs[j - 1] > ka {
            (tris[j], cs[j], angs[j]) = (tris[j - 1], cs[j - 1], angs[j - 1]);
            j -= 1;
        }
        (tris[j], cs[j], angs[j]) = (kt, kc, ka);
    }
    let mut nbr = [NONE; 6];
    for i in 0..k {
        let tb = tris[(i + 1) % k].pts.map(|q| lat.canonical(q));
        for q in tris[i].pts.map(|q| lat.canonical(q)) {
            if q != p && tb.contains(&q) {
                nbr[i] = lat.tile_id(q);
                break;
            }
        }
    }
    if k == 5 {
        cs[5] = cs[4];
    }
    TileGeo { center, corners: cs, nbr, sides: k as u8, legacy: lat.legacy(p) }
}

/// Geometry of tile id `t`, worked out from scratch (all zero for an unused id).
pub fn tile_geometry(lat: &Lattice, t: u32) -> TileGeo {
    lat.point_of_tile(t).map(|p| tile_geo(lat, p)).unwrap_or(UNUSED)
}

fn build_packed_tile(
    lat: &Lattice,
    p: Pt,
    corners: &mut Vec<Vec3>,
    corner_map: &mut HashMap<[u32; 3], u16>,
) -> PackedTile {
    let center = lat.position(p).as_vec3();
    let (e1, e2) = tangent_frame(center);
    let (mut tris, k) = lat.triangles_around(p);
    let mut c_idx = [0u16; 6];
    let mut angs = [0.0f32; 6];
    for i in 0..k {
        let mut key = tris[i].pts.map(|q| lat.tile_id(lat.canonical(q)));
        key.sort_unstable();
        let idx = *corner_map.entry(key).or_insert_with(|| {
            let next = corners.len() as u16;
            corners.push(tri_center(lat, &tris[i]));
            next
        });
        c_idx[i] = idx;
        let c = corners[idx as usize];
        angs[i] = c.dot(e2).atan2(c.dot(e1));
    }
    for i in 1..k {
        let (kt, ki, ka) = (tris[i], c_idx[i], angs[i]);
        let mut j = i;
        while j > 0 && angs[j - 1] > ka {
            (tris[j], c_idx[j], angs[j]) = (tris[j - 1], c_idx[j - 1], angs[j - 1]);
            j -= 1;
        }
        (tris[j], c_idx[j], angs[j]) = (kt, ki, ka);
    }
    let mut nbr = [NONE; 6];
    for i in 0..k {
        let tb = tris[(i + 1) % k].pts.map(|q| lat.canonical(q));
        for q in tris[i].pts.map(|q| lat.canonical(q)) {
            if q != p && tb.contains(&q) {
                nbr[i] = lat.tile_id(q);
                break;
            }
        }
    }
    if k == 5 {
        c_idx[5] = c_idx[4];
    }
    PackedTile { center, nbr, corners: c_idx, legacy: lat.legacy(p), sides: k as u8 }
}

impl RegionGeo {
    #[inline]
    fn packed(&self, t: u32) -> Option<&PackedTile> {
        if t as usize / SLOTS != self.region {
            return None;
        }
        let idx = self.slot_idx[t as usize % SLOTS];
        (idx != u16::MAX).then(|| &self.geo[idx as usize])
    }

    #[inline]
    fn unpack(&self, p: &PackedTile) -> TileGeo {
        TileGeo {
            center: p.center,
            corners: p.corners.map(|i| self.corners[i as usize]),
            nbr: p.nbr,
            sides: p.sides,
            legacy: p.legacy,
        }
    }

    /// Geometry of tile `t` if it is one of this region's.
    pub fn tile(&self, t: u32) -> Option<TileGeo> {
        self.packed(t).map(|p| self.unpack(p))
    }

    pub fn build(lat: &Lattice, region: usize) -> RegionGeo {
        let first = (region * SLOTS) as u32;
        let mut slot_idx = [u16::MAX; SLOTS];
        let mut geo = Vec::with_capacity(SLOTS);
        let mut tiles = Vec::with_capacity(SLOTS);
        let mut corners = Vec::with_capacity(SLOTS * 2 + 256);
        let mut corner_map = HashMap::with_capacity(SLOTS * 2 + 256);
        let mut groups: [Vec<u32>; GROUPS_PER_REGION] = Default::default();
        for (local, slot) in slot_idx.iter_mut().enumerate() {
            let id = first + local as u32;
            if let Some(p) = lat.point_of_tile(id) {
                let idx = geo.len() as u16;
                geo.push(build_packed_tile(lat, p, &mut corners, &mut corner_map));
                *slot = idx;
                tiles.push(id);
                groups[quarter(local)].push(id);
            }
        }
        let group_dirs = std::array::from_fn(|q| {
            groups[q]
                .iter()
                .fold(Vec3::ZERO, |acc, &t| acc + geo[slot_idx[t as usize - first as usize] as usize].center)
                .normalize_or(Vec3::Y)
        });
        tiles.shrink_to_fit();
        geo.shrink_to_fit();
        corners.shrink_to_fit();
        for g in &mut groups {
            g.shrink_to_fit();
        }
        RegionGeo { region, tiles, slot_idx, geo, corners, groups, group_dirs }
    }
}

/// The planet's tiles. Geometry of regions the world has loaded is kept;
/// other tiles are worked out when asked for, which is slower.
pub struct Grid {
    pub spec: PlanetSpec,
    pub lat: Arc<Lattice>,
    regions: Vec<Option<Arc<RegionGeo>>>,
    /// per face, the matrix taking a direction to weights on its corners
    to_weights: [DMat3; 20],
}

impl Grid {
    pub fn new(spec: PlanetSpec) -> Grid {
        let lat = Arc::new(Lattice::new(spec.freq));
        let to_weights = std::array::from_fn(|f| {
            let [a, b, c] = lat.face_corners(f);
            DMat3::from_cols(a, b, c).inverse()
        });
        Grid { regions: vec![None; lat.region_count()], spec, lat, to_weights }
    }

    pub fn region_count(&self) -> usize {
        self.regions.len()
    }

    /// One past the largest tile id.
    pub fn id_space(&self) -> usize {
        self.regions.len() * SLOTS
    }

    #[inline]
    pub fn region_of(t: u32) -> usize {
        t as usize / SLOTS
    }

    /// Work out the geometry of every region, on `threads` threads.
    pub fn build_all_geometry(&mut self, threads: usize) {
        let lat = &self.lat;
        let per = self.regions.len().div_ceil(threads.max(1));
        std::thread::scope(|s| {
            for (ci, part) in self.regions.chunks_mut(per).enumerate() {
                s.spawn(move || {
                    for (j, slot) in part.iter_mut().enumerate() {
                        if slot.is_none() {
                            *slot = Some(Arc::new(RegionGeo::build(lat, ci * per + j)));
                        }
                    }
                });
            }
        });
    }

    pub fn set_geometry(&mut self, region: usize, geo: Arc<RegionGeo>) {
        self.regions[region] = Some(geo);
    }

    pub fn forget_geometry(&mut self, region: usize) {
        self.regions[region] = None;
    }

    pub fn region_geo(&self, region: usize) -> Option<&Arc<RegionGeo>> {
        self.regions.get(region)?.as_ref()
    }

    #[inline]
    fn cached(&self, t: u32) -> Option<(&RegionGeo, &PackedTile)> {
        let rg = self.regions.get(t as usize / SLOTS)?.as_ref()?;
        let idx = rg.slot_idx[t as usize % SLOTS];
        (idx != u16::MAX).then(|| (rg.as_ref(), &rg.geo[idx as usize]))
    }

    /// Geometry of any tile, cached or not.
    pub fn tile(&self, t: u32) -> TileGeo {
        match self.cached(t) {
            Some((rg, p)) => rg.unpack(p),
            None => tile_geometry(&self.lat, t),
        }
    }

    pub fn is_tile(&self, t: u32) -> bool {
        self.cached(t).is_some() || self.lat.point_of_tile(t).is_some()
    }

    #[inline]
    pub fn center(&self, t: u32) -> Vec3 {
        match self.cached(t) {
            Some((_, p)) => p.center,
            None => self.lat.point_of_tile(t).map(|p| self.lat.position(p).as_vec3()).unwrap_or(Vec3::Y),
        }
    }

    #[inline]
    pub fn corners(&self, t: u32) -> [Vec3; 6] {
        match self.cached(t) {
            Some((rg, p)) => p.corners.map(|i| rg.corners[i as usize]),
            None => self.tile(t).corners,
        }
    }

    #[inline]
    pub fn sides(&self, t: u32) -> usize {
        match self.cached(t) {
            Some((_, p)) => p.sides as usize,
            None => self.tile(t).sides as usize,
        }
    }

    pub fn is_pentagon(&self, t: u32) -> bool {
        self.sides(t) == 5
    }

    #[inline]
    pub fn neighbors(&self, t: u32) -> Nbrs {
        match self.cached(t) {
            Some((_, p)) => Nbrs { ids: p.nbr, n: p.sides },
            None => {
                let g = self.tile(t);
                Nbrs { ids: g.nbr, n: g.sides }
            }
        }
    }

    /// The tile's number in the original whole-planet sweep.
    pub fn legacy(&self, t: u32) -> u32 {
        match self.cached(t) {
            Some((_, p)) => p.legacy,
            None => self.lat.point_of_tile(t).map(|p| self.lat.legacy(p)).unwrap_or(NONE),
        }
    }

    /// Tile id of a legacy tile number.
    pub fn tile_of_legacy(&self, legacy: u32) -> Option<u32> {
        self.lat.point_of_legacy(legacy).map(|p| self.lat.tile_id(p))
    }

    /// Mesh group of a tile: one quarter of its region.
    #[inline]
    pub fn group_of(t: u32) -> u32 {
        ((t as usize / SLOTS) * GROUPS_PER_REGION + quarter(t as usize % SLOTS)) as u32
    }

    /// Tiles of a mesh group, if its region's geometry is loaded.
    pub fn group_tiles(&self, g: u32) -> &[u32] {
        let (r, q) = (g as usize / GROUPS_PER_REGION, g as usize % GROUPS_PER_REGION);
        self.region_geo(r).map_or(&[], |geo| &geo.groups[q])
    }

    pub fn group_dir(&self, g: u32) -> Vec3 {
        let (r, q) = (g as usize / GROUPS_PER_REGION, g as usize % GROUPS_PER_REGION);
        match self.region_geo(r) {
            Some(geo) => geo.group_dirs[q],
            None => self.center(((r * SLOTS) + q * (REGION_STEPS / 2)) as u32),
        }
    }

    pub fn group_count(&self) -> usize {
        self.regions.len() * GROUPS_PER_REGION
    }

    /// Tile containing direction `p`, walking from tile `start`.
    pub fn locate_from(&self, p: Vec3, start: u32) -> u32 {
        let mut t = start;
        let mut prev = [NONE; 3];
        for step in 0..4096 {
            let next = if let Some((rg, pt)) = self.cached(t) {
                let n = pt.sides as usize;
                let mut best = 0.0;
                let mut bi = usize::MAX;
                for k in 0..n {
                    let c0 = rg.corners[pt.corners[k] as usize];
                    let c1 = rg.corners[pt.corners[(k + 1) % n] as usize];
                    let s = p.dot(c0.cross(c1));
                    if s < best {
                        best = s;
                        bi = k;
                    }
                }
                if bi == usize::MAX {
                    return t;
                }
                pt.nbr[bi]
            } else {
                let g = self.tile(t);
                let n = g.sides as usize;
                let mut best = 0.0;
                let mut bi = usize::MAX;
                for k in 0..n {
                    let s = p.dot(g.corners[k].cross(g.corners[(k + 1) % n]));
                    if s < best {
                        best = s;
                        bi = k;
                    }
                }
                if bi == usize::MAX {
                    return t;
                }
                g.nbr[bi]
            };
            if prev.contains(&next) {
                return if p.dot(self.center(next)) > p.dot(self.center(t)) { next } else { t };
            }
            prev[step % 3] = t;
            t = next;
        }
        t
    }

    /// Tile containing direction `p`.
    pub fn locate(&self, p: Vec3) -> u32 {
        let d = p.normalize_or(Vec3::Y);
        self.locate_from(d, self.nearby_tile(d.as_dvec3()))
    }

    /// A tile at or next to direction `d`, found from the face it is on.
    fn nearby_tile(&self, d: DVec3) -> u32 {
        let n = self.lat.n as f64;
        let mut best = (f64::MIN, Pt { f: 0, i: 0, j: 0 });
        for (f, m) in self.to_weights.iter().enumerate() {
            let w = *m * d;
            let lowest = w.min_element();
            if lowest > best.0 {
                let w = w / w.element_sum();
                let i = (w.y * n).round().clamp(0.0, n);
                let j = (w.z * n).round().clamp(0.0, n - i);
                best = (lowest, Pt { f: f as u8, i: i as u32, j: j as u32 });
            }
        }
        self.lat.tile_id(self.lat.canonical(best.1))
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
                for nb in self.neighbors(f) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_geo_shares_corners_and_matches_tile_geometry() {
        let lat = Lattice::new(160);
        let rg = RegionGeo::build(&lat, 0);
        assert!(rg.corners.len() < rg.geo.len() * 3, "expected shared corners, got {} for {} tiles", rg.corners.len(), rg.geo.len());
        for &t in &rg.tiles {
            let a = rg.tile(t).expect("tile in region");
            let b = tile_geometry(&lat, t);
            assert_eq!(a.sides, b.sides);
            assert_eq!(a.nbr, b.nbr);
            assert_eq!(a.legacy, b.legacy);
            assert!(a.center.distance(b.center) < 1e-6);
            for i in 0..6 {
                assert!(a.corners[i].distance(b.corners[i]) < 1e-6);
            }
        }
    }

    #[test]
    fn locate_from_handles_shared_edges_and_corners_on_huge_planets_quickly() {
        let mut grid = Grid::new(PlanetSpec::new(2560));
        let rg = Arc::new(RegionGeo::build(&grid.lat, 0));
        let sample: Vec<u32> = rg.tiles.iter().copied().take(64).collect();
        grid.set_geometry(0, rg);
        let t0 = std::time::Instant::now();
        for &t in &sample {
            let g = grid.tile(t);
            let n = g.sides as usize;
            for k in 0..n {
                let c0 = g.corners[k];
                let c1 = g.corners[(k + 1) % n];
                let mid = (c0 + c1).normalize();
                let hit_edge = grid.locate_from(mid, t);
                assert!(hit_edge == t || g.nbr[..n].contains(&hit_edge));
                let hit_corner = grid.locate_from(c0.normalize(), t);
                assert!(hit_corner == t || g.nbr[..n].contains(&hit_corner));
            }
        }
        assert!(t0.elapsed().as_millis() < 200, "boundary locate_from took {:?}", t0.elapsed());
    }
}
