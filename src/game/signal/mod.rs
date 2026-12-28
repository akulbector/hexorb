//! Signal circuits: wire, switches, sensors, inverting torches and
//! repeaters that open doors, light lamps and drive pushers, droppers and
//! chimes.
//!
//! Only the host (or a single player) runs them. Nothing scans the world:
//! `World::signal_dirty` names the cells where a part came or went, and
//! each of those wakes the parts around it through a queue of jobs, each
//! due at a signal tick. A tick runs at most `TICK_WORK` jobs; the rest
//! wait for the next. A job whose cells are in a region that is not loaded
//! waits with that region and runs again once it loads. The queue is saved
//! in `signals.bin` in each realm's folder.

mod hook;
mod parts;
mod pipe;
mod push;
mod save;
#[cfg(test)]
pub(crate) mod tests;

use crate::craft::Stack;
use crate::world::{self, Cell, Voxel, World};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap, HashSet};

pub use parts::{click, clicks, place_state};
#[cfg(test)]
pub use pipe::WATCHER_TICKS;

/// Highest strength; wire loses one per column, so a signal reaches this
/// many columns of wire from its source.
pub const RANGE: u8 = crate::defs::blocks::SIGNAL_RANGE;
/// Simulation steps per signal tick: 30 ticks a second.
pub const STEPS_PER_TICK: u32 = 2;
/// Most jobs one signal tick runs.
pub const TICK_WORK: usize = 512;
/// Most blocks a pusher moves.
pub const PUSH_LIMIT: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Job {
    /// look at the part in the cell and bring it up to date
    Look,
    /// put this voxel in the cell, if the part there is still the same kind
    Set(Voxel),
}

/// Something heard this tick: a chime struck, with its note.
pub type Ring = (Cell, u8);

#[derive(Default)]
pub struct Signals {
    /// signal ticks run so far
    now: u64,
    steps: u32,
    seq: u64,
    /// jobs by (due tick, order made)
    queue: BTreeMap<(u64, u64), (Cell, Job)>,
    /// the queue key of the pending look and set of each cell
    pending: HashMap<(Cell, bool), (u64, u64)>,
    /// doors, droppers and chimes that were powered when last looked at
    powered: HashSet<Cell>,
    /// jobs waiting for a region to load, with the ticks they had left
    parked: HashMap<usize, Vec<(Cell, Job, u64)>>,
    /// chimes struck in the last tick
    pub rang: Vec<Ring>,
    pub launches: Vec<(Vec3,u8)>,
    /// arrows fired by droppers in the last tick: `(origin, aim, shot)`
    pub fired: Vec<(Vec3, Vec3, crate::defs::shots::Shot)>,
    /// court bells rung by signal power in the last tick
    pub bells: Vec<Cell>,
    flashes: Vec<(Vec3, u64, u8)>,
    /// droppers that threw out an item in the last tick
    pub emptied: Vec<Cell>,
    /// jobs run in the last tick
    pub work: usize,
    /// cells where a player, creature or dropped item stands, filled
    /// before each step
    pub standing: Vec<(u32, i32)>,
    /// last voxel each block watcher saw in front of it
    watcher_seen: HashMap<Cell, Voxel>,
    /// reusable scratch buffers for single-pass wire power fall-off
    wire_cells: Vec<(u32, i32)>,
    wire_index: HashMap<(u32, i32), usize>,
    wire_strengths: Vec<u8>,
    wire_buckets: [Vec<usize>; RANGE as usize + 1],
}

/// What a tick needs from the rest of the realm.
pub struct Around<'a> {
    pub storage: &'a mut super::storage::Storage,
    pub drops: &'a mut super::drops::Drops,
    pub carts: &'a mut super::cart::Carts,
    /// where the sun is, or None where it is always day
    pub sun: Option<Vec3>,
}

impl Signals {
    /// One simulation step: every `STEPS_PER_TICK` steps, run a signal tick.
    pub fn step(&mut self, w: &mut World, around: &mut Around) {
        self.steps += 1;
        if self.steps < STEPS_PER_TICK {
            return;
        }
        self.steps = 0;
        self.tick(w, around);
    }

    fn tick(&mut self, w: &mut World, around: &mut Around) {
        self.now += 1;
        self.rang.clear();
        self.bells.clear();
        self.emptied.clear();
        self.unpark(w);
        let standing = std::mem::take(&mut self.standing);
        for &(t, k) in &standing {
            if w.is_loaded(t) && w.get(t, k) == world::PLATE {
                self.press_plate(w, w.cell_index(t, k));
            }
        }
        self.standing = standing;
        self.wake_pipes(w, around);
        self.work = 0;
        while self.work < TICK_WORK {
            self.take_dirty(w);
            let Some((&key, &(cell, job))) = self.queue.first_key_value() else { break };
            if key.0 > self.now {
                break;
            }
            self.queue.remove(&key);
            self.pending.remove(&(cell, matches!(job, Job::Set(_))));
            self.work += 1;
            match unloaded_region(w, cell) {
                Some(r) => self.parked.entry(r).or_default().push((cell, job, 0)),
                None => self.run(w, around, cell, job),
            }
        }
        self.take_dirty(w);
    }

    /// Wake the parts around each cell the world says changed.
    fn take_dirty(&mut self, w: &mut World) {
        let mut dirty = std::mem::take(&mut w.signal_dirty);
        for &c in &dirty {
            self.look_around(w, c);
        }
        dirty.clear();
        w.signal_dirty = dirty;
    }

    /// Put back the jobs of regions that have loaded since they waited.
    fn unpark(&mut self, w: &World) {
        if self.parked.is_empty() {
            return;
        }
        let Signals { parked, queue, pending, seq, now, .. } = self;
        parked.retain(|&r, jobs| {
            if w.region(r).is_none() {
                return true;
            }
            for &(cell, job, left) in jobs.iter() {
                *seq += 1;
                let key = (*now + left, *seq);
                let set = matches!(job, Job::Set(_));
                if let Some(old) = pending.insert((cell, set), key) {
                    queue.remove(&old);
                }
                queue.insert(key, (cell, job));
            }
            false
        });
    }

    /// Look at cell `c` and every cell whose part could read it.
    fn look_around(&mut self, w: &World, c: Cell) {
        let (t, k) = w.cell_of(c);
        if !w.grid.is_tile(t) {
            return;
        }
        let nb = w.grid.neighbors(t);
        let layers = w.spec().layers;
        let mut at = |u: u32, j: i32| {
            if (0..layers).contains(&j) {
                self.look(w.cell_index(u, j), 0);
            }
        };
        for dk in -1..=1 {
            at(t, k + dk);
            for &n in nb.iter() {
                at(n, k + dk);
            }
        }
    }

    /// Look at cell `c` in `delay` ticks, unless a look is due sooner.
    fn look(&mut self, c: Cell, delay: u64) {
        let due = self.now + delay;
        if self.pending.get(&(c, false)).is_some_and(|k| k.0 <= due) {
            return;
        }
        self.add(c, Job::Look, due);
    }

    /// Put `v` in cell `c` in `delay` ticks, in place of any set still due.
    fn set_later(&mut self, c: Cell, v: Voxel, delay: u64) {
        self.add(c, Job::Set(v), self.now + delay);
    }

    fn set_pending(&self, c: Cell) -> bool {
        self.pending.contains_key(&(c, true))
    }

    fn add(&mut self, c: Cell, job: Job, due: u64) {
        self.seq += 1;
        let key = (due, self.seq);
        if let Some(old) = self.pending.insert((c, matches!(job, Job::Set(_))), key) {
            self.queue.remove(&old);
        }
        self.queue.insert(key, (c, job));
    }

    fn run(&mut self, w: &mut World, around: &mut Around, c: Cell, job: Job) {
        let v = w.voxel_at(c);
        match job {
            Job::Set(new) => {
                let same = v.block() == new.block() || v.block().def().flip == Some(new.block());
                // a repeater clicked while it waited keeps its new delay
                let new = parts::keep_clicks(v, new);
                if same && v != new {
                    let (t, k) = w.cell_of(c);
                    w.set_edit(t, k, new);
                }
            }
            Job::Look => self.update(w, around, c, v),
        }
    }

    /// Jobs waiting in the queue and for regions, for tests and the report.
    pub fn queued(&self) -> usize {
        self.queue.len() + self.parked.values().map(Vec::len).sum::<usize>()
    }

    /// A stored item thrown out of dropper `c` into the cell in front.
    fn throw_out(&mut self, w: &World, around: &mut Around, c: Cell, front: (u32, i32)) {
        let at = w.cell_of(c);
        around.storage.ensure_loot(w, at, world::DROPPER.def().storage as usize);
        let Some(one) = take_first(around.storage, at) else { return };
        let pos = w.grid.center(front.0) * w.spec().radius(front.1 as f32 + 0.5);
        if let Some(code) = crate::defs::items::festival::code(one.item) {
            self.launches.push((pos, code));
        } else if let Some(shot) = one.item.def().ammo.filter(|s| s.def().arrow.is_some()) {
            let from_c = w.grid.center(at.0) * w.spec().radius(at.1 as f32 + 0.5);
            let aim = (pos - from_c).normalize_or(w.grid.center(front.0));
            self.fired.push((pos, aim, shot));
        } else {
            let drop_pos = w.grid.center(front.0) * w.spec().radius(front.1 as f32 + 0.3);
            around.drops.spawn(w, drop_pos, one);
        }
        self.emptied.push(c);
    }

    /// The first stored item of dropper `c` put into the compost bin in
    /// front, if the bin takes it.
    fn feed_bin(&mut self, w: &mut World, around: &mut Around, c: Cell, bin: (u32, i32)) {
        let at = w.cell_of(c);
        let Some(first) = around.storage.boxes.get(&at.into()).and_then(|b| b.slots.iter().flatten().next()) else { return };
        if super::compost::feed(w, bin, first.item) {
            take_first(around.storage, at);
            self.emptied.push(c);
        }
    }
}

/// Take one item of the first stack stored in the dropper at `at`.
fn take_first(storage: &mut super::storage::Storage, at: (u32, i32)) -> Option<Stack> {
    let slot = storage.boxes.get_mut(&at.into())?.slots.iter_mut().find(|s| s.is_some())?;
    let stack = (*slot)?;
    *slot = (stack.count > 1).then(|| Stack { count: stack.count - 1, ..stack });
    storage.prune(at);
    Some(Stack { count: 1, ..stack })
}

/// `n` columns in a straight line from `start` through its neighbour `next`.
pub fn line(w: &World, start: u32, next: u32, n: usize) -> Vec<u32> {
    let mut out = vec![start, next];
    while out.len() < n {
        let (p, c) = (out[out.len() - 2], out[out.len() - 1]);
        let Some(ahead) = parts::side_to(w, c, p).and_then(|back| parts::opposite(w, c, back)) else { break };
        out.push(w.grid.neighbors(c)[ahead as usize]);
    }
    out.truncate(n);
    out
}

/// The region of the first unloaded column a part in cell `c` reads, if any.
fn unloaded_region(w: &World, c: Cell) -> Option<usize> {
    let (t, _) = w.cell_of(c);
    if !w.is_loaded(t) {
        return Some(crate::planet::Grid::region_of(t));
    }
    w.grid.neighbors(t).iter().find(|&&n| !w.is_loaded(n)).map(|&n| crate::planet::Grid::region_of(n))
}
