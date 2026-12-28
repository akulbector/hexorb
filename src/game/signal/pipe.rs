//! Item pipes, store fullness readers and block watchers for the signal system.
//!
//! Funnels pull dropped items and store contents from the cell above and push
//! one item per step into the store they point at (stopped while powered).
//! Readers output signal strength `0..=RANGE` proportional to how full the
//! store behind them is. Watchers emit a short full-strength pulse behind
//! them whenever the block or state in front of them changes.

use super::parts::{ahead, opposite, power_in, side_tile, DOWN, UP};
use super::*;
use crate::craft::{Item, Stack, RECIPES};
use crate::defs::blocks::{is_kinchest, reader_side, reader_strength, BIN_READY};
use crate::defs::creatures::{HIVES, HONEY_FULL};
use crate::game::cart::{CartKind, CRATE_CART_SLOTS};
use crate::game::compost;
use crate::game::storage::{quick_move_to_box, Storage};
use crate::net::StoreKey;

/// Signal ticks between funnel item transfers (30 ticks/s -> ~7.5 items/s).
pub const FUNNEL_TICKS: u64 = 4;
/// Signal ticks a block watcher pulse stays lit.
pub const WATCHER_TICKS: u64 = 3;
/// Automated buffer slots used by funnels on a furnace or steeper:
/// slot 0 = base/input, slot 1 = fuel/reagent, slot 2 = finished output.
pub const STATION_SLOTS: usize = 3;

/// Encode a reader's output side and strength (`0..=RANGE`) into a voxel.
pub fn reader_voxel(side: u8, strength: u8) -> Voxel {
    let s = side % 6;
    let level = strength.min(RANGE);
    if level <= 6 {
        Voxel::new(world::READER, level * 6 + s)
    } else {
        Voxel::new(world::READER_HIGH, (level - 7) * 6 + s)
    }
}

/// The cell opposite `facing` from `at` (for watcher output behind its face).
pub(super) fn opposite_dir(w: &World, at: (u32, i32), facing: u8) -> Option<(u32, i32)> {
    match facing {
        UP => (at.1 > 0).then_some((at.0, at.1 - 1)),
        DOWN => (at.1 + 1 < w.spec().layers).then_some((at.0, at.1 + 1)),
        s => opposite(w, at.0, s).and_then(|o| side_tile(w, at.0, o)).map(|u| (u, at.1)),
    }
}

/// True if `b` is a furnace or steeper that funnels can feed and drain.
fn is_station_pipe(b: world::Block) -> bool {
    b == world::FURNACE || b == world::STEEPER
}

/// Run one automated craft step inside a furnace or steeper's 3-slot buffer.
fn station_craft(station: world::Block, slots: &mut [Option<Stack>]) -> bool {
    let (Some(a), Some(b)) = (slots[0], slots[1]) else { return false };
    let Some(r) = RECIPES.iter().find(|r| r.station == Some(station) && r.cells[0] == a.item && r.cells[1] == b.item) else {
        return false;
    };
    let Some(out) = Stack::new(r.output.0, r.output.1 as u16) else { return false };
    let mut out_slot = [slots[2]];
    if quick_move_to_box(&mut out_slot, out).is_some() {
        return false;
    }
    slots[2] = out_slot[0];
    slots[0] = (a.count > 1).then(|| Stack { count: a.count - 1, ..a });
    slots[1] = (b.count > 1).then(|| Stack { count: b.count - 1, ..b });
    true
}

/// Check whether `item` fits into slot 0 (base/input) or slot 1 (fuel/reagent)
/// of `station`.
fn station_slot_for(station: world::Block, item: Item, slots: &[Option<Stack>]) -> Option<usize> {
    let fits_slot = |idx: usize| -> bool {
        let mut s = [slots[idx]];
        Stack::new(item, 1).is_some_and(|st| quick_move_to_box(&mut s, st).is_none())
    };
    let is_in = RECIPES.iter().any(|r| r.station == Some(station) && r.cells[0] == item);
    let is_fuel = RECIPES.iter().any(|r| r.station == Some(station) && r.cells[1] == item);
    if is_in && fits_slot(0) {
        Some(0)
    } else if is_fuel && fits_slot(1) {
        Some(1)
    } else {
        None
    }
}

/// Crate cart standing in cell `(t, k)`, if any.
fn crate_cart_at(carts: &super::super::cart::Carts, (t, k): (u32, i32)) -> Option<u32> {
    carts
        .list
        .iter()
        .find(|c| c.kind == CartKind::Crate && c.body.tile == t && (c.body.y - k as f32).abs() < 0.75)
        .map(|c| c.id)
}

/// Try to insert one item `one` into the store or crate cart at `target`.
/// Returns `Some(key)` if the item was accepted.
fn push_into(w: &mut World, around: &mut Around, target: (u32, i32), one: Stack) -> Option<StoreKey> {
    let b = w.get(target.0, target.1);
    if b == world::COMPOST_BIN {
        return compost::feed(w, target, one.item).then_some(StoreKey::Block(target));
    }
    if is_station_pipe(b) {
        let mut slots = around.storage.slots_at(target, STATION_SLOTS);
        let idx = station_slot_for(b, one.item, &slots)?;
        let mut s = [slots[idx]];
        if quick_move_to_box(&mut s, one).is_some() {
            return None;
        }
        slots[idx] = s[0];
        station_craft(b, &mut slots);
        around.storage.ensure(target, STATION_SLOTS).slots = slots;
        return Some(StoreKey::Block(target));
    }
    let d = b.def();
    if d.storage > 0 && d.display.is_none() && !is_kinchest(b) {
        if d.books_only && one.item != crate::craft::BOOK {
            return None;
        }
        let cap = d.storage as usize;
        around.storage.ensure_loot(w, target, cap);
        let mut slots = around.storage.slots_at(target, cap);
        if quick_move_to_box(&mut slots, one).is_some() {
            return None;
        }
        around.storage.ensure(target, cap).slots = slots;
        return Some(StoreKey::Block(target));
    }
    if let Some(cid) = crate_cart_at(around.carts, target) {
        let key = StoreKey::Creature(cid);
        let mut slots = around.storage.slots_at(key, CRATE_CART_SLOTS);
        if quick_move_to_box(&mut slots, one).is_some() {
            return None;
        }
        around.storage.ensure(key, CRATE_CART_SLOTS).slots = slots;
        return Some(key);
    }
    None
}

/// Try to move one item from `src` (restricted to `slot_range`) into the
/// funnel at `dst`.
fn move_one(storage: &mut Storage, src: StoreKey, src_cap: usize, slot_range: std::ops::Range<usize>, dst: (u32, i32), dst_cap: usize) -> bool {
    let mut from = storage.slots_at(src, src_cap);
    let to = storage.slots_at(dst, dst_cap);
    for slot in &mut from[slot_range] {
        let Some(st) = *slot else { continue };
        let one = Stack { count: 1, ..st };
        let mut probe = to.clone();
        if quick_move_to_box(&mut probe, one).is_none() {
            *slot = (st.count > 1).then(|| Stack { count: st.count - 1, ..st });
            storage.ensure(src, src_cap).slots = from;
            storage.prune(src);
            storage.ensure(dst, dst_cap).slots = probe;
            return true;
        }
    }
    false
}

/// Pull one item from the cell above the funnel at `at` (block store, crate
/// cart, or dropped item). Returns `Some(changed_source_block)` if pulled.
fn pull_above(w: &mut World, around: &mut Around, at: (u32, i32), dst_cap: usize) -> Option<Option<(u32, i32)>> {
    let above = (at.0, at.1 + 1);
    if above.1 >= w.spec().layers {
        return None;
    }
    let b = w.get(above.0, above.1);
    if b == world::COMPOST_BIN {
        return compost::drain(w, around.storage, at).then_some(None);
    }
    if is_station_pipe(b) {
        let mut slots = around.storage.slots_at(above, STATION_SLOTS);
        if station_craft(b, &mut slots) {
            around.storage.ensure(above, STATION_SLOTS).slots = slots;
        }
        if move_one(around.storage, StoreKey::Block(above), STATION_SLOTS, 2..3, at, dst_cap) {
            return Some(Some(above));
        }
        return None;
    }
    let d = b.def();
    if d.storage > 0 && d.display.is_none() && !is_kinchest(b) {
        let cap = d.storage as usize;
        around.storage.ensure_loot(w, above, cap);
        if move_one(around.storage, StoreKey::Block(above), cap, 0..cap, at, dst_cap) {
            return Some(Some(above));
        }
        return None;
    }
    if let Some(cid) = crate_cart_at(around.carts, above) {
        if move_one(around.storage, StoreKey::Creature(cid), CRATE_CART_SLOTS, 0..CRATE_CART_SLOTS, at, dst_cap) {
            return Some(None);
        }
        return None;
    }
    // Pull one item from a ground drop resting over or inside the funnel mouth.
    let mut slots = around.storage.slots_at(at, dst_cap);
    let mut picked = None;
    for (idx, drop) in around.drops.list.iter_mut().enumerate() {
        if drop.body.tile == at.0 && drop.body.y >= at.1 as f32 + 0.3 && drop.body.y <= at.1 as f32 + 1.6 {
            let one = Stack { count: 1, ..drop.state.stack };
            let mut probe = slots.clone();
            if quick_move_to_box(&mut probe, one).is_none() {
                slots = probe;
                if drop.state.stack.count > 1 {
                    drop.state.stack.count -= 1;
                } else {
                    picked = Some(idx);
                }
                around.storage.ensure(at, dst_cap).slots = slots;
                if let Some(rm) = picked {
                    around.drops.list.remove(rm);
                }
                return Some(None);
            }
        }
    }
    None
}

/// Signal strength `0..=RANGE` from container slot fullness.
fn fullness_strength(slots: &[Option<Stack>], cap: usize) -> u8 {
    if cap == 0 {
        return 0;
    }
    let mut fill = 0.0f32;
    let mut any = false;
    for s in slots.iter().take(cap).flatten() {
        let max = s.item.def().max_stack.max(1) as f32;
        fill += (s.count as f32 / max).min(1.0);
        any = true;
    }
    if !any {
        return 0;
    }
    let frac = (fill / cap as f32).clamp(0.0, 1.0);
    (1 + (frac * (RANGE - 1) as f32).floor() as u8).min(RANGE)
}

/// Fullness strength `0..=RANGE` of the store or crate cart in cell `src`.
fn read_store_strength(w: &World, around: &Around, src: (u32, i32)) -> u8 {
    if !w.is_loaded(src.0) || !(0..w.spec().layers).contains(&src.1) {
        return 0;
    }
    let v = w.voxel(src.0, src.1);
    let b = v.block();
    if b == world::REEL_BOX {
        return v.state().min(RANGE);
    }
    if b == world::COMPOST_BIN {
        let s = v.state();
        return if s == 0 { 0 } else { ((u16::from(s) * u16::from(RANGE)) / u16::from(BIN_READY)).clamp(1, u16::from(RANGE)) as u8 };
    }
    if HIVES.contains(&b) {
        let s = v.state();
        return if s == 0 { 0 } else { ((u16::from(s) * u16::from(RANGE)) / u16::from(HONEY_FULL)).clamp(1, u16::from(RANGE)) as u8 };
    }
    if is_station_pipe(b) {
        let slots = around.storage.slots_at(src, STATION_SLOTS);
        return fullness_strength(&slots, STATION_SLOTS);
    }
    let cap = b.def().storage as usize;
    if cap > 0 {
        let slots = around.storage.slots_at(src, cap);
        return fullness_strength(&slots, cap);
    }
    if let Some(cid) = crate_cart_at(around.carts, src) {
        let slots = around.storage.slots_at(StoreKey::Creature(cid), CRATE_CART_SLOTS);
        return fullness_strength(&slots, CRATE_CART_SLOTS);
    }
    0
}

impl Signals {
    /// One step of the funnel at cell `c` facing `facing`.
    pub(super) fn update_funnel(&mut self, w: &mut World, around: &mut Around, c: Cell, at: (u32, i32), facing: u8) {
        if power_in(w, at) > 0 {
            return;
        }
        let cap = world::FUNNEL.def().storage as usize;
        let mut moved = false;
        // 1. Push one item from the funnel into the store it points at.
        if let Some(target) = ahead(w, at, facing)
            && w.is_loaded(target.0)
            && (0..w.spec().layers).contains(&target.1)
        {
            let slots = around.storage.slots_at(at, cap);
            for (i, slot) in slots.iter().enumerate() {
                let Some(st) = *slot else { continue };
                let one = Stack { count: 1, ..st };
                if let Some(key) = push_into(w, around, target, one) {
                    let mut updated = slots;
                    updated[i] = (st.count > 1).then(|| Stack { count: st.count - 1, ..st });
                    around.storage.ensure(at, cap).slots = updated;
                    around.storage.prune(at);
                    self.emptied.push(c);
                    if let StoreKey::Block(dst) = key {
                        let dst_c = w.cell_index(dst.0, dst.1);
                        self.emptied.push(dst_c);
                        w.signal_dirty.push(dst_c);
                    }
                    moved = true;
                    break;
                }
            }
        }
        // 2. Pull one item from a store, crate cart or drop above the funnel.
        if let Some(src_block) = pull_above(w, around, at, cap) {
            self.emptied.push(c);
            if let Some(src) = src_block {
                let src_c = w.cell_index(src.0, src.1);
                self.emptied.push(src_c);
                w.signal_dirty.push(src_c);
            }
            moved = true;
        }
        if moved {
            w.signal_dirty.push(c);
            self.look(c, FUNNEL_TICKS);
        }
    }

    /// Bring the signal reader at `at` up to date with the fullness of the
    /// store behind it.
    pub(super) fn update_reader(&mut self, w: &mut World, around: &Around, at: (u32, i32), state: u8, high: bool) {
        let side = reader_side(state);
        let strength = opposite(w, at.0, side)
            .and_then(|back| side_tile(w, at.0, back))
            .map_or(0, |u| read_store_strength(w, around, (u, at.1)));
        if strength != reader_strength(high, state) {
            w.set_edit(at.0, at.1, reader_voxel(side, strength));
        }
    }

    /// Bring the block watcher at cell `c` up to date: pulse when the voxel
    /// in front of it changes.
    pub(super) fn update_watcher(&mut self, w: &mut World, c: Cell, at: (u32, i32), state: u8, lit: bool) {
        let facing = state & 7;
        let front = ahead(w, at, facing)
            .filter(|&(u, j)| w.is_loaded(u) && (0..w.spec().layers).contains(&j))
            .map(|(u, j)| w.voxel(u, j))
            .unwrap_or(world::AIR.into());
        let prev = self.watcher_seen.insert(c, front);
        if let Some(old) = prev
            && old != front
            && !lit
        {
            w.set_edit(at.0, at.1, Voxel::new(world::WATCHER_LIT, facing));
            self.set_later(c, Voxel::new(world::WATCHER, facing), WATCHER_TICKS);
        } else if lit && !self.set_pending(c) {
            self.set_later(c, Voxel::new(world::WATCHER, facing), WATCHER_TICKS);
        }
    }

    /// Wake any funnel or reader affected by dropped items or crate carts.
    pub(super) fn wake_pipes(&mut self, w: &World, around: &Around) {
        if !w.signal_funnels.is_empty() {
            for d in &around.drops.list {
                let k = (d.body.y - 0.3).floor() as i32;
                for dk in [0, -1] {
                    let fk = k + dk;
                    if fk >= 0 && fk < w.spec().layers {
                        let fc = w.cell_index(d.body.tile, fk);
                        if w.signal_funnels.contains(&fc) {
                            self.look(fc, 0);
                        }
                    }
                }
            }
            for cart in &around.carts.list {
                if cart.kind != CartKind::Crate {
                    continue;
                }
                let k = cart.body.y.round() as i32;
                let t = cart.body.tile;
                for cell in std::iter::once((t, k - 1))
                    .chain(std::iter::once((t, k + 1)))
                    .chain(w.grid.neighbors(t).into_iter().map(|n| (n, k)))
                {
                    if (0..w.spec().layers).contains(&cell.1) {
                        let fc = w.cell_index(cell.0, cell.1);
                        if w.signal_funnels.contains(&fc) {
                            self.look(fc, 0);
                        }
                    }
                }
            }
        }
        if !w.signal_readers.is_empty() && !around.carts.list.is_empty() {
            for &rc in &w.signal_readers {
                self.look(rc, 0);
            }
        }
    }
}
