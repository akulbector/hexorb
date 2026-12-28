//! Ore vein table: one row per ore with depth range, vein size and frequency.
//!
//! To add an ore: add its block in `defs/blocks.rs`, its drop item in
//! `defs/items.rs`, and append a row to `ORES` below.

use super::blocks::{self, Block};

pub struct OreDef {
    pub block: Block,
    /// Inclusive depth bounds (layer k).
    pub min_k: i32,
    pub max_k: i32,
    /// Number of ore blocks in one connected vein.
    pub min_vein: usize,
    pub max_vein: usize,
    /// Per-column chance to seed a vein in deep stone.
    pub chance: f32,
    /// Extra chance to seed a vein exposed on a cave wall when a cave passes through this depth.
    pub cave_chance: f32,
}

pub static ORES: &[OreDef] = &[
    OreDef {
        block: blocks::COAL_ORE,
        min_k: 20,
        max_k: 108,
        min_vein: 6,
        max_vein: 12,
        chance: 0.011,
        cave_chance: 0.075,
    },
    OreDef {
        block: blocks::COPPER_ORE,
        min_k: 34,
        max_k: 94,
        min_vein: 5,
        max_vein: 9,
        chance: 0.0085,
        cave_chance: 0.065,
    },
    OreDef {
        block: blocks::IRON_ORE,
        min_k: 12,
        max_k: 78,
        min_vein: 4,
        max_vein: 8,
        chance: 0.0075,
        cave_chance: 0.060,
    },
    OreDef {
        block: blocks::ORE,
        min_k: 6,
        max_k: 44,
        min_vein: 3,
        max_vein: 6,
        chance: 0.0045,
        cave_chance: 0.042,
    },
    OreDef {
        block: blocks::ASTRAL_ORE,
        min_k: 3,
        max_k: 22,
        min_vein: 2,
        max_vein: 4,
        chance: 0.0018,
        cave_chance: 0.024,
    },
    OreDef {
        block: blocks::SLAG_ORE,
        min_k: 3,
        max_k: 21,
        min_vein: 2,
        max_vein: 3,
        chance: 0.0016,
        cave_chance: 0.030,
    },
];

pub fn check() -> Result<(), String> {
    ensure!(ORES.len() >= 5, "need at least 5 ores");
    for o in ORES {
        let n = o.block.name();
        ensure!(o.block.is_solid() && o.block.def().drop.is_some(), "{n}: ore must be solid and drop an item");
        ensure!(o.min_k >= 2 && o.min_k <= o.max_k && o.max_k < crate::planet::PlanetSpec::default_size().layers, "{n}: bad depth range");
        ensure!(o.min_vein >= 1 && o.min_vein <= o.max_vein && o.max_vein <= 24, "{n}: bad vein size");
        ensure!(o.chance > 0.0 && o.chance < 1.0 && o.cave_chance >= o.chance && o.cave_chance < 1.0, "{n}: bad ore frequency");
    }
    Ok(())
}
