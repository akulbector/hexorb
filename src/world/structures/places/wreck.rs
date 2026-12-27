//! The Saltwreck of generator version 8: a long, narrow hull with a pointed
//! bow, a raised square stern and broken ribs, lying heeled over to starboard with
//! that side half buried in sand, a broken deck and a mast that leans and
//! snaps, its top lying on the sand beside the hull.
//!
//! The hull runs along the `q` axis. In axial hex coordinates a cell
//! `(q, r)` sits `q + r / 2` blocks along the keel and `r` rows to port.

use super::*;

/// Positive rows are port, negative rows starboard.
const ROWS: std::ops::RangeInclusive<i32> = -2..=2;

/// How far along the keel row `r` runs, stern to bow, in blocks.
fn span(r: i32) -> (f32, f32) {
    match r.abs() {
        0 => (-4., 4.),
        1 => (-3.5, 2.5),
        _ => (-3., 2.),
    }
}

/// The cells of row `r` with their distance along the keel.
fn row(r: i32) -> impl Iterator<Item = (Hex, f32)> {
    let (lo, hi) = span(r);
    (-5..=5).map(move |q| ((q, r), q as f32 + r as f32 / 2.)).filter(move |&(_, x)| (lo..=hi).contains(&x))
}

impl PlaceBuilder<'_> {
    pub(super) fn build_wreck_v8(&mut self) {
        let k = self.ps.site.floor;
        let under = k < self.ctx.spec.sea_level;
        for r in ROWS {
            for (p, _) in row(r) {
                for dy in 1..=8 {
                    self.clear_fill(p, k + dy);
                }
                self.put(p, k - 2, SAND);
                self.put(p, k - 1, if r == 0 { PLANKS } else { SAND });
                self.put(p, k, PLANKS);
            }
        }
        self.build_hull_sides(k);
        self.build_ends(k, under);
        self.build_deck(k);
        self.build_mast(k);
        self.put_crate((-2, 0), k + 1);
        let h = splitmix(self.ctx.seed ^ self.tile((0, 0)) as u64);
        if h.is_multiple_of(2) {
            self.put_crate((2, 0), k + 1);
        }
    }

    /// The sides sweep up from midships toward bow and stern. The port
    /// side stands a block higher than the starboard side, which has heeled
    /// into the sand. Thin broken rib ends stick out above the planking,
    /// and one port plank is missing.
    fn build_hull_sides(&mut self, k: i32) {
        for (r, lower) in [(2, 0), (-2, 1)] {
            for (p, x) in row(r) {
                let sheer = 2 + (x.abs() / 2.).round() as i32 - lower;
                let height = if r > 0 && x == -1. { 1 } else { sheer };
                for dy in 1..=height {
                    self.put(p, k + dy, PLANKS);
                }
                if x == 0. || x == -2. {
                    self.put(p, k + sheer + 1, FENCE);
                }
            }
        }
        // Sand drifts up the starboard quarter and into the low half of the hold.
        for (p, x) in row(-3) {
            for dy in 1..=6 {
                self.clear_fill(p, k + dy);
            }
            self.put(p, k, SAND);
            if x < -1. {
                self.put(p, k + 1, SAND);
            }
        }
        for (p, _) in row(-1).filter(|&(_, x)| (-1.5..=0.5).contains(&x)) {
            self.put(p, k + 1, SAND);
        }
    }

    /// A tall plank stem makes the pointed bow; the bow sides close in on
    /// it. A flat transom closes the stern, with a lantern on the
    /// sternpost when the wreck lies above water.
    fn build_ends(&mut self, k: i32, under: bool) {
        for dy in 1..=5 {
            self.put((4, 0), k + dy, PLANKS);
        }
        self.put((4, 0), k + 6, FENCE);
        for dy in 1..=4 {
            self.put((3, 0), k + dy, PLANKS);
        }
        for p in [(2, 1), (3, -1)] {
            for dy in 1..=3 {
                self.put(p, k + dy, PLANKS);
            }
        }
        for p in [(-4, 0), (-4, 1), (-3, -1)] {
            for dy in 1..=4 {
                self.put(p, k + dy, PLANKS);
            }
        }
        self.put((-4, 0), k + 5, if under { FENCE } else { LANTERN });
    }

    /// Fore and stern decks with a wide gap midships over the hold. Most
    /// of the starboard deck has broken away.
    fn build_deck(&mut self, k: i32) {
        for r in [0, 1] {
            for (p, _) in row(r).filter(|&(_, x)| x <= -1.5 || (1. ..=2.5).contains(&x)) {
                self.put(p, k + 2, PLANKS);
            }
        }
        for (p, _) in row(-1).filter(|&(_, x)| x <= -2.5) {
            self.put(p, k + 2, PLANK_SLAB);
        }
        // The stern deck stands higher, with a short rail.
        for (p, _) in row(0).chain(row(1)).filter(|&(_, x)| x <= -2.5) {
            self.put(p, k + 3, PLANKS);
        }
        for p in [(-3, 1), (-2, 1)] {
            self.put(p, k + 4, FENCE);
        }
    }

    /// The mast rises from the keel through the gap in the deck, leans
    /// over to starboard and snaps; its top lies half buried in the sand.
    fn build_mast(&mut self, k: i32) {
        for dy in 1..=3 {
            self.put((0, 0), k + dy, PINE_LOG);
        }
        for dy in 4..=5 {
            self.put((1, -1), k + dy, PINE_LOG);
        }
        self.put((1, -2), k + 6, PINE_LOG);
        self.put((1, -2), k + 5, ROPE);
        // It sinks into the sand rather than resting on it, so nothing
        // stands on the beach the way a tree trunk would.
        for q in 0..=3 {
            self.put((q, -3), if q < 2 { k + 1 } else { k }, PINE_LOG);
        }
    }
}

impl PlaceBuilder<'_> {
    pub(super) fn build_wreck(&mut self) {
        let k = self.ps.site.floor;
        // A continuous rail follows the outside of the deck. Keep the
        // hold open above both crates, even on a submerged wreck.
        for r in ROWS {
            for (p, x) in row(r) {
                for dy in 1..=8 {
                    self.clear_fill(p, k + dy);
                }
                self.put(p, k - 2, SAND);
                self.put(p, k - 1, SAND);
                self.put(p, k, PLANKS);
                let rail = r.abs() == 2 || x <= -3.5 || x >= 2.5;
                if rail {
                    self.put(p, k + 1, PLANKS);
                    self.put(p, k + 2, if x >= 3. { PLANKS } else { PLANK_SLAB });
                } else if r != 0 || !(-2. ..=0.).contains(&x) {
                    self.put(p, k + 1, PLANKS);
                }
            }
        }
        self.put_crate((-2, 0), k + 1);
        if splitmix(self.ctx.seed ^ self.tile((0, 0)) as u64).is_multiple_of(2) {
            self.put_crate((2, 0), k + 2);
        }
        // A single narrow spar leans aft in two connected steps.
        for (q, dy) in [(1, 2), (1, 3), (0, 4), (0, 5), (-1, 6)] {
            if let Some(col) = self.column((q, 0))
                && let Some(cell) = col.get_mut((k + dy) as usize)
            {
                *cell = Voxel::new(FENCE, 1);
            }
        }
    }
}
