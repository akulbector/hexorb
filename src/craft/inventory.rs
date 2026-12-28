//! Stacks and the slot inventory: the hotbar, the storage rows and their
//! limits, merging, splitting and wear, and the armour slots.
use super::*;

/// One occupied inventory slot: an item id, a non-zero count up to
/// `item.def().max_stack`, and remaining durability for tools (0 otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub book: book::Book,
    pub item: Item,
    pub count: u16,
    pub durability: u16,
    pub mark: Option<boon::Mark>,
    /// Bound chart id (`0` if not a bound chart).
    pub map_id: u16,
    /// a name typed at the mending bench, empty for most stacks
    pub name: mend::ItemName,
    /// what a carrysack holds, or what a haul crate held when it was broken
    pub packed: packed::Packed,
    /// loaded arrow shot id + 1 for a carried loaded crank bow (0 when unloaded)
    pub charge: u8,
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
        Some(Stack { book: book::Book::BLANK, mark: None, map_id: 0, name: mend::ItemName::default(), packed: packed::Packed::EMPTY, charge: 0, item, count: count.min(d.max_stack), durability: dur })
    }

    pub fn with_map(item: Item, map_id: u16) -> Option<Stack> {
        let mut s = Self::new(item, 1)?;
        if item.def().map_scale.is_some() {
            s.map_id = map_id;
        }
        Some(s)
    }

    pub fn max_durability(self) -> u16 {
        self.item.def().durability
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    /// Fixed slot array: 0..HOTBAR_SLOTS is the hotbar, then storage up to
    /// INV_SLOTS, then the armour slots. Adding, counting, removing and
    /// crafting use only the hotbar and storage, so worn armour is never
    /// spent or filled with other things.
    pub(super) slots: [Option<Stack>; SLOTS],
}

impl Default for Inventory {
    fn default() -> Inventory {
        Inventory::new()
    }
}

impl Inventory {
    pub fn stock(&mut self, slot: usize, item: Item) {
        if slot < HOTBAR_SLOTS {
            self.slots[slot] = Stack::new(item, item.def().max_stack);
        }
    }

    pub fn replace_single(&mut self,slot:usize,item:Item){
        if let Some(s)=self.slots.get_mut(slot) && s.is_some_and(|v|v.count==1) {
            *s=Stack::new(item,1);
        }
    }
    pub fn new() -> Inventory {
        Inventory { slots: [None; SLOTS] }
    }

    pub fn from_slots(slots: [Option<Stack>; SLOTS]) -> Inventory {
        Inventory { slots }
    }

    pub fn slot(&self, idx: usize) -> Option<Stack> {
        self.slots.get(idx).copied().flatten()
    }

    pub fn slots(&self) -> &[Option<Stack>; SLOTS] {
        &self.slots
    }

    pub fn set_slots(&mut self, slots: [Option<Stack>; SLOTS]) {
        self.slots = slots;
    }

    pub fn set_slot(&mut self, idx: usize, stack: Option<Stack>) {
        if idx < SLOTS {
            self.slots[idx] = stack;
        }
    }

    /// Bind chart id `map_id` to a chart stack in slot `idx`.
    pub fn set_map_id(&mut self, idx: usize, map_id: u16) {
        if let Some(Some(s)) = self.slots.get_mut(idx)
            && s.item.def().map_scale.is_some()
        {
            s.map_id = map_id;
        }
    }

    /// The hotbar and storage slots.
    fn pack(&self) -> std::slice::Iter<'_, Option<Stack>> {
        self.slots[..INV_SLOTS].iter()
    }

    /// Whether `stack` may go in slot `idx`: anything goes in the hotbar
    /// and storage, only matching armour in an armour slot.
    pub fn fits(&self, idx: usize, stack: Option<Stack>) -> bool {
        if idx == OFF_HAND { return stack.is_none_or(|s| s.item.def().off_hand); }
        match (idx.checked_sub(INV_SLOTS), stack) {
            (None, _) | (Some(_), None) => true,
            (Some(a), Some(s)) => s.item.def().wear.is_some_and(|w| w.slot as usize == a),
        }
    }

    /// What is worn in each armour slot, in `ArmourSlot` order.
    pub fn off_hand(&self) -> Item {
        self.slot(OFF_HAND).map_or(NOTHING, |s| s.item)
    }

    pub fn worn(&self) -> [Item; ARMOUR_SLOTS] {
        std::array::from_fn(|i| self.slot(INV_SLOTS + i).map_or(NOTHING, |s| s.item))
    }

    /// Put on the armour in slot `idx`, swapping out whatever was worn there.
    pub fn equip(&mut self, idx: usize) -> Option<usize> {
        let wear = self.slot(idx)?.item.def().wear?;
        let to = armour_slot(wear.slot);
        (idx < INV_SLOTS && self.swap(idx, to)).then_some(to)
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
        self.pack().flatten().filter(|s| s.item == item).map(|s| s.count as u32).sum()
    }

    /// True if `n` of `item` can all fit without overflowing the inventory.
    pub fn can_add(&self, item: Item, n: u32) -> bool {
        if item == NOTHING || n == 0 {
            return true;
        }
        let max = item.def().max_stack as u32;
        let stackable = max > 1 && item.def().durability == 0;
        let mut space = 0u32;
        for slot in self.pack() {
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
            for slot in self.slots[..INV_SLOTS].iter_mut().flatten() {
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
        for slot in &mut self.slots[..INV_SLOTS] {
            if slot.is_none() {
                let put = max.min(stack.count);
                *slot = Some(Stack { count: put, ..stack });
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
            if let Some(s) = &mut self.slots[idx]
                && s.item == item
            {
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
        true
    }

    /// Take up to `n` items from one slot, clearing it when empty.
    pub fn take_from_slot(&mut self, idx: usize, n: u16) -> Option<Stack> {
        if n == 0 || idx >= SLOTS {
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
        if a >= SLOTS || b >= SLOTS || a == b || !self.fits(a, self.slots[b]) || !self.fits(b, self.slots[a]) {
            return false;
        }
        self.slots.swap(a, b);
        true
    }

    /// Merge `from` into `to` when both hold the same stackable item and `to`
    /// has room; otherwise swap them.
    pub fn move_or_swap(&mut self, from: usize, to: usize) -> bool {
        if from >= SLOTS || to >= SLOTS || from == to {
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
        self.swap(from, to)
    }

    /// Split half of the stack in `from` into `to` (which must be empty or
    /// hold the same stackable item with room).
    pub fn split(&mut self, from: usize, to: usize) -> bool {
        // armour does not stack, so only the pack takes part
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
                self.slots[to] = Some(Stack { count: half, ..src });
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
        if amount == 0 || idx >= SLOTS {
            return None;
        }
        let mut s = self.slots[idx]?;
        if s.max_durability() == 0 {
            return None;
        }
        // a glider frays down to its last point and waits for repair
        let floor = s.item.def().glides as u16;
        s.durability = s.durability.saturating_sub(amount).max(floor);
        if s.durability == 0 {
            self.slots[idx] = None;
            Some(s.item)
        } else {
            self.slots[idx] = Some(s);
            None
        }
    }

    pub fn can_craft_with(&self, r: &Recipe, has_station: impl Fn(Block) -> bool) -> bool {
        if let Some(st) = r.station
            && !has_station(st)
        {
            return false;
        }
        if r.output == (BOOK, 2) {
            return self.pack().flatten().any(|s| s.book.signed())
                && self.pack().flatten().any(|s| s.item == BOOK && s.book == book::Book::BLANK);
        }
        r.inputs().all(|(i, n)| {
            if i == BOOK { self.pack().flatten().filter(|s| s.item == BOOK && s.book == book::Book::BLANK).count() >= n as usize }
            else { self.count(i) >= n }
        })
    }

    /// Craft recipe `r` atomically: if a required station is absent, materials
    /// are missing, or the output cannot fit even after consuming inputs,
    /// nothing is changed.
    pub fn craft_with(&mut self, r: &Recipe, has_station: impl Fn(Block) -> bool) -> Result<(), CraftError> {
        if let Some(st) = r.station
            && !has_station(st)
        {
            return Err(CraftError::MissingStation(st));
        }
        if !self.can_craft_with(r, |_| true) {
            return Err(CraftError::MissingMaterials);
        }
        if r.output == (BOOK, 2) { return self.copy_book(); }
        let copy_map_id = if r.output.0.def().map_scale.is_some() && r.inputs().any(|(i, _)| i == r.output.0) {
            self.slots[..INV_SLOTS]
                .iter()
                .rev()
                .flatten()
                .find(|s| s.item == r.output.0 && s.map_id != 0)
                .map_or(0, |s| s.map_id)
        } else {
            0
        };
        let mut next = self.clone();
        for (i, n) in r.inputs() {
            if i == BOOK {
                for _ in 0..n {
                    let blank = next.slots[..INV_SLOTS].iter_mut().rev()
                        .find(|s| s.is_some_and(|s| s.item == BOOK && s.book == book::Book::BLANK))
                        .ok_or(CraftError::MissingMaterials)?;
                    *blank = None;
                }
            } else if !next.remove(i, n) {
                return Err(CraftError::MissingMaterials);
            }
        }
        if copy_map_id != 0 {
            for _ in 0..r.output.1 {
                let Some(st) = Stack::with_map(r.output.0, copy_map_id) else {
                    return Err(CraftError::InventoryFull);
                };
                if next.add_stack(st).is_some() {
                    return Err(CraftError::InventoryFull);
                }
            }
        } else if next.add(r.output.0, r.output.1) > 0 {
            return Err(CraftError::InventoryFull);
        }
        *self = next;
        Ok(())
    }

    /// The off hand selects ammunition ahead of the pack.
    pub fn ammunition(&self, bow: bool) -> Option<(usize, crate::defs::shots::Shot)> {
        std::iter::once(OFF_HAND).chain(0..INV_SLOTS).find_map(|i| {
            let shot = self.slot(i)?.item.def().ammo?;
            (shot.def().arrow.is_some() == bow).then_some((i, shot))
        })
    }

    /// Total count of each held item, in item id order.
    pub fn items(&self) -> Vec<(Item, u32)> {
        let mut totals = vec![0u32; ITEMS.len()];
        for s in self.pack().flatten() {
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
            if i != NOTHING
                && let Some(c) = rem.get_mut(i.0 as usize)
            {
                *c = c.saturating_add(n);
            }
        }
        let mut inv = Inventory::new();
        for (slot_idx, &item) in hotbar.iter().enumerate() {
            if item == NOTHING {
                continue;
            }
            if let Some(r) = rem.get_mut(item.0 as usize)
                && *r > 0
            {
                let take = (*r).min(item.def().max_stack as u32) as u16;
                inv.slots[slot_idx] = Stack::new(item, take);
                *r -= take as u32;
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn armour_slots_take_only_matching_armour_and_stay_out_of_the_pack() {
        let mut inv = Inventory::new();
        inv.add(IRON_HELM, 1);
        inv.add(LEATHER_BOOTS, 1);
        inv.add(STONE, 3);
        let head = armour_slot(ArmourSlot::Head);
        assert!(!inv.swap(2, head), "stone is not a helm");
        assert!(!inv.move_or_swap(1, head), "boots are not a helm");
        assert_eq!(inv.equip(0), Some(head));
        assert_eq!(inv.worn(), [IRON_HELM, NOTHING, NOTHING, NOTHING]);
        assert_eq!(inv.count(IRON_HELM), 0, "worn armour is not in the pack");
        assert!(!inv.remove(IRON_HELM, 1));
        // a second helm swaps with the first
        inv.add(GLIMMER_HELM, 1);
        let spare = (0..INV_SLOTS).find(|&i| inv.hotbar_item(i) == GLIMMER_HELM).unwrap();
        assert_eq!(inv.equip(spare), Some(head));
        assert_eq!(inv.hotbar_item(spare), IRON_HELM);
        assert!(!inv.split(head, 5));
        // filling the pack never fills an armour slot
        assert_eq!(inv.add(DIRT, 64 * 40), 64 * 40 - 64 * (INV_SLOTS as u32 - 3));
        assert_eq!(inv.worn()[1..], [NOTHING; 3]);
        // taking it off into the pack is allowed
        let mut inv = Inventory::new();
        inv.add(IRON_HELM, 1);
        inv.equip(0);
        assert!(inv.move_or_swap(head, 4));
        assert_eq!(inv.hotbar_item(4), IRON_HELM);
    }
}
