//! Where the heart gates stand in Cinderdeep and where the Heartkeeper's
//! keep stands in Hollowheart. Both come from the realm's seed alone, so
//! the generator and the game find the same tiles without saving them.
//!
//! Each gate is a paved disk with three socket pillars round an open
//! centre, on a face of its own away from the ember hearth's face. The
//! keep is a wide brick floor inside a low wall, with three tether stones
//! and the heart altar in the middle.

use super::structures::{Hex, disk, hex_dist, rotate};
use crate::planet::{Lattice, Pt};

/// Heart gates in each world's Cinderdeep.
pub const GATES: usize = 3;
/// Tiles from a gate's centre to its socket pillars.
pub const GATE_REACH: i32 = 2;
/// Tiles from the keep's centre to the edge of its floor; its wall stands
/// one tile further out.
pub const KEEP_FLOOR: i32 = 11;
/// Tiles from the keep's centre to its tether stones.
pub const TETHER_REACH: i32 = 7;

pub struct GatePlan {
    pub centre: u32,
    /// the paving, centre included
    pub floor: Vec<u32>,
    pub sockets: [u32; 3],
}

pub struct KeepPlan {
    pub centre: u32,
    pub floor: Vec<u32>,
    pub wall: Vec<u32>,
    pub tethers: [u32; 3],
    /// where the way home opens once the keeper falls
    pub home: u32,
}

/// The tile at hex `at` from the point a third of the way into face `f`
/// from two of its edges, where a plan of radius up to 12 stays on the face.
pub(super) fn on_face(lat: &Lattice, f: u8, (q, r): Hex) -> u32 {
    let n = lat.n as i32;
    lat.tile_id(Pt { f, i: (n / 3 + q).max(0) as u32, j: (n / 3 + r).max(0) as u32 })
}

/// The face the ember hearth uses, so the gates keep off it.
fn hearth_face(seed: u64) -> u8 {
    (crate::noise::splitmix(seed ^ 0x4EA27) % 20) as u8
}

/// The face of gate `g`: faces 5 apart are never neighbours of each other
/// or of the hearth's.
fn gate_face(seed: u64, g: usize) -> u8 {
    (hearth_face(seed) + 5 * (g as u8 + 1)) % 20
}

/// The centres of the heart gates of a Cinderdeep made from `seed`, worked
/// out without the paving, for use every frame.
pub fn gate_centres(lat: &Lattice, seed: u64) -> [u32; GATES] {
    std::array::from_fn(|g| on_face(lat, gate_face(seed, g), (0, 0)))
}

/// The heart gates of a Cinderdeep made from `seed`.
pub fn gate_plans(lat: &Lattice, seed: u64) -> [GatePlan; GATES] {
    std::array::from_fn(|g| {
        let f = gate_face(seed, g);
        GatePlan {
            centre: on_face(lat, f, (0, 0)),
            floor: disk(GATE_REACH).map(|h| on_face(lat, f, h)).collect(),
            sockets: gate_sockets(lat, seed, g),
        }
    })
}

/// The three socket tiles of gate `g`.
pub fn gate_sockets(lat: &Lattice, seed: u64, g: usize) -> [u32; 3] {
    [0, 2, 4].map(|arm| on_face(lat, gate_face(seed, g), rotate((GATE_REACH, 0), arm)))
}

pub(super) fn keep_face(seed: u64) -> u8 {
    (crate::noise::splitmix(seed ^ 0x4EE9) % 20) as u8
}

/// The keep's centre, worked out without its floor and wall, for use every
/// frame.
pub fn keep_centre(lat: &Lattice, seed: u64) -> u32 {
    on_face(lat, keep_face(seed), (0, 0))
}

/// Where a beaten keeper rests, away from the altar and the tether stones,
/// and where its prizes drop, beside the altar.
pub fn keep_rest(lat: &Lattice, seed: u64) -> (u32, u32) {
    let f = keep_face(seed);
    (on_face(lat, f, (0, -5)), on_face(lat, f, (0, 2)))
}

/// The keep's tether stones, likewise.
pub fn keep_tethers(lat: &Lattice, seed: u64) -> [u32; 3] {
    [1, 3, 5].map(|arm| on_face(lat, keep_face(seed), rotate((TETHER_REACH, 0), arm)))
}

/// Whether `tile` is part of the keep's floor, the area inside its wall.
/// It matches the floor `keep_plan` builds, corners included.
pub fn keep_holds(lat: &Lattice, seed: u64, tile: u32) -> bool {
    within_keep(lat, seed, tile, KEEP_FLOOR)
}

/// Whether `tile` is part of the keep's floor or wall.
pub fn keep_covers(lat: &Lattice, seed: u64, tile: u32) -> bool {
    within_keep(lat, seed, tile, KEEP_FLOOR + 1)
}

fn within_keep(lat: &Lattice, seed: u64, tile: u32, reach: i32) -> bool {
    let Some(p) = lat.point_of_tile(tile) else { return false };
    let third = lat.n as i32 / 3;
    p.f == keep_face(seed) && hex_dist((p.i as i32 - third, p.j as i32 - third)) <= reach
}

/// The keep of a Hollowheart made from `seed`.
pub fn keep_plan(lat: &Lattice, seed: u64) -> KeepPlan {
    let f = keep_face(seed);
    let at = |h: Hex| on_face(lat, f, h);
    let ring = |r: i32| (0..6u8).flat_map(move |arm| (0..r).map(move |s| rotate((r - s, s), arm)));
    KeepPlan {
        centre: at((0, 0)),
        floor: disk(KEEP_FLOOR).map(at).collect(),
        wall: ring(KEEP_FLOOR + 1).map(at).collect(),
        tethers: keep_tethers(lat, seed),
        home: at((3, 0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::realms::RealmId;
    use crate::planet::PlanetSize;

    #[test]
    fn gates_stand_apart_on_faces_of_their_own() {
        for size in ["Small", "Huge"] {
            let freq = PlanetSize::by_name(size).unwrap().freq;
            let grid = crate::world::Grid::new(RealmId::CORE.spec(freq));
            for seed in [1, 77, 4040] {
                let s = RealmId::CORE.seed(seed);
                let gates = gate_plans(&grid.lat, s);
                let hearth = crate::world::structures::hearth_plan(&grid.lat, s);
                for (i, g) in gates.iter().enumerate() {
                    assert_eq!(g.floor.len(), 19);
                    assert!(g.sockets.iter().all(|t| g.floor.contains(t)), "sockets stand on the paving");
                    assert!(!hearth.floor.contains(&g.centre));
                    for o in &gates[i + 1..] {
                        let d = grid.spec.blocks_between(grid.center(g.centre), grid.center(o.centre));
                        assert!(d > 20.0, "{size}: gates {d} blocks apart");
                    }
                }
            }
        }
    }

    #[test]
    fn the_keep_fits_on_its_face_with_every_tile_once() {
        let grid = crate::world::Grid::new(RealmId::HOLLOW.spec(160));
        let k = keep_plan(&grid.lat, RealmId::HOLLOW.seed(9));
        let mut all: Vec<u32> = k.floor.iter().chain(&k.wall).copied().collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "no tile is both floor and wall");
        assert_eq!(k.wall.len(), 6 * (KEEP_FLOOR as usize + 1));
        assert!(k.tethers.iter().chain([&k.home, &k.centre]).all(|t| k.floor.contains(t)));
        let (rest, loot) = keep_rest(&grid.lat, RealmId::HOLLOW.seed(9));
        assert!(k.floor.contains(&rest) && k.floor.contains(&loot));
        assert!(![k.centre, k.home].iter().chain(&k.tethers).any(|&t| t == rest || t == loot), "they keep off the altar, the way home and the stones");
        assert!(k.floor.iter().all(|&t| keep_holds(&grid.lat, RealmId::HOLLOW.seed(9), t)), "every floor tile, corners too, is inside");
        assert!(k.wall.iter().all(|&t| !keep_holds(&grid.lat, RealmId::HOLLOW.seed(9), t)), "the wall is not floor");
        assert!(k.wall.iter().chain(&k.floor).all(|&t| keep_covers(&grid.lat, RealmId::HOLLOW.seed(9), t)));
        // a hex floor that crossed a face edge would bunch its tiles up
        let c = grid.center(k.centre);
        for &w in &k.wall {
            let d = grid.spec.blocks_between(c, grid.center(w));
            assert!((9.0..15.0).contains(&d), "a wall tile {d} blocks out");
        }
    }
}
