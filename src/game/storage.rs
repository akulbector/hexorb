//! Placeable storage containers (Hex crate, Iron coffer).
//!
//! Each realm owns a `Storage` map from a block or creature to non-empty
//! container slots, saved as `storage.bin` in that realm's folder. Single
//! player and LAN host share `apply_store_op` so slot rules never diverge.
//! Unified slot indices: `0..SLOTS` are the player's inventory (with armour
//! at `INV_SLOTS..SLOTS`), and `SLOTS..SLOTS + cap` are the container's.

use super::*;
use crate::craft::{Stack, INV_SLOTS, SLOTS};
use crate::net::{Msg, StoreKey, StoreOp, MAX_STORE_SLOTS, R, W};
use std::path::Path;

/// Format 5 allows typed names on stacks.
const MAGIC: &[u8; 8] = b"HEXS0005";
const OPEN_REACH: f32 = 7.5;
const KEEP_REACH: f32 = 9.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    pub slots: Vec<Option<Stack>>,
}

impl Container {
    pub fn empty(cap: usize) -> Self {
        Self { slots: vec![None; cap.min(MAX_STORE_SLOTS)] }
    }
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Storage {
    pub boxes: HashMap<StoreKey, Container>,
    /// Generated loot crates whose contents have already been rolled once.
    pub rolled: HashSet<Cell>,
}

impl Storage {
    /// Populate a generated structure crate once on first access, leaving an
    /// already-rolled (or emptied) crate untouched.
    pub fn ensure_loot(&mut self, world: &World, cell: Cell, cap: usize) {
        if cap == 0 || self.rolled.contains(&cell) {
            return;
        }
        let Some(table) = world.loot_table_at(cell.0, cell.1) else {
            return;
        };
        self.rolled.insert(cell);
        if self.boxes.get(&cell.into()).is_none_or(Container::is_empty) {
            let slots = crate::defs::loot::roll_loot(world.seed, cell.0, cell.1, table, cap.min(MAX_STORE_SLOTS));
            if slots.iter().any(Option::is_some) {
                self.boxes.insert(cell.into(), Container { slots });
            }
        }
    }

    pub fn loaded_pack(&self, id: u32) -> bool {
        self.boxes.get(&StoreKey::Creature(id)).is_some_and(|c| !c.is_empty())
    }

    pub fn slots_at(&self, key: impl Into<StoreKey>, cap: usize) -> Vec<Option<Stack>> {
        let cell = key.into();
        let cap = cap.min(MAX_STORE_SLOTS);
        let mut out = vec![None; cap];
        if let Some(c) = self.boxes.get(&cell) {
            let n = cap.min(c.slots.len());
            out[..n].copy_from_slice(&c.slots[..n]);
        }
        out
    }

    pub fn ensure(&mut self, key: impl Into<StoreKey>, cap: usize) -> &mut Container {
        let cell = key.into();
        let cap = cap.min(MAX_STORE_SLOTS);
        let c = self.boxes.entry(cell).or_insert_with(|| Container::empty(cap));
        c.slots.resize(cap, None);
        c
    }

    pub fn prune(&mut self, key: impl Into<StoreKey>) {
        let cell = key.into();
        if self.boxes.get(&cell).is_some_and(Container::is_empty) {
            self.boxes.remove(&cell);
        }
    }

    pub fn remove(&mut self, key: impl Into<StoreKey>) -> Option<Container> {
        let cell = key.into();
        self.boxes.remove(&cell)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut entries: Vec<(StoreKey, &Container)> = self.boxes.iter().filter(|(_, c)| !c.is_empty()).map(|(&k, v)| (k, v)).collect();
        entries.sort_unstable_by_key(|(c, _)| *c);
        let mut w = W(MAGIC.to_vec());
        w.u32(entries.len() as u32);
        for (key, c) in entries {
            key.write(&mut w);
            w.u8(c.slots.len() as u8);
            let filled: Vec<(u8, Stack)> = c.slots.iter().enumerate().filter_map(|(i, s)| s.map(|st| (i as u8, st))).collect();
            w.u8(filled.len() as u8);
            for (idx, st) in filled {
                w.u8(idx);
                st.write(&mut w);
            }
        }
        let mut rolled: Vec<Cell> = self.rolled.iter().copied().collect();
        rolled.sort_unstable();
        w.u32(rolled.len() as u32);
        for (tile, layer) in rolled {
            w.u32(tile);
            w.u16(layer as u16);
        }
        w.0
    }

    pub fn decode(data: &[u8], grid: &Grid) -> Result<Storage, String> {
        let (magic, body) = data.split_at_checked(8).ok_or("Storage file too short")?;
        let has_rolled = match magic {
            b"HEXS0001" | b"HEXS0002" => false,
            b"HEXS0003" | b"HEXS0004" | b"HEXS0005" => true,
            _ => return Err("Unknown storage format".into()),
        };
        let mut r = R::new(body);
        let count = r.count(7)?;
        let mut out = Storage::default();
        for _ in 0..count {
            let key = if magic == MAGIC || magic == b"HEXS0004" { StoreKey::read(&mut r)? } else {
                StoreKey::Block((r.u32()?, i32::from(r.u16()?)))
            };
            let cap = r.u8()? as usize;
            let filled = r.u8()? as usize;
            if cap == 0 || cap > MAX_STORE_SLOTS || filled > cap || filled.saturating_mul(7) > r.remaining() {
                return Err("Invalid container entry".into());
            }
            let valid_cell = match key {
                StoreKey::Block((tile, layer)) => grid.is_tile(tile) && (0..grid.spec.layers).contains(&layer),
                StoreKey::Creature(_) if cap == 9 || cap == cart::CRATE_CART_SLOTS => true,
                _ => return Err("Invalid saddlebags".into()),
            };
            let mut c = Container::empty(cap);
            for _ in 0..filled {
                let idx = r.u8()? as usize;
                let stack = Stack::read(&mut r)?;
                if idx >= cap {
                    return Err("Container slot out of range".into());
                }
                c.slots[idx] = stack;
            }
            if valid_cell && !c.is_empty() {
                out.boxes.insert(key, c);
            }
        }
        if has_rolled {
            let rcount = r.count(6)?;
            for _ in 0..rcount {
                let (tile, layer) = (r.u32()?, r.u16()? as i32);
                if grid.is_tile(tile) && (0..grid.spec.layers).contains(&layer) {
                    out.rolled.insert((tile, layer));
                }
            }
        }
        if !r.done() {
            return Err("Extra storage bytes".into());
        }
        Ok(out)
    }

    pub fn write_file(&self, path: &Path) -> std::io::Result<()> {
        if self.boxes.values().all(Container::is_empty) && self.rolled.is_empty() {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => return Ok(()),
            }
        }
        world::write_atomic(path, &self.encode())
    }

    pub fn read_file(path: &Path, grid: &Grid) -> Storage {
        let Ok(bytes) = std::fs::read(path) else { return Storage::default() };
        match Self::decode(&bytes, grid) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Skipped damaged storage file {}: {e}", path.display());
                Storage::default()
            }
        }
    }
}

pub(super) fn in_reach(w: &World, body: &player::Body, (t, k): Cell, max_blocks: f32) -> bool {
    if !w.grid.is_tile(t) || !w.is_loaded(t) || !(0..w.spec().layers).contains(&k) {
        return false;
    }
    let target = w.grid.center(t) * w.spec().radius(k as f32 + 0.5);
    let step = w.spec().radius(body.y + 1.0) - w.spec().radius(body.y);
    target.distance(body.world_at(w.spec(), 1.5)) <= max_blocks * step
}

fn owns_pack(realm: &realm::Realm, id: u32, owner: mobs::OwnerKey) -> bool {
    if realm.carts.is_crate(id) {
        return true;
    }
    realm.mobs.index_of(id).is_some_and(|i| {
        let bond = realm.mobs.list[i].state.bond;
        bond.pack && bond.owner == Some(owner)
    })
}

fn capacity(realm: &realm::Realm, key: StoreKey) -> usize {
    let w = &realm.world;
    match key {
        StoreKey::Block((t, k)) if w.grid.is_tile(t) && w.is_loaded(t) && (0..w.spec().layers).contains(&k)
            && w.get(t, k).def().display.is_none() => w.get(t, k).def().storage as usize,
        StoreKey::Creature(id) if realm.carts.is_crate(id) => cart::CRATE_CART_SLOTS,
        StoreKey::Creature(id) if realm.mobs.index_of(id).is_some_and(|i| realm.mobs.list[i].state.bond.pack) => 9,
        _ => 0,
    }
}

fn near(realm: &realm::Realm, body: &player::Body, key: StoreKey, reach: f32) -> bool {
    let at = match key {
        StoreKey::Block(cell) => cell,
        StoreKey::Creature(id) => {
            if let Some(c) = realm.carts.by_id(id) {
                (c.body.tile, c.body.y as i32)
            } else {
                let Some(i) = realm.mobs.index_of(id) else { return false };
                let b = &realm.mobs.list[i].body;
                (b.tile, b.y as i32)
            }
        }
    };
    in_reach(&realm.world, body, at, reach)
}

fn can_merge(a: Stack, b: Stack) -> bool {
    let max = a.item.def().max_stack;
    a.item == b.item && max > 1 && a.durability == 0 && b.durability == 0 && b.count < max
}

fn merge_into(src: &mut Option<Stack>, dst: &mut Option<Stack>) -> bool {
    let (Some(mut a), Some(mut b)) = (*src, *dst) else { return false };
    if !can_merge(a, b) {
        return false;
    }
    let put = (a.item.def().max_stack - b.count).min(a.count);
    b.count += put;
    a.count -= put;
    *dst = Some(b);
    *src = if a.count == 0 { None } else { Some(a) };
    true
}

fn get_unified(inv: &Inventory, box_slots: &[Option<Stack>], idx: usize) -> Option<Option<Stack>> {
    if idx < SLOTS {
        Some(inv.slot(idx))
    } else {
        box_slots.get(idx - SLOTS).copied()
    }
}

fn set_unified(inv: &mut Inventory, box_slots: &mut [Option<Stack>], idx: usize, val: Option<Stack>) {
    if idx < SLOTS {
        let mut all = *inv.slots();
        all[idx] = val;
        inv.set_slots(all);
    } else if let Some(s) = box_slots.get_mut(idx - SLOTS) {
        *s = val;
    }
}

fn fits_unified(inv: &Inventory, idx: usize, val: Option<Stack>) -> bool {
    idx >= SLOTS || inv.fits(idx, val)
}

pub(super) fn quick_move_to_box(box_slots: &mut [Option<Stack>], mut st: Stack) -> Option<Stack> {
    let d = st.item.def();
    let max = d.max_stack;
    if max > 1 && d.durability == 0 {
        for slot in box_slots.iter_mut().flatten() {
            if slot.item == st.item && slot.count < max {
                let put = (max - slot.count).min(st.count);
                slot.count += put;
                st.count -= put;
                if st.count == 0 {
                    return None;
                }
            }
        }
    }
    for slot in box_slots.iter_mut() {
        if slot.is_none() {
            let put = max.min(st.count);
            *slot = Some(Stack { count: put, ..st });
            st.count -= put;
            if st.count == 0 {
                return None;
            }
        }
    }
    Some(st)
}

fn allowed(w: &World, cell: StoreKey, inv: &Inventory, op: StoreOp) -> bool {
    let StoreKey::Block((t, k)) = cell else { return true };
    if !w.grid.is_tile(t) || !(0..w.spec().layers).contains(&k) { return false; }
    if !w.get(t, k).def().books_only { return true; }
    let pack_slot = match op {
        StoreOp::QuickMove { slot } => slot,
        StoreOp::MoveOrSwap { from, to } | StoreOp::Split { from, to } => {
            if (from as usize >= SLOTS) == (to as usize >= SLOTS) { return true; }
            from.min(to)
        }
    };
    inv.slot(pack_slot as usize).is_none_or(|s| s.item == craft::BOOK)
}

/// Apply one container operation across player `inv` and `box_slots`.
pub(super) fn apply_store_op(inv: &mut Inventory, box_slots: &mut [Option<Stack>], op: StoreOp) -> bool {
    let total = SLOTS + box_slots.len();
    match op {
        StoreOp::MoveOrSwap { from, to } => {
            let (from, to) = (from as usize, to as usize);
            if from >= total || to >= total || from == to {
                return false;
            }
            if from < SLOTS && to < SLOTS {
                return inv.move_or_swap(from, to);
            }
            let (mut a, mut b) = (get_unified(inv, box_slots, from).flatten(), get_unified(inv, box_slots, to).flatten());
            if a.is_none() && b.is_none() {
                return false;
            }
            if merge_into(&mut a, &mut b) {
                set_unified(inv, box_slots, from, a);
                set_unified(inv, box_slots, to, b);
                return true;
            }
            if !fits_unified(inv, from, b) || !fits_unified(inv, to, a) {
                return false;
            }
            set_unified(inv, box_slots, from, b);
            set_unified(inv, box_slots, to, a);
            true
        }
        StoreOp::Split { from, to } => {
            let (from, to) = (from as usize, to as usize);
            let is_armour = |i: usize| (INV_SLOTS..SLOTS).contains(&i);
            if from >= total || to >= total || from == to || is_armour(from) || is_armour(to) {
                return false;
            }
            if from < SLOTS && to < SLOTS {
                return inv.split(from, to);
            }
            let Some(mut src) = get_unified(inv, box_slots, from).flatten() else { return false };
            let max = src.item.def().max_stack;
            if src.count < 2 || max <= 1 || src.durability != 0 {
                return false;
            }
            let half = src.count.div_ceil(2);
            match get_unified(inv, box_slots, to).flatten() {
                None => {
                    src.count -= half;
                    set_unified(inv, box_slots, from, Some(src));
                    set_unified(inv, box_slots, to, Some(Stack { count: half, ..src }));
                    true
                }
                Some(mut dst) if can_merge(src, dst) => {
                    let put = half.min(max - dst.count);
                    src.count -= put;
                    dst.count += put;
                    set_unified(inv, box_slots, from, Some(src));
                    set_unified(inv, box_slots, to, Some(dst));
                    true
                }
                _ => false,
            }
        }
        StoreOp::QuickMove { slot } => {
            let slot = slot as usize;
            if slot >= total {
                return false;
            }
            if slot < SLOTS {
                let Some(st) = inv.slot(slot) else { return false };
                let left = quick_move_to_box(box_slots, st);
                if left == Some(st) {
                    return false;
                }
                set_unified(inv, box_slots, slot, left);
                true
            } else {
                let Some(st) = box_slots[slot - SLOTS] else { return false };
                let left = inv.add_stack(st);
                if left == Some(st) {
                    return false;
                }
                box_slots[slot - SLOTS] = left;
                true
            }
        }
    }
}

impl Game {
    pub(super) fn open_storage(&mut self, key: impl Into<StoreKey>) {
        let cell = key.into();
        let cap = capacity(&self.realm, cell);
        if cap == 0 || !near(&self.realm, &self.player.body, cell, OPEN_REACH) {
            return;
        }
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::OpenStore { cell });
            return;
        }
        if let StoreKey::Creature(id) = cell && !owns_pack(&self.realm, id, mobs::owner_key("")) { return; }
        if let StoreKey::Block(at) = cell { self.realm.storage.ensure_loot(&self.realm.world, at, cap); }
        let slots = self.realm.storage.slots_at(cell, cap);
        self.craft_open = true;
        self.inv_ui.clear();
        self.inv_ui.store = Some(inv_ui::OpenStore::new(cell, slots));
        self.refresh_stand();
        self.ungrab = true;
    }

    pub(super) fn store_op(&mut self, op: StoreOp) -> bool {
        let Some(open) = &mut self.inv_ui.store else { return false };
        let cell = open.cell;
        let cap = open.slots.len();
        if !allowed(&self.realm.world, cell, &self.inv, op) { return false; }
        if self.role.is_guest() {
            // The guest only asks: the host's answer moves the stack, so a
            // stack two players race for never shows in both packs.
            let ok = apply_store_op(&mut self.inv.clone(), &mut open.slots.clone(), op);
            if ok && let Role::Guest(g) = &mut self.role {
                g.conn.send(&Msg::StoreAction { cell, op });
            }
            return ok;
        }
        if capacity(&self.realm, cell) != cap {
            self.close_craft();
            return false;
        }
        let ok = apply_store_op(&mut self.inv, &mut self.realm.storage.ensure(cell, cap).slots, op);
        self.realm.storage.prune(cell);
        if ok {
            let latest = self.realm.storage.slots_at(cell, cap);
            if let Some(open) = &mut self.inv_ui.store {
                open.slots = latest.clone();
            }
            self.refresh_stand();
            self.broadcast_store(cell, &latest);
        }
        ok
    }

    /// Drop every item stored in `cell` when its container block breaks, and
    /// close any player currently viewing it.
    pub(super) fn drop_storage(&mut self, cell: Cell, toward: Vec3) {
        let cap = self.realm.world.get(cell.0, cell.1).def().storage as usize;
        if cap > 0 {
            self.realm.storage.ensure_loot(&self.realm.world, cell, cap);
        }
        if let Some(c) = self.realm.storage.remove(cell) {
            let w = &self.realm.world;
            let base = w.grid.center(cell.0) * w.spec().radius(cell.1 as f32 + 0.6);
            let (e1, e2) = planet::tangent_frame(w.grid.center(cell.0));
            for (i, st) in c.slots.into_iter().enumerate().filter_map(|(i, s)| s.map(|st| (i, st))) {
                let ang = i as f32 * 1.1;
                let d = self.realm.drops.spawn(w, base, st);
                d.body.vel = (e1 * ang.cos() + e2 * ang.sin()) * 2.2 + mobs::toward(d.body.dir, toward) * 1.5;
                d.body.vy = 4.2 + (i % 3) as f32 * 0.6;
            }
        }
        self.close_store(cell.into());
    }

    pub(super) fn close_store(&mut self, cell: StoreKey) {
        if self.here() && self.inv_ui.store.as_ref().is_some_and(|s| s.cell == cell) {
            self.close_craft();
        }
        let realm = self.realm.id;
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == realm && c.open_store == Some(cell)) {
                c.open_store = None;
                c.conn.send(&Msg::StoreContents { cell, slots: Vec::new() });
            }
        }
    }

    /// Show whoever has `cell` open what it holds now.
    pub(super) fn store_changed(&mut self, cell: Cell) {
        let cap = self.realm.world.get(cell.0, cell.1).def().storage as usize;
        let latest = self.realm.storage.slots_at(cell, cap);
        self.broadcast_store(cell.into(), &latest);
    }

    fn broadcast_store(&mut self, cell: StoreKey, slots: &[Option<Stack>]) {
        if let StoreKey::Block(at) = cell && self.realm.world.is_loaded(at.0) {
            let ci = self.realm.world.cell_index(at.0, at.1);
            self.realm.world.signal_dirty.push(ci);
        }
        if self.here() && self.inv_ui.refresh_store(cell, slots) { self.refresh_stand(); }
        let realm = self.realm.id;
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == realm && c.open_store == Some(cell)) {
                c.conn.send(&Msg::StoreContents { cell, slots: slots.to_vec() });
            }
        }
    }

    pub(super) fn host_open_store(&mut self, id: u16, cell: StoreKey) {
        let cap = capacity(&self.realm, cell);
        if cap == 0 {
            return;
        }
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        if !c.body.as_ref().is_some_and(|b| near(&self.realm, b, cell, OPEN_REACH)) {
            return;
        }
        if let StoreKey::Creature(mid) = cell
            && !owns_pack(&self.realm, mid, mobs::owner_key(&c.name)) { return; }
        c.open_store = Some(cell);
        if let StoreKey::Block(at) = cell { self.realm.storage.ensure_loot(&self.realm.world, at, cap); }
        let slots = self.realm.storage.slots_at(cell, cap);
        c.conn.send(&Msg::StoreContents { cell, slots });
    }

    pub(super) fn host_close_store(&mut self, id: u16) {
        if let Role::Host(h) = &mut self.role
            && let Some(c) = h.clients.iter_mut().find(|c| c.id == id)
        {
            c.open_store = None;
        }
    }

    pub(super) fn host_store_action(&mut self, id: u16, cell: StoreKey, op: StoreOp) {
        let cap = capacity(&self.realm, cell);
        let mut updated = None;
        {
            let Role::Host(h) = &mut self.role else { return };
            let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
            let ok_open = cap > 0
                && c.open_store == Some(cell)
                && c.body.as_ref().is_some_and(|b| near(&self.realm, b, cell, KEEP_REACH));
            if !ok_open {
                c.open_store = None;
                c.conn.send(&Msg::StoreContents { cell, slots: Vec::new() });
                c.sync_inventory();
                return;
            }
            let changed = allowed(&self.realm.world, cell, &c.inv, op)
                && apply_store_op(&mut c.inv, &mut self.realm.storage.ensure(cell, cap).slots, op);
            self.realm.storage.prune(cell);
            c.sync_inventory();
            if changed {
                updated = Some(self.realm.storage.slots_at(cell, cap));
            } else {
                c.conn.send(&Msg::StoreContents { cell, slots: self.realm.storage.slots_at(cell, cap) });
            }
        }
        if let Some(slots) = updated {
            self.broadcast_store(cell, &slots);
        }
    }

    pub(super) fn guest_store_contents(&mut self, cell: StoreKey, slots: Vec<Option<Stack>>) {
        if slots.is_empty() {
            if self.inv_ui.store.as_ref().is_some_and(|s| s.cell == cell) {
                self.close_craft();
            }
            return;
        }
        if self.inv_ui.refresh_store(cell, &slots) {
            self.refresh_stand();
            return;
        }
        self.craft_open = true;
        self.inv_ui.clear();
        self.inv_ui.store = Some(inv_ui::OpenStore::new(cell, slots));
        self.refresh_stand();
        self.ungrab = true;
    }

    /// Close any open container whose block vanished or moved out of reach.
    pub(super) fn check_open_stores(&mut self) {
        if self.here() && let Some(open) = &self.inv_ui.store {
            let cell = open.cell;
            let gone = capacity(&self.realm, cell) != open.slots.len()
                || !near(&self.realm, &self.player.body, cell, KEEP_REACH);
            if gone {
                self.close_craft();
            }
        }
        let realm = self.realm.id;
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == realm) {
                let Some(cell) = c.open_store else { continue };
                let gone = capacity(&self.realm, cell) == 0
                    || !c.body.as_ref().is_some_and(|b| near(&self.realm, b, cell, KEEP_REACH));
                if gone {
                    c.open_store = None;
                    c.conn.send(&Msg::StoreContents { cell, slots: Vec::new() });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::realms::RealmId;

    fn game() -> Game {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g
    }

    #[test]
    fn store_ops_move_merge_split_quick_move_and_guard_armour() {
        let mut inv = Inventory::new();
        inv.add(craft::STONE, 10);
        inv.add(craft::IRON_HELM, 1);
        let mut bx = vec![None; 18];
        let b0 = SLOTS as u8;
        let b1 = (SLOTS + 1) as u8;
        // Split half of player slot 0 (10 stone) into container slot 0.
        assert!(apply_store_op(&mut inv, &mut bx, StoreOp::Split { from: 0, to: b0 }));
        assert_eq!(inv.slot(0), Stack::new(craft::STONE, 5));
        assert_eq!(bx[0], Stack::new(craft::STONE, 5));
        // Merge remaining 5 into container slot 0.
        assert!(apply_store_op(&mut inv, &mut bx, StoreOp::MoveOrSwap { from: 0, to: b0 }));
        assert_eq!(inv.slot(0), None);
        assert_eq!(bx[0], Stack::new(craft::STONE, 10));
        // Non-armour from container cannot swap into head armour slot.
        let head = craft::armour_slot(crate::defs::items::ArmourSlot::Head) as u8;
        assert!(!apply_store_op(&mut inv, &mut bx, StoreOp::MoveOrSwap { from: b0, to: head }));
        // Quick-move helm into container, then stone back to player.
        assert!(apply_store_op(&mut inv, &mut bx, StoreOp::QuickMove { slot: 1 }));
        assert_eq!(inv.slot(1), None);
        assert_eq!(bx[1], Stack::new(craft::IRON_HELM, 1));
        assert!(apply_store_op(&mut inv, &mut bx, StoreOp::QuickMove { slot: b0 }));
        assert_eq!(bx[0], None);
        assert_eq!(inv.count(craft::STONE), 10);
        // Quick-move helm straight into player's head armour via MoveOrSwap works.
        assert!(apply_store_op(&mut inv, &mut bx, StoreOp::MoveOrSwap { from: b1, to: head }));
        assert_eq!(inv.slot(head as usize), Stack::new(craft::IRON_HELM, 1));
    }

    #[test]
    fn storage_save_roundtrips_and_rejects_bad_input() {
        let grid = Grid::new(planet::PlanetSpec::new(40));
        let mut s = Storage::default();
        let c = s.ensure((5, 51), 18);
        c.slots[0] = Stack::new(craft::BRICK, 12);
        c.slots[17] = Stack::with_durability(craft::IRON_PICK, 1, 77);
        c.slots[17].as_mut().unwrap().mark = Some(craft::boon::Mark{boon:craft::boon::Boon::Mend,rank:1});
        c.slots[17].as_mut().unwrap().name = craft::mend::item_name("Deep pick").unwrap();
        let bytes = s.encode();
        let back = Storage::decode(&bytes, &grid).unwrap();
        assert_eq!(back, s);
        let mut older = bytes.clone();
        older[..8].copy_from_slice(b"HEXS0004");
        assert_eq!(Storage::decode(&older, &grid).unwrap(), s, "format 4 still loads");
        // Legacy HEXS0002 payload without rolled count still loads cleanly.
        let mut legacy = b"HEXS0002".to_vec();
        legacy.extend_from_slice(&bytes[8..12]);
        legacy.extend_from_slice(&bytes[13..bytes.len() - 4]);
        assert_eq!(Storage::decode(&legacy, &grid).unwrap(), s);
        legacy[..8].copy_from_slice(b"HEXS0003");
        legacy.extend_from_slice(&[0; 4]);
        assert_eq!(Storage::decode(&legacy, &grid).unwrap(), s);
        let key = StoreKey::Creature(5);
        s.ensure(key, 9).slots[8] = Stack::new(craft::LOAF, 3);
        let mut encoded = s.encode();
        assert_eq!(Storage::decode(&encoded, &grid).unwrap(), s);
        encoded[12] = 2;
        assert!(Storage::decode(&encoded, &grid).is_err());
        // Rolled crates survive round-trip even when emptied.
        s.rolled.insert((5, 51));
        s.boxes.clear();
        let rolled_bytes = s.encode();
        assert_eq!(Storage::decode(&rolled_bytes, &grid).unwrap(), s);
        for cut in 0..rolled_bytes.len() {
            assert!(Storage::decode(&rolled_bytes[..cut], &grid).is_err(), "cut at {cut}");
        }
        let mut huge = MAGIC.to_vec();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(Storage::decode(&huge, &grid).is_err());
        let mut huge_rolled = MAGIC.to_vec();
        huge_rolled.extend_from_slice(&0u32.to_le_bytes());
        huge_rolled.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(Storage::decode(&huge_rolled, &grid).is_err());
        let mut bad_cap = MAGIC.to_vec();
        bad_cap.extend_from_slice(&1u32.to_le_bytes());
        bad_cap.push(0);
        bad_cap.extend_from_slice(&5u32.to_le_bytes());
        bad_cap.extend_from_slice(&51u16.to_le_bytes());
        bad_cap.push(99); // cap > MAX_STORE_SLOTS
        bad_cap.push(0);
        assert!(Storage::decode(&bad_cap, &grid).is_err());
        let mut bad_idx = MAGIC.to_vec();
        bad_idx.extend_from_slice(&1u32.to_le_bytes());
        bad_idx.push(0);
        bad_idx.extend_from_slice(&5u32.to_le_bytes());
        bad_idx.extend_from_slice(&51u16.to_le_bytes());
        bad_idx.push(18);
        bad_idx.push(1);
        bad_idx.push(18); // slot >= cap
        bad_idx.extend_from_slice(&[1, 0, 1, 0, 0, 0]);
        assert!(Storage::decode(&bad_idx, &grid).is_err());
    }

    #[test]
    fn breaking_a_container_drops_all_contents_and_closes_screen() {
        let mut g = game();
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[0];
        g.realm.world.set_edit(t, 51, world::CRATE);
        g.inv.add(craft::LOAF, 5);
        g.open_storage((t, 51));
        assert!(g.craft_open && g.inv_ui.store.is_some());
        assert!(g.store_op(StoreOp::QuickMove { slot: 0 }));
        assert_eq!(g.inv.count(craft::LOAF), 0);
        g.drop_storage((t, 51), g.player.up());
        assert!(!g.craft_open && g.inv_ui.store.is_none());
        assert!(g.realm.storage.boxes.is_empty());
        assert_eq!(g.realm.drops.list.len(), 1);
        assert_eq!(g.realm.drops.list[0].state.stack, Stack::new(craft::LOAF, 5).unwrap());
    }

    #[test]
    fn storage_saves_and_loads_in_both_realms() {
        let dir = std::env::temp_dir().join(format!("hexorb-storage-realms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Store", 40, g.world_seed), old_file: None });
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 52, world::CRATE);
        g.realm.storage.ensure((t, 52), 18).slots[2] = Stack::new(craft::GLIMMER, 9);
        let up = g.player.up();
        g.enter_realm(RealmId::CORE, up, 80.0);
        let map = world::stream::RegionMap::new(&g.realm.world.grid);
        g.realm.world.load_near(&map, &[up], 20.0, 2);
        let ct = g.player.body.tile;
        g.realm.world.set_edit(ct, 70, world::COFFER);
        g.realm.storage.ensure((ct, 70), 36).slots[30] = Stack::new(craft::HEARTSTONE, 4);
        g.write_place().unwrap();
        let mut back = game();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(back.realm.id, RealmId::CORE);
        assert_eq!(back.realm.storage.slots_at((ct, 70), 36)[30], Stack::new(craft::HEARTSTONE, 4));
        let surf = back.in_realm(RealmId::SURFACE, |g| g.realm.storage.slots_at((t, 52), 18)[2]);
        assert_eq!(surf, Some(Stack::new(craft::GLIMMER, 9)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loot_crate_rolls_once_and_stays_empty_after_emptying_and_reload() {
        let dir = std::env::temp_dir().join(format!("hexorb-loot-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Loot", 40, g.world_seed), old_file: None });
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[0];
        g.realm.world.set_raw(t, 51, world::CRATE);
        g.realm.world.region_mut(Grid::region_of(t)).unwrap().loot_crates.push((t, 51, crate::defs::loot::LootTable::Mine));
        g.open_storage((t, 51));
        let first = g.inv_ui.store.as_ref().unwrap().slots.clone();
        assert!(first.iter().any(Option::is_some), "first open populates crate");
        assert_eq!(first, crate::defs::loot::roll_loot(g.realm.world.seed, t, 51, crate::defs::loot::LootTable::Mine, 18));
        // Empty every slot from the crate into inventory.
        for i in 0..18 {
            if g.inv_ui.store.as_ref().unwrap().slots[i].is_some() {
                assert!(g.store_op(StoreOp::QuickMove { slot: (SLOTS + i) as u8 }));
            }
        }
        assert!(g.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none));
        g.close_craft();
        // Re-opening must NOT refill it.
        g.open_storage((t, 51));
        assert!(g.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none));
        // Saving and reloading must ALSO keep it empty.
        g.write_place().unwrap();
        let mut back = game();
        back.realm.world.set_raw(t, 51, world::CRATE);
        back.realm.world.region_mut(Grid::region_of(t)).unwrap().loot_crates.push((t, 51, crate::defs::loot::LootTable::Mine));
        back.open_place(Place::at(dir.clone()).unwrap());
        back.open_storage((t, 51));
        assert!(back.inv_ui.store.as_ref().unwrap().slots.iter().all(Option::is_none), "emptied loot crate must stay empty on reload");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
