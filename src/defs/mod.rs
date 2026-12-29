//! Definition tables for blocks, items and recipes, and how blocks are
//! drawn.
//!
//! To add a block: add one row at the end of the `blocks!` table in
//! `blocks.rs` with the next free id. Give it a name, its physical
//! properties, what it drops, its sound and a `Look`. If none of the
//! patterns in `looks.rs` fits, add a `Pattern` variant there and a case
//! for it in `block_base` in shader.wgsl. Meshing, collision, digging, the
//! HUD and the shader palette all read the table.
//!
//! To add an item: add one row at the end of the `items!` table in
//! `items.rs` with the next free id. A placeable item names its block in
//! `places`; a tool gives its class, tier and dig speeds. If breaking a
//! block should give the new item, set the block's `drop`. A piece of
//! armour is an `armour(...)` row: its slot, defence, durability and the
//! figure look it is drawn with; the inventory, damage rules, saving and
//! the player figure read it from there.
//!
//! To add a creature, append a stable id and a model row in creatures.rs.
//! The host uses the same row for spawning, behaviour, calls and loot.
//!
//! To add a recipe: add one row to `RECIPES` in `recipes.rs`.
//!
//! To add a projectile: add a row to `shots!` in `shots.rs`. Ammunition
//! for a launcher names it in the item's `ammo`.
//!
//! Ids of blocks and items are stored in save files and sent over the
//! network, so never renumber or remove a row.

/// Return an error from a table check when a condition fails.
macro_rules! ensure {
    ($cond:expr, $($msg:tt)+) => {
        if $cond {
        } else {
            return Err(format!($($msg)+));
        }
    };
}

pub mod assets;
pub mod biomes;
pub mod realms;
pub mod blocks;
pub mod canvas;
pub mod combat;
pub mod creatures;
pub mod goals;
pub mod guide;
pub mod icons;
pub mod items;
pub mod looks;
pub mod loot;
pub mod ores;
pub mod portraits;
pub mod recipes;
pub mod shots;
pub mod signs;
pub mod tutorial;

pub use blocks::*;

/// Checks that the rows of every table are consistent with each other. The
/// game runs it at startup, so a bad row stops it at once with the row's
/// name instead of showing up later as a wrong block or item.
pub fn check_tables() -> Result<(), String> {
    blocks::check()?;
    items::check()?;
    icons::check()?;
    portraits::check()?;
    signs::check()?;
    canvas::check()?;
    biomes::check()?;
    ores::check()?;
    creatures::check()?;
    shots::check()?;
    realms::check()?;
    recipes::check()?;
    goals::check()?;
    tutorial::check()?;
    guide::check()?;
    loot::check()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_table_row_is_consistent() {
        assert_eq!(super::check_tables(), Ok(()));
    }
}
