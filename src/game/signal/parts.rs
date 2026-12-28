//! What each part gives out, what it reads and what it does when looked
//! at or clicked.
//!
//! States: a lever, button or plate is on at 1, a sensor gives out at 1.
//! A wire's state is its strength. A torch's state is the side it reads.
//! A repeater keeps the side it faces in bits 0-2, its delay in bits 3-4
//! and whether it is on in bit 5. Pushers, droppers and arms keep a
//! facing in bits 0-2 (a side, or `UP` or `DOWN`); a pusher that is out
//! has bit 3 set. A chime keeps its note in bits 0-2 and flips bit 3 each
//! time it rings, so guests hear it too.
use super::*;
use crate::defs::blocks::{Block, RailKind, Signal};
use crate::game::compost;

pub(super) const UP: u8 = 6;
pub(super) const DOWN: u8 = 7;
pub(super) const OUT: u8 = 8;
const REPEATER_ON: u8 = 32;
const STRUCK: u8 = 8;
/// Repeater delays in ticks, picked by bits 3-4 of its state.
pub const DELAYS: [u64; 4] = [2, 4, 6, 8];
pub const TORCH_DELAY: u64 = 1;
pub const BUTTON_TICKS: u64 = 15;
pub const PLATE_TICKS: u64 = 10;
pub const SENSOR_TICKS: u64 = 30;
pub const ROD_TICKS: u64 = 30;
pub const DETECTOR_TICKS: u64 = 12;
pub const NOTES: u8 = 8;

/// The column beside `t` across side `side`, if it has that side.
pub(super) fn side_tile(w: &World, t: u32, side: u8) -> Option<u32> {
    w.grid.neighbors(t).get(side as usize).copied()
}

/// The side of `t` that faces away from side `side` most nearly. On a
/// hexagon it is three sides round; a pentagon has no exact opposite.
pub(super) fn opposite(w: &World, t: u32, side: u8) -> Option<u8> {
    let nb = w.grid.neighbors(t);
    let c = w.grid.center(t);
    let toward = w.grid.center(*nb.get(side as usize)?) - c;
    (0..nb.len()).min_by(|&a, &b| (w.grid.center(nb[a]) - c).dot(toward).total_cmp(&(w.grid.center(nb[b]) - c).dot(toward))).map(|i| i as u8)
}

/// Which side of `t` leads to column `u`.
pub(super) fn side_to(w: &World, t: u32, u: u32) -> Option<u8> {
    w.grid.neighbors(t).iter().position(|&n| n == u).map(|i| i as u8)
}

/// The cell next to (t, k) in `facing`.
pub(super) fn ahead(w: &World, (t, k): (u32, i32), facing: u8) -> Option<(u32, i32)> {
    match facing {
        UP => Some((t, k + 1)),
        DOWN => Some((t, k - 1)),
        s => side_tile(w, t, s).map(|u| (u, k)),
    }
}

/// What the part at `from` gives the cell `to` beside, above or below it.
fn gives(w: &World, from: (u32, i32), to: (u32, i32)) -> u8 {
    let v = w.voxel(from.0, from.1);
    let on = |b: bool| if b { RANGE } else { 0 };
    match v.block().def().signal {
        Some(Signal::Wire) => v.state().min(RANGE),
        Some(Signal::Lever | Signal::Button | Signal::Plate | Signal::Sensor { .. }) => on(v.state() & 1 == 1),
        Some(Signal::Rod { lit: true }) => RANGE,
        Some(Signal::Rail(RailKind::Detector { lit: true })) => RANGE,
        Some(Signal::Torch { lit: true }) => on(to.1 >= from.1 && (to.1 > from.1 || side_tile(w, from.0, v.state()) != Some(to.0))),
        Some(Signal::Repeater) => on(v.state() & REPEATER_ON != 0 && to.1 == from.1 && side_tile(w, from.0, v.state() & 7) == Some(to.0)),
        Some(Signal::Reader { high }) => {
            let side = crate::defs::blocks::reader_side(v.state());
            let level = crate::defs::blocks::reader_strength(high, v.state());
            if level > 0 && to.1 == from.1 && side_tile(w, from.0, side) == Some(to.0) { level } else { 0 }
        }
        Some(Signal::Watcher { lit: true }) => on(pipe::opposite_dir(w, from, v.state() & 7) == Some(to)),
        Some(Signal::ReelBox) => on(v.state() > 0),
        _ => 0,
    }
}

/// The strongest signal reaching cell `c` from beside, above and below.
pub(super) fn power_in(w: &World, c: (u32, i32)) -> u8 {
    let (t, k) = c;
    let sides = w.grid.neighbors(t).iter().map(|&n| gives(w, (n, k), c)).max().unwrap_or(0);
    sides.max(gives(w, (t, k + 1), c)).max(gives(w, (t, k - 1), c))
}

/// The strength wire at `c` gets from non-wire sources beside, above or below.
fn wire_ext_power(w: &World, c: (u32, i32)) -> u8 {
    let (t, k) = c;
    let mut best = gives(w, (t, k - 1), c).max(gives(w, (t, k + 1), c));
    for &n in w.grid.neighbors(t).iter() {
        if w.voxel(n, k).block().def().signal != Some(Signal::Wire) {
            best = best.max(gives(w, (n, k), c));
        }
    }
    best.min(RANGE)
}

/// Visit every connected wire cell adjacent to `c` (same layer, or one layer up/down where unobstructed).
fn for_wire_neighbors(w: &World, c: (u32, i32), mut f: impl FnMut((u32, i32))) {
    let (t, k) = c;
    let is_wire = |u: u32, j: i32| w.voxel(u, j).block().def().signal == Some(Signal::Wire);
    let open_above = !w.get(t, k + 1).is_solid();
    for &n in w.grid.neighbors(t).iter() {
        if is_wire(n, k) {
            f((n, k));
        }
        if open_above && is_wire(n, k + 1) {
            f((n, k + 1));
        }
        if !w.get(n, k).is_solid() && is_wire(n, k - 1) {
            f((n, k - 1));
        }
    }
}

/// The strength wire at `c` should have: one less than the wire beside it,
/// or full beside a source, up or down one layer where nothing solid is in
/// the way.
pub(super) fn wire_strength(w: &World, c: (u32, i32)) -> u8 {
    let mut best = wire_ext_power(w, c);
    for_wire_neighbors(w, c, |(u, j)| {
        let s = w.voxel(u, j).state().min(RANGE).saturating_sub(1);
        best = best.max(s);
    });
    best.min(RANGE)
}

/// The strength reaching a torch or repeater at `c` from side `side` only.
fn power_from(w: &World, c: (u32, i32), side: u8) -> u8 {
    side_tile(w, c.0, side).map_or(0, |n| gives(w, (n, c.1), c))
}

/// The block `b` turns into when its signal changes.
fn flipped(b: Block) -> Block {
    b.def().flip.unwrap_or(b)
}

impl Signals {
    /// Bring the part in cell `c`, holding `v`, up to date.
    pub(super) fn update(&mut self, w: &mut World, around: &mut Around, c: Cell, v: Voxel) {
        let at = w.cell_of(c);
        let def = v.block().def();
        let Some(sig) = def.signal else {
            self.door(w, c, v);
            return;
        };
        let s = v.state();
        match sig {
            Signal::Wire => {
                let want = wire_strength(w, at);
                if want < s {
                    self.settle_wire_drop(w, at);
                } else if want > s {
                    w.set_edit(at.0, at.1, Voxel::new(world::WIRE_LIT, want));
                }
            }
            Signal::Lever => {}
            Signal::Button | Signal::Plate => {
                if s & 1 == 1 && !self.set_pending(c) {
                    let ticks = if sig == Signal::Button { BUTTON_TICKS } else { PLATE_TICKS };
                    self.set_later(c, Voxel::new(v.block(), 0), ticks);
                }
            }
            Signal::Sensor { night } => {
                let day = around.sun.is_none_or(|sun| w.grid.center(at.0).dot(sun) > 0.);
                let want = (day != night) as u8;
                if want != s & 1 {
                    w.set_edit(at.0, at.1, Voxel::new(v.block(), want));
                }
                self.look(c, SENSOR_TICKS);
            }
            Signal::Torch { lit } => {
                let want = power_from(w, at, s) == 0;
                if want != lit && !self.set_pending(c) {
                    self.set_later(c, Voxel::new(flipped(v.block()), s), TORCH_DELAY);
                }
            }
            Signal::Repeater => {
                let back = opposite(w, at.0, s & 7).unwrap_or(0);
                let want = power_from(w, at, back) > 0;
                if want != (s & REPEATER_ON != 0) && !self.set_pending(c) {
                    let next = if want { s | REPEATER_ON } else { s & !REPEATER_ON };
                    self.set_later(c, Voxel::new(v.block(), next), DELAYS[(s >> 3 & 3) as usize]);
                }
            }
            Signal::Lamp { lit } => {
                if (power_in(w, at) > 0) != lit {
                    w.set_edit(at.0, at.1, Voxel::new(flipped(v.block()), 0));
                }
            }
            Signal::Pusher { pull } => {
                let on = power_in(w, at) > 0;
                if on && s & OUT == 0 {
                    push::push(w, at, s & 7);
                } else if !on && s & OUT != 0 {
                    push::retract(w, at, s & 7, pull);
                }
            }
            Signal::Arm => push::check_arm(w, at, s),
            Signal::Dropper => {
                if self.edge(c, power_in(w, at) > 0) == Some(true) {
                    if s & 7 != UP && compost::drain(w, around.storage, at) {
                        self.emptied.push(c);
                    }
                    match ahead(w, at, s & 7) {
                        Some(front) if w.get(front.0, front.1) == world::COMPOST_BIN => self.feed_bin(w, around, c, front),
                        Some(front) if !w.get(front.0, front.1).is_solid() => self.throw_out(w, around, c, front),
                        _ => {}
                    }
                }
            }
            Signal::Chime => {
                if self.edge(c, power_in(w, at) > 0) == Some(true) {
                    w.set_edit(at.0, at.1, Voxel::new(v.block(), s ^ STRUCK));
                    self.rang.push((c, s & 7));
                }
            }
            Signal::MusicBox => {
                if self.edge(c, power_in(w, at) > 0) == Some(true) {
                    let piece = (s & 7) % crate::sound::music::BOX_PIECE_COUNT;
                    let next = if s & STRUCK == 0 { piece | STRUCK } else { piece };
                    w.set_edit(at.0, at.1, Voxel::new(v.block(), next));
                }
            }
            Signal::ReelBox => {}
            Signal::Rod { lit } => {
                if lit && !self.set_pending(c) {
                    self.set_later(c, Voxel::new(world::LIGHTNING_ROD, 0), ROD_TICKS);
                }
            }
            Signal::Rail(RailKind::Track) => {
                let is_junc = world::rail::junction_branch(w, at.0, at.1, s).is_some();
                let want = if is_junc && power_in(w, at) > 0 { s | world::rail::SWITCHED } else { s & !world::rail::SWITCHED };
                if want != s {
                    w.set_edit(at.0, at.1, Voxel::new(v.block(), want));
                }
            }
            Signal::Rail(RailKind::Powered { lit }) => {
                let want = power_in(w, at) > 0;
                if want != lit {
                    w.set_edit(at.0, at.1, Voxel::new(flipped(v.block()), s & 31));
                }
            }
            Signal::Rail(RailKind::Detector { lit }) => {
                if lit && !self.set_pending(c) {
                    self.set_later(c, Voxel::new(world::DETECTOR_RAIL, s & 31), DETECTOR_TICKS);
                }
            }
            Signal::Funnel => self.update_funnel(w, around, c, at, s & 7),
            Signal::Reader { high } => self.update_reader(w, around, at, s, high),
            Signal::Watcher { lit } => self.update_watcher(w, c, at, s, lit),
            Signal::Bell => {
                if self.edge(c, power_in(w, at) > 0) == Some(true) {
                    w.set_edit(at.0, at.1, Voxel::new(v.block(), s ^ 1));
                    self.bells.push(c);
                }
            }
        }
    }

    /// Single-pass connected wire power fall-off: avoids O(RANGE^2) step-by-step
    /// bounce-back edits and redundant chunk remeshes when a wire source turns off.
    fn settle_wire_drop(&mut self, w: &mut World, start: (u32, i32)) {
        const MAX_NET: usize = 256;
        self.wire_cells.clear();
        self.wire_index.clear();
        self.wire_strengths.clear();
        self.wire_index.insert(start, 0);
        self.wire_cells.push(start);
        let mut head = 0usize;
        while head < self.wire_cells.len() && self.wire_cells.len() < MAX_NET {
            let cur = self.wire_cells[head];
            head += 1;
            let cur_s = w.voxel(cur.0, cur.1).state().min(RANGE);
            for_wire_neighbors(w, cur, |nb| {
                if self.wire_cells.len() >= MAX_NET || self.wire_index.contains_key(&nb) {
                    return;
                }
                let ns = w.voxel(nb.0, nb.1).state().min(RANGE);
                if ns > 0 && ns < cur_s {
                    let idx = self.wire_cells.len();
                    self.wire_index.insert(nb, idx);
                    self.wire_cells.push(nb);
                }
            });
        }
        let n = self.wire_cells.len();
        self.wire_strengths.resize(n, 0);
        for b in &mut self.wire_buckets {
            b.clear();
        }
        for i in 0..n {
            let c = self.wire_cells[i];
            let mut best = wire_ext_power(w, c);
            for_wire_neighbors(w, c, |nb| {
                if !self.wire_index.contains_key(&nb) {
                    let ns = w.voxel(nb.0, nb.1).state().min(RANGE).saturating_sub(1);
                    best = best.max(ns);
                }
            });
            self.wire_strengths[i] = best;
            if best > 1 {
                self.wire_buckets[best as usize].push(i);
            }
        }
        for lv in (2..=RANGE as usize).rev() {
            let mut j = 0;
            while j < self.wire_buckets[lv].len() {
                let idx = self.wire_buckets[lv][j];
                j += 1;
                if self.wire_strengths[idx] as usize != lv {
                    continue;
                }
                let next_lv = (lv - 1) as u8;
                let c = self.wire_cells[idx];
                for_wire_neighbors(w, c, |nb| {
                    if let Some(&ni) = self.wire_index.get(&nb)
                        && next_lv > self.wire_strengths[ni]
                    {
                        self.wire_strengths[ni] = next_lv;
                        if next_lv > 1 {
                            self.wire_buckets[next_lv as usize].push(ni);
                        }
                    }
                });
            }
        }
        for i in 0..n {
            let c = self.wire_cells[i];
            let want = self.wire_strengths[i];
            let cur = w.voxel(c.0, c.1);
            let want_block = if want > 0 { world::WIRE_LIT } else { world::WIRE };
            let want_vox = Voxel::new(want_block, want);
            if cur != want_vox {
                w.set_edit(c.0, c.1, want_vox);
            }
        }
    }

    /// A door, gate or hatch opens when its power comes on and shuts when
    /// it goes; a player may still open or shut it between.
    fn door(&mut self, w: &mut World, c: Cell, v: Voxel) {
        self.watcher_seen.remove(&c);
        if !v.block().def().gate {
            self.powered.remove(&c);
            return;
        }
        let at = w.cell_of(c);
        if let Some(open) = self.edge(c, power_in(w, at) > 0)
            && v.state() != open as u8
        {
            w.set_edit(at.0, at.1, Voxel::new(v.block(), open as u8));
        }
    }

    /// Note whether responder `c` is powered now: Some(on) when that changed.
    fn edge(&mut self, c: Cell, on: bool) -> Option<bool> {
        let changed = if on { self.powered.insert(c) } else { self.powered.remove(&c) };
        changed.then_some(on)
    }

    /// Someone stands on the plate at `c`: it is on until they have been
    /// off it for `PLATE_TICKS`.
    pub(super) fn press_plate(&mut self, w: &mut World, c: Cell) {
        let (t, k) = w.cell_of(c);
        if w.voxel(t, k).state() & 1 == 0 {
            w.set_edit(t, k, Voxel::new(world::PLATE, 1));
        }
        self.set_later(c, Voxel::new(world::PLATE, 0), PLATE_TICKS);
    }

    /// A cart rolls over a detector rail at `(t, k)`: pulse it on for `DETECTOR_TICKS`.
    pub fn trigger_detector(&mut self, w: &mut World, (t, k): (u32, i32)) {
        if !w.is_loaded(t) {
            return;
        }
        let v = w.voxel(t, k);
        if !matches!(v.block().def().signal, Some(Signal::Rail(RailKind::Detector { .. }))) {
            return;
        }
        let shape = v.state() & 31;
        let c = w.cell_index(t, k);
        if v.block() != world::DETECTOR_RAIL_LIT {
            w.set_edit(t, k, Voxel::new(world::DETECTOR_RAIL_LIT, shape));
        }
        self.set_later(c, Voxel::new(world::DETECTOR_RAIL, shape), DETECTOR_TICKS);
    }
}

/// What a set waiting for the part `now` puts in place of `new`: a
/// repeater's delay, which a click may have changed, stays as it is.
pub(super) fn keep_clicks(now: Voxel, new: Voxel) -> Voxel {
    if now.block().def().signal == Some(Signal::Repeater) {
        Voxel::new(now.block(), (now.state() & !REPEATER_ON) | (new.state() & REPEATER_ON))
    } else {
        new
    }
}

/// True if clicking a block of this kind does something.
pub fn clicks(b: Block) -> bool {
    matches!(
        b.def().signal,
        Some(Signal::Lever | Signal::Button | Signal::Sensor { .. } | Signal::Repeater | Signal::Chime | Signal::MusicBox | Signal::Bell)
    )
}

/// A click on the part at (t, k): flip a lever, press a button, swap a
/// sensor between day and night, step a repeater's delay or a chime's
/// note. False if the part does nothing when clicked.
pub fn click(w: &mut World, (t, k): (u32, i32)) -> bool {
    let v = w.voxel(t, k);
    let s = v.state();
    let next = match v.block().def().signal {
        Some(Signal::Lever) => Voxel::new(v.block(), s ^ 1),
        Some(Signal::Button) if s & 1 == 0 => Voxel::new(v.block(), 1),
        Some(Signal::Sensor { .. }) => Voxel::new(flipped(v.block()), s),
        Some(Signal::Repeater) => Voxel::new(v.block(), (s & !24) | ((((s >> 3) & 3) + 1) % 4) << 3),
        Some(Signal::Chime) => Voxel::new(v.block(), (s & !7) | (((s & 7) + 1) % NOTES)),
        Some(Signal::Bell) => Voxel::new(v.block(), s ^ 1),
        Some(Signal::MusicBox) => {
            let n = crate::sound::music::BOX_PIECE_COUNT;
            let piece = (s & 7) % n;
            let next = if s & STRUCK == 0 {
                piece | STRUCK
            } else if piece + 1 < n {
                (piece + 1) | STRUCK
            } else {
                0
            };
            Voxel::new(v.block(), next)
        }
        _ => return false,
    };
    w.set_edit(t, k, next)
}

/// The state a part placed in cell `at` starts in, given where the player
/// stands (`from`) and looks (`look`). Signals run away from the player: a
/// repeater faces away, a torch reads the side toward them, and a pusher
/// or dropper faces where they look.
pub fn place_state(w: &World, b: Block, at: (u32, i32), from: Vec3, look: Vec3) -> u8 {
    let up = w.grid.center(at.0);
    let toward = w.facing_edge(at.0, from);
    let away = opposite(w, at.0, toward).unwrap_or(0);
    match b.def().signal {
        Some(Signal::Torch { .. }) => toward,
        Some(Signal::Repeater) => away,
        Some(Signal::Reader { .. }) => away,
        Some(Signal::Rail(_)) => world::rail::place_state(w, at.0, at.1, from),
        Some(Signal::Funnel) => {
            if look.dot(up) < -0.45 {
                DOWN
            } else {
                w.facing_edge(at.0, up + look)
            }
        }
        Some(Signal::Pusher { .. } | Signal::Dropper | Signal::Watcher { .. }) => {
            let lift = look.dot(up);
            if lift > 0.7 {
                UP
            } else if lift < -0.7 {
                DOWN
            } else {
                w.facing_edge(at.0, up + look)
            }
        }
        _ => 0,
    }
}
