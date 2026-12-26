//! Fixtures such as torches (`defs::blocks::Fixture`) stand on the block
//! below them or hang on the side of a block beside them, as their state
//! says, and go when that block goes.
use super::*;

impl World {
    /// The cell that holds up a fixture at (t, k) in `state`, if the state
    /// names a floor or a side this tile has.
    pub fn fixture_holder(&self, t: u32, k: i32, state: u8) -> Option<Cell> {
        let nb = self.grid.neighbors(t);
        let (t, k) = match state {
            _ if k < 1 || k >= self.spec().layers => return None,
            0 => (t, k - 1),
            s if (s as usize) <= nb.len() => (nb[s as usize - 1], k),
            _ => return None,
        };
        Some(self.cell_index(t, k))
    }

    fn holds(&self, t: u32, k: i32, state: u8) -> bool {
        self.fixture_holder(t, k, state).is_some_and(|i| self.voxel_at(i).block().is_solid())
    }

    /// True if `v` may be put in cell (t, k): a fixture needs a solid block
    /// to hold it, and other blocks are placed in state 0.
    pub fn can_place(&self, t: u32, k: i32, v: Voxel) -> bool {
        match v.block().def().fixture {
            Some(_) => self.holds(t, k, v.state()),
            None => v.state() == 0,
        }
    }

    /// The state of a fixture put in cell `at` while looking at block
    /// `hit`: on the side of `hit` if it is beside `at`, otherwise standing
    /// on the block below.
    pub fn fixture_state(&self, at: (u32, i32), hit: (u32, i32)) -> Option<u8> {
        let (t, k) = at;
        let side = self.grid.neighbors(t).iter().position(|&n| (n, k) == hit).map(|i| i as u8 + 1);
        side.into_iter().chain([0]).find(|&s| self.holds(t, k, s))
    }

    /// Take away the fixtures that cell (t, k) was holding up, after it
    /// stopped being solid.
    pub(super) fn drop_held_fixtures(&mut self, t: u32, k: i32) {
        let held = self.cell_index(t, k);
        let nb = self.grid.neighbors(t);
        let around = std::iter::once((t, k + 1)).chain(nb.iter().map(|&n| (n, k)));
        let mut gone = [None; 7];
        for (slot, (u, j)) in gone.iter_mut().zip(around) {
            let v = self.voxel(u, j);
            if v.block().def().fixture.is_some() && self.fixture_holder(u, j, v.state()) == Some(held) {
                *slot = Some((u, j));
            }
        }
        for (u, j) in gone.into_iter().flatten() {
            if self.set_raw(u, j, AIR) {
                self.record_change(self.cell_index(u, j), AIR.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{LANTERN, PITCH_TORCH};

    #[test]
    fn fixtures_stand_or_hang_where_a_block_holds_them_and_go_with_it() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = 7;
        let n = w.grid.neighbors(t)[2];
        w.set_edit(n, 51, STONE);
        // looking at the floor stands it up; looking at the stone hangs it on that side
        assert_eq!(w.fixture_state((t, 51), (t, 50)), Some(0));
        assert_eq!(w.fixture_state((t, 51), (n, 51)), Some(3));
        assert_eq!(w.fixture_state((t, 53), (t, 54)), None, "nothing holds it in the air");
        assert!(!w.can_place(t, 52, Voxel::new(PITCH_TORCH, 0)) && !w.can_place(t, 51, Voxel::new(STONE, 2)));
        assert!(Voxel::new(PITCH_TORCH, 7).known().is_none());
        w.set_edit(n, 52, STONE);
        w.set_edit(t, 51, Voxel::new(PITCH_TORCH, 3));
        w.set_edit(t, 52, Voxel::new(LANTERN, 3));
        w.set_edit(n, 53, Voxel::new(PITCH_TORCH, 0));
        w.set_edit(n, 51, AIR);
        assert_eq!((w.get(t, 51), w.get(t, 52), w.get(n, 53)), (AIR, LANTERN, PITCH_TORCH));
        w.set_edit(n, 52, AIR);
        assert_eq!((w.get(t, 52), w.get(n, 53)), (AIR, AIR));
        w.set_edit(t, 51, Voxel::new(PITCH_TORCH, 0));
        w.set_edit(t, 50, LEAVES);
        assert_eq!(w.get(t, 51), PITCH_TORCH, "leaves are solid enough");
        w.set_edit(t, 50, AIR);
        assert_eq!(w.get(t, 51), AIR);
    }
}
