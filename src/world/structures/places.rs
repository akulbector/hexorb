//! Generated places to find on the surface and underground (generator v7+).
//!
//! Each kind of place is a row in `PLACES`. Sites sit on three disjoint
//! sub-grids of the `STEP = 26` per-face triangular lattice (`S1`, `S2` for
//! surface places and `U` for underground places) so two generated places can
//! never overlap each other, and each candidate checks nearby Hexfolk court
//! and ruined-well points so it never cuts through them either.

use super::{disk, hex_dist, rotate, ruin_at_raw, survey_court_raw, Hex, Site, MARGIN, REACH, RUIN_REACH, STEP};
use crate::defs::biomes::{self, Biome};
use crate::defs::blocks::*;
use crate::defs::loot::LootTable;
use crate::noise::splitmix;
use crate::planet::{Grid, Lattice, PlanetSpec, Pt, REGION_STEPS};
use crate::world::climate::ClimateGen;
use crate::world::region::slot;
use crate::world::{regiongen::GenCtx, Block, Region, Voxel};

mod wreck;

/// Which generated structure sits at a site.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PlaceKind {
    Mine,
    Vault,
    Wreck,
    Tower,
    SunSpire,
    TrenchShrine,
}

impl PlaceKind {
    pub const ALL: &[PlaceKind] = &[
        PlaceKind::Mine,
        PlaceKind::Vault,
        PlaceKind::Wreck,
        PlaceKind::Tower,
        PlaceKind::SunSpire,
        PlaceKind::TrenchShrine,
    ];

    pub fn spec(self) -> &'static PlaceSpec {
        &PLACES[self as usize]
    }

    /// How far from its centre a place of this kind reaches in worlds made
    /// by `gen_version`. Wrecks before version 8 were a shorter hull.
    pub fn reach(self, gen_version: u32) -> i32 {
        if self == PlaceKind::Wreck && gen_version < 8 { 3 } else { self.spec().reach }
    }
}

/// The farthest any surface place reaches in worlds made by `gen_version`.
fn surface_reach(gen_version: u32) -> i32 {
    [PlaceKind::Wreck, PlaceKind::Tower, PlaceKind::SunSpire, PlaceKind::TrenchShrine]
        .iter()
        .map(|k| k.reach(gen_version))
        .max()
        .unwrap_or(3)
}

/// How an above-ground place is marked in coarse far-terrain rendering.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LandmarkKind {
    Court,
    Tower,
    SunSpire,
    Wreck,
}

/// One row of the structure definition table.
#[derive(Clone, Copy, Debug)]
pub struct PlaceSpec {
    pub name: &'static str,
    pub reach: i32,
    pub odds: u64,
    pub biomes: &'static [Biome],
    pub loot: LootTable,
    pub landmark: Option<LandmarkKind>,
}

pub static PLACES: &[PlaceSpec] = &[
    PlaceSpec {
        name: "Drift Mine",
        reach: 5,
        odds: 5,
        biomes: &[],
        loot: LootTable::Mine,
        landmark: None,
    },
    PlaceSpec {
        name: "Hollow Vault",
        reach: 4,
        odds: 6,
        biomes: &[],
        loot: LootTable::Vault,
        landmark: None,
    },
    PlaceSpec {
        name: "Saltwreck",
        reach: 4,
        odds: 8,
        biomes: &[],
        loot: LootTable::Wreck,
        landmark: Some(LandmarkKind::Wreck),
    },
    PlaceSpec {
        name: "Watchcairn",
        reach: 2,
        odds: 8,
        biomes: &[biomes::HIGHLANDS, biomes::BOREAL, biomes::MEADOW, biomes::OCHRE_SCRUB],
        loot: LootTable::Tower,
        landmark: Some(LandmarkKind::Tower),
    },
    PlaceSpec {
        name: "Sun Spire",
        reach: 3,
        odds: 7,
        biomes: &[biomes::SUN_DUNES],
        loot: LootTable::Shrine,
        landmark: Some(LandmarkKind::SunSpire),
    },
    PlaceSpec {
        name: "Trench Shrine",
        reach: 4,
        odds: 5,
        biomes: &[biomes::COLD_DEEPS],
        loot: LootTable::Trench,
        landmark: None,
    },
];

/// A surveyed structure site.
#[derive(Clone, Copy, Debug)]
pub struct PlaceSite {
    pub kind: PlaceKind,
    pub site: Site,
}

impl PlaceSite {
    pub fn centre(self, lat: &Lattice) -> u32 {
        self.site.tile(lat, (0, 0))
    }

    pub fn tile(self, lat: &Lattice, offset: Hex) -> u32 {
        self.site.tile(lat, offset)
    }

    /// Every tile this place may build on in worlds made by `gen_version`.
    #[cfg(test)]
    pub fn footprint(self, lat: &Lattice, gen_version: u32) -> impl Iterator<Item = u32> + '_ {
        disk(self.kind.reach(gen_version)).map(move |off| self.tile(lat, off))
    }
}

/// Disjoint sub-grid offsets inside each `STEP x STEP` face cell.
/// Pairwise hex distance between any two points of `S1`, `S2`, and `U` is >= 10,
/// strictly larger than `max_reach(surface) + max_reach(underground) = 4 + 5 = 9`.
const SURFACE_SHIFTS: [(i32, i32); 2] = [(6, 18), (18, 6)];
const UNDERGROUND_SHIFT: (i32, i32) = (16, 16);

fn in_face_bounds(lat: &Lattice, p: Pt, reach: i32) -> bool {
    let m = (reach + 1) as u32;
    p.i >= m && p.j >= m && p.i + p.j + m <= lat.n as u32
}

/// Every point `(oi + a*STEP, oj + b*STEP)` inside face `f` whose footprint of
/// radius `reach` could touch `region`.
fn subgrid_points(lat: &Lattice, region: usize, (oi, oj): (i32, i32), reach: i32, mut visit: impl FnMut(Pt)) {
    let (f, x, y) = lat.region_block(region);
    let range = |a: usize, off: i32| {
        let start = (a * REGION_STEPS) as i32;
        let low = (start - reach - off + STEP - 1).max(0) / STEP;
        let high = (start + REGION_STEPS as i32 + reach - off).div_euclid(STEP);
        (low..=high).map(move |k| off + k * STEP)
    };
    for i in range(x, oi) {
        if i < reach + 1 {
            continue;
        }
        for j in range(y, oj) {
            if j < reach + 1 || i + j + reach + 1 > lat.n as i32 {
                continue;
            }
            visit(Pt { f, i: i as u32, j: j as u32 });
        }
    }
}

/// Check that a footprint of `reach` around `origin` does not touch any
/// Hexfolk court (`REACH`) or ruined well (`RUIN_REACH`) on the same face.
fn clear_of_courts_and_wells(lat: &Lattice, clim: &ClimateGen, spec: &PlanetSpec, seed: u64, origin: Pt, reach: i32) -> bool {
    let (oi, oj) = (origin.i as i32, origin.j as i32);
    let check_grid = |first: i32, other_reach: i32, exists: &dyn Fn(Pt) -> bool| -> bool {
        let a0 = (oi - first).div_euclid(STEP);
        let b0 = (oj - first).div_euclid(STEP);
        for da in -1..=1 {
            let ci = first + (a0 + da) * STEP;
            if ci < MARGIN {
                continue;
            }
            for db in -1..=1 {
                let cj = first + (b0 + db) * STEP;
                if cj < MARGIN || ci + cj + MARGIN > lat.n as i32 {
                    continue;
                }
                if hex_dist((oi - ci, oj - cj)) <= reach + other_reach {
                    let pt = Pt { f: origin.f, i: ci as u32, j: cj as u32 };
                    if exists(pt) {
                        return false;
                    }
                }
            }
        }
        true
    };
    if !check_grid(MARGIN, REACH, &|pt| survey_court_raw(lat, clim, spec, seed, pt).is_some()) {
        return false;
    }
    check_grid(MARGIN + STEP / 2, RUIN_REACH, &|pt| ruin_at_raw(lat, clim, spec, seed, pt).is_some())
}

/// Survey one surface sub-grid point for a Wreck, Sun Spire, or Watchcairn.
pub(crate) fn survey_surface(lat: &Lattice, clim: &ClimateGen, spec: &PlanetSpec, seed: u64, origin: Pt, gen_version: u32) -> Option<PlaceSite> {
    if !in_face_bounds(lat, origin, 3) {
        return None;
    }
    let tid = lat.tile_id(origin);
    let h = splitmix(seed ^ 0x57A2_C0DE ^ (tid as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let sun = PlaceKind::SunSpire.spec();
    let wreck = PlaceKind::Wreck.spec();
    let tower = PlaceKind::Tower.spec();
    let trench = PlaceKind::TrenchShrine.spec();
    let may_trench = gen_version >= 12 && h.is_multiple_of(trench.odds);
    if !h.is_multiple_of(sun.odds) && !h.is_multiple_of(wreck.odds) && !h.is_multiple_of(tower.odds) && !may_trench {
        return None;
    }
    let sample = |p: Pt| clim.sample(lat.legacy(p), lat.position(p).as_vec3());
    let c = sample(origin);
    let turn = ((h >> 12) % 6) as u8;
    let sea = spec.sea_level;

    // 1. Sun Spire in Sun Dunes (desert biome with no courts or trees).
    if sun.biomes.contains(&c.biome)
        && c.height > sea
        && c.height + 14 < spec.layers
        && h.is_multiple_of(sun.odds)
    {
        let site = Site { origin, turn, floor: c.height, biome: c.biome };
        let ok = disk(sun.reach).all(|off| {
            lat.point_of_tile(site.tile(lat, off))
                .is_some_and(|p| {
                    let s = sample(p);
                    s.height >= sea && (s.height - c.height).abs() <= 4
                })
        });
        if ok && clear_of_courts_and_wells(lat, clim, spec, seed, origin, sun.reach) {
            return Some(PlaceSite { kind: PlaceKind::SunSpire, site });
        }
    }

    // 2. Saltwreck on sea floor or low sandy beach beside water.
    let in_sea = c.height >= sea - 11 && c.height <= sea - 2;
    let on_shore = c.height >= sea && c.height <= sea + 2 && c.biome != biomes::POLAR_CAP;
    if (in_sea || on_shore) && h.is_multiple_of(wreck.odds) {
        let site = Site { origin, turn, floor: c.height, biome: c.biome };
        let mut touches_water = in_sea;
        let reach = PlaceKind::Wreck.reach(gen_version);
        let ok = disk(reach).all(|off| {
            lat.point_of_tile(site.tile(lat, off))
                .is_some_and(|p| {
                    let sh = sample(p).height;
                    if sh < sea {
                        touches_water = true;
                    }
                    (sh - c.height).abs() <= 3
                })
        });
        if ok && touches_water && clear_of_courts_and_wells(lat, clim, spec, seed, origin, reach) {
            return Some(PlaceSite { kind: PlaceKind::Wreck, site });
        }
    }

    // 3. Watchcairn tower on high dry ground.
    if tower.biomes.contains(&c.biome)
        && c.height >= sea + 5
        && c.height + 15 < spec.layers
        && h.is_multiple_of(tower.odds)
    {
        let site = Site { origin, turn, floor: c.height, biome: c.biome };
        let ok = disk(tower.reach).all(|off| {
            lat.point_of_tile(site.tile(lat, off))
                .is_some_and(|p| {
                    let s = sample(p);
                    s.height >= sea + 2 && (s.height - c.height).abs() <= 4
                })
        });
        if ok && clear_of_courts_and_wells(lat, clim, spec, seed, origin, tower.reach) {
            return Some(PlaceSite { kind: PlaceKind::Tower, site });
        }
    }

    // 4. Trench Shrine in Cold Deeps (generator v12+).
    if may_trench
        && c.height >= 12
        && c.height <= sea - 9
        && in_face_bounds(lat, origin, trench.reach)
    {
        let sea_biome = biomes::classify_sea(sea - c.height, c.climate.temp, c.climate.moist);
        if sea_biome == biomes::COLD_DEEPS {
            let site = Site { origin, turn, floor: c.height, biome: sea_biome };
            let ok = disk(trench.reach).all(|off| {
                lat.point_of_tile(site.tile(lat, off))
                    .is_some_and(|p| {
                        let sh = sample(p).height;
                        sh <= sea - 5 && (sh - c.height).abs() <= 4
                    })
            });
            if ok && clear_of_courts_and_wells(lat, clim, spec, seed, origin, trench.reach) {
                return Some(PlaceSite { kind: PlaceKind::TrenchShrine, site });
            }
        }
    }
    None
}

/// Survey one underground sub-grid point for a Drift Mine or Hollow Vault.
fn survey_underground(lat: &Lattice, clim: &ClimateGen, spec: &PlanetSpec, seed: u64, origin: Pt) -> Option<PlaceSite> {
    let mine = PlaceKind::Mine.spec();
    let vault = PlaceKind::Vault.spec();
    if !in_face_bounds(lat, origin, mine.reach) {
        return None;
    }
    let tid = lat.tile_id(origin);
    let h = splitmix(seed ^ 0xD3E9_71A3 ^ (tid as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    if !h.is_multiple_of(mine.odds) && !(h >> 4).is_multiple_of(vault.odds) {
        return None;
    }
    let sample = |p: Pt| clim.sample(lat.legacy(p), lat.position(p).as_vec3());
    let c = sample(origin);
    let sea = spec.sea_level;
    if c.height < sea + 1 {
        return None;
    }
    let turn = ((h >> 16) % 6) as u8;

    // 1. Drift Mine (timber-propped branching tunnels in cave layers).
    if c.height >= 24 && h.is_multiple_of(mine.odds) {
        let mut min_surf = c.height;
        let mut valid = true;
        for off in disk(mine.reach) {
            let Some(p) = lat.point_of_tile(Site { origin, turn, floor: 0, biome: c.biome }.tile(lat, off)) else {
                valid = false;
                break;
            };
            min_surf = min_surf.min(sample(p).height);
        }
        let max_floor = (min_surf - 10).min(sea - 8);
        if valid && max_floor >= 10 && clear_of_courts_and_wells(lat, clim, spec, seed, origin, mine.reach) {
            let span = (max_floor - 10) as u64 + 1;
            let floor = 10 + ((h >> 24) % span) as i32;
            return Some(PlaceSite { kind: PlaceKind::Mine, site: Site { origin, turn, floor, biome: c.biome } });
        }
    }

    // 2. Hollow Vault (buried stone room with creature nest and two loot crates).
    if c.height >= 22 && (h >> 4).is_multiple_of(vault.odds) {
        let mut min_surf = c.height;
        let mut valid = true;
        for off in disk(vault.reach) {
            let Some(p) = lat.point_of_tile(Site { origin, turn, floor: 0, biome: c.biome }.tile(lat, off)) else {
                valid = false;
                break;
            };
            min_surf = min_surf.min(sample(p).height);
        }
        let max_floor = (min_surf - 10).min(sea - 8);
        if valid && max_floor >= 10 && clear_of_courts_and_wells(lat, clim, spec, seed, origin, vault.reach) {
            let span = (max_floor - 10) as u64 + 1;
            let floor = 10 + ((h >> 28) % span) as i32;
            return Some(PlaceSite { kind: PlaceKind::Vault, site: Site { origin, turn, floor, biome: c.biome } });
        }
    }
    None
}

/// Every v7+ structure whose footprint could touch `region`.
pub fn places(ctx: &GenCtx, region: usize, mut visit: impl FnMut(PlaceSite)) {
    if ctx.gen_version < 7 {
        return;
    }
    let (lat, clim, spec, seed) = (&ctx.lat, &ctx.terrain.clim, &ctx.spec, ctx.seed);
    for shift in SURFACE_SHIFTS {
        subgrid_points(lat, region, shift, surface_reach(ctx.gen_version), |p| {
            if let Some(ps) = survey_surface(lat, clim, spec, seed, p, ctx.gen_version) {
                visit(ps);
            }
        });
    }
    subgrid_points(lat, region, UNDERGROUND_SHIFT, PlaceKind::Mine.spec().reach, |p| {
        if let Some(ps) = survey_underground(lat, clim, spec, seed, p) {
            visit(ps);
        }
    });
}

/// Inputs for querying above-ground landmarks inside one face box.
pub struct LandmarkQuery<'a> {
    pub lat: &'a Lattice,
    pub clim: &'a ClimateGen,
    pub spec: &'a PlanetSpec,
    pub seed: u64,
    pub gen_version: u32,
}

/// Above-ground landmarks (courts, towers, sun spires, shallow wrecks) inside a
/// coarse patch's `(face, i0..=i1, j0..=j1)` lattice box, for far-terrain beacons.
pub fn landmarks_in_box(
    q: &LandmarkQuery<'_>,
    face: u8,
    i_range: (u32, u32),
    j_range: (u32, u32),
    tri: Option<(u32, u32, u32, bool)>,
    mut visit: impl FnMut(Pt, i32, LandmarkKind),
) {
    let (lat, clim, spec, seed) = (q.lat, q.clim, q.spec, q.seed);
    let visit_grid = |oi: i32, oj: i32, min_m: i32, cb: &mut dyn FnMut(Pt)| {
        let a0 = (i_range.0 as i32 - oi + STEP - 1).max(0) / STEP;
        let a1 = (i_range.1 as i32 - oi).div_euclid(STEP);
        let b0 = (j_range.0 as i32 - oj + STEP - 1).max(0) / STEP;
        let b1 = (j_range.1 as i32 - oj).div_euclid(STEP);
        for a in a0..=a1 {
            let i = oi + a * STEP;
            if i < min_m {
                continue;
            }
            for b in b0..=b1 {
                let j = oj + b * STEP;
                if j < min_m || i + j + min_m > lat.n as i32 {
                    continue;
                }
                if let Some((i0, j0, scale, down)) = tri {
                    let (pi, pj) = (i as u32, j as u32);
                    if pi < i0 || pj < j0 || pi >= i0 + scale || pj >= j0 + scale {
                        continue;
                    }
                    let (di, dj) = (pi - i0, pj - j0);
                    let inside = if !down { di + dj <= scale } else { di + dj > scale };
                    if !inside {
                        continue;
                    }
                }
                cb(Pt { f: face, i: i as u32, j: j as u32 });
            }
        }
    };
    visit_grid(MARGIN, MARGIN, MARGIN, &mut |pt| {
        if let Some(site) = survey_court_raw(lat, clim, spec, seed, pt) {
            visit(pt, site.floor, LandmarkKind::Court);
        }
    });
    if q.gen_version < 7 {
        return;
    }
    for (oi, oj) in SURFACE_SHIFTS {
        visit_grid(oi, oj, 4, &mut |pt| {
            if let Some(ps) = survey_surface(lat, clim, spec, seed, pt, q.gen_version)
                && let Some(kind) = ps.kind.spec().landmark
                && (kind != LandmarkKind::Wreck || ps.site.floor >= spec.sea_level - 3)
            {
                visit(pt, ps.site.floor, kind);
            }
        });
    }
}

fn ore_for_layer(layer: i32, h: u64) -> Block {
    let mut valid = [STONE; 8];
    let mut n = 0;
    for ore in crate::defs::ores::ORES {
        if layer >= ore.min_k && layer <= ore.max_k && n < valid.len() {
            valid[n] = ore.block;
            n += 1;
        }
    }
    if n == 0 { STONE } else { valid[(h as usize) % n] }
}

struct PlaceBuilder<'a> {
    ps: PlaceSite,
    ctx: &'a GenCtx,
    region: usize,
    out: &'a mut Region,
    cells: &'a mut [Voxel],
}

impl PlaceBuilder<'_> {
    fn tile(&self, at: Hex) -> u32 {
        self.ps.tile(&self.ctx.lat, at)
    }

    fn column(&mut self, at: Hex) -> Option<&mut [Voxel]> {
        let t = self.tile(at);
        if Grid::region_of(t) != self.region {
            return None;
        }
        let n = self.ctx.spec.layers as usize;
        Some(&mut self.cells[slot(t) * n..][..n])
    }

    fn put(&mut self, at: Hex, k: i32, b: Block) {
        if k < 1 || k >= self.ctx.spec.layers {
            return;
        }
        if let Some(col) = self.column(at) {
            col[k as usize] = b.into();
        }
    }

    fn put_crate(&mut self, at: Hex, k: i32) {
        if k < 1 || k >= self.ctx.spec.layers {
            return;
        }
        let t = self.tile(at);
        if Grid::region_of(t) != self.region {
            return;
        }
        let n = self.ctx.spec.layers as usize;
        self.cells[slot(t) * n + k as usize] = CRATE.into();
        self.out.loot_crates.push((t, k, self.ps.kind.spec().loot));
    }

    fn level(&mut self, at: Hex, k: i32, top: Block, fill: Block) {
        let Some(col) = self.column(at) else { return };
        if k < 1 || k >= col.len() as i32 {
            return;
        }
        col[k as usize + 1..].fill(AIR.into());
        col[k as usize] = top.into();
        for v in col[1..k as usize].iter_mut().rev() {
            if v.block().is_opaque()
                && !matches!(
                    v.block(),
                    LOG | PINE_LOG | SCRUB_LOG | LEAVES | PINE_NEEDLES | FEN_LEAVES | SCRUB_LEAVES | PRISM_CRYSTAL
                )
            {
                break;
            }
            *v = fill.into();
        }
    }

    fn clear_fill(&mut self, at: Hex, k: i32) {
        let fill = if k <= self.ctx.spec.sea_level { WATER } else { AIR };
        self.put(at, k, fill);
    }

    fn build(&mut self) {
        match self.ps.kind {
            PlaceKind::Mine => self.build_mine(),
            PlaceKind::Vault => self.build_vault(),
            PlaceKind::Wreck if self.ctx.gen_version < 8 => self.build_wreck_v7(),
            PlaceKind::Wreck if self.ctx.gen_version == 8 => self.build_wreck_v8(),
            PlaceKind::Wreck => self.build_wreck(),
            PlaceKind::Tower => self.build_tower(),
            PlaceKind::SunSpire => self.build_sun_spire(),
            PlaceKind::TrenchShrine => self.build_trench_shrine(),
        }
    }

    /// Timber-propped branching tunnels in the cave layers with plank walkways,
    /// exposed ore veins in the walls, loot crates, and a hostile mine zone.
    fn build_mine(&mut self) {
        let k = self.ps.site.floor;
        let centre = self.tile((0, 0));
        if Grid::region_of(centre) == self.region {
            self.out.mine_zones.push((centre, k + 1, 14));
        }
        // Central timber-framed hub chamber (`disk(1)`, 3 blocks high).
        for p in disk(1) {
            self.put(p, k, PLANKS);
            for dy in 1..=3 {
                self.put(p, k + dy, AIR);
            }
            self.put(p, k + 4, STONE);
        }
        for arm in [3u8, 5] {
            let p = rotate((1, 0), arm);
            self.put(p, k + 1, LOG);
            self.put(p, k + 2, LOG);
            self.put(p, k + 3, PLANKS);
        }
        // Dim torch on a central floor post leaves the side branches dark for creatures.
        self.put((0, 0), k + 1, FENCE);
        self.put((0, 0), k + 2, PITCH_TORCH);
        let nook = rotate((1, 0), 1);
        self.put_crate(nook, k + 1);
        self.put(nook, k + 3, PLANKS);

        // Three branching timber-propped drifts along arms 0, 2, 4.
        let seed_mix = splitmix(self.ctx.seed ^ centre as u64);
        for (bi, &arm) in [0u8, 2, 4].iter().enumerate() {
            for d in 1..=4 {
                let mid = rotate((d, 0), arm);
                self.put(mid, k, PLANKS);
                self.put(mid, k + 1, AIR);
                self.put(mid, k + 2, AIR);
                self.put(mid, k + 3, if d % 2 == 0 { PLANKS } else { AIR });
                self.put(mid, k + 4, STONE);
                if self.ctx.gen_version >= 12 && (1..=3).contains(&d) {
                    // Lay real hex rails along the mine drift floor in v12+ worlds.
                    let t_mid = self.tile(mid);
                    if Grid::region_of(t_mid) == self.region {
                        let t_prev = self.tile(rotate((d - 1, 0), arm));
                        let t_next = self.tile(rotate((d + 1, 0), arm));
                        let nb = crate::planet::tile_geometry(&self.ctx.lat, t_mid).nbr;
                        let ea = nb.iter().position(|&n| n == t_prev).unwrap_or(0) as u8;
                        let eb = nb.iter().position(|&n| n == t_next).unwrap_or(3) as u8;
                        let shape = crate::world::rail::flat_shape(ea, eb);
                        if let Some(col) = self.column(mid) {
                            col[(k + 1) as usize] = Voxel::new(TRACK_RAIL, shape);
                        }
                    }
                }
                for side in [-1, 1] {
                    let wall = rotate((d, side), arm);
                    // The first inner wall belongs to the hub, including its loot nook.
                    if self.ctx.gen_version >= 9 && hex_dist(wall) == 1 { continue; }
                    self.put(wall, k, STONE);
                    if d % 2 == 0 {
                        // Timber prop post and cross-brace.
                        self.put(wall, k + 1, LOG);
                        self.put(wall, k + 2, LOG);
                        self.put(wall, k + 3, PLANKS);
                    } else {
                        // Exposed stone wall with depth-appropriate ore veins.
                        let oh = splitmix(seed_mix ^ ((bi as u64) << 8) ^ (d as u64 * 17) ^ (side as u64));
                        let b1 = if oh.is_multiple_of(3) { ore_for_layer(k + 1, oh >> 4) } else { STONE };
                        let b2 = if (oh >> 6).is_multiple_of(4) { ore_for_layer(k + 2, oh >> 10) } else { STONE };
                        self.put(wall, k + 1, b1);
                        self.put(wall, k + 2, b2);
                        self.put(wall, k + 3, STONE);
                    }
                }
            }
            // Dead-end ore face at d = 5 and crate in the end alcove of arms 2 & 4.
            let face = rotate((5, 0), arm);
            let ore_1 = ore_for_layer(k + 1, seed_mix.wrapping_add(bi as u64));
            let ore_2 = ore_for_layer(k + 2, seed_mix.wrapping_add(bi as u64 + 3));
            self.put(face, k, STONE);
            self.put(face, k + 1, ore_1);
            self.put(face, k + 2, ore_2);
            self.put(face, k + 3, STONE);
            if bi > 0 {
                self.put_crate(rotate((4, 0), arm), k + 1);
            } else {
                // Plank walkway slab leading down arm 0 entrance.
                self.put(rotate((3, 0), arm), k, PLANK_SLAB);
            }
        }
    }

    /// Buried stone-and-brick vaulted chamber with a creature nest in the centre and two loot crates.
    fn build_vault(&mut self) {
        let k = self.ps.site.floor;
        // Solid outer shell (`d == 4`) so caves cannot break in or leak sky light.
        for p in disk(4) {
            let d = hex_dist(p);
            if d == 4 {
                for dy in 0..=5 {
                    self.put(p, k + dy, STONE);
                }
            } else if d == 3 {
                let corner = p.0 == 0 || p.1 == 0 || p.0 + p.1 == 0;
                self.put(p, k, BASALT);
                self.put(p, k + 1, if corner { BASALT } else { BRICK });
                self.put(p, k + 2, if corner { BASALT } else if (p.0 + p.1).rem_euclid(2) == 0 { STONE } else { BRICK });
                self.put(p, k + 3, BRICK);
                self.put(p, k + 4, STONE);
                self.put(p, k + 5, STONE);
            } else {
                self.put(p, k, if d == 1 { BRICK } else { BASALT });
                for dy in 1..=3 {
                    self.put(p, k + dy, AIR);
                }
                self.put(p, k + 4, if d == 2 { STONE } else { AIR });
                self.put(p, k + 5, STONE);
            }
        }
        // Central creature nest on the basalt floor.
        let centre = self.tile((0, 0));
        self.put((0, 0), k + 1, NEST);
        if Grid::region_of(centre) == self.region {
            self.out.nests.push((centre, k + 1));
        }
        // Two loot crates flanking the far walls of the chamber.
        self.put_crate(rotate((2, 0), 1), k + 1);
        self.put_crate(rotate((2, 0), 5), k + 1);
    }

    /// The short plank hull of generator version 7, kept so those worlds
    /// generate unchanged.
    fn build_wreck_v7(&mut self) {
        let k = self.ps.site.floor;
        let sea = self.ctx.spec.sea_level;
        let under = k < sea;
        let bed = if under { SAND } else { SANDSTONE };
        let hull: &[Hex] = &[
            (-3, 0), (-2, 0), (-1, 0), (0, 0), (1, 0), (2, 0), (3, 0),
            (-2, 1), (-1, 1), (0, 1), (1, 1), (2, 1),
            (-2, -1), (-1, -1), (0, -1), (1, -1), (2, -1),
        ];
        for &p in hull {
            self.put(p, k - 2, bed);
            self.put(p, k - 1, bed);
            self.put(p, k, PLANKS);
            for dy in 1..=7 {
                self.clear_fill(p, k + dy);
            }
        }
        // Heavy keel spine and curved bow prow (plank hull with fence spars, no tree logs).
        for q in -3..=3 {
            self.put((q, 0), k - 1, PLANKS);
        }
        self.put((3, 0), k + 1, PLANKS);
        self.put((3, 0), k + 2, PLANK_SLAB);
        self.put((3, 0), k + 3, FENCE);
        // Intact port gunwale with timber posts and plank railing.
        for &p in &[(-2, 1), (-1, 1), (0, 1), (1, 1), (2, 1)] {
            self.put(p, k + 1, PLANKS);
        }
        self.put((-2, 1), k + 2, PLANKS);
        self.put((-1, 1), k + 2, PLANK_SLAB);
        self.put((0, 1), k + 2, FENCE);
        self.put((1, 1), k + 2, PLANK_SLAB);
        self.put((2, 1), k + 2, PLANKS);
        // Starboard side has a jagged breach midships at (0, -1) exposing the deck.
        self.put((-2, -1), k + 1, PLANKS);
        self.put((-2, -1), k + 2, PLANKS);
        self.put((-1, -1), k + 1, PLANKS);
        self.put((-1, -1), k + 2, PLANK_SLAB);
        self.put((1, -1), k + 1, PLANK_SLAB);
        self.put((2, -1), k + 1, PLANKS);
        self.put((2, -1), k + 2, PLANK_SLAB);
        // Broken stern cabin roof arch and sternpost lantern.
        self.put((-3, 0), k + 1, PLANKS);
        self.put((-3, 0), k + 2, PLANKS);
        self.put((-3, 0), k + 3, PLANKS);
        self.put((-3, 0), k + 4, if under { FENCE } else { LANTERN });
        self.put((-2, 0), k + 3, PLANKS);
        self.put((-2, 1), k + 3, PLANK_SLAB);
        self.put((-2, -1), k + 3, PLANK_SLAB);
        // Snapped mainmast spar with cross-yard, hanging rope rigging and weathered pennant.
        let mast_h = if under { 5 } else { 6 };
        self.put((0, 0), k + 1, PLANKS);
        for dy in 2..=mast_h {
            self.put((0, 0), k + dy, FENCE);
        }
        self.put((0, 1), k + mast_h - 1, FENCE);
        self.put((0, -1), k + mast_h - 1, FENCE);
        self.put((0, 1), k + mast_h - 2, ROPE);
        self.put((0, 1), k + mast_h - 3, ROPE);
        self.put((0, 0), k + mast_h + 1, MARKER);
        // One crate in the stern hold, and a second on the fore-deck on half of wrecks.
        self.put_crate((-1, 0), k + 1);
        let h = splitmix(self.ctx.seed ^ self.tile((0, 0)) as u64);
        if h.is_multiple_of(2) {
            self.put_crate((1, 0), k + 1);
        }
    }

    /// Lone stone watchcairn on high ground with climbable rope shaft, top crate, and tall beacon.
    fn build_tower(&mut self) {
        let k = self.ps.site.floor;
        let wall = match self.ps.site.biome {
            biomes::HIGHLANDS => BASALT,
            biomes::OCHRE_SCRUB => SANDSTONE,
            _ => STONE,
        };
        // Solid foundation apron (`disk(2)`).
        for p in disk(2) {
            self.level(p, k, wall, STONE);
            if hex_dist(p) == 2 && p == (2, 0) {
                self.put(p, k + 1, STONE_SLAB);
            }
        }
        // Hexagonal stone tower (`disk(1)`, 8 blocks tall).
        for p in disk(1) {
            let d = hex_dist(p);
            if d == 1 {
                for dy in 1..=8 {
                    self.put(p, k + dy, wall);
                }
                self.put(p, k + 8, PLANKS);
            } else {
                for dy in 1..=8 {
                    self.put(p, k + dy, ROPE);
                }
            }
        }
        // Doorway on arm 0, slit windows partway up.
        self.put((1, 0), k + 1, SHUTTER);
        self.put((1, 0), k + 2, AIR);
        for arm in [0u8, 2, 4] {
            let p = rotate((1, 0), arm);
            self.put(p, k + 4, WINDOW);
            self.put(p, k + 6, WINDOW);
        }
        // Battlements on top (`k + 9`), loot crate, and tall beacon finial (`k + 9..=k + 13`).
        for arm in 0..6 {
            let p = rotate((1, 0), arm);
            if arm == 3 {
                self.put_crate(p, k + 9);
            } else if arm == 4 {
                self.put(p, k + 9, wall);
                self.put(p, k + 10, FENCE);
                self.put(p, k + 11, FENCE);
                self.put(p, k + 12, LAMP);
                self.put(p, k + 13, LANTERN);
            } else if arm % 2 == 0 {
                self.put(p, k + 9, BRICK);
            } else {
                self.put(p, k + 9, STONE_SLAB);
            }
        }
        // Top beacon banner flag beside the lamp.
        self.put((0, 0), k + 12, SUN_TILE);
    }

    /// Stepped sandstone & prism obelisk shrine in the Sun Dunes.
    fn build_sun_spire(&mut self) {
        let k = self.ps.site.floor;
        // Lower stepped sandstone terrace (`disk(3)`).
        for p in disk(3) {
            self.level(p, k, SANDSTONE, SANDSTONE);
        }
        for arm in 0..6 {
            let corner = rotate((3, 0), arm);
            self.put(corner, k + 1, SANDSTONE);
            self.put(corner, k + 2, SUN_TILE);
        }
        // Raised altar platform (`disk(2)`) and six colonnade pillars.
        for p in disk(2) {
            let d = hex_dist(p);
            self.put(p, k + 1, if d == 1 { SUN_TILE } else { SANDSTONE });
        }
        for arm in 0..6 {
            let col = rotate((2, 0), arm);
            for dy in 2..=5 {
                self.put(col, k + dy, SANDSTONE);
            }
            self.put(col, k + 6, SUN_TILE);
        }
        // Central obelisk spire rising to `k + 11` with glowing prism crystal & lamp apex.
        for dy in 2..=6 {
            self.put((0, 0), k + dy, SANDSTONE);
        }
        self.put((0, 0), k + 7, SUN_TILE);
        self.put((0, 0), k + 8, PRISM_CRYSTAL);
        self.put((0, 0), k + 9, PRISM_CRYSTAL);
        self.put((0, 0), k + 10, LAMP);
        self.put((0, 0), k + 11, LANTERN);
        // Loot crate and twin flanking lanterns on the raised altar.
        self.put_crate((1, 0), k + 2);
        self.put(rotate((1, 0), 2), k + 2, LANTERN);
        self.put(rotate((1, 0), 4), k + 2, LANTERN);
    }

    /// Ribbed abyss-stone & coral-brick sunken sanctuary in Cold Deeps with
    /// glowing sea-lamp dome, central bubbling brine vent, and twin loot crates.
    fn build_trench_shrine(&mut self) {
        let k = self.ps.site.floor;
        // Stepped abyss-stone foundation filled down to solid seabed.
        for p in disk(4) {
            let d = hex_dist(p);
            if let Some(col) = self.column(p) {
                for v in col[1..k as usize].iter_mut().rev() {
                    if v.block().is_opaque() {
                        break;
                    }
                    *v = ABYSS_STONE.into();
                }
            }
            self.put(p, k, if d <= 2 { CORAL_BRICK } else { ABYSS_STONE });
            for dy in 1..=8 {
                self.clear_fill(p, k + dy);
            }
            if d <= 2 {
                self.put(p, k + 1, if d == 1 { CORAL_BRICK } else { ABYSS_STONE });
            }
        }
        // Six ribbed abyss-stone pillars rising into an arched sea-lamp dome.
        for arm in 0..6 {
            let outer = rotate((3, 0), arm);
            for dy in 1..=5 {
                self.put(outer, k + dy, if dy == 3 { CORAL_BRICK } else { ABYSS_STONE });
            }
            self.put(outer, k + 6, SEA_LAMP);
            // Inward arch ribs connecting each pillar to the central keystone.
            self.put(rotate((2, 0), arm), k + 6, CORAL_BRICK);
            self.put(rotate((1, 0), arm), k + 7, ABYSS_STONE);
            // Outer low parapet coral accents and glowing bulbs.
            let corner = rotate((4, 0), arm);
            self.put(corner, k + 1, if arm % 2 == 0 { CORAL_TEAL } else { CORAL_ROSE });
            if arm % 2 == 0 {
                self.put(rotate((2, 0), arm), k + 2, BRINE_BULB);
            }
        }
        // Central thermal brine vent under the crown sea-lamp keystone.
        self.put((0, 0), k + 1, BRINE_VENT);
        self.put((0, 0), k + 7, SEA_LAMP);
        // Two loot crates on inner sanctuary plinths.
        self.put_crate(rotate((1, 0), 1), k + 2);
        self.put_crate(rotate((1, 0), 4), k + 2);
    }
}

/// Stamp all v7+ structures touching `region`.
pub(super) fn stamp_places(ctx: &GenCtx, region: usize, out: &mut Region, cells: &mut [Voxel]) {
    places(ctx, region, |ps| {
        PlaceBuilder { ps, ctx, region, out, cells }.build();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_loot_crates_survive_every_rotation() {
        let ctx = GenCtx::new(&Grid::new(PlanetSpec::new(80)), 42);
        let n = ctx.spec.layers as usize;
        let mut cells = vec![Voxel::from(STONE); crate::planet::SLOTS * n];
        for &kind in PlaceKind::ALL {
            for turn in 0..6 {
                let origin = Pt { f: 0, i: 16, j: 16 };
                let ps = PlaceSite { kind, site: Site { origin, turn, floor: 35, biome: biomes::MEADOW } };
                let regions: std::collections::BTreeSet<_> =
                    ps.footprint(&ctx.lat, ctx.gen_version).map(Grid::region_of).collect();
                let mut count = 0;
                for region in regions {
                    cells.fill(STONE.into());
                    let mut out = Region::blank(n);
                    PlaceBuilder { ps, ctx: &ctx, region, out: &mut out, cells: &mut cells }.build();
                    for (t, k, _) in out.loot_crates {
                        assert_eq!(cells[slot(t) * n + k as usize].block(), CRATE, "{kind:?} turn {turn}");
                        count += 1;
                    }
                }
                assert!(count > 0);
                if kind == PlaceKind::Mine { assert_eq!(count, 3); }
            }
        }
    }
}
