//! The two outer courts use different faces from the keep. Each column
//! depends only on its face coordinates, even across a region boundary.
use super::*;
use crate::defs::loot::LootTable;
use crate::planet::Lattice;

pub struct Place {
    pub slug: &'static str,
    face_offset: u8,
    table: LootTable,
    paint: fn(&mut [Voxel], i32, i32, i32),
}

pub const PLACES: &[Place] = &[
    Place { slug: "orrery", face_offset: 6, table: LootTable::Lens, paint: orrery },
    Place { slug: "archive", face_offset: 13, table: LootTable::Stacks, paint: archive },
];

pub const FLOOR: i32 = 102;
const REACH: i32 = 8;

impl Place {
    fn face(&self, seed: u64) -> u8 { (heart::keep_face(seed) + self.face_offset) % 20 }

    pub fn tile(&self, lat: &Lattice, seed: u64, q: i32, r: i32) -> u32 {
        heart::on_face(lat, self.face(seed), (q, r))
    }
}

pub(super) fn build(ctx: &GenCtx, tile: u32, cells: &mut [Voxel], region: &mut Region) -> Option<i32> {
    let p = ctx.lat.point_of_tile(tile)?;
    let place = PLACES.iter().find(|s| s.face(ctx.seed) == p.f)?;
    let mid = ctx.lat.n as i32 / 3;
    let (q, r) = (p.i as i32 - mid, p.j as i32 - mid);
    let d = q.abs().max(r.abs()).max((q+r).abs());
    if d > REACH { return None; }
    let floor = FLOOR as usize;
    cells[floor-7..floor-3].fill(CHALKSTONE.into());
    cells[floor-3..].fill(AIR.into());
    let levels = &mut cells[floor-3..];
    (place.paint)(levels, q, r, d);
    let top = levels.iter().rposition(|v| v.block() != AIR)?;
    let k = FLOOR - 3 + top as i32;
    if levels[top].block() == COFFER { region.loot_crates.push((tile, k, place.table)); }
    Some(k)
}

/// A standing meridian ring, a suspended sun and the broken outer gallery.
fn orrery(c: &mut [Voxel], q: i32, r: i32, d: i32) {
    c[..=3].fill(CHALK_BRICK.into());
    if d == 5 || d == 2 { c[3] = CHIMESTONE.into(); }
    if d == 7 && (q == 0 || r == 0 || q+r == 0) {
        let h = if q < 0 { 6 } else { 10 };
        c[4..h].fill(CHALKSTONE.into());
        c[h] = QUILL_LAMP.into();
    }
    if d == 7 && q > 0 { c[9] = CHALK_BRICK.into(); }
    if d <= 2 { c[4] = CHALKSTONE.into(); }
    if r == 0 {
        let a = q.unsigned_abs() as usize;
        if a <= 4 {
            let span = [4, 4, 3, 2, 1][a];
            c[9-span..=9+span].fill(if a == 4 { CHIMESTONE } else { VEILGLASS }.into());
            c[9-span] = CHIMESTONE.into();
            c[9+span] = CHIMESTONE.into();
            if a == 0 { c[8..=10].fill(QUILL_LAMP.into()); }
            if a == 1 { c[9] = QUILL_LAMP.into(); }
            if a == 4 { c[4..8].fill(CHALKSTONE.into()); }
        }
    }
    if (q, r) == (0, 2) { c[5] = COFFER.into(); }
}

/// Broad descending steps lead to a reading floor. The missing front
/// section of the roof lets the Heartlight fall across the shelves.
fn archive(c: &mut [Voxel], q: i32, r: i32, d: i32) {
    let level = (d - 5).max(0) as usize;
    c[..=level].fill(CHALK_BRICK.into());
    if d == 4 || d == 7 { c[level] = CHIMESTONE.into(); }
    if d == 6 && (q == 0 || r == 0 || q+r == 0) {
        c[2..=6].fill(CHALKSTONE.into());
        c[7] = QUILL_LAMP.into();
    }
    if d == 5 && r <= 0 {
        c[1..=3].fill(SHELF.into());
        c[4] = CHALKSTONE.into();
    }
    if (5..=6).contains(&d) && r <= 0 { c[5] = CHALK_BRICK.into(); }
    if d == 4 && r < 0 { c[5] = VEILGLASS.into(); }
    if d == 3 && (q == 0 || r == 0 || q+r == 0) {
        c[1] = CHALKSTONE.into();
        c[2] = QUILL_LAMP.into();
    }
    if d == 0 { c[1] = READING_STAND.into(); }
    if (q, r) == (1, -2) { c[1] = COFFER.into(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::regiongen::generate_region;
    use crate::craft;

    #[test]
    fn both_outer_courts_have_a_cache_and_leave_the_keep_alone() {
        for seed in [1, 77, 222] {
            let grid = Grid::new(RealmId::HOLLOW.spec(640));
            let ctx = GenCtx::in_realm(RealmId::HOLLOW, &grid, seed);
            let keep = heart::keep_plan(&ctx.lat, seed);
            for (place, (q, r)) in PLACES.iter().zip([(0, 2), (1, -2)]) {
                let tile = place.tile(&ctx.lat, seed, q, r);
                let (reg, _) = generate_region(&ctx, Grid::region_of(tile));
                assert!(reg.loot_crates.iter().any(|&(t, _, table)| t == tile && table == place.table));
                for offset in crate::world::structures::disk(REACH) {
                    let t = place.tile(&ctx.lat, seed, offset.0, offset.1);
                    assert!(!keep.floor.contains(&t) && !keep.wall.contains(&t));
                }
                let old = GenCtx::with_version(RealmId::HOLLOW, &grid, seed, 10);
                let (reg, _) = generate_region(&old, Grid::region_of(tile));
                assert!(reg.loot_crates.is_empty());
            }
        }
    }

    #[test]
    fn each_cache_can_hold_a_book_a_local_ingredient_and_rank_three_gear() {
        for (place, special) in PLACES.iter().zip([craft::LENS_DUST, craft::DEW_SALT]) {
            let loot: Vec<_> = (0..80).flat_map(|seed| crate::defs::loot::roll_loot(seed, 55, 102, place.table, 18)).flatten().collect();
            assert!(loot.iter().any(|s| s.item == special));
            assert!(loot.iter().any(|s| s.item == craft::SKYQUILL));
            assert!(loot.iter().any(|s| s.book.signed()));
            assert!(loot.iter().any(|s| s.mark.is_some_and(|m| m.rank == 3)));
        }
    }
}
