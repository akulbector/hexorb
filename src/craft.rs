//! Items, inventory, crafting recipes and digging speed.
//!
//! Item ids below 64 are blocks and can be placed. Ids from 100 up are
//! materials and tools that exist only in the inventory.

use crate::world::{self, Block};

pub type Item = u8;
pub const NOTHING: Item = 0;
pub const STICK: Item = 100;
pub const WOOD_PICK: Item = 101;
pub const STONE_PICK: Item = 102;
pub const GLIMMER_PICK: Item = 103;
pub const WOOD_SHOVEL: Item = 104;
pub const GLIMMER: Item = 105;

pub fn is_block_item(i: Item) -> bool {
    i != NOTHING && i < 64
}

pub fn is_tool(i: Item) -> bool {
    matches!(i, WOOD_PICK | STONE_PICK | GLIMMER_PICK | WOOD_SHOVEL)
}

pub fn item_name(i: Item) -> &'static str {
    match i {
        STICK => "Stick",
        WOOD_PICK => "Wood pick",
        STONE_PICK => "Stone pick",
        GLIMMER_PICK => "Glimmer pick",
        WOOD_SHOVEL => "Wood shovel",
        GLIMMER => "Glimmer",
        NOTHING => "Empty hand",
        b => world::block_name(b),
    }
}

pub fn item_color(i: Item) -> [f32; 3] {
    match i {
        STICK => [0.55, 0.40, 0.22],
        WOOD_PICK | WOOD_SHOVEL => [0.74, 0.58, 0.36],
        STONE_PICK => [0.55, 0.55, 0.58],
        GLIMMER_PICK | GLIMMER => [0.45, 0.85, 0.95],
        b => world::block_color(b),
    }
}

pub struct Recipe {
    pub inputs: &'static [(Item, u32)],
    pub output: (Item, u32),
}

pub const RECIPES: &[Recipe] = &[
    Recipe { inputs: &[(world::LOG, 1)], output: (world::PLANKS, 4) },
    Recipe { inputs: &[(world::PLANKS, 2)], output: (STICK, 4) },
    Recipe { inputs: &[(world::PLANKS, 3), (STICK, 2)], output: (WOOD_PICK, 1) },
    Recipe { inputs: &[(world::PLANKS, 1), (STICK, 2)], output: (WOOD_SHOVEL, 1) },
    Recipe { inputs: &[(world::STONE, 3), (STICK, 2)], output: (STONE_PICK, 1) },
    Recipe { inputs: &[(GLIMMER, 3), (STICK, 2)], output: (GLIMMER_PICK, 1) },
    Recipe { inputs: &[(world::DIRT, 2), (world::SAND, 2)], output: (world::BRICK, 2) },
    Recipe { inputs: &[(GLIMMER, 1), (world::PLANKS, 1)], output: (world::LAMP, 2) },
    Recipe { inputs: &[(world::SNOW, 4)], output: (world::WATER, 1) },
    Recipe { inputs: &[(world::STONE, 4), (GLIMMER, 1)], output: (world::LAVA, 1) },
];

pub fn recipe_text(r: &Recipe) -> String {
    let ins: Vec<String> = r.inputs.iter().map(|(i, n)| format!("{n} {}", item_name(*i))).collect();
    format!("{} {} <- {}", r.output.1, item_name(r.output.0), ins.join(" + "))
}

pub struct Inventory {
    counts: [u32; 256],
    pub hotbar: [Item; 9],
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory { counts: [0; 256], hotbar: [NOTHING; 9] }
    }

    pub fn count(&self, i: Item) -> u32 {
        self.counts[i as usize]
    }

    pub fn add(&mut self, i: Item, n: u32) {
        if i == NOTHING || n == 0 {
            return;
        }
        self.counts[i as usize] += n;
        if !self.hotbar.contains(&i) {
            if let Some(slot) = self.hotbar.iter().position(|&s| s == NOTHING) {
                self.hotbar[slot] = i;
            }
        }
    }

    pub fn remove(&mut self, i: Item, n: u32) -> bool {
        if self.counts[i as usize] < n {
            return false;
        }
        self.counts[i as usize] -= n;
        if self.counts[i as usize] == 0 {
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
        (0..256).filter(|&i| self.counts[i] > 0).map(|i| (i as Item, self.counts[i])).collect()
    }

    pub fn set_all(&mut self, items: &[(Item, u32)], hotbar: [Item; 9]) {
        self.counts = [0; 256];
        for &(i, n) in items {
            self.counts[i as usize] = n;
        }
        self.hotbar = hotbar;
        for s in self.hotbar.iter_mut() {
            if self.counts[*s as usize] == 0 {
                *s = NOTHING;
            }
        }
    }
}

/// What breaking a block gives.
pub fn drop_of(b: Block) -> Option<Item> {
    match b {
        world::GRASS => Some(world::DIRT),
        world::ORE => Some(GLIMMER),
        world::BEDROCK | world::AIR => None,
        b if world::is_fluid(b) => None,
        b => Some(b),
    }
}

/// Seconds to dig block `b` with item `held` in hand.
pub fn dig_time(b: Block, held: Item) -> f32 {
    let rocky = matches!(b, world::STONE | world::BRICK | world::ORE | world::LAMP);
    let soft = matches!(b, world::DIRT | world::GRASS | world::SAND | world::SNOW);
    let base = match b {
        world::LEAVES => 0.3,
        world::DIRT | world::GRASS | world::SAND | world::SNOW => 0.75,
        world::LOG | world::PLANKS => 1.5,
        world::STONE => 3.0,
        world::BRICK => 3.5,
        world::ORE => 4.5,
        world::LAMP => 0.8,
        _ => 1.0,
    };
    let speed = match held {
        WOOD_PICK if rocky => 2.0,
        STONE_PICK if rocky => 3.5,
        GLIMMER_PICK if rocky => 6.0,
        GLIMMER_PICK if soft => 1.5,
        WOOD_SHOVEL if soft => 3.0,
        _ => 1.0,
    };
    base / speed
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
        inv.add(world::LOG, 2);
        assert!(inv.craft(&RECIPES[0]));
        assert!(inv.craft(&RECIPES[0]));
        assert_eq!(inv.count(world::PLANKS), 8);
        assert!(inv.craft(&RECIPES[1]));
        assert!(inv.craft(&RECIPES[2]));
        assert_eq!(inv.count(WOOD_PICK), 1);
        assert_eq!(inv.count(world::PLANKS), 3);
        assert_eq!(inv.count(STICK), 2);
    }

    #[test]
    fn tools_dig_faster() {
        let hand = dig_time(world::STONE, NOTHING);
        assert!(dig_time(world::STONE, WOOD_PICK) < hand);
        assert!(dig_time(world::STONE, STONE_PICK) < dig_time(world::STONE, WOOD_PICK));
        assert!(dig_time(world::STONE, GLIMMER_PICK) < dig_time(world::STONE, STONE_PICK));
        assert!(dig_time(world::DIRT, WOOD_SHOVEL) < dig_time(world::DIRT, NOTHING));
        // a pick does not help on dirt
        assert_eq!(dig_time(world::DIRT, WOOD_PICK), dig_time(world::DIRT, NOTHING));
    }

    #[test]
    fn placing_uses_up_items() {
        let mut inv = Inventory::new();
        inv.add(world::STONE, 2);
        let slot = inv.hotbar.iter().position(|&s| s == world::STONE).unwrap();
        assert!(inv.remove(world::STONE, 1));
        assert!(inv.remove(world::STONE, 1));
        assert!(!inv.remove(world::STONE, 1));
        assert_eq!(inv.hotbar[slot], NOTHING);
    }
}
