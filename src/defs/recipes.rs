//! Crafting recipes, by item. See `defs/mod.rs` for how to add one.

use super::items::{self, Item};

pub struct Recipe {
    pub inputs: &'static [(Item, u32)],
    pub output: (Item, u32),
}

/// In the order the crafting screen lists them.
pub const RECIPES: &[Recipe] = &[
    Recipe { inputs: &[(items::LOG, 1)], output: (items::PLANKS, 4) },
    Recipe { inputs: &[(items::PLANKS, 2)], output: (items::STICK, 4) },
    Recipe { inputs: &[(items::PLANKS, 3), (items::STICK, 2)], output: (items::WOOD_PICK, 1) },
    Recipe { inputs: &[(items::PLANKS, 1), (items::STICK, 2)], output: (items::WOOD_SHOVEL, 1) },
    Recipe { inputs: &[(items::STONE, 3), (items::STICK, 2)], output: (items::STONE_PICK, 1) },
    Recipe { inputs: &[(items::GLIMMER, 3), (items::STICK, 2)], output: (items::GLIMMER_PICK, 1) },
    Recipe { inputs: &[(items::DIRT, 2), (items::SAND, 2)], output: (items::BRICK, 2) },
    Recipe { inputs: &[(items::GLIMMER, 1), (items::PLANKS, 1)], output: (items::LAMP, 2) },
    Recipe { inputs: &[(items::SNOW, 4)], output: (items::WATER, 1) },
    Recipe { inputs: &[(items::STONE, 4), (items::GLIMMER, 1)], output: (items::LAVA, 1) },
    Recipe { inputs: &[(items::PLANKS, 3), (items::STICK, 2)], output: (items::WOOD_AXE, 1) },
    Recipe { inputs: &[(items::STONE, 1), (items::STICK, 2)], output: (items::STONE_SHOVEL, 1) },
    Recipe { inputs: &[(items::STONE, 3), (items::STICK, 2)], output: (items::STONE_AXE, 1) },
    Recipe { inputs: &[(items::RAW_IRON, 1), (items::PLANKS, 1)], output: (items::IRON_BAR, 1) },
    Recipe { inputs: &[(items::IRON_BAR, 3), (items::STICK, 2)], output: (items::IRON_PICK, 1) },
    Recipe { inputs: &[(items::IRON_BAR, 1), (items::STICK, 2)], output: (items::IRON_SHOVEL, 1) },
    Recipe { inputs: &[(items::IRON_BAR, 3), (items::STICK, 2)], output: (items::IRON_AXE, 1) },
    Recipe { inputs: &[(items::GLIMMER, 1), (items::STICK, 2)], output: (items::GLIMMER_SHOVEL, 1) },
    Recipe { inputs: &[(items::GLIMMER, 3), (items::STICK, 2)], output: (items::GLIMMER_AXE, 1) },
    Recipe { inputs: &[(items::PLANKS, 2), (items::STICK, 1)], output: (items::WOOD_SWORD, 1) },
    Recipe { inputs: &[(items::STONE, 2), (items::STICK, 1)], output: (items::STONE_SWORD, 1) },
    Recipe { inputs: &[(items::IRON_BAR, 2), (items::STICK, 1)], output: (items::IRON_SWORD, 1) },
    Recipe { inputs: &[(items::GLIMMER, 2), (items::STICK, 1)], output: (items::GLIMMER_SWORD, 1) },
];

/// Checks that each recipe uses and makes real items.
pub fn check() -> Result<(), String> {
    for (n, r) in RECIPES.iter().enumerate() {
        let real = |i: Item| i != items::NOTHING && (i.0 as usize) < items::ITEMS.len();
        ensure!(!r.inputs.is_empty() && r.output.1 > 0 && real(r.output.0), "recipe {n} makes nothing");
        ensure!(r.inputs.iter().all(|&(i, c)| c > 0 && real(i)), "recipe {n} has an empty input");
    }
    Ok(())
}
