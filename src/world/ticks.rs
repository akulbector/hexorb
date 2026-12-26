use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

const BUDGET: usize = 16;

#[derive(Default)]
pub(super) struct Queue {
    pub(super) now: u64,
    due: BinaryHeap<Reverse<(u64, Cell)>>,
    pending: HashMap<Cell, u64>,
}

impl Queue {
    /// Take out the scheduled ticks of cells in `cells`, with their due ticks.
    pub(super) fn take_range(&mut self, cells: std::ops::Range<Cell>) -> Vec<(Cell, u64)> {
        let out: Vec<(Cell, u64)> = self.pending.iter().filter(|(c, _)| cells.contains(c)).map(|(&c, &d)| (c, d)).collect();
        for (c, _) in &out {
            self.pending.remove(c);
        }
        out
    }

    /// Put back ticks taken out by `take_range`.
    pub(super) fn restore(&mut self, ticks: Vec<(Cell, u64)>) {
        for (c, due) in ticks {
            self.pending.insert(c, due);
            self.due.push(Reverse((due, c)));
        }
    }
}

impl World {
    // Edits wake only the affected cells. A deadline also identifies a stale
    // entry after a block is dug and replaced before its first tick.
    pub(super) fn schedule(&mut self, i: Cell, v: Voxel) {
        let Some((delay, jitter, _)) = v.block().def().tick else {
            self.ticks.pending.remove(&i);
            if v.block() == AIR && self.cell_of(i).1 > 0 {
                let below = i - 1;
                let soil = self.voxel_at(below);
                if soil.block() == DIRT {
                    self.schedule(below, soil);
                }
            }
            return;
        };
        let roll = crate::noise::hash01(i as i64, self.ticks.now as i64, 71, self.seed);
        let due = self.ticks.now + u64::from(delay.max(1)) + (roll * jitter as f32) as u64;
        if self.ticks.pending.insert(i, due) != Some(due) {
            self.ticks.due.push(Reverse((due, i)));
        }
    }

    /// When cell `i`'s scheduled tick is due, if it has one.
    #[cfg(test)]
    pub fn tick_due(&self, i: Cell) -> Option<u64> {
        self.ticks.pending.get(&i).copied()
    }

    pub fn tick_blocks(&mut self, players: &[Vec3]) -> usize {
        self.ticks.now += 1;
        for n in 0..BUDGET {
            let Some(&Reverse((due, i))) = self.ticks.due.peek() else {
                return n;
            };
            if due > self.ticks.now {
                return n;
            }
            self.ticks.due.pop();
            if self.ticks.pending.get(&i) != Some(&due) {
                continue;
            }
            self.ticks.pending.remove(&i);
            let (t, k) = self.cell_of(i);
            let v = self.voxel(t, k);
            let Some((_, jitter, op)) = v.block().def().tick else {
                continue;
            };
            if jitter != 0
                && !players
                    .iter()
                    .any(|p| p.dot(self.grid.center(t)) > self.spec().angle(48.).cos())
            {
                self.schedule(i, v);
                continue;
            }
            match op {
                Tick::Moisture => self.moisture(t, k, v),
                Tick::Grow { home, aquatic, .. } => self.grow(t, k, v, home, aquatic),
                Tick::Tree(home) => self.sapling(t, k, v, home),
                Tick::Spread => {
                    if self.get(t, k + 1) != AIR {
                        continue;
                    }
                    if self
                        .grid
                        .neighbors(t)
                        .iter()
                        .any(|&u| self.get(u, k) == GRASS)
                    {
                        self.set_edit(t, k, GRASS);
                    } else {
                        self.schedule(i, v);
                    }
                }
            }
        }
        BUDGET
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_seed_and_step_produce_the_same_field() {
        let run = |seed| {
            let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), seed);
            let near = [w.grid.center(0)];
            for t in w.grid.ring(0, 4) {
                w.set_edit(t, 40, TILLED);
                w.set_edit(t, 41, GRAIN);
            }
            for _ in 0..900 {
                assert!(w.tick_blocks(&near) <= BUDGET);
            }
            w.edits
        };
        let a = run(9);
        assert_eq!(a, run(9));
        assert_ne!(a, run(10));
    }

    #[test]
    fn bounded_repeatable_deadlines_and_local_spread() {
        let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), 4);
        assert_eq!(w.tick_blocks(&[]), 0);
        let p = w.grid.center(0);
        let u = w.grid.neighbors(0)[0];
        w.set_edit(u, 40, GRASS);
        w.set_edit(0, 40, DIRT);
        let first = w.ticks.due.peek().copied();
        w.set_edit(0, 40, DIRT);
        assert_eq!(w.ticks.due.peek().copied(), first);
        for t in 1..100 {
            w.set_edit(t, 39, DIRT);
        }
        w.ticks.now = 1500;
        assert_eq!(w.tick_blocks(&[]), BUDGET);
        for _ in 0..10 {
            w.tick_blocks(&[]);
        }
        assert_eq!(w.get(0, 40), DIRT);
        for _ in 0..1300 {
            w.tick_blocks(&[p]);
        }
        assert_eq!(w.get(0, 40), GRASS);
    }
}
