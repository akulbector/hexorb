use super::*;
use crate::defs::blocks::BLOCKS_LIGHT;
use std::{cmp::Reverse, collections::{BTreeMap, BinaryHeap}};

/// Blocks that a direct lightning strike can briefly ignite.
pub(crate) fn is_flammable(b: Block) -> bool {
    matches!(
        b,
        LOG
            | PINE_LOG
            | SCRUB_LOG
            | PLANKS
            | PLANK_SLAB
            | FENCE
            | GATE
            | LEAVES
            | PINE_NEEDLES
            | FEN_LEAVES
            | SCRUB_LEAVES
            | KELP_BUNDLE
    )
}

const BUDGET: usize = 16;

#[derive(Default)]
pub(super) struct Queue {
    pub(super) now: u64,
    due: BinaryHeap<Reverse<(u64, Cell)>>,
    pending: BTreeMap<Cell, u64>,
}

impl Queue {
    /// Take out the scheduled ticks of cells in `cells`, with their due ticks.
    pub(super) fn take_range(&mut self, cells: std::ops::Range<Cell>) -> Vec<(Cell, u64)> {
        let out: Vec<(Cell, u64)> = self.pending.range(cells).map(|(&c, &d)| (c, d)).collect();
        for &(c, _) in &out {
            self.pending.remove(&c);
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
        self.wake_soil_below(i, v.block());
        let Some((delay, jitter, _)) = v.block().def().tick else {
            self.ticks.pending.remove(&i);
            return;
        };
        let roll = crate::noise::hash01(i as i64, self.ticks.now as i64, 71, self.seed);
        let due = self.ticks.now + u64::from(delay.max(1)) + (roll * jitter as f32) as u64;
        if self.ticks.pending.insert(i, due) != Some(due) {
            self.ticks.due.push(Reverse((due, i)));
        }
    }

    /// Opening the cell above dirt lets grass spread onto it, and covering
    /// grass with a block that stops light makes it die.
    fn wake_soil_below(&mut self, i: Cell, b: Block) {
        if self.cell_of(i).1 == 0 {
            return;
        }
        let below = i - 1;
        let soil = self.voxel_at(below);
        let wakes = match soil.block() {
            DIRT => b == AIR,
            GRASS => b.def().dim >= BLOCKS_LIGHT,
            _ => false,
        };
        if wakes {
            self.schedule(below, soil);
        }
    }

    /// Wake any living coral adjacent to `(t, k)` when water is removed.
    pub(crate) fn wake_coral_around(&mut self, t: u32, k: i32) {
        let layers = self.spec().layers;
        for (nt, nk) in [(t, k + 1), (t, k - 1)]
            .into_iter()
            .chain(self.grid.neighbors(t).into_iter().map(|n| (n, k)))
        {
            if !(0..layers).contains(&nk) || !self.is_loaded(nt) {
                continue;
            }
            let v = self.voxel(nt, nk);
            if matches!(v.block().def().tick, Some((_, _, Tick::CoralDry(_)))) {
                self.schedule(self.cell_index(nt, nk), v);
            }
        }
    }

    /// Natural growths start ticking only when someone explores their cave.
    pub fn wake_cavern(&mut self, t: u32, feet: i32) -> Option<Vec3> {
        let mut drip = None;
        for y in (feet-3).max(2)..=(feet+7).min(self.spec().layers-2) {
            let v = self.voxel(t,y);
            if matches!(v.block().def().tick, Some((_,_,Tick::Cave))) {
                let i = self.cell_index(t,y);
                if !self.ticks.pending.contains_key(&i) { self.schedule(i,v); }
                if v.block() == ROOF_FANG && self.get(t,y-1) == AIR {
                    drip = Some(self.grid.center(t) * self.spec().radius(y as f32));
                }
            }
        }
        drip
    }

    /// When cell i's scheduled tick is due, if it has one.
    #[cfg(test)]
    pub fn tick_due(&self, i: Cell) -> Option<u64> {
        self.ticks.pending.get(&i).copied()
    }

    #[cfg(test)]
    pub fn tick_blocks(&mut self, players: &[Vec3]) -> usize {
        self.tick_blocks_checked(players, true, |_, _, _| true)
    }

    pub fn tick_blocks_checked(&mut self, players: &[Vec3], fire_spread: bool, mut sapling_clear: impl FnMut(&World, u32, i32) -> bool) -> usize {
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
                Tick::Cave => self.grow_cavern(t, k, v.block()),
                Tick::Moisture => self.moisture(t, k, v),
                Tick::Grow { home, aquatic, .. } => self.grow(t, k, v, home, aquatic),
                Tick::Tree(_) => {
                    if sapling_clear(self, t, k) {
                        self.sapling(t, k, v);
                    } else {
                        self.schedule(i, v);
                    }
                }
                Tick::Compost => self.ripen(t, k, v),
                Tick::Rig => self.rig_tick(t, k, v),
                Tick::Burnout(to) => {
                    // Only the original lightning fire can jump to nearby wood.
                    if fire_spread && v.block()==SPARK_FIRE && v.state()==0 && k>0 {
                        for n in self.grid.neighbors(t) {
                            if self.is_loaded(n) && self.get(n,k)==AIR && is_flammable(self.get(n,k-1)) {
                                self.set_edit(n,k,Voxel::new(SPARK_FIRE,1));
                            }
                        }
                    }
                    self.set_edit(t, k, to);
                }
                Tick::CoralDry(dead) => {
                    if !self.touches_water(t, k) {
                        self.set_edit(t, k, dead);
                    }
                }
                Tick::Smother => {
                    if self.get(t, k + 1).def().dim >= BLOCKS_LIGHT {
                        self.set_edit(t, k, DIRT);
                    }
                }
                Tick::Spread => {
                    if self.get(t, k + 1) != AIR {
                        continue;
                    }
                    if self.lit(t, k + 1)
                        && self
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
    fn only_the_first_flame_spreads_and_only_when_allowed() {
        for spread in [false,true] {
            let mut w=World::flat(Grid::new(PlanetSpec::new(40)),40);
            let t=w.grid.locate(Vec3::Y);
            let n=w.grid.neighbors(t).into_iter().next().unwrap();
            w.set_edit(n,40,PLANKS);
            w.set_edit(t,41,SPARK_FIRE);
            let due=w.tick_due(w.cell_index(t,41)).unwrap();
            for _ in 0..due { w.tick_blocks_checked(&[Vec3::Y],spread,|_,_,_|true); }
            assert_eq!(w.get(t,41),AIR);
            assert_eq!(w.get(n,41)==SPARK_FIRE,spread);
            w.set_edit(t,40,PLANKS);
            for _ in 0..160 { w.tick_blocks(&[Vec3::Y]); }
            assert_eq!(w.get(t,41),AIR);
            assert_eq!(w.get(n,41),AIR);
        }
    }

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

    #[test]
    fn grass_needs_light_to_spread_and_dies_under_a_block() {
        let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), 4);
        w.relight();
        let near = [w.grid.center(0)];
        let u = w.grid.neighbors(0)[0];
        w.set_edit(u, 40, GRASS);
        w.set_edit(0, 40, DIRT);
        let roof = w.grid.ring(0, 8);
        let cover = |w: &mut World, b| {
            for &t in &roof {
                w.set_edit(t, 42, b);
            }
            w.settle_light();
        };
        cover(&mut w, STONE);
        assert!(!w.lit(0, 41));
        for _ in 0..3000 {
            w.tick_blocks(&near);
        }
        assert_eq!(w.get(0, 40), DIRT, "no grass in the dark");
        cover(&mut w, AIR);
        for _ in 0..3000 {
            w.tick_blocks(&near);
        }
        assert_eq!(w.get(0, 40), GRASS);
        // leaves let enough light through, stone does not
        w.set_edit(u, 41, LEAVES);
        w.set_edit(0, 41, STONE);
        for _ in 0..200 {
            w.tick_blocks(&near);
        }
        assert_eq!((w.get(u, 40), w.get(0, 40)), (GRASS, DIRT));
    }

    #[test]
    fn take_range_extracts_only_requested_cells_and_restores() {
        let mut q = Queue::default();
        for c in [5u64, 10, 15, 25, 30] {
            q.pending.insert(c, c * 10);
        }
        let taken = q.take_range(10..26);
        assert_eq!(taken, vec![(10, 100), (15, 150), (25, 250)]);
        assert_eq!(q.pending.len(), 2);
        assert!(q.pending.contains_key(&5) && q.pending.contains_key(&30));
        assert!(q.take_range(100..200).is_empty());
        q.restore(taken);
        assert_eq!(q.pending.len(), 5);
        assert_eq!(q.pending.get(&15), Some(&150));
    }

    #[test]
    fn coral_stays_alive_in_water_and_dies_to_grey_out_of_water() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = w.grid.locate(Vec3::Y);
        let near = [w.grid.center(t)];
        let nb = w.grid.neighbors(t)[0];
        // Coral touching water stays vibrant.
        w.set_edit(nb, 51, WATER);
        w.set_edit(t, 51, CORAL_ROSE);
        for _ in 0..200 {
            w.tick_blocks(&near);
        }
        assert_eq!(w.get(t, 51), CORAL_ROSE, "coral touching water stays alive");
        // Removing water wakes the coral so it dies to grey coral.
        w.set_edit(nb, 51, AIR);
        for _ in 0..200 {
            w.tick_blocks(&near);
        }
        assert_eq!(w.get(t, 51), CORAL_DEAD, "coral out of water dies to grey");
    }
}
