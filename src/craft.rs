//! Slot inventory, crafting and digging speed. The item, block and recipe
//! tables are in `defs`.

pub use crate::defs::items::*;
pub use crate::defs::recipes::*;
use crate::planet::LAYERS;
use crate::world::{Block, World};

/// Hotbar slots (indices 0..HOTBAR_SLOTS).
pub const HOTBAR_SLOTS: usize = 9;
/// Storage rows below/above the hotbar.
pub const STORAGE_ROWS: usize = 3;
/// Total slots in a player inventory (hotbar + storage rows).
pub const INV_SLOTS: usize = HOTBAR_SLOTS + STORAGE_ROWS * HOTBAR_SLOTS;

pub fn recipe_text(r: &Recipe) -> String {
    let ins: Vec<String> = r.inputs.iter().map(|(i, n)| format!("{n} {}", i.name())).collect();
    match r.station {
        Some(st) => format!("{} {} <- {} [{}]", r.output.1, r.output.0.name(), ins.join(" + "), st.name()),
        None => format!("{} {} <- {}", r.output.1, r.output.0.name(), ins.join(" + ")),
    }
}

/// True if block `station` is placed within reach of `(tile, y)`.
pub fn has_station_near(world: &World, tile: u32, y: f32, station: Block) -> bool {
    let y0 = (y.floor() as i32 - 3).max(0);
    let y1 = (y.floor() as i32 + 4).min(LAYERS - 1);
    for t in world.grid.ring(tile, 4) {
        for k in y0..=y1 {
            if world.get(t, k) == station {
                return true;
            }
        }
    }
    false
}

/// One occupied inventory slot: an item id, a non-zero count up to
/// `item.def().max_stack`, and remaining durability for tools (0 otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub item: Item,
    pub count: u16,
    pub durability: u16,
}

impl Stack {
    /// A fresh stack of `count` of `item` (clamped to `max_stack`), or None
    /// if `item == NOTHING` or `count == 0`.
    pub fn new(item: Item, count: u16) -> Option<Stack> {
        if item == NOTHING || count == 0 {
            return None;
        }
        Stack::with_durability(item, count, item.def().durability)
    }

    /// A stack with explicit remaining durability; broken tools (durability 0)
    /// and empty counts become None.
    pub fn with_durability(item: Item, count: u16, durability: u16) -> Option<Stack> {
        if item == NOTHING || count == 0 {
            return None;
        }
        let d = item.def();
        let dur = if d.durability > 0 {
            if durability == 0 {
                return None;
            }
            durability.min(d.durability)
        } else {
            0
        };
        Some(Stack { item, count: count.min(d.max_stack), durability: dur })
    }

    pub fn max_durability(self) -> u16 {
        self.item.def().durability
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftError {
    MissingMaterials,
    MissingStation(Block),
    InventoryFull,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    /// Fixed slot array: 0..HOTBAR_SLOTS is the hotbar, the rest is storage.
    slots: [Option<Stack>; INV_SLOTS],
}

impl Default for Inventory {
    fn default() -> Inventory {
        Inventory::new()
    }
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory { slots: [None; INV_SLOTS] }
    }

    pub fn from_slots(slots: [Option<Stack>; INV_SLOTS]) -> Inventory {
        Inventory { slots }
    }

    pub fn slot(&self, idx: usize) -> Option<Stack> {
        self.slots.get(idx).copied().flatten()
    }

    pub fn slots(&self) -> &[Option<Stack>; INV_SLOTS] {
        &self.slots
    }

    pub fn set_slots(&mut self, slots: [Option<Stack>; INV_SLOTS]) {
        self.slots = slots;
    }

    pub fn hotbar_item(&self, idx: usize) -> Item {
        self.slot(idx).map_or(NOTHING, |s| s.item)
    }

    pub fn hotbar_items(&self) -> [Item; HOTBAR_SLOTS] {
        let mut h = [NOTHING; HOTBAR_SLOTS];
        for (i, slot) in h.iter_mut().enumerate() {
            *slot = self.hotbar_item(i);
        }
        h
    }

    pub fn find_in_hotbar(&self, item: Item) -> Option<usize> {
        (0..HOTBAR_SLOTS).find(|&i| self.hotbar_item(i) == item)
    }

    pub fn count(&self, item: Item) -> u32 {
        if item == NOTHING {
            return 0;
        }
        self.slots.iter().flatten().filter(|s| s.item == item).map(|s| s.count as u32).sum()
    }

    /// True if `n` of `item` can all fit without overflowing the inventory.
    #[cfg(test)]
    pub fn can_add(&self, item: Item, n: u32) -> bool {
        if item == NOTHING || n == 0 {
            return true;
        }
        let max = item.def().max_stack as u32;
        let stackable = max > 1 && item.def().durability == 0;
        let mut space = 0u32;
        for slot in &self.slots {
            match slot {
                Some(s) if stackable && s.item == item => space += max.saturating_sub(s.count as u32),
                None => space += max,
                _ => {}
            }
            if space >= n {
                return true;
            }
        }
        false
    }

    /// Add up to `n` fresh copies of `item`, topping up partial stacks first
    /// then filling empty slots (hotbar first, then storage). Returns the
    /// number of items that could not fit (0 when everything fit).
    pub fn add(&mut self, item: Item, mut n: u32) -> u32 {
        if item == NOTHING || n == 0 {
            return 0;
        }
        let max = item.def().max_stack as u32;
        while n > 0 {
            let chunk = n.min(max) as u16;
            let Some(st) = Stack::new(item, chunk) else { break };
            match self.add_stack(st) {
                None => n -= chunk as u32,
                Some(left) => {
                    n -= (chunk - left.count) as u32;
                    break;
                }
            }
        }
        n
    }

    /// Add a specific stack (preserving tool durability, e.g. from a ground
    /// pickup). Returns any leftover stack that did not fit, or None when the
    /// whole stack entered the inventory.
    pub fn add_stack(&mut self, mut stack: Stack) -> Option<Stack> {
        if stack.item == NOTHING || stack.count == 0 {
            return None;
        }
        let d = stack.item.def();
        let max = d.max_stack;
        if max > 1 && d.durability == 0 {
            for slot in self.slots.iter_mut().flatten() {
                if slot.item == stack.item && slot.count < max {
                    let put = (max - slot.count).min(stack.count);
                    slot.count += put;
                    stack.count -= put;
                    if stack.count == 0 {
                        return None;
                    }
                }
            }
        }
        for slot in &mut self.slots {
            if slot.is_none() {
                let put = max.min(stack.count);
                *slot = Stack::with_durability(stack.item, put, stack.durability);
                stack.count -= put;
                if stack.count == 0 {
                    return None;
                }
            }
        }
        Some(stack)
    }

    /// Remove `n` of `item` atomically across slots (taking from storage
    /// before the hotbar so the player's hotbar stays ready).
    pub fn remove(&mut self, item: Item, mut n: u32) -> bool {
        if n == 0 {
            return true;
        }
        if item == NOTHING || self.count(item) < n {
            return false;
        }
        for idx in (0..INV_SLOTS).rev() {
            if let Some(s) = &mut self.slots[idx] {
                if s.item == item {
                    let take = (s.count as u32).min(n) as u16;
                    s.count -= take;
                    n -= take as u32;
                    if s.count == 0 {
                        self.slots[idx] = None;
                    }
                    if n == 0 {
                        return true;
                    }
                }
            }
        }
        true
    }

    /// Take up to `n` items from one slot, clearing it when empty.
    pub fn take_from_slot(&mut self, idx: usize, n: u16) -> Option<Stack> {
        if n == 0 || idx >= INV_SLOTS {
            return None;
        }
        let s = self.slots[idx]?;
        let take = s.count.min(n);
        if take == s.count {
            self.slots[idx] = None;
            Some(s)
        } else {
            self.slots[idx] = Some(Stack { count: s.count - take, ..s });
            Some(Stack { count: take, ..s })
        }
    }

    /// Swap two slots unconditionally.
    pub fn swap(&mut self, a: usize, b: usize) -> bool {
        if a >= INV_SLOTS || b >= INV_SLOTS || a == b {
            return false;
        }
        self.slots.swap(a, b);
        true
    }

    /// Merge `from` into `to` when both hold the same stackable item and `to`
    /// has room; otherwise swap them.
    pub fn move_or_swap(&mut self, from: usize, to: usize) -> bool {
        if from >= INV_SLOTS || to >= INV_SLOTS || from == to {
            return false;
        }
        if let (Some(mut a), Some(mut b)) = (self.slots[from], self.slots[to]) {
            let max = a.item.def().max_stack;
            if a.item == b.item && max > 1 && a.durability == 0 && b.durability == 0 && b.count < max {
                let put = (max - b.count).min(a.count);
                b.count += put;
                a.count -= put;
                self.slots[to] = Some(b);
                self.slots[from] = if a.count == 0 { None } else { Some(a) };
                return true;
            }
        }
        self.slots.swap(from, to);
        true
    }

    /// Split half of the stack in `from` into `to` (which must be empty or
    /// hold the same stackable item with room).
    pub fn split(&mut self, from: usize, to: usize) -> bool {
        if from >= INV_SLOTS || to >= INV_SLOTS || from == to {
            return false;
        }
        let Some(mut src) = self.slots[from] else { return false };
        let max = src.item.def().max_stack;
        if src.count < 2 || max <= 1 || src.durability != 0 {
            return false;
        }
        let half = src.count.div_ceil(2);
        match self.slots[to] {
            None => {
                src.count -= half;
                self.slots[from] = Some(src);
                self.slots[to] = Some(Stack { item: src.item, count: half, durability: 0 });
                true
            }
            Some(mut dst) if dst.item == src.item && dst.durability == 0 && dst.count < max => {
                let put = half.min(max - dst.count);
                src.count -= put;
                dst.count += put;
                self.slots[from] = Some(src);
                self.slots[to] = Some(dst);
                true
            }
            _ => false,
        }
    }

    /// Spend `amount` durability on the tool in `idx`. If durability reaches
    /// zero the tool is removed and its item id is returned.
    pub fn damage_slot(&mut self, idx: usize, amount: u16) -> Option<Item> {
        if amount == 0 || idx >= INV_SLOTS {
            return None;
        }
        let mut s = self.slots[idx]?;
        if s.max_durability() == 0 {
            return None;
        }
        s.durability = s.durability.saturating_sub(amount);
        if s.durability == 0 {
            self.slots[idx] = None;
            Some(s.item)
        } else {
            self.slots[idx] = Some(s);
            None
        }
    }

    pub fn can_craft_with(&self, r: &Recipe, has_station: impl Fn(Block) -> bool) -> bool {
        if let Some(st) = r.station {
            if !has_station(st) {
                return false;
            }
        }
        r.inputs.iter().all(|(i, n)| self.count(*i) >= *n)
    }

    /// Craft recipe `r` atomically: if a required station is absent, materials
    /// are missing, or the output cannot fit even after consuming inputs,
    /// nothing is changed.
    pub fn craft_with(&mut self, r: &Recipe, has_station: impl Fn(Block) -> bool) -> Result<(), CraftError> {
        if let Some(st) = r.station {
            if !has_station(st) {
                return Err(CraftError::MissingStation(st));
            }
        }
        if !r.inputs.iter().all(|(i, n)| self.count(*i) >= *n) {
            return Err(CraftError::MissingMaterials);
        }
        let mut next = self.clone();
        for &(i, n) in r.inputs {
            if !next.remove(i, n) {
                return Err(CraftError::MissingMaterials);
            }
        }
        if next.add(r.output.0, r.output.1) > 0 {
            return Err(CraftError::InventoryFull);
        }
        *self = next;
        Ok(())
    }

    /// Total count of each held item, in item id order.
    pub fn items(&self) -> Vec<(Item, u32)> {
        let mut totals = vec![0u32; ITEMS.len()];
        for s in self.slots.iter().flatten() {
            if let Some(c) = totals.get_mut(s.item.0 as usize) {
                *c += s.count as u32;
            }
        }
        totals
            .into_iter()
            .enumerate()
            .filter(|(_, c)| *c > 0)
            .map(|(i, c)| (Item(i as u16), c))
            .collect()
    }

    /// Load an old count-per-item inventory and hotbar into slots, keeping
    /// hotbar assignments and splitting counts across stacks up to `max_stack`.
    pub fn from_legacy(items: &[(Item, u32)], hotbar: [Item; HOTBAR_SLOTS]) -> Inventory {
        let mut rem = vec![0u32; ITEMS.len()];
        for &(i, n) in items {
            if i != NOTHING {
                if let Some(c) = rem.get_mut(i.0 as usize) {
                    *c = c.saturating_add(n);
                }
            }
        }
        let mut inv = Inventory::new();
        for (slot_idx, &item) in hotbar.iter().enumerate() {
            if item == NOTHING {
                continue;
            }
            if let Some(r) = rem.get_mut(item.0 as usize) {
                if *r > 0 {
                    let take = (*r).min(item.def().max_stack as u32) as u16;
                    inv.slots[slot_idx] = Stack::new(item, take);
                    *r -= take as u32;
                }
            }
        }
        for (id, &left) in rem.iter().enumerate() {
            if left > 0 {
                inv.add(Item(id as u16), left);
            }
        }
        inv
    }
}

/// Seconds to dig block `b` with item `held` in hand.
pub fn dig_time(b: Block, held: Item) -> f32 {
    let def = b.def();
    def.hardness / held.dig_speed(def.tool)
}

/// What breaking block `b` with `held` drops, respecting the block's minimum tool tier.
pub fn block_drop(b: Block, held: Item) -> Option<Item> {
    let def = b.def();
    if def.can_harvest(held) { def.drop } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_crafts_exactly() {
        assert!(RECIPES.len() >= 20);
        for r in RECIPES {
            let mut inv = Inventory::new();
            assert_eq!(inv.craft_with(r, |_| true), Err(CraftError::MissingMaterials), "crafted {} from nothing", recipe_text(r));
            for (i, n) in r.inputs {
                assert_eq!(inv.add(*i, *n), 0);
            }
            // one input short: must fail
            let (i0, _) = r.inputs[0];
            assert!(inv.remove(i0, 1));
            assert!(!inv.can_craft_with(r, |_| true));
            assert_eq!(inv.add(i0, 1), 0);
            assert_eq!(inv.craft_with(r, |_| true), Ok(()), "could not craft {}", recipe_text(r));
            assert_eq!(inv.count(r.output.0), r.output.1);
            for (i, _) in r.inputs {
                if *i != r.output.0 {
                    assert_eq!(inv.count(*i), 0, "inputs used up for {}", recipe_text(r));
                }
            }
            assert!(inv.find_in_hotbar(r.output.0).is_some());
        }
    }

    #[test]
    fn crafting_chain_from_logs_to_pick() {
        let mut inv = Inventory::new();
        inv.add(LOG, 2);
        assert_eq!(inv.craft_with(&RECIPES[0], |_| false), Ok(()));
        assert_eq!(inv.craft_with(&RECIPES[0], |_| false), Ok(()));
        assert_eq!(inv.count(PLANKS), 8);
        assert_eq!(inv.craft_with(&RECIPES[1], |_| false), Ok(()));
        assert_eq!(inv.craft_with(&RECIPES[2], |_| false), Ok(()));
        assert_eq!(inv.count(WOOD_PICK), 1);
        assert_eq!(inv.count(PLANKS), 3);
        assert_eq!(inv.count(STICK), 2);
    }

    #[test]
    fn tools_dig_faster_by_class_and_tier() {
        let hand_stone = dig_time(crate::world::STONE, NOTHING);
        assert!(dig_time(crate::world::STONE, WOOD_PICK) < hand_stone);
        assert!(dig_time(crate::world::STONE, STONE_PICK) < dig_time(crate::world::STONE, WOOD_PICK));
        assert!(dig_time(crate::world::STONE, IRON_PICK) < dig_time(crate::world::STONE, STONE_PICK));
        assert!(dig_time(crate::world::STONE, GLIMMER_PICK) < dig_time(crate::world::STONE, IRON_PICK));

        let hand_dirt = dig_time(crate::world::DIRT, NOTHING);
        assert!(dig_time(crate::world::DIRT, WOOD_SHOVEL) < hand_dirt);
        assert!(dig_time(crate::world::DIRT, STONE_SHOVEL) < dig_time(crate::world::DIRT, WOOD_SHOVEL));
        assert!(dig_time(crate::world::DIRT, IRON_SHOVEL) < dig_time(crate::world::DIRT, STONE_SHOVEL));
        assert!(dig_time(crate::world::DIRT, GLIMMER_SHOVEL) < dig_time(crate::world::DIRT, IRON_SHOVEL));

        let hand_log = dig_time(crate::world::LOG, NOTHING);
        assert!(dig_time(crate::world::LOG, WOOD_AXE) < hand_log);
        assert!(dig_time(crate::world::LOG, STONE_AXE) < dig_time(crate::world::LOG, WOOD_AXE));
        assert!(dig_time(crate::world::LOG, IRON_AXE) < dig_time(crate::world::LOG, STONE_AXE));
        assert!(dig_time(crate::world::LOG, GLIMMER_AXE) < dig_time(crate::world::LOG, IRON_AXE));

        // wrong tool class does not speed up digging
        assert_eq!(dig_time(crate::world::DIRT, WOOD_PICK), hand_dirt);
        assert_eq!(dig_time(crate::world::LOG, STONE_PICK), hand_log);
        assert_eq!(dig_time(crate::world::STONE, GLIMMER_AXE), hand_stone);
    }

    #[test]
    fn minimum_tool_tier_gates_block_drops() {
        use crate::world::{DIRT, IRON_ORE, LOG, ORE, STONE as B_STONE};
        // tier 0 blocks drop even with bare hand
        assert_eq!(block_drop(DIRT, NOTHING), Some(crate::craft::DIRT));
        assert_eq!(block_drop(LOG, NOTHING), Some(crate::craft::LOG));
        // stone needs at least a wood pick (tier 1), not bare hand or axe
        assert_eq!(block_drop(B_STONE, NOTHING), None);
        assert_eq!(block_drop(B_STONE, GLIMMER_AXE), None);
        assert_eq!(block_drop(B_STONE, WOOD_PICK), Some(STONE));
        // iron ore needs at least a stone pick (tier 2)
        assert_eq!(block_drop(IRON_ORE, WOOD_PICK), None);
        assert_eq!(block_drop(IRON_ORE, STONE_PICK), Some(RAW_IRON));
        assert_eq!(block_drop(IRON_ORE, IRON_PICK), Some(RAW_IRON));
        // glimmer ore needs at least an iron pick (tier 3)
        assert_eq!(block_drop(ORE, STONE_PICK), None);
        assert_eq!(block_drop(ORE, IRON_PICK), Some(GLIMMER));
        assert_eq!(block_drop(ORE, GLIMMER_PICK), Some(GLIMMER));
    }

    #[test]
    fn durability_reaches_zero_and_breaks_tool() {
        let mut inv = Inventory::new();
        let worn = Stack::with_durability(IRON_PICK, 1, 2).unwrap();
        assert!(inv.add_stack(worn).is_none());
        assert_eq!(inv.damage_slot(0, 1), None);
        assert_eq!(inv.slot(0).unwrap().durability, 1);
        assert_eq!(inv.damage_slot(0, 1), Some(IRON_PICK));
        assert_eq!(inv.slot(0), None);
        // non-tools do not wear out
        inv.add(STONE, 4);
        assert_eq!(inv.damage_slot(0, 10), None);
        assert_eq!(inv.slot(0), Stack::new(STONE, 4));
    }

    #[test]
    fn placing_uses_up_items() {
        let mut inv = Inventory::new();
        inv.add(STONE, 2);
        let slot = inv.find_in_hotbar(STONE).unwrap();
        assert_eq!(inv.take_from_slot(slot, 1).unwrap().item, STONE);
        assert_eq!(inv.take_from_slot(slot, 1).unwrap().item, STONE);
        assert!(inv.take_from_slot(slot, 1).is_none());
        assert_eq!(inv.hotbar_item(slot), NOTHING);
    }

    #[test]
    fn stack_limits_split_across_slots_and_tools_never_stack() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(STONE, 130), 0);
        assert_eq!(inv.slot(0), Stack::new(STONE, 64));
        assert_eq!(inv.slot(1), Stack::new(STONE, 64));
        assert_eq!(inv.slot(2), Stack::new(STONE, 2));
        // tools have max_stack == 1 and keep separate slots with full durability
        assert_eq!(inv.add(WOOD_PICK, 2), 0);
        assert_eq!(inv.slot(3), Stack::new(WOOD_PICK, 1));
        assert_eq!(inv.slot(4), Stack::new(WOOD_PICK, 1));
        assert_eq!(inv.slot(3).unwrap().durability, WOOD_PICK.def().durability);
    }

    #[test]
    fn swap_merge_and_split_slots() {
        let mut inv = Inventory::new();
        inv.add(DIRT, 10);
        inv.add(SAND, 5);
        assert!(inv.split(0, 10));
        assert_eq!(inv.slot(0), Stack::new(DIRT, 5));
        assert_eq!(inv.slot(10), Stack::new(DIRT, 5));
        // odd count split: 5 -> 3 moved, 2 left
        assert!(inv.split(0, 11));
        assert_eq!(inv.slot(0), Stack::new(DIRT, 2));
        assert_eq!(inv.slot(11), Stack::new(DIRT, 3));
        // cannot split into a slot with a different item
        assert!(!inv.split(10, 1));
        assert_eq!(inv.slot(10), Stack::new(DIRT, 5));
        assert_eq!(inv.slot(1), Stack::new(SAND, 5));
        // swap two different stacks
        assert!(inv.swap(0, 1));
        assert_eq!(inv.slot(0), Stack::new(SAND, 5));
        assert_eq!(inv.slot(1), Stack::new(DIRT, 2));
        // move_or_swap merges matching stacks up to max_stack
        assert!(inv.move_or_swap(11, 10));
        assert_eq!(inv.slot(10), Stack::new(DIRT, 8));
        assert_eq!(inv.slot(11), None);
        // merging beyond max_stack leaves remainder in source
        inv.add(PLANKS, 64);
        inv.add(PLANKS, 10);
        let a = inv.slots.iter().position(|s| *s == Stack::new(PLANKS, 64)).unwrap();
        let b = inv.slots.iter().position(|s| *s == Stack::new(PLANKS, 10)).unwrap();
        assert!(inv.split(a, 20)); // a=32, 20=32
        assert!(inv.move_or_swap(b, 20)); // 20=42, b=None
        assert_eq!(inv.slot(20), Stack::new(PLANKS, 42));
        assert!(inv.move_or_swap(a, 20)); // 20=64, a=10
        assert_eq!(inv.slot(20), Stack::new(PLANKS, 64));
        assert_eq!(inv.slot(a), Stack::new(PLANKS, 10));
    }

    #[test]
    fn full_inventory_refuses_overflow_and_does_not_consume_craft_inputs() {
        let mut inv = Inventory::new();
        // fill 35 slots with full stone stacks and 1 slot with 2 logs
        for _ in 0..35 {
            assert_eq!(inv.add(STONE, 64), 0);
        }
        assert_eq!(inv.add(LOG, 2), 0);
        assert!(!inv.can_add(DIRT, 1));
        assert_eq!(inv.add(DIRT, 5), 5);
        assert_eq!(inv.count(DIRT), 0);
        // add_stack returns the full leftover stack untouched
        let pick = Stack::with_durability(WOOD_PICK, 1, 25).unwrap();
        assert_eq!(inv.add_stack(pick), Some(pick));
        // crafting 1 log -> 4 planks when 2 logs remain in the last slot needs a new slot
        assert_eq!(inv.craft_with(&RECIPES[0], |_| false), Err(CraftError::InventoryFull));
        assert_eq!(inv.count(LOG), 2, "failed craft must not consume inputs");
        assert_eq!(inv.count(PLANKS), 0);
        // remove 1 log so crafting 1 log -> 4 planks frees that slot and succeeds
        assert!(inv.remove(LOG, 1));
        assert_eq!(inv.craft_with(&RECIPES[0], |_| false), Ok(()));
        assert_eq!(inv.count(LOG), 0);
        assert_eq!(inv.count(PLANKS), 4);
    }

    #[test]
    fn furnace_recipe_requires_nearby_furnace() {
        let mut world = World::flat(crate::planet::Grid::new(), 50);
        let tile = 100u32;
        let iron_recipe = RECIPES.iter().find(|r| r.output.0 == IRON_BAR).expect("iron bar recipe");
        let mut inv = Inventory::new();
        inv.add(RAW_IRON, 1);
        inv.add(PLANKS, 1);
        assert!(!has_station_near(&world, tile, 51.0, crate::world::FURNACE));
        assert_eq!(
            inv.craft_with(iron_recipe, |b| has_station_near(&world, tile, 51.0, b)),
            Err(CraftError::MissingStation(crate::world::FURNACE))
        );
        assert_eq!(inv.count(RAW_IRON), 1, "station error must not consume inputs");
        let near = world.grid.neighbors(tile)[0];
        world.set_raw(near, 51, crate::world::FURNACE);
        assert!(has_station_near(&world, tile, 51.0, crate::world::FURNACE));
        assert_eq!(inv.craft_with(iron_recipe, |b| has_station_near(&world, tile, 51.0, b)), Ok(()));
        assert_eq!(inv.count(IRON_BAR), 1);
    }

    /// Starting from an empty inventory and only naturally generated blocks,
    /// every recipe in `RECIPES` and every real item in `ITEMS` is reachable
    /// in survival play.
    #[test]
    fn every_recipe_is_reachable_from_raw_materials() {
        use crate::world::{DIRT as B_DIRT, GRASS, IRON_ORE, LEAVES as B_LEAVES, LOG as B_LOG, ORE, SAND as B_SAND, SNOW as B_SNOW, STONE as B_STONE};
        use std::collections::HashSet;

        let natural_blocks = [B_DIRT, GRASS, B_SAND, B_LOG, B_LEAVES, B_SNOW, B_STONE, IRON_ORE, ORE];
        let mut have: HashSet<Item> = HashSet::from([NOTHING]);
        for kind in crate::mobs::Kind::ALL {
            have.extend(kind.def().drops.iter().filter(|d| d.2 > 0.0).map(|d| d.0));
        }
        let mut stations: HashSet<Block> = HashSet::new();
        let mut reached = vec![false; RECIPES.len()];

        loop {
            let mut progress = false;
            for &b in &natural_blocks {
                if let Some(drop) = b.def().drop {
                    if !have.contains(&drop) && have.iter().any(|&tool| b.def().can_harvest(tool)) {
                        have.insert(drop);
                        progress = true;
                    }
                }
            }
            for &item in &have {
                if let Some(b) = item.def().places {
                    if stations.insert(b) {
                        progress = true;
                    }
                }
            }
            for (idx, r) in RECIPES.iter().enumerate() {
                if reached[idx] {
                    continue;
                }
                let ok_station = r.station.is_none_or(|st| stations.contains(&st));
                let ok_inputs = r.inputs.iter().all(|&(i, _)| have.contains(&i));
                if ok_station && ok_inputs {
                    reached[idx] = true;
                    have.insert(r.output.0);
                    progress = true;
                }
            }
            if !progress {
                break;
            }
        }

        for (idx, r) in RECIPES.iter().enumerate() {
            assert!(reached[idx], "recipe {idx} ({}) is not reachable from raw materials", recipe_text(r));
        }
        for id in 1..ITEMS.len() as u16 {
            let item = Item(id);
            assert!(have.contains(&item), "item {} is not reachable in survival play", item.name());
        }
    }

    #[test]
    fn legacy_inventory_loads_into_slots_respecting_max_stack() {
        let mut hb = [NOTHING; HOTBAR_SLOTS];
        hb[0] = STONE;
        hb[2] = WOOD_PICK;
        hb[8] = PLANKS;
        let inv = Inventory::from_legacy(&[(STONE, 150), (WOOD_PICK, 1), (PLANKS, 12), (DIRT, 7)], hb);
        assert_eq!(inv.slot(0), Stack::new(STONE, 64));
        assert_eq!(inv.slot(2), Stack::new(WOOD_PICK, 1));
        assert_eq!(inv.slot(8), Stack::new(PLANKS, 12));
        assert_eq!(inv.count(STONE), 150);
        assert_eq!(inv.count(DIRT), 7);
        assert!(inv.slots.iter().flatten().all(|s| s.count <= s.item.def().max_stack));
    }
}
