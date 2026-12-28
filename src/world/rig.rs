//! Rigpoles stand on a solid block or on another rigpole. A rigplank is
//! held up by a rigpole beside it or under it, or by a rigplank beside it
//! that is nearer to a rigpole, up to `WALK_REACH` tiles from one; its
//! state is that distance. When what holds one up goes, it falls on its
//! next tick, `RIG_FALL_STEPS` steps later, and drops as an item. The
//! blocks it held then fall in turn, so a column falls from the bottom up.
use super::*;

fn is_pole(v: Voxel) -> bool {
    v.block().def().climb == Some(Climb::Pole)
}

impl World {
    /// How many tiles from a rigpole a rigplank at (t, k) would be, if
    /// something holds it up there.
    pub fn walk_reach(&self, t: u32, k: i32) -> Option<u8> {
        if !(1..self.spec().layers).contains(&k) {
            return None;
        }
        if is_pole(self.voxel(t, k - 1)) {
            return Some(1);
        }
        self.grid.neighbors(t).iter()
            .filter_map(|&n| {
                let v = self.voxel(n, k);
                if is_pole(v) { Some(1) } else if v.block().def().walkway { Some(v.state() + 1) } else { None }
            })
            .min()
            .filter(|&d| d <= WALK_REACH)
    }

    /// The tick of a rigpole or rigplank `v` at (t, k): it falls if
    /// nothing holds it up, and a rigplank takes its new distance.
    pub(super) fn rig_tick(&mut self, t: u32, k: i32, v: Voxel) {
        let held = if v.block().def().walkway { self.walk_reach(t, k) } else { self.holds_climb(t, k, Climb::Pole, 0).then_some(0) };
        match held {
            Some(s) if s == v.state() => {}
            Some(s) => {
                self.set_edit(t, k, Voxel::new(v.block(), s));
            }
            None => {
                if self.set_edit(t, k, AIR) {
                    self.detached.push((t, k, v));
                }
            }
        }
    }

    /// Wake the rigpoles and rigplanks that cell (t, k) may hold up after
    /// it changed: the ones above it and the rigplanks beside it.
    pub(super) fn wake_rig(&mut self, t: u32, k: i32) {
        let layers = self.spec().layers;
        let nb = self.grid.neighbors(t);
        for (u, j) in std::iter::once((t, k + 1)).chain(nb.iter().map(|&n| (n, k))) {
            if !(0..layers).contains(&j) || !self.is_loaded(u) {
                continue;
            }
            let v = self.voxel(u, j);
            let d = v.block().def();
            if d.walkway || (d.climb == Some(Climb::Pole) && (u, j) == (t, k + 1)) {
                self.schedule(self.cell_index(u, j), v);
            }
        }
    }

    /// Where a rigpole goes when a player holding one clicks the rigpole
    /// at `hit`: on top of the column it is in, if that cell is empty.
    pub fn pole_top(&self, hit: (u32, i32), placing: Block) -> Option<(u32, i32)> {
        if placing.def().climb != Some(Climb::Pole) || !is_pole(self.voxel(hit.0, hit.1)) {
            return None;
        }
        let mut k = hit.1 + 1;
        while k < self.spec().layers && is_pole(self.voxel(hit.0, k)) {
            k += 1;
        }
        (k < self.spec().layers && self.get(hit.0, k) == AIR).then_some((hit.0, k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{RIGPLANK, RIGPOLE};

    fn world() -> World {
        World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50)
    }

    fn run(w: &mut World, ticks: usize) {
        for _ in 0..ticks {
            w.tick_blocks(&[]);
        }
    }

    #[test]
    fn rigpoles_stack_on_the_ground_and_not_in_the_air() {
        let mut w = world();
        let t = 7;
        assert!(w.can_place(t, 51, Voxel::new(RIGPOLE, 0)));
        assert!(!w.can_place(t, 52, Voxel::new(RIGPOLE, 0)), "nothing holds it up");
        assert!(!w.can_place(t, 51, Voxel::new(RIGPOLE, 1)));
        w.set_edit(t, 51, RIGPOLE);
        assert!(w.can_place(t, 52, Voxel::new(RIGPOLE, 0)), "a rigpole stands on another");
        w.set_edit(t, 52, RIGPOLE);
        assert_eq!(w.pole_top((t, 51), RIGPOLE), Some((t, 53)), "clicking the column puts the next one on top");
        assert_eq!(w.pole_top((t, 51), RIGPLANK), None);
        run(&mut w, 30);
        assert_eq!((w.get(t, 51), w.get(t, 52)), (RIGPOLE, RIGPOLE), "a held column stands");
    }

    #[test]
    fn rigplanks_reach_four_tiles_from_a_rigpole() {
        let mut w = world();
        let pole = w.grid.locate(glam::Vec3::new(0.2, 0.8, 0.5).normalize());
        for k in 51..=53 {
            w.set_edit(pole, k, RIGPOLE);
        }
        // a line of tiles going away from the pole
        let mut line = vec![pole];
        while line.len() < 7 {
            let last = *line.last().unwrap();
            let next = w.grid.neighbors(last).into_iter()
                .filter(|&n| !line.contains(&n))
                .max_by(|&a, &b| {
                    let far = |x: u32| -w.grid.center(x).dot(w.grid.center(pole));
                    far(a).total_cmp(&far(b))
                })
                .unwrap();
            line.push(next);
        }
        assert_eq!(w.walk_reach(pole, 54), Some(1), "a rigplank rests on top of a rigpole");
        assert_eq!(w.walk_reach(line[1], 53), Some(1));
        assert_eq!(w.walk_reach(line[2], 53), None, "it must touch a rigpole or a rigplank");
        for (i, &t) in line[1..].iter().enumerate() {
            let d = (i + 1) as u8;
            let fits = w.can_place(t, 53, Voxel::new(RIGPLANK, d));
            assert_eq!(fits, d <= WALK_REACH, "rigplank {d} tiles out");
            if fits {
                w.set_edit(t, 53, Voxel::new(RIGPLANK, d));
            }
        }
        assert_eq!(w.walk_reach(line[5], 53), None, "five tiles out is too far");
        run(&mut w, 30);
        assert_eq!(w.get(line[4], 53), RIGPLANK, "four out stays up");
    }

    #[test]
    fn a_rig_falls_from_the_bottom_up_when_its_base_goes_and_drops_each_part() {
        let mut w = world();
        let t = w.grid.locate(glam::Vec3::new(-0.6, 0.3, 0.7).normalize());
        let side = w.grid.neighbors(t)[0];
        for k in 51..=55 {
            w.set_edit(t, k, RIGPOLE);
        }
        w.set_edit(side, 55, Voxel::new(RIGPLANK, 1));
        run(&mut w, 20);
        w.detached.clear();
        w.set_edit(t, 50, AIR);
        let mut fallen = Vec::new();
        for _ in 0..80 {
            w.tick_blocks(&[]);
            for &(u, j, v) in &w.detached {
                if !fallen.contains(&(u, j, v.block())) {
                    fallen.push((u, j, v.block()));
                }
            }
            if fallen.len() == 1 {
                assert_eq!(w.get(t, 52), RIGPOLE, "only the bottom rigpole has fallen yet");
            }
        }
        let poles: Vec<i32> = fallen.iter().filter(|f| f.2 == RIGPOLE).map(|f| f.1).collect();
        assert_eq!(poles, [51, 52, 53, 54, 55], "the column falls from the bottom up");
        assert!(fallen.contains(&(side, 55, RIGPLANK)), "the rigplank falls once its rigpole has gone");
        assert!((51..=55).all(|k| w.get(t, k) == AIR) && w.get(side, 55) == AIR);
    }
}
