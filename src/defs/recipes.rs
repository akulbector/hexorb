//! Crafting recipes, by item. See `defs/mod.rs` for how to add one.

use super::blocks::{self, Block};
use super::items::{self, Item};

pub struct Recipe {
    pub inputs: &'static [(Item, u32)],
    pub output: (Item, u32),
    /// Block that must be placed near the player to use this recipe, if any.
    pub station: Option<Block>,
}

const fn hand(inputs: &'static [(Item, u32)], output: (Item, u32)) -> Recipe {
    Recipe { inputs, output, station: None }
}

const fn at(station: Block, inputs: &'static [(Item, u32)], output: (Item, u32)) -> Recipe {
    Recipe { inputs, output, station: Some(station) }
}

/// In the order the crafting screen lists them. Indices 0..10 stay fixed for
/// the smoke script.
pub const RECIPES: &[Recipe] = &[
    hand(&[(items::LOG, 1)], (items::PLANKS, 4)),
    hand(&[(items::PLANKS, 2)], (items::STICK, 4)),
    hand(&[(items::PLANKS, 3), (items::STICK, 2)], (items::WOOD_PICK, 1)),
    hand(&[(items::PLANKS, 1), (items::STICK, 2)], (items::WOOD_SHOVEL, 1)),
    hand(&[(items::STONE, 3), (items::STICK, 2)], (items::STONE_PICK, 1)),
    hand(&[(items::GLIMMER, 3), (items::STICK, 2)], (items::GLIMMER_PICK, 1)),
    hand(&[(items::DIRT, 2), (items::SAND, 2)], (items::BRICK, 2)),
    hand(&[(items::GLIMMER, 1), (items::PLANKS, 1)], (items::LAMP, 2)),
    hand(&[(items::SNOW, 4)], (items::WATER, 1)),
    hand(&[(items::STONE, 4), (items::GLIMMER, 1)], (items::LAVA, 1)),
    hand(&[(items::PLANKS, 3), (items::STICK, 2)], (items::WOOD_AXE, 1)),
    hand(&[(items::PLANKS, 2), (items::STICK, 1)], (items::WOOD_SWORD, 1)),
    hand(&[(items::STONE, 1), (items::STICK, 2)], (items::STONE_SHOVEL, 1)),
    hand(&[(items::STONE, 3), (items::STICK, 2)], (items::STONE_AXE, 1)),
    hand(&[(items::STONE, 2), (items::STICK, 1)], (items::STONE_SWORD, 1)),
    hand(&[(items::STONE, 8)], (items::FURNACE, 1)),
    at(blocks::FURNACE, &[(items::RAW_IRON, 1), (items::PLANKS, 1)], (items::IRON_BAR, 1)),
    hand(&[(items::IRON_BAR, 3), (items::STICK, 2)], (items::IRON_PICK, 1)),
    hand(&[(items::IRON_BAR, 1), (items::STICK, 2)], (items::IRON_SHOVEL, 1)),
    hand(&[(items::IRON_BAR, 3), (items::STICK, 2)], (items::IRON_AXE, 1)),
    hand(&[(items::IRON_BAR, 2), (items::STICK, 1)], (items::IRON_SWORD, 1)),
    hand(&[(items::GLIMMER, 1), (items::STICK, 2)], (items::GLIMMER_SHOVEL, 1)),
    hand(&[(items::GLIMMER, 3), (items::STICK, 2)], (items::GLIMMER_AXE, 1)),
    hand(&[(items::GLIMMER, 2), (items::STICK, 1)], (items::GLIMMER_SWORD, 1)),
];

/// Checks that each recipe uses and makes real items and valid stations.
pub fn check() -> Result<(), String> {
    for (n, r) in RECIPES.iter().enumerate() {
        let real = |i: Item| i != items::NOTHING && (i.0 as usize) < items::ITEMS.len();
        ensure!(!r.inputs.is_empty() && r.output.1 > 0 && real(r.output.0), "recipe {n} makes nothing");
        ensure!(r.inputs.iter().all(|&(i, c)| c > 0 && real(i)), "recipe {n} has an empty input");
        if let Some(st) = r.station {
            ensure!((st.0 as usize) < blocks::BLOCKS.len() && st.is_solid(), "recipe {n} uses an invalid station");
        }
    }
    Ok(())
}
