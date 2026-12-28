//! Hexcanvases hang on the side of a solid block like a frame. A tall
//! one fills two cells of a column; the two cells always show the same
//! picture, and when one goes the other goes with it, so breaking it
//! gives back one hexcanvas.
use super::*;

/// The other half of tall canvas cell `v` at layer `k`: its layer and voxel.
fn partner(v: Voxel, k: i32) -> (i32, Voxel) {
    let s = v.state();
    let upper = canvas_upper(s);
    (if upper { k - 1 } else { k + 1 }, Voxel::new(TALL_HEXCANVAS, canvas_state(canvas_side(s), canvas_picture(s), !upper)))
}

impl World {
    /// True if canvas cell `v` may be put at (t, k). A tall canvas is put
    /// by its lower cell, and needs the cell above free and the same wall
    /// there.
    pub(super) fn canvas_fits(&self, t: u32, k: i32, v: Voxel) -> bool {
        let (height, s) = (v.block().def().canvas, v.state());
        if !canvas_accepts(height, s) || !self.holds(t, k, canvas_side(s)) {
            return false;
        }
        height == 1 || (!canvas_upper(s) && self.get(t, k + 1) == AIR && self.holds(t, k + 1, canvas_side(s)))
    }

    /// The canvas a player puts in cell `at` while looking at the wall
    /// block `hit` beside it: a picture chosen by `roll` from those that
    /// fit, tall ones only where the wall and the free space go up two
    /// cells. None if `hit` is not a wall beside `at`.
    pub fn canvas_for(&self, at: (u32, i32), hit: (u32, i32), roll: u32) -> Option<Voxel> {
        let (t, k) = at;
        let side = self.grid.neighbors(t).iter().position(|&n| (n, k) == hit)? as u8 + 1;
        let fits = |b: Block, picture: u8| {
            let v = Voxel::new(b, canvas_state(side, picture, false));
            self.canvas_fits(t, k, v).then_some(v)
        };
        let choices: Vec<Voxel> = [HEXCANVAS, TALL_HEXCANVAS].into_iter()
            .flat_map(|b| (0..CANVAS_PICTURES).filter_map(move |p| fits(b, p)))
            .collect();
        (!choices.is_empty()).then(|| choices[roll as usize % choices.len()])
    }

    /// The canvas at (t, k) showing the next picture of its size.
    pub fn canvas_cycled(&self, t: u32, k: i32) -> Option<Voxel> {
        let v = self.voxel(t, k);
        let s = v.state();
        (v.block().def().canvas > 0).then(|| Voxel::new(v.block(), canvas_state(canvas_side(s), canvas_picture(s) + 1, canvas_upper(s))))
    }

    /// Keep the two cells of a tall canvas alike after cell (t, k) went
    /// from `old` to `new`: write the other half to match, or take it away
    /// with this one.
    pub(super) fn match_canvas_half(&mut self, t: u32, k: i32, old: Voxel, new: Voxel) {
        let tall = |v: Voxel| v.block() == TALL_HEXCANVAS;
        let this = if tall(new) { new } else if tall(old) { old } else { return };
        let (j, mate) = partner(this, k);
        let want = if tall(new) { mate } else { AIR.into() };
        let cur = self.voxel(t, j);
        let ours = tall(cur) && canvas_upper(cur.state()) != canvas_upper(this.state());
        if cur != want && (ours || (cur.block() == AIR && tall(want))) && self.set_raw(t, j, want) {
            self.record_change(self.cell_index(t, j), want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat world with a stone wall two cells high beside tile `t` and a
    /// wall one cell high beside tile `u`; returns the wall tiles.
    fn walls(w: &mut World, t: u32, u: u32) -> (u32, u32) {
        let (wt, wu) = (w.grid.neighbors(t)[0], w.grid.neighbors(u)[0]);
        for k in 51..=52 {
            w.set_edit(wt, k, STONE);
        }
        w.set_edit(wu, 51, STONE);
        (wt, wu)
    }

    #[test]
    fn a_canvas_takes_a_size_that_fits_and_cycles_its_pictures() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let (t, u) = (20, 80);
        let (wt, wu) = walls(&mut w, t, u);
        let picks = |w: &World, at: (u32, i32), hit| (0..16).filter_map(|r| w.canvas_for(at, hit, r)).collect::<Vec<_>>();
        let low = picks(&w, (u, 51), (wu, 51));
        assert!(low.iter().all(|v| v.block() == HEXCANVAS), "a wall one cell high takes only small pictures");
        assert_eq!(low.iter().map(|v| canvas_picture(v.state())).collect::<std::collections::HashSet<_>>().len(), 4);
        let high = picks(&w, (t, 51), (wt, 51));
        assert!(high.iter().any(|v| v.block() == TALL_HEXCANVAS) && high.iter().any(|v| v.block() == HEXCANVAS));
        assert_eq!(w.canvas_for((t, 51), (t, 50), 0), None, "a canvas hangs on a wall, not the floor");
        // a tall canvas fills both cells with one picture, and cycling keeps them together
        let tall = *high.iter().find(|v| v.block() == TALL_HEXCANVAS).unwrap();
        w.set_edit(t, 51, tall);
        let top = w.voxel(t, 52);
        assert_eq!(top.block(), TALL_HEXCANVAS);
        assert!(canvas_upper(top.state()) && canvas_picture(top.state()) == canvas_picture(tall.state()));
        let mut seen = vec![canvas_picture(tall.state())];
        for _ in 0..4 {
            let next = w.canvas_cycled(t, 52).unwrap();
            w.set_edit(t, 52, next);
            assert_eq!(canvas_picture(w.voxel(t, 51).state()), canvas_picture(next.state()), "the lower half follows");
            seen.push(canvas_picture(next.state()));
        }
        assert_eq!(seen[4], seen[0], "four pictures, then round again");
        assert_eq!(seen[..4].iter().collect::<std::collections::HashSet<_>>().len(), 4);
        // taking the wall from under one half drops it and takes the other
        w.detached.clear();
        w.set_edit(wt, 52, AIR);
        assert_eq!((w.get(t, 51), w.get(t, 52)), (AIR, AIR));
        assert_eq!(w.detached.len(), 1, "one hexcanvas drops");
        // breaking a half by hand takes the other half too
        w.set_edit(wt, 52, STONE);
        w.set_edit(t, 51, tall);
        w.set_edit(t, 51, AIR);
        assert_eq!(w.get(t, 52), AIR);
    }
}
