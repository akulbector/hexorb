//! Fixtures such as torches (`defs::blocks::Fixture`) stand on the block
//! below them or hang on the side of a block beside them, as their state
//! says, and go when that block goes. Lanterns and hangchains also hang
//! from the block or hangchain above.
use super::*;

/// What a tile of combwicks `cur` becomes when a player puts block
/// `placing` on it: one more combwick, lit or not as it was, if it has
/// fewer than four.
pub fn candle_added(cur: Voxel, placing: Block) -> Option<Voxel> {
    let candle = |b: Block| b.def().decor == Some(Decor::Candle);
    (candle(cur.block()) && candle(placing) && candles(cur.state()) < MAX_CANDLES).then(|| Voxel::new(cur.block(), cur.state() + 1))
}

/// What a tile of combwicks `cur` becomes when a player right-clicks it
/// holding `held`: a cinder or a pitch torch lights it and an empty hand
/// puts it out.
pub fn candle_lit_by(cur: Voxel, held: crate::defs::items::Item) -> Option<Voxel> {
    use crate::defs::items::{CINDER, NOTHING, PITCH_TORCH};
    match cur.block() {
        COMBWICK if held == CINDER || held == PITCH_TORCH => Some(Voxel::new(COMBWICK_LIT, cur.state())),
        COMBWICK_LIT if held == NOTHING => Some(Voxel::new(COMBWICK, cur.state())),
        _ => None,
    }
}

impl World {
    /// The cell that holds up a fixture at (t, k) in `state`, if the state
    /// names a floor or a side this tile has.
    pub fn fixture_holder(&self, t: u32, k: i32, state: u8) -> Option<Cell> {
        let nb = self.grid.neighbors(t);
        let (t, k) = match state {
            _ if k < 1 || k >= self.spec().layers => return None,
            0 | 7..=12 => (t, k - 1),
            HANG if k + 1 < self.spec().layers => (t, k + 1),
            s if (s as usize) <= nb.len() => (nb[s as usize - 1], k),
            _ => return None,
        };
        Some(self.cell_index(t, k))
    }

    pub(super) fn holds(&self, t: u32, k: i32, state: u8) -> bool {
        if state == HANG {
            return self.hangs_under(t, k);
        }
        self.fixture_holder(t, k, state).is_some_and(|i| self.voxel_at(i).block().is_solid())
    }

    /// True if a solid block or a hangchain above (t, k) can hold up a
    /// hangchain or a hanging lantern.
    pub fn hangs_under(&self, t: u32, k: i32) -> bool {
        (1..self.spec().layers - 1).contains(&k) && {
            let b = self.get(t, k + 1);
            b.is_solid() || b.def().decor == Some(Decor::Chain)
        }
    }

    /// True if a climbable block of `kind` in `state` has support at (t, k).
    pub fn holds_climb(&self, t: u32, k: i32, kind: Climb, state: u8) -> bool {
        if !(1..self.spec().layers).contains(&k) {
            return false;
        }
        let nb = self.grid.neighbors(t);
        let side_solid = |s: u8| s >= 1 && (s as usize) <= nb.len() && self.get(nb[s as usize - 1], k).is_solid();
        match kind {
            Climb::Wall => side_solid(state),
            Climb::Hang => {
                if state as usize > nb.len() {
                    return false;
                }
                let above = k + 1 < self.spec().layers && {
                    let b = self.get(t, k + 1);
                    b.is_solid() || b.def().climb == Some(Climb::Hang)
                };
                if state == 0 {
                    above
                } else {
                    side_solid(state) || above
                }
            }
            Climb::Pole => state == 0 && {
                let below = self.get(t, k - 1);
                below.is_solid() || below.def().climb == Some(Climb::Pole)
            },
        }
    }

    /// True if `v` may be put in cell (t, k): fixtures, climbables, marker
    /// posts and signal parts that are not solid need a supporting block, slabs accept states 0..=2, steps accept
    /// 0..sides, and other blocks are placed in state 0.
    pub fn can_place(&self, t: u32, k: i32, v: Voxel) -> bool {
        if let Some(f) = v.block().def().fixture {
            let hang = f.hangs && v.state() == HANG;
            (v.state() <= 6 || hang || (v.block() == SIGN && v.state() as usize <= 6 + self.grid.sides(t))) && self.holds(t, k, v.state())
        } else if let Some(decor) = v.block().def().decor {
            match decor {
                Decor::Chain => v.state() == 0 && self.hangs_under(t, k),
                Decor::Rug => v.state() == 0 && k >= 1 && self.get(t, k - 1).is_solid(),
                Decor::Candle => v.state() < MAX_CANDLES && k >= 1 && self.get(t, k - 1).is_solid(),
            }
        } else if let Some(kind) = v.block().def().climb {
            self.holds_climb(t, k, kind, v.state())
        } else if v.block().def().walkway {
            v.state() >= 1 && self.walk_reach(t, k) == Some(v.state())
        } else if v.block().def().canvas > 0 {
            self.canvas_fits(t, k, v)
        } else if v.block().def().display == Some(Display::Frame) {
            let side = frame_side(v.state());
            v.state() == frame_state(side, 0) && (side as usize) <= self.grid.sides(t) && self.holds(t, k, side)
        } else if v.block().def().display == Some(Display::Stand) {
            (v.state() as usize) < self.grid.sides(t)
        } else if v.block().def().display == Some(Display::Pot) {
            v.state() == 0 && k >= 1 && self.get(t, k - 1).is_solid()
        } else if v.block().def().marker {
            v.state() < MARKER_COLORS.len() as u8 && k >= 1 && self.get(t, k - 1).is_solid()
        } else if v.block().def().signal.is_some() {
            v.block().is_solid() || (k >= 1 && self.get(t, k - 1).is_solid())
        } else {
            match v.block().def().shape {
                Shape::Half => v.state() <= 2,
                Shape::Step | Shape::Pane => (v.state() as usize) < self.grid.sides(t),
                Shape::Full | Shape::Hatch => v.state() == 0,
            }
        }
    }

    /// Which edge of tile `t` faces closest to direction `toward`, used to aim
    /// a step's low front tread toward the player who places it.
    pub fn facing_edge(&self, t: u32, toward: Vec3) -> u8 {
        let geo = self.grid.tile(t);
        let n = geo.sides as usize;
        let up = geo.center;
        let dir = (toward - up).normalize_or_zero();
        (0..n)
            .max_by(|&a, &b| {
                let mid = |i: usize| ((geo.corners[i] + geo.corners[(i + 1) % n]) * 0.5 - up).normalize_or_zero();
                mid(a).dot(dir).total_cmp(&mid(b).dot(dir))
            })
            .unwrap_or(0) as u8
    }

    /// The state of a climbable block placed in cell `at` while looking at
    /// `hit`: wall ladders attach to the aimed side (or extend an adjacent
    /// ladder along the same wall); hanging ropes attach to a ceiling, rope
    /// above, or cliff-side lip.
    pub fn climb_state(&self, at: (u32, i32), hit: (u32, i32), kind: Climb) -> Option<u8> {
        let (t, k) = at;
        let nb = self.grid.neighbors(t);
        let side = nb.iter().position(|&n| (n, k) == hit).map(|i| i as u8 + 1);
        match kind {
            Climb::Wall => {
                let inherit = (hit.0 == t && (hit.1 == k - 1 || hit.1 == k + 1))
                    .then(|| self.voxel(hit.0, hit.1))
                    .filter(|v| v.block().def().climb == Some(Climb::Wall))
                    .map(Voxel::state);
                side.into_iter()
                    .chain(inherit)
                    .chain(1..=nb.len() as u8)
                    .find(|&s| self.holds_climb(t, k, Climb::Wall, s))
            }
            Climb::Hang => {
                let above = (hit == (t, k + 1)).then_some(0u8);
                let inherit = (hit == (t, k + 1))
                    .then(|| self.voxel(hit.0, hit.1))
                    .filter(|v| v.block().def().climb == Some(Climb::Hang))
                    .map(Voxel::state);
                inherit
                    .into_iter()
                    .chain(side)
                    .chain(above)
                    .chain([0u8])
                    .chain(1..=nb.len() as u8)
                    .find(|&s| self.holds_climb(t, k, Climb::Hang, s))
            }
            Climb::Pole => self.holds_climb(t, k, Climb::Pole, 0).then_some(0),
        }
    }

    /// The state of a frame put in cell `at` while looking at block `hit`:
    /// on the side of `hit` if it is a solid block beside `at`.
    pub fn frame_state_at(&self, at: (u32, i32), hit: (u32, i32)) -> Option<u8> {
        let (t, k) = at;
        let side = self.grid.neighbors(t).iter().position(|&n| (n, k) == hit)? as u8 + 1;
        self.holds(t, k, side).then_some(frame_state(side, 0))
    }

    /// The state of a fixture put in cell `at` while looking at block
    /// `hit`: on the side of `hit` if it is beside `at`, otherwise standing
    /// on the block below. One that `hangs` hangs from `hit` when it is
    /// above, and hangs when nothing else holds it.
    pub fn fixture_state(&self, at: (u32, i32), hit: (u32, i32), hangs: bool) -> Option<u8> {
        let (t, k) = at;
        let side = self.grid.neighbors(t).iter().position(|&n| (n, k) == hit).map(|i| i as u8 + 1);
        let above = (hangs && hit == (t, k + 1)).then_some(HANG);
        above.into_iter().chain(side).chain([0]).chain(hangs.then_some(HANG)).find(|&s| self.holds(t, k, s))
    }

    /// The edge of tile `t` whose sheerpane state puts the pane most nearly
    /// across direction `toward`, so a placed pane faces the player.
    pub fn pane_edge(&self, t: u32, toward: Vec3) -> u8 {
        let geo = self.grid.tile(t);
        let n = geo.sides as usize;
        let up = geo.center;
        let dir = (toward - up * toward.dot(up)).normalize_or_zero();
        (0..n)
            .min_by(|&a, &b| {
                let mid = |i: usize| ((geo.corners[i] + geo.corners[(i + 1) % n]) * 0.5 - up).normalize_or_zero();
                mid(a).dot(dir).abs().total_cmp(&mid(b).dot(dir).abs())
            })
            .unwrap_or(0) as u8
    }

    /// Take away the fixtures, climbables, posts and signal parts that cell
    /// (t, k) was holding up, after it stopped being solid (or after a
    /// hanging rope above broke).
    pub(super) fn drop_held_fixtures(&mut self, t: u32, k: i32) {
        let held = self.cell_index(t, k);
        let nb = self.grid.neighbors(t);
        let around = std::iter::once((t, k + 1)).chain(nb.iter().map(|&n| (n, k)));
        let mut gone = [None; 7];
        for (slot, (u, j)) in gone.iter_mut().zip(around) {
            let v = self.voxel(u, j);
            let drop_fix = v.block().def().fixture.is_some() && self.fixture_holder(u, j, v.state()) == Some(held);
            let drop_frame = v.block().def().display == Some(Display::Frame) && self.fixture_holder(u, j, frame_side(v.state())) == Some(held);
            // rigpoles fall on their own tick instead (`world::rig`)
            let drop_climb = v.block().def().climb.is_some_and(|c| c != Climb::Pole && !self.holds_climb(u, j, c, v.state()));
            let drop_canvas = v.block().def().canvas > 0 && self.fixture_holder(u, j, canvas_side(v.state())) == Some(held);
            let stands = v.block().def().marker
                || v.block().def().decor.is_some_and(Decor::stands)
                || v.block().def().display == Some(Display::Pot)
                || (v.block().def().signal.is_some() && !v.block().is_solid());
            let drop_marker = stands && (u, j) == (t, k + 1);
            if drop_fix || drop_frame || drop_climb || drop_canvas || drop_marker {
                *slot = Some((u, j, v));
            }
        }
        for (u, j, v) in gone.into_iter().flatten() {
            if self.set_raw(u, j, AIR) {
                self.record_change(self.cell_index(u, j), AIR.into());
                self.detached.push((u, j, v));
                self.match_canvas_half(u, j, v, AIR.into());
            }
        }
        // Hangchains and lanterns hanging below go, and whatever hangs from them.
        let mut j = k - 1;
        while j >= 1 {
            let v = self.voxel(t, j);
            let d = v.block().def();
            let hanging = d.decor == Some(Decor::Chain) || (d.fixture.is_some() && v.state() == HANG);
            if !hanging || self.hangs_under(t, j) {
                break;
            }
            if self.set_raw(t, j, AIR) {
                self.record_change(self.cell_index(t, j), AIR.into());
                self.detached.push((t, j, v));
            }
            j -= 1;
        }
        // Cascade downward for hanging ropes whose support above vanished.
        for col in std::iter::once(t).chain(nb.iter().copied()) {
            let mut j = k - 1;
            while j >= 1 {
                let v = self.voxel(col, j);
                if v.block().def().climb == Some(Climb::Hang) && !self.holds_climb(col, j, Climb::Hang, v.state()) {
                    if self.set_raw(col, j, AIR) {
                        self.record_change(self.cell_index(col, j), AIR.into());
                        self.detached.push((col, j, v));
                    }
                    j -= 1;
                } else {
                    break;
                }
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
        assert_eq!(w.fixture_state((t, 51), (t, 50), false), Some(0));
        assert_eq!(w.fixture_state((t, 51), (n, 51), false), Some(3));
        assert_eq!(w.fixture_state((t, 53), (t, 54), false), None, "nothing holds it in the air");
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

    #[test]
    fn ladders_attach_to_hex_and_pentagon_walls_and_ropes_cascade_down() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50);
        // Find one pentagon tile (5 sides) and one hexagon tile (6 sides).
        let pent = w.tiles().find(|&t| w.grid.sides(t) == 5).unwrap();
        let hex = w.tiles().find(|&t| w.grid.sides(t) == 6).unwrap();
        for t in [pent, hex] {
            let n = w.grid.sides(t);
            let last_nb = w.grid.neighbors(t)[n - 1];
            w.set_edit(last_nb, 51, STONE);
            assert_eq!(w.climb_state((t, 51), (last_nb, 51), Climb::Wall), Some(n as u8));
            assert!(w.can_place(t, 51, Voxel::new(LADDER, n as u8)));
            assert!(!w.can_place(t, 51, Voxel::new(LADDER, n as u8 + 1)));
            assert!(!w.can_place(t, 51, Voxel::new(LADDER, 0)));
            w.set_edit(t, 51, Voxel::new(LADDER, n as u8));
            w.set_edit(last_nb, 51, AIR);
            assert_eq!(w.get(t, 51), AIR, "ladder detaches when wall goes");
        }
        // Hanging rope anchors under a ceiling block and cascades down when broken.
        w.set_edit(hex, 56, STONE);
        assert_eq!(w.climb_state((hex, 55), (hex, 56), Climb::Hang), Some(0));
        w.set_edit(hex, 55, Voxel::new(ROPE, 0));
        assert!(w.can_place(hex, 54, Voxel::new(ROPE, 0)));
        w.set_edit(hex, 54, Voxel::new(ROPE, 0));
        w.set_edit(hex, 53, Voxel::new(ROPE, 0));
        w.set_edit(hex, 56, AIR);
        assert_eq!((w.get(hex, 55), w.get(hex, 54), w.get(hex, 53)), (AIR, AIR, AIR));
    }

    #[test]
    fn lanterns_hang_from_ceilings_and_hangchains_and_fall_with_them() {
        use crate::world::{HANGCHAIN, LANTERN, PITCH_TORCH};
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = 9;
        assert_eq!(w.fixture_state((t, 51), (t, 50), true), Some(0), "a lantern still stands on the floor");
        assert!(!w.can_place(t, 53, Voxel::new(HANGCHAIN, 0)), "nothing above to hang from");
        w.set_edit(t, 56, STONE);
        assert!(w.can_place(t, 55, Voxel::new(HANGCHAIN, 0)));
        w.set_edit(t, 55, HANGCHAIN);
        assert!(w.can_place(t, 54, Voxel::new(HANGCHAIN, 0)), "a hangchain hangs from another");
        w.set_edit(t, 54, HANGCHAIN);
        // looking up at the hangchain hangs the lantern from it; a torch cannot hang
        assert_eq!(w.fixture_state((t, 53), (t, 54), true), Some(HANG));
        assert_eq!(w.fixture_state((t, 53), (t, 54), false), None);
        assert!(!w.can_place(t, 53, Voxel::new(PITCH_TORCH, HANG)));
        assert!(Voxel::new(LANTERN, HANG).known().is_some() && Voxel::new(PITCH_TORCH, HANG).known().is_none());
        w.set_edit(t, 53, Voxel::new(LANTERN, HANG));
        // breaking the upper hangchain drops the lower one and the lantern
        w.detached.clear();
        w.set_edit(t, 55, AIR);
        assert_eq!((w.get(t, 54), w.get(t, 53)), (AIR, AIR));
        let gone: Vec<Block> = w.detached.iter().map(|d| d.2.block()).collect();
        assert_eq!(gone, [HANGCHAIN, LANTERN]);
        // a lantern under a ceiling goes when the ceiling goes
        w.set_edit(t, 55, Voxel::new(LANTERN, HANG));
        w.set_edit(t, 56, AIR);
        assert_eq!(w.get(t, 55), AIR);
    }

    #[test]
    fn combwicks_join_up_to_four_and_light_and_go_out_by_hand() {
        use crate::defs::items::{CINDER, NOTHING, PITCH_TORCH};
        use crate::world::{COMBWICK, COMBWICK_LIT, ROSE_FLOORWEAVE};
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = 11;
        assert!(w.can_place(t, 51, Voxel::new(COMBWICK_LIT, 0)) && !w.can_place(t, 52, Voxel::new(COMBWICK_LIT, 0)));
        let mut v = Voxel::new(COMBWICK_LIT, 0);
        let mut counts = vec![candles(v.state())];
        while let Some(more) = candle_added(v, COMBWICK_LIT) {
            v = more;
            counts.push(candles(v.state()));
        }
        assert_eq!(counts, [1, 2, 3, 4]);
        assert!(Voxel::new(COMBWICK, MAX_CANDLES).known().is_none());
        assert_eq!(candle_added(Voxel::new(COMBWICK, 1), COMBWICK_LIT), Some(Voxel::new(COMBWICK, 2)), "an unlit tile stays unlit");
        assert_eq!(candle_added(STONE.into(), COMBWICK_LIT), None);
        assert_eq!(candle_lit_by(v, NOTHING), Some(Voxel::new(COMBWICK, 3)));
        assert_eq!(candle_lit_by(Voxel::new(COMBWICK, 3), CINDER), Some(v));
        assert_eq!(candle_lit_by(Voxel::new(COMBWICK, 3), PITCH_TORCH), Some(v));
        assert_eq!((candle_lit_by(v, CINDER), candle_lit_by(Voxel::new(COMBWICK, 0), NOTHING)), (None, None));
        assert_eq!((drop_count(COMBWICK_LIT, 3), drop_count(COMBWICK, 0)), (4, 1));
        // combwicks and floorweaves go with the floor under them
        w.set_edit(t, 51, v);
        let u = w.grid.neighbors(t)[0];
        w.set_edit(u, 51, ROSE_FLOORWEAVE);
        w.set_edit(t, 50, AIR);
        w.set_edit(u, 50, AIR);
        assert_eq!((w.get(t, 51), w.get(u, 51)), (AIR, AIR));
    }
}
