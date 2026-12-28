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

use glam::Vec3;

mod grid;
mod lattice;

pub use grid::{tile_geometry, Grid, Nbrs, RegionGeo, TileGeo, GROUPS_PER_REGION};
pub use lattice::{Lattice, Pt, REGION_STEPS, SLOTS};

/// Sea-level radius of the planet with 160 subdivisions, chosen so that
/// neighbouring tile centres are about 1 unit apart there:
/// tile count * (sqrt(3)/2) = 4 pi R^2. Other sizes scale it linearly.
const DEFAULT_R_SEA: f32 = 132.825;
const DEFAULT_FREQ: usize = 160;
/// How far out the orbit view looks from, in sea radii, on a planet whose
/// top layer is as far out as the default planet's.
const ORBIT_RADII: f32 = 3.4;

/// A planet size offered when a world is created.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetSize {
    pub name: &'static str,
    /// subdivisions along each icosahedron edge
    pub freq: usize,
}

/// Every size a new world can have, smallest first. Saves store `freq`, so
/// a row's `freq` never changes; add new sizes as new rows.
///
/// Positions are f32 world coordinates from the planet's centre. On the
/// Huge planet the surface is about 2,200 blocks out, where f32 steps are
/// about 0.0002 blocks, far below a pixel, so meshes and the camera need no
/// coordinates relative to the camera. A size 30 times larger would.
pub const SIZES: &[PlanetSize] = &[
    PlanetSize { name: "Small", freq: 40 },
    PlanetSize::STANDARD,
    PlanetSize { name: "Large", freq: 640 },
    PlanetSize { name: "Huge", freq: 2560 },
];

/// Layers in every column, at every size.
pub const LAYERS: i32 = 128;

/// Hash of the size table and region layout, the same at every size. Two
/// builds that agree on it number tiles and cells the same way.
pub fn layout_hash() -> u64 {
    let mut h = crate::net::Hasher64::new();
    for s in SIZES {
        h.word(s.freq as u64);
    }
    h.word(LAYERS as u64);
    h.word(SLOTS as u64 | (lattice::REGION_STEPS as u64) << 32);
    h.finish()
}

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
    fly_ceiling: f32,
}

/// Highest layer a flying player reaches on planets small enough to hold
/// whole.
const FLY_CEILING: f32 = 430.0;
/// On planets too big to hold whole, how far above the sea a flying player
/// can go to see the far terrain. The smoke test's climb renders at this
/// height on the Huge planet.
const FLY_ABOVE_SEA: f32 = 2100.0;

/// How far out the top layer is, in sea radii, on a planet of sea radius
/// `r_sea` with `layers` layers and the sea at `sea_level`.
fn top_ratio(r_sea: f32, layers: i32, sea_level: i32) -> f32 {
    (1.0 + 1.0 / r_sea).powf((layers - sea_level) as f32)
}

impl PlanetSpec {
    pub fn new(freq: usize) -> PlanetSpec {
        let layers = LAYERS;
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
        let mut spec = PlanetSpec { freq, layers, sea_level, r_sea, q, r0, radii, radii_half, orbit_distance, fly_ceiling: FLY_CEILING };
        if !spec.fits_whole() {
            // never above the orbit view's camera
            let r = (r_sea + FLY_ABOVE_SEA).min(orbit_distance);
            spec.fly_ceiling = spec.layer_of_radius(r).max(FLY_CEILING);
        }
        spec
    }

    /// Highest layer a flying player can reach. Positions from saves and
    /// the network above it (plus a little slack) are rejected.
    pub fn fly_ceiling(&self) -> f32 {
        self.fly_ceiling
    }

    /// The planet every world had before sizes could be chosen.
    pub fn default_size() -> PlanetSpec {
        PlanetSpec::new(DEFAULT_FREQ)
    }

    pub fn tile_count(&self) -> usize {
        10 * self.freq * self.freq + 2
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

    /// A direction `blocks` from `centre` along the ground towards angle `a`
    /// in `centre`'s tangent frame.
    pub fn along(&self, centre: Vec3, a: f32, blocks: f32) -> Vec3 {
        let (e1, e2) = tangent_frame(centre);
        let ang = self.angle(blocks);
        (centre * ang.cos() + (e1 * a.cos() + e2 * a.sin()) * ang.sin()).normalize()
    }
}

pub const NONE: u32 = u32::MAX;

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
    /// again from its own centre and its legacy number.
    fn check_grid(spec: PlanetSpec) -> u64 {
        let mut g = Grid::new(spec);
        g.build_all_geometry(4);
        let tile_count = g.spec.tile_count();
        let r_sea = g.spec.r_sea;
        let tiles: Vec<u32> = (0..g.region_count()).flat_map(|r| g.region_geo(r).unwrap().tiles.clone()).collect();
        assert_eq!(tiles.len(), tile_count);
        assert_eq!(tiles.iter().filter(|&&t| g.is_pentagon(t)).count(), 12);
        let mut dist_sum = 0.0f64;
        let mut dist_n = 0;
        for &t in &tiles {
            let ns = g.neighbors(t);
            let cs = g.corners(t);
            for (k, &n) in ns.iter().enumerate() {
                assert_ne!(n, t);
                let back = g.neighbors(n);
                let nk = back.iter().position(|&x| x == t).unwrap_or_else(|| panic!("tile {t} -> {n} not reciprocal"));
                let (a, b) = (cs[k], cs[(k + 1) % ns.len()]);
                let nc = g.corners(n);
                let (c, d) = (nc[nk], nc[(nk + 1) % back.len()]);
                assert!((a - d).length() < 1e-5 && (b - c).length() < 1e-5, "edge mismatch {t} {n}");
                dist_sum += ((g.center(t) - g.center(n)).length() * r_sea) as f64;
                dist_n += 1;
            }
            assert_eq!(g.locate(g.center(t)), t);
            assert_eq!(g.tile_of_legacy(g.legacy(t)), Some(t));
        }
        let mean = dist_sum / dist_n as f64;
        assert!((mean - 1.0).abs() < 0.06, "mean spacing {mean}");
        // geometry tile by tile in the original sweep order
        let mut h = crate::net::Hasher64::new();
        for l in 0..tile_count as u32 {
            let tg = g.tile(g.tile_of_legacy(l).unwrap());
            for v in std::iter::once(tg.center).chain(tg.corners) {
                for x in v.to_array() {
                    h.word(x.to_bits() as u64);
                }
            }
            for x in tg.nbr {
                h.word(if x == NONE { NONE } else { g.legacy(x) } as u64);
            }
        }
        h.finish()
    }

    /// The hashes are of the geometry the whole-planet build made before
    /// tiles were computed region by region; it must not change, because
    /// terrain and saves depend on it.
    #[test]
    fn small_and_standard_grids_are_sound_and_unchanged() {
        assert_eq!(check_grid(PlanetSize::by_name("Small").unwrap().spec()), 10400288500775301038);
        assert_eq!(check_grid(PlanetSpec::default_size()), 9298737323875417794);
    }

    #[test]
    fn large_and_huge_grids_number_their_tiles_consistently() {
        for name in ["Large", "Huge"] {
            let g = Grid::new(PlanetSize::by_name(name).unwrap().spec());
            let last = g.spec.tile_count() as u32 - 1;
            for l in [0, 1, 12_345, last / 3, last / 2, last - 1, last] {
                let t = g.tile_of_legacy(l).unwrap();
                assert_eq!(g.legacy(t), l, "{name}");
                assert_eq!(g.locate(g.center(t)), t, "{name}");
                for n in g.neighbors(t) {
                    assert!(g.neighbors(n).contains(&t), "{name}: {t} -> {n}");
                }
            }
            let pent = (0..12).map(|v| g.lat.corner_tile(v)).filter(|&t| g.is_pentagon(t)).count();
            assert_eq!(pent, 12, "{name}");
        }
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

    #[test]
    fn flight_goes_about_two_thousand_blocks_up_on_big_planets() {
        let up = |name| {
            let spec = PlanetSize::by_name(name).unwrap().spec();
            (spec.fly_ceiling(), spec.radius(spec.fly_ceiling()) - spec.r_sea, spec.orbit_distance() - spec.r_sea)
        };
        assert_eq!(up("Small").0, FLY_CEILING);
        assert_eq!(up("Standard").0, FLY_CEILING);
        let (layer, huge, _) = up("Huge");
        assert!((2000.0..2200.0).contains(&huge) && layer > 1000.0, "Huge flies to layer {layer}, {huge} up");
        let (_, large, orbit) = up("Large");
        assert!((large - orbit).abs() < 1.0 && large > 1000.0, "Large stops at the orbit camera: {large} up");
    }
}
