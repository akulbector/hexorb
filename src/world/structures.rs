//! Each face owns a triangular grid of sites. Keep an untouched strip along
//! face edges so no plan crosses a pentagon or needs a change of basis.
//! Region boundaries, in contrast, may cut straight through any piece.
use super::{regiongen::GenCtx, *};
use crate::planet::{Lattice, Pt, REGION_STEPS};

pub mod places;
pub use places::{landmarks_in_box, places, LandmarkKind, LandmarkQuery, PlaceKind, PlaceSite};
#[cfg(test)]
pub use places::{DUNE_PIT_HATCH, DUNE_PIT_PLATE, MOSS_LEVERS, MOSS_SHUTTER, TEMPLE_PLATE};

pub(super) type Hex = (i32, i32);
const STEP: i32 = 26;
const MARGIN: i32 = 12;
const REACH: i32 = 10;

pub(super) fn hex_dist((q, r): Hex) -> i32 {
    q.abs().max(r.abs()).max((q + r).abs())
}

pub(super) fn rotate((mut q, mut r): Hex, turns: u8) -> Hex {
    for _ in 0..turns % 6 {
        (q, r) = (-r, q + r);
    }
    (q, r)
}

pub(super) fn disk(radius: i32) -> impl Iterator<Item = Hex> {
    (-radius..=radius).flat_map(move |q| {
        (-radius..=radius).filter_map(move |r| ((q + r).abs() <= radius).then_some((q, r)))
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    origin: Pt,
    turn: u8,
    pub floor: i32,
    pub biome: Biome,
}

impl Site {
    pub fn spoke(self, lat: &Lattice, arm: u8, q: i32, r: i32) -> u32 {
        self.tile(lat, rotate((self.span() + q, r), arm))
    }
    pub fn meeting(self,lat:&Lattice,arm:u8)->u32 {self.tile(lat,rotate((1,0),arm))}
    /// The arm whose house has a Steeper and a flask steeper in place of
    /// the dye vat and the bloom dyer. Half the courts of worlds made by
    /// generator version 14 or later have one.
    pub fn steeper_arm(self, seed: u64, gen_version: u32) -> Option<u8> {
        let Pt { f, i, j } = self.origin;
        let hash = crate::noise::splitmix(seed ^ 0x57EE_9E72 ^ (u64::from(i) << 32 | u64::from(j)) ^ u64::from(f) << 58);
        (gen_version >= 14 && hash.is_multiple_of(2)).then_some(4)
    }
    fn span(self) -> i32 {
        6 + (self.origin.f % 3) as i32
    }
    fn grade(self, lat: &Lattice, clim: &climate::ClimateGen, arm: u8) -> i32 {
        let t = self.spoke(lat, arm, 0, 0);
        let g = planet::tile_geometry(lat, t);
        clim.sample(g.legacy, g.center)
            .height
            .clamp(self.floor - 1, self.floor + 1)
    }

    pub fn tile(self, lat: &Lattice, offset: Hex) -> u32 {
        let (q, r) = rotate(offset, self.turn);
        lat.tile_id(Pt {
            f: self.origin.f,
            i: self.origin.i.checked_add_signed(q).unwrap(),
            j: self.origin.j.checked_add_signed(r).unwrap(),
        })
    }

    fn survey(ctx: &GenCtx, origin: Pt) -> Option<Self> {
        survey_court_raw(&ctx.lat, &ctx.terrain.clim, &ctx.spec, ctx.seed, origin)
    }
}

pub(crate) fn survey_court_raw(lat: &Lattice, clim: &climate::ClimateGen, spec: &PlanetSpec, seed: u64, origin: Pt) -> Option<Site> {
    let sample = |p| clim.sample(lat.legacy(p), lat.position(p).as_vec3());
    let c = sample(origin);
    if matches!(c.biome, biomes::POLAR_CAP | biomes::SUN_DUNES)
        || c.height <= spec.sea_level
        || c.height + 9 >= spec.layers
    {
        return None;
    }
    let hash = crate::noise::splitmix(seed ^ lat.tile_id(origin) as u64);
    let site = Site {
        origin,
        turn: (hash % 6) as u8,
        floor: c.height,
        biome: c.biome,
    };
    for offset in disk(REACH) {
        let h = sample(lat.point_of_tile(site.tile(lat, offset))?).height;
        if h < spec.sea_level || (h - c.height).abs() > 7 {
            return None;
        }
    }
    Some(site)
}

/// Every point of the site grid shifted by `shift` steps whose plan, up to
/// `reach` steps from it, could touch `region`.
fn grid_points(ctx: &GenCtx, region: usize, shift: i32, reach: i32, mut visit: impl FnMut(Pt)) {
    let (f, x, y) = ctx.lat.region_block(region);
    let first = MARGIN + shift;
    let range = |a: usize| {
        let start = (a * REGION_STEPS) as i32;
        let low = (start - reach - first + STEP - 1).max(0) / STEP;
        (low..=(start + REGION_STEPS as i32 + reach - first) / STEP).map(move |i| first + i * STEP)
    };
    for i in range(x) {
        for j in range(y) {
            if i + j + MARGIN > ctx.lat.n as i32 {
                continue;
            }
            visit(Pt {
                f,
                i: i as u32,
                j: j as u32,
            })
        }
    }
}

pub fn sites(ctx: &GenCtx, region: usize, mut visit: impl FnMut(Site)) {
    grid_points(ctx, region, 0, REACH, |p| {
        if let Some(site) = Site::survey(ctx, p) {
            visit(site)
        }
    })
}

/// Ruined wells stand on a grid of points halfway between village sites,
/// so the two never meet: a village reaches `REACH` steps from its centre
/// and a ruin `RUIN_REACH`, less than half a `STEP` together.
const RUIN_REACH: i32 = 2;
/// One point in this many on dry, level ground holds a ruin.
const RUIN_ODDS: u64 = 5;

/// A ruined well at grid point `origin`, if the ground there is dry, level
/// and the point's hash picks it.
fn ruin_at(ctx: &GenCtx, origin: Pt) -> Option<Site> {
    ruin_at_raw(&ctx.lat, &ctx.terrain.clim, &ctx.spec, ctx.seed, origin)
}

pub(crate) fn ruin_at_raw(lat: &Lattice, clim: &climate::ClimateGen, spec: &PlanetSpec, seed: u64, origin: Pt) -> Option<Site> {
    let hash = crate::noise::splitmix(seed ^ 0x3E11 ^ lat.tile_id(origin) as u64);
    if !hash.is_multiple_of(RUIN_ODDS) {
        return None;
    }
    let sample = |p: Pt| clim.sample(lat.legacy(p), lat.position(p).as_vec3());
    let c = sample(origin);
    if c.height <= spec.sea_level || c.height + 6 >= spec.layers {
        return None;
    }
    let site = Site { origin, turn: ((hash >> 8) % 6) as u8, floor: c.height, biome: c.biome };
    for offset in disk(RUIN_REACH) {
        let h = sample(lat.point_of_tile(site.tile(lat, offset))?).height;
        if h <= spec.sea_level || (h - c.height).abs() > 2 {
            return None;
        }
    }
    Some(site)
}

/// The ruined wells whose ground could touch `region`.
pub fn ruins(ctx: &GenCtx, region: usize, mut visit: impl FnMut(Site)) {
    grid_points(ctx, region, STEP / 2, RUIN_REACH, |p| {
        if let Some(site) = ruin_at(ctx, p) {
            visit(site)
        }
    })
}

/// Tiles from the ember hearth to each of its three braziers.
pub const HEARTH_REACH: i32 = 12;
/// Tiles of brick floor round the hearth.
const HEARTH_FLOOR: i32 = 2;

/// Where Cinderdeep's one ember hearth stands: inside a face picked by the
/// seed, a third of the way in from two of its edges, so the whole plan
/// stays on that face.
pub struct HearthPlan {
    pub centre: u32,
    pub floor: Vec<u32>,
    pub braziers: [u32; 3],
}

pub fn hearth_plan(lat: &Lattice, seed: u64) -> HearthPlan {
    let n = lat.n as i32;
    let f = (crate::noise::splitmix(seed ^ 0x4EA27) % 20) as u8;
    let at = |(q, r): Hex| lat.tile_id(Pt { f, i: (n / 3 + q).max(0) as u32, j: (n / 3 + r).max(0) as u32 });
    HearthPlan {
        centre: at((0, 0)),
        floor: disk(HEARTH_FLOOR).map(at).collect(),
        braziers: [0, 2, 4].map(|arm| at(rotate((HEARTH_REACH, 0), arm))),
    }
}

#[derive(Clone, Copy)]
enum Paint {
    Local,
    Fixed(Block),
}
struct Piece(&'static [(Hex, i32, Paint)]);
const POST: Piece = Piece(&[
    ((0, 0), 1, Paint::Local),
    ((0, 0), 2, Paint::Local),
    ((0, 0), 3, Paint::Fixed(LAMP)),
]);

const WALL: Piece = Piece(&[
    ((0, 0), 1, Paint::Local),
    ((0, 0), 2, Paint::Local),
    ((0, 0), 3, Paint::Local),
]);
const ENTRY: Piece = Piece(&[
    ((0, 0), 1, Paint::Fixed(SHUTTER)),
    ((0, 0), 2, Paint::Fixed(AIR)),
    ((0, 0), 3, Paint::Fixed(LAMP)),
]);
const ROOM: Piece = Piece(&[
    ((1, 0), 1, Paint::Fixed(BED)),
    ((0, 0), 4, Paint::Fixed(LAMP)),
]);
const STATIONS: [Block; 6] = [LOOM, PRESS, LENS, RACK, DYE, FURNACE];

struct Builder<'a> {
    site: Site,
    ctx: &'a GenCtx,
    region: usize,
    out: &'a mut Region,
    cells: &'a mut [Voxel],
}

impl Builder<'_> {
    fn column(&mut self, at: Hex) -> Option<&mut [Voxel]> {
        let t = self.site.tile(&self.ctx.lat, at);
        if Grid::region_of(t) != self.region {
            return None;
        }
        let n = self.ctx.spec.layers as usize;
        Some(&mut self.cells[slot(t) * n..][..n])
    }

    fn level(&mut self, at: Hex, k: i32, b: Block) {
        let Some(col) = self.column(at) else { return };
        col[k as usize + 1..].fill(AIR.into());
        col[k as usize] = b.into();
        for v in col[..k as usize].iter_mut().rev() {
            if v.block().is_opaque()
                && !matches!(
                    v.block(),
                    LOG | PINE_LOG
                        | SCRUB_LOG
                        | LEAVES
                        | PINE_NEEDLES
                        | FEN_LEAVES
                        | SCRUB_LEAVES
                        | PRISM_CRYSTAL
                )
            {
                break;
            }
            *v = STONE.into();
        }
    }

    fn place(&mut self, piece: &Piece, anchor: Hex, k: i32, turn: u8) {
        for &(offset, h, paint) in piece.0 {
            let (q, r) = rotate(offset, turn);
            let b = match paint {
                Paint::Fixed(b) => b,
                Paint::Local => match self.site.biome {
                    biomes::BOREAL => STONE,
                    biomes::OCHRE_SCRUB => SANDSTONE,
                    biomes::HIGHLANDS => BASALT,
                    biomes::PRISM_REACH => PRISM_CRYSTAL,
                    biomes::MIRE_FEN => BRICK,
                    _ => PLANKS,
                },
            };
            if let Some(col) = self.column((anchor.0 + q, anchor.1 + r)) {
                col[(k + h) as usize] = b.into()
            }
        }
    }

    fn village(&mut self) {
        self.square();
        let k = self.site.floor;
        for arm in 0..6 {
            let h = self.site.grade(&self.ctx.lat, &self.ctx.terrain.clim, arm);
            for d in 3..self.site.span() - 2 {
                let p = rotate((d, 0), arm);
                self.level(p, k + (h - k).clamp(2 - d, d - 2), SANDSTONE);
            }
            self.house(arm, h);
            self.plot(arm);
        }
    }

    fn house(&mut self, arm: u8, h: i32) {
        let site = self.site;
        let a = rotate((site.span(), 0), arm);
        let roof = match site.biome {
            biomes::BOREAL | biomes::MIRE_FEN => TIDE_TILE,
            biomes::PRISM_REACH | biomes::HIGHLANDS => GLASS,
            _ => SUN_TILE,
        };
        for (q, r) in disk(2) {
            let p = rotate((site.span() + q, r), arm);
            let d = q.abs().max(r.abs()).max((q + r).abs());
            self.level(p, h, PLANKS);
            if d == 2 {
                self.place(&WALL, p, h, arm);
                if (q, r) == (-2, 0) {
                    self.place(&ENTRY, p, h, arm);
                } else if q * r * (q + r) == 0 {
                    self.put(p, h + 2, WINDOW);
                }
            }
            self.put(p, h + if d == 2 { 4 } else { 5 }, roof);
            if d == 1 {
                self.put(p, h + 4, if q == 0 { WINDOW } else { roof });
            }
        }
        self.place(&ROOM, a, h, arm);
        if arm == 0 {
            self.put(rotate((site.span(), -1), arm), h + 1, BED);
        }

        let station = if site.steeper_arm(self.ctx.seed, self.ctx.gen_version) == Some(arm) { STEEPER } else { STATIONS[arm as usize] };
        self.put(rotate((site.span(), 1), arm), h + 1, station);
        self.put(a, h + 6, if arm.is_multiple_of(2) { LANTERN } else { roof });
    }
    fn put(&mut self, p: Hex, k: i32, b: Block) {
        if let Some(col) = self.column(p) {
            col[k as usize] = b.into()
        }
    }

    fn plot(&mut self, arm: u8) {
        let k = self.site.floor;
        let (a, b) = (4, 4);
        for (q, r) in disk(2) {
            let p = rotate((a + q, b + r), arm);
            let edge = q.abs().max(r.abs()).max((q + r).abs()) == 2;
            if arm == 0 {
                self.level(p, k, GRASS);
                if edge {
                    self.put(p, k + 1, if (q, r) == (-1, -1) { GATE } else { FENCE })
                }
            } else if arm == 3 {
                self.level(p, k, BRICK);
                if edge && (q, r) != (-1, -1) {
                    self.place(&WALL, p, k, arm)
                }
                if !edge && q == 1 {
                    self.put(p, k + 1, CACHE)
                }
                self.put(p, k + 4, TIDE_TILE);
            } else if edge {
                self.level(p, k, SANDSTONE);
            } else if (q, r) == (0, 0) {
                self.level(p, k, WATER);
            } else {
                self.level(p, k, WET);
                self.put(p, k + 1, [GRAIN, ROOT, POD, MELON][arm as usize % 4]);
            }
        }
        for d in 1..=2 {
            self.level(rotate((d, d), arm), k, BRICK);
            self.level(rotate((d + 1, d), arm), k, BRICK);
        }
        self.place(&POST, rotate((1, 2), arm), k, arm);
    }
    /// A paved floor with the broken ring of an old well on it: four of its
    /// six stones are left, the two missing ones side by side.
    fn ruined_well(&mut self) {
        let k = self.site.floor;
        for p in disk(RUIN_REACH) {
            self.level(p, k, BRICK);
        }
        self.level((0, 0), k, WELLSTONE);
        for arm in 2..6 {
            self.put(rotate((1, 0), arm + self.site.turn), k + 1, WELLSTONE);
        }
        let t = self.site.tile(&self.ctx.lat, (0, 0));
        if Grid::region_of(t) == self.region {
            self.out.ruins.push((t, k + 1));
        }
    }

    fn square(&mut self) {
        let k = self.site.floor;
        for p in disk(2) {
            self.level(p, k, BRICK)
        }
        self.place(&POST, (0, 0), k, 0);
        if self.ctx.gen_version >= 7 && k + 10 < self.ctx.spec.layers {
            // Tall court banner mast on the square rim (leaving (0, 0) clear for the focus lamp).
            let flag = match self.site.biome {
                biomes::BOREAL | biomes::MIRE_FEN => TIDE_TILE,
                _ => SUN_TILE,
            };
            let mast = (-1, 2);
            self.put(mast, k + 1, BRICK);
            self.put(mast, k + 2, BRICK);
            for dy in 3..=8 {
                self.put(mast, k + dy, FENCE);
            }
            self.put(mast, k + 9, LANTERN);
            self.put((-1, 1), k + 6, flag);
            self.put((-1, 1), k + 7, flag);
        }
    }
}

pub(super) fn stamp(ctx: &GenCtx, region: usize, out: &mut Region, cells: &mut [Voxel]) {
    sites(ctx, region, |site| {
        out.sites.push(site);
        Builder {
            site,
            ctx,
            region,
            out,
            cells,
        }
        .village()
    });
    ruins(ctx, region, |site| Builder { site, ctx, region, out, cells }.ruined_well());
    places::stamp_places(ctx, region, out, cells);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn doors_are_supported_and_clear_across_region_edges() {
        let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
        let mut split = false;
        for r in w.loaded_regions() {
            for &s in &w.region(r).unwrap().sites {
                for arm in 0..6 {
                    let t = s.spoke(&w.grid.lat, arm, -2, 0);
                    let k = (s.floor..=s.floor + 2)
                        .find(|&k| w.get(t, k) == SHUTTER)
                        .unwrap();
                    assert_eq!(w.get(t, k + 1), AIR);
                    assert_eq!(w.get(t, k - 1), PLANKS);
                    assert!(w.get(t, k - 2).is_solid());
                    split |= Grid::region_of(t) != Grid::region_of(s.tile(&w.grid.lat, (0, 0)));
                }
            }
        }
        assert!(split)
    }
    #[test]
    fn sites_have_dry_separated_footprints() {
        for size in planet::SIZES {
            let grid = Grid::new(size.spec());
            let ctx = GenCtx::new(&grid, 20261225);
            let mut occupied = HashSet::new();
            let mut centers = HashSet::new();
            for f in 0..20 {
                sites(&ctx, f * ctx.lat.per_face, |s| {
                    if centers.insert(s.tile(&ctx.lat, (0, 0))) {
                        for p in disk(REACH) {
                            let t = s.tile(&ctx.lat, p);
                            assert!(occupied.insert(t));
                            assert!(!grid.is_pentagon(t));
                            let g = grid.tile(t);
                            assert!(
                                ctx.terrain.clim.sample(g.legacy, g.center).height
                                    >= ctx.spec.sea_level
                            );
                        }
                    }
                })
            }
            assert!(!centers.is_empty(), "{}", size.name)
        }
    }

    #[test]
    fn ruined_wells_stand_apart_from_villages_on_dry_level_ground() {
        let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
        let ctx = GenCtx::new(&w.grid, 20261225);
        let mut village = HashSet::new();
        let mut ruins = Vec::new();
        for r in w.loaded_regions() {
            sites(&ctx, r, |s| village.extend(disk(REACH).map(|p| s.tile(&ctx.lat, p))));
            ruins.extend(w.region(r).unwrap().ruins.iter().copied());
        }
        assert!(ruins.len() >= 5, "only {} ruined wells", ruins.len());
        for (t, k) in ruins {
            assert!(!village.contains(&t));
            assert_eq!(w.get(t, k), AIR, "the centre is open");
            assert_eq!(w.get(t, k - 1), WELLSTONE);
            let stones = w.grid.neighbors(t).into_iter().filter(|&n| w.get(n, k) == WELLSTONE).count();
            assert_eq!(stones, 4, "four stones left of six");
            assert!(k - 1 > w.spec().sea_level);
        }
    }

    #[test]
    fn places_fit_biomes_depths_and_never_overlap_courts_wells_or_each_other() {
        // Check all 5 structure kinds exist, obey biome & depth rules, stay off
        // pentagons, and never overlap courts, wells, or each other on Standard.
        let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
        let ctx = GenCtx::of(&w);
        let sea = w.spec().sea_level;
        let mut occupied = HashSet::new();
        for r in w.loaded_regions() {
            sites(&ctx, r, |s| occupied.extend(disk(REACH).map(|p| s.tile(&ctx.lat, p))));
            ruins(&ctx, r, |s| occupied.extend(disk(RUIN_REACH).map(|p| s.tile(&ctx.lat, p))));
        }
        let mut seen_centres = HashSet::new();
        let mut halls=0;
        let mut counts = [0usize; PlaceKind::ALL.len()];
        for r in w.loaded_regions() {
            places(&ctx, r, |ps| {
                let c = ps.centre(&ctx.lat);
                if !seen_centres.insert(c) {
                    return;
                }
                let spec = ps.kind.spec();
                counts[ps.kind as usize] += 1;
                if !spec.biomes.is_empty() {
                    assert!(spec.biomes.contains(&ps.site.biome), "{} in wrong biome {:?}", spec.name, ps.site.biome);
                }
                for off in disk(ps.kind.reach(ctx.gen_version)) {
                    let t = ps.tile(&ctx.lat, off);
                    assert!(!w.grid.is_pentagon(t), "{} touched pentagon", spec.name);
                    assert!(occupied.insert(t), "{} overlapped another structure at tile {t}", spec.name);
                }
                let surf = w.height(c) as i32;
                match ps.kind {
                    PlaceKind::Mine => {
                        assert!(ps.site.floor >= 10 && ps.site.floor + 8 <= surf, "mine depth {} vs surf {surf}", ps.site.floor);
                        assert_eq!(w.get(c, ps.site.floor), PLANKS);
                        let drift_t = ps.tile(&ctx.lat, (2, 0));
                        assert_eq!(w.get(drift_t, ps.site.floor + 1), TRACK_RAIL, "v12 drift mine should lay real rails");
                    }
                    PlaceKind::Vault => {
                        assert!(ps.site.floor >= 10 && ps.site.floor + 7 <= surf, "vault depth {} vs surf {surf}", ps.site.floor);
                        let hall = (19..=26).contains(&ps.site.floor);
                        halls+=usize::from(hall);
                        assert_eq!(w.get(c, ps.site.floor + 1), if hall { CRATE } else { NEST });
                        if hall { assert_eq!(w.get(c,ps.site.floor), HUSH_FELT); }
                        let crate_n = disk(2).filter(|&off| w.get(ps.tile(&ctx.lat, off), ps.site.floor + 1) == CRATE).count();
                        assert_eq!(crate_n, if hall {3} else {2});
                    }
                    PlaceKind::Wreck => {
                        let k = ps.site.floor;
                        assert!((sea - 11..=sea + 2).contains(&k), "wreck floor {k}");
                        assert_eq!(w.get(c, k), PLANKS);
                        let at = |off: Hex, dy: i32| w.get(ps.tile(&ctx.lat, off), k + dy);
                        assert!((-4..=4).all(|q| at((q, 0), 0) == PLANKS), "continuous keel");
                        assert_eq!(at((4, 0), 2), PLANKS, "raised bow");
                        assert_eq!(at((-1, 2), 2), PLANK_SLAB, "low rail");
                        assert!(matches!(at((0, 0), 1), AIR | WATER), "open hold");
                        assert_eq!(at((-1, 0), 6), FENCE, "mast leans aft");
                    }
                    PlaceKind::Tower => {
                        assert!(ps.site.floor >= sea + 5, "tower on low ground {}", ps.site.floor);
                        assert_eq!(w.get(c, ps.site.floor + 1), ROPE);
                        let top_crate = disk(1).any(|off| w.get(ps.tile(&ctx.lat, off), ps.site.floor + 9) == CRATE);
                        assert!(top_crate, "tower must have crate at top");
                    }
                    PlaceKind::SunSpire => {
                        assert_eq!(ps.site.biome, biomes::SUN_DUNES);
                        assert_eq!(w.get(c, ps.site.floor + 8), PRISM_CRYSTAL);
                        assert_eq!(w.get(c, ps.site.floor + 10), LAMP);
                    }
                    PlaceKind::TrenchShrine => {
                        assert_eq!(ps.site.biome, biomes::COLD_DEEPS);
                        assert!(ps.site.floor + 7 <= sea, "trench shrine must sit underwater ({} vs sea {sea})", ps.site.floor);
                        assert_eq!(w.get(c, ps.site.floor + 1), BRINE_VENT);
                        assert_eq!(w.get(c, ps.site.floor + 7), SEA_LAMP);
                        let crate_n = disk(2).filter(|&off| w.get(ps.tile(&ctx.lat, off), ps.site.floor + 2) == CRATE).count();
                        assert_eq!(crate_n, 2, "trench shrine must hold two crates");
                    }
                    PlaceKind::DuneTemple => {
                        assert_eq!(ps.site.biome, biomes::SUN_DUNES);
                        assert_eq!(w.get(ps.tile(&ctx.lat, places::TEMPLE_PLATE), ps.site.floor + 1), PLATE);
                        assert_eq!(w.get(ps.tile(&ctx.lat, places::TEMPLE_DROPPER), ps.site.floor + 1), DROPPER);
                        assert_eq!(w.get(ps.tile(&ctx.lat, places::DUNE_PIT_HATCH), ps.site.floor), HATCH);
                        assert_eq!(w.get(ps.tile(&ctx.lat, places::DUNE_PIT_HATCH), ps.site.floor - 4), FLOOR_FANG);
                    }
                    PlaceKind::MossTemple => {
                        assert!(ps.kind.spec().biomes.contains(&ps.site.biome));
                        assert_eq!(w.get(ps.tile(&ctx.lat, places::TEMPLE_PLATE), ps.site.floor + 1), PLATE);
                        assert_eq!(w.get(ps.tile(&ctx.lat, places::MOSS_SHUTTER), ps.site.floor + 1), VAULT_SHUTTER);
                        for lv in places::MOSS_LEVERS {
                            assert_eq!(w.get(ps.tile(&ctx.lat, lv), ps.site.floor + 1), LEVER);
                        }
                    }
                }
            });
        }
        for kind in PlaceKind::ALL {
            assert!(counts[*kind as usize] > 0, "expected at least one {} on Standard", kind.spec().name);
        }
        let total_crates: usize = w.loaded_regions().map(|r| w.region(r).unwrap().loot_crates.len()).sum();
        let total_nests: usize = w.loaded_regions().map(|r| w.region(r).unwrap().nests.len()).sum();
        let total_mines: usize = w.loaded_regions().map(|r| w.region(r).unwrap().mine_zones.len()).sum();
        assert!(total_crates >= counts.iter().sum::<usize>());
        assert!(halls>0);
        assert_eq!(total_nests+halls, counts[PlaceKind::Vault as usize]);
        assert_eq!(total_mines, counts[PlaceKind::Mine as usize]);
    }

    #[test]
    fn places_survey_cleanly_on_all_four_world_sizes() {
        for size in planet::SIZES {
            let grid = Grid::new(size.spec());
            let ctx = GenCtx::new(&grid, 20261225);
            let mut found = 0usize;
            for f in 0..20 {
                places(&ctx, f * ctx.lat.per_face, |ps| {
                    found += 1;
                    for off in disk(ps.kind.reach(ctx.gen_version)) {
                        let t = ps.tile(&ctx.lat, off);
                        assert!(!grid.is_pentagon(t));
                    }
                });
            }
            assert!(found > 0, "expected places on {}", size.name);
        }
    }
}
