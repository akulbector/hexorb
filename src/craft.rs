//! Inventory, crafting and digging speed. The item, block and recipe
//! tables are in `defs`.

pub use crate::defs::items::*;
pub use crate::defs::recipes::*;
use crate::world::Block;

pub fn recipe_text(r: &Recipe) -> String {
    let ins: Vec<String> = r.inputs.iter().map(|(i, n)| format!("{n} {}", i.name())).collect();
    format!("{} {} <- {}", r.output.1, r.output.0.name(), ins.join(" + "))
}

pub struct Inventory {
    /// count of each item, by item id
    counts: Vec<u32>,
    pub hotbar: [Item; 9],
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory { counts: vec![0; ITEMS.len()], hotbar: [NOTHING; 9] }
    }

    pub fn count(&self, i: Item) -> u32 {
        self.counts[i.0 as usize]
    }

    pub fn add(&mut self, i: Item, n: u32) {
        if i == NOTHING || n == 0 {
            return;
        }
        self.counts[i.0 as usize] += n;
        if !self.hotbar.contains(&i) {
            if let Some(slot) = self.hotbar.iter().position(|&s| s == NOTHING) {
                self.hotbar[slot] = i;
            }
        }
    }

    pub fn remove(&mut self, i: Item, n: u32) -> bool {
        if self.counts[i.0 as usize] < n {
            return false;
        }
        self.counts[i.0 as usize] -= n;
        if self.counts[i.0 as usize] == 0 {
            for s in self.hotbar.iter_mut() {
                if *s == i {
                    *s = NOTHING;
                }
            }
        }
        true
    }

    pub fn can_craft(&self, r: &Recipe) -> bool {
        r.inputs.iter().all(|(i, n)| self.count(*i) >= *n)
    }

    pub fn craft(&mut self, r: &Recipe) -> bool {
        if !self.can_craft(r) {
            return false;
        }
        for (i, n) in r.inputs {
            self.remove(*i, *n);
        }
        self.add(r.output.0, r.output.1);
        true
    }

    /// All held items with their counts.
    pub fn items(&self) -> Vec<(Item, u32)> {
        (0..ITEMS.len()).filter(|&i| self.counts[i] > 0).map(|i| (Item(i as u16), self.counts[i])).collect()
    }

    pub fn set_all(&mut self, items: &[(Item, u32)], hotbar: [Item; 9]) {
        self.counts = vec![0; ITEMS.len()];
        for &(i, n) in items {
            if let Some(c) = self.counts.get_mut(i.0 as usize) {
                *c = n;
            }
        }
        self.hotbar = hotbar;
        for s in self.hotbar.iter_mut() {
            if self.counts.get(s.0 as usize).is_none_or(|&c| c == 0) {
                *s = NOTHING;
            }
        }
    }
}

/// Seconds to dig block `b` with item `held` in hand.
pub fn dig_time(b: Block, held: Item) -> f32 {
    let def = b.def();
    def.hardness / held.dig_speed(def.tool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_crafts_exactly() {
        assert!(RECIPES.len() >= 8);
        for r in RECIPES {
            let mut inv = Inventory::new();
            assert!(!inv.craft(r), "crafted {} from nothing", recipe_text(r));
            for (i, n) in r.inputs {
                inv.add(*i, *n);
            }
            // one input short: must fail
            let (i0, _) = r.inputs[0];
            inv.remove(i0, 1);
            assert!(!inv.can_craft(r));
            inv.add(i0, 1);
            assert!(inv.craft(r), "could not craft {}", recipe_text(r));
            assert_eq!(inv.count(r.output.0), r.output.1);
            for (i, _) in r.inputs {
                if *i != r.output.0 {
                    assert_eq!(inv.count(*i), 0, "inputs used up for {}", recipe_text(r));
                }
            }
            assert!(inv.hotbar.contains(&r.output.0));
        }
    }

    #[test]
    fn crafting_chain_from_logs_to_pick() {
        let mut inv = Inventory::new();
        inv.add(LOG, 2);
        assert!(inv.craft(&RECIPES[0]));
        assert!(inv.craft(&RECIPES[0]));
        assert_eq!(inv.count(PLANKS), 8);
        assert!(inv.craft(&RECIPES[1]));
        assert!(inv.craft(&RECIPES[2]));
        assert_eq!(inv.count(WOOD_PICK), 1);
        assert_eq!(inv.count(PLANKS), 3);
        assert_eq!(inv.count(STICK), 2);
    }

    #[test]
    fn tools_dig_faster() {
        let hand = dig_time(crate::world::STONE, NOTHING);
        assert!(dig_time(crate::world::STONE, WOOD_PICK) < hand);
        assert!(dig_time(crate::world::STONE, STONE_PICK) < dig_time(crate::world::STONE, WOOD_PICK));
        assert!(dig_time(crate::world::STONE, GLIMMER_PICK) < dig_time(crate::world::STONE, STONE_PICK));
        assert!(dig_time(crate::world::DIRT, WOOD_SHOVEL) < dig_time(crate::world::DIRT, NOTHING));
        // a pick does not help on dirt
        assert_eq!(dig_time(crate::world::DIRT, WOOD_PICK), dig_time(crate::world::DIRT, NOTHING));
    }

    #[test]
    fn placing_uses_up_items() {
        let mut inv = Inventory::new();
        inv.add(STONE, 2);
        let slot = inv.hotbar.iter().position(|&s| s == STONE).unwrap();
        assert!(inv.remove(STONE, 1));
        assert!(inv.remove(STONE, 1));
        assert!(!inv.remove(STONE, 1));
        assert_eq!(inv.hotbar[slot], NOTHING);
    }
}
