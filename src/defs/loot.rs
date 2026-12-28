//! Weighted loot tables for generated structure crates.
//!
//! Each table lists weighted item stacks (food, tools, ingots, seeds, star grit,
//! signal parts, and occasionally a boon-marked piece of gear). `roll_loot`
//! rolls deterministically from the world seed and crate cell so reloads and
//! LAN players always agree on a crate's first contents.

use crate::craft::{boon, Item, Stack};
use crate::defs::items;
use crate::noise::splitmix;

pub mod catch;
pub mod notes;

/// Which loot table stocks a generated crate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum LootTable {
    Mine = 1,
    Vault = 2,
    Wreck = 3,
    Tower = 4,
    Shrine = 5,
    Lens = 6,
    Stacks = 7,
    Trench = 8,
    Cache = 9,
    Temple = 10,
    TrapArrows = 11,
}

impl LootTable {
    pub const ALL: &[LootTable] = &[
        LootTable::Mine,
        LootTable::Vault,
        LootTable::Wreck,
        LootTable::Tower,
        LootTable::Shrine,
        LootTable::Lens,
        LootTable::Stacks,
        LootTable::Trench,
        LootTable::Cache,
        LootTable::Temple,
        LootTable::TrapArrows,
    ];

    pub fn def(self) -> &'static LootTableDef {
        &LOOT_TABLES[(self as usize) - 1]
    }
}

/// One weighted item row inside a loot table.
#[derive(Clone, Copy, Debug)]
pub struct LootEntry {
    pub item: Item,
    pub min: u16,
    pub max: u16,
    pub weight: u16,
    /// Percent chance (0..=100) for durable gear to carry a facet boon.
    pub boon_chance: u8,
}

/// A named table of weighted loot rows.
#[derive(Clone, Copy, Debug)]
pub struct LootTableDef {
    pub id: LootTable,
    pub name: &'static str,
    /// Inclusive range of rolls per crate.
    pub rolls: (u8, u8),
    pub entries: &'static [LootEntry],
}

const fn row(item: Item, min: u16, max: u16, weight: u16) -> LootEntry {
    LootEntry { item, min, max, weight, boon_chance: 0 }
}

const fn gear(item: Item, weight: u16, boon_chance: u8) -> LootEntry {
    LootEntry { item, min: 1, max: 1, weight, boon_chance }
}

pub static LOOT_TABLES: &[LootTableDef] = &[
    LootTableDef {
        id: LootTable::Mine,
        name: "Drift Mine",
        rolls: (3, 5),
        entries: &[
            row(items::PITCH_TORCH, 4, 10, 18),
            row(items::PITCHCOAL, 3, 8, 16),
            row(items::COPPER_BAR, 2, 5, 14),
            row(items::IRON_BAR, 1, 4, 12),
            row(items::LOAF, 2, 4, 12),
            row(items::WIRE, 4, 10, 10),
            row(items::LEVER, 1, 2, 6),
            row(items::SIGNAL_LAMP, 1, 2, 5),
            row(items::STAR_GRIT, 1, 2, 6),
            gear(items::COPPER_PICK, 5, 15),
            gear(items::IRON_PICK, 3, 20),
            row(items::REEL_HOLLOW, 1, 1, 5),
        ],
    },
    LootTableDef {
        id: LootTable::Vault,
        name: "Hollow Vault",
        rolls: (3, 5),
        entries: &[
            row(items::BOOK, 1, 1, 16),
            row(items::IRON_BAR, 2, 5, 16),
            row(items::STAR_GRIT, 2, 4, 14),
            row(items::GLIMMER, 1, 3, 10),
            row(items::ROAST, 2, 4, 12),
            row(items::ROOT_SEED, 2, 5, 10),
            row(items::REPEATER, 1, 3, 8),
            row(items::SIGNAL_TORCH, 2, 4, 8),
            row(items::SLING_STONE, 6, 14, 9),
            gear(items::IRON_SWORD, 5, 22),
            gear(items::IRON_HELM, 4, 18),
            gear(items::IRON_BOOTS, 4, 18),
            row(items::TREASURE_CHART, 1, 1, 9),
            row(items::REEL_HOLLOW, 1, 1, 5),
            row(items::REEL_EMBER, 1, 1, 5),
        ],
    },
    LootTableDef {
        id: LootTable::Wreck,
        name: "Saltwreck",
        rolls: (2, 4),
        entries: &[
            row(items::PLANKS, 8, 18, 16),
            row(items::COPPER_BAR, 2, 5, 14),
            row(items::IRON_BAR, 1, 3, 10),
            row(items::LOAF, 2, 5, 14),
            row(items::POD_SEED, 2, 4, 10),
            row(items::PEAR_SEED, 2, 4, 8),
            row(items::ROPE, 4, 10, 12),
            row(items::LANTERN, 1, 2, 9),
            row(items::WIRE, 3, 8, 7),
            row(items::STAR_GRIT, 1, 2, 6),
            gear(items::IRON_AXE, 4, 16),
            gear(items::WAYGLASS, 4, 0),
            row(items::TREASURE_CHART, 1, 1, 12),
            row(items::REEL_HORIZON, 1, 1, 5),
            row(items::REEL_PLAINS, 1, 1, 5),
        ],
    },
    LootTableDef {
        id: LootTable::Tower,
        name: "Watchcairn",
        rolls: (3, 4),
        entries: &[
            row(items::LANTERN, 1, 2, 14),
            row(items::ROAST, 2, 4, 14),
            row(items::SLING_STONE, 8, 16, 14),
            row(items::BOOK, 1, 1, 16),
            row(items::MARKER, 2, 4, 12),
            row(items::SEEDS, 3, 6, 10),
            row(items::SENSOR, 1, 2, 8),
            row(items::CHIME, 1, 2, 6),
            row(items::STAR_GRIT, 1, 3, 10),
            row(items::IRON_BAR, 1, 4, 10),
            gear(items::SLING, 5, 0),
            gear(items::WAYGLASS, 5, 0),
            gear(items::IRON_SWORD, 3, 16),
            row(items::REEL_HORIZON, 1, 1, 5),
            row(items::REEL_STARLIGHT, 1, 1, 5),
        ],
    },
    LootTableDef {
        id: LootTable::Shrine,
        name: "Sun Spire",
        rolls: (3, 5),
        entries: &[
            row(items::STAR_GRIT, 2, 4, 16),
            row(items::GLIMMER, 1, 3, 12),
            row(items::IRON_BAR, 2, 4, 12),
            row(items::COPPER_BAR, 2, 6, 12),
            row(items::SUN_CAKE, 1, 2, 10),
            row(items::CRISP, 2, 4, 12),
            row(items::GOLD_DYE, 2, 4, 9),
            row(items::SIGNAL_LAMP, 1, 3, 8),
            row(items::WIRE, 4, 10, 8),
            gear(items::IRON_PICK, 4, 22),
            gear(items::IRON_CUIRASS, 3, 20),
            row(items::REEL_COURT, 1, 1, 6),
        ],
    },
    LootTableDef {
        id: LootTable::Lens, name: "Broken Orrery", rolls: (5, 7),
        entries: &[
            row(items::LENS_DUST, 1, 3, 24), row(items::SKYQUILL, 1, 2, 12),
            row(items::BOOK, 1, 1, 16), row(items::VEILGLASS, 4, 8, 18),
            gear(items::HEARTSTONE_PICK, 5, 100), row(items::STAR_GRIT, 2, 4, 10),
            row(items::REEL_HEARTLIGHT, 1, 1, 7), row(items::REEL_KEEPER, 1, 1, 5),
        ],
    },
    LootTableDef {
        id: LootTable::Stacks, name: "Low Archive", rolls: (5, 7),
        entries: &[
            row(items::DEW_SALT, 1, 3, 22), row(items::SKYQUILL, 1, 2, 12),
            row(items::BOOK, 1, 1, 28), row(items::REED_PAPER, 4, 8, 12),
            gear(items::HEARTSTONE_MANTLE, 5, 100), row(items::VEIL_SILK, 1, 2, 10),
            row(items::REEL_HEARTLIGHT, 1, 1, 7), row(items::REEL_KEEPER, 1, 1, 5),
        ],
    },
    LootTableDef {
        id: LootTable::Trench,
        name: "Trench Shrine",
        rolls: (3, 5),
        entries: &[
            row(items::DRIED_KELP, 4, 10, 16),
            row(items::SEA_SPONGE, 2, 5, 14),
            row(items::SEA_LAMP, 1, 3, 14),
            row(items::CORAL_BRICK, 4, 12, 12),
            row(items::BRINE_BULB, 2, 5, 12),
            row(items::INK_SAC, 2, 5, 10),
            row(items::GLIMMER, 2, 4, 10),
            row(items::STAR_GRIT, 2, 4, 10),
            row(items::IRON_BAR, 2, 5, 10),
            gear(items::DIVING_HELM, 6, 25),
            gear(items::GLIMMER_SWORD, 3, 25),
            row(items::REEL_KEEPER, 1, 1, 6),
        ],
    },
    LootTableDef {
        id: LootTable::Cache,
        name: "Buried Cache",
        rolls: (4, 6),
        entries: &[
            row(items::GLIMMER, 2, 5, 18),
            row(items::IRON_BAR, 3, 7, 16),
            row(items::STAR_GRIT, 2, 5, 14),
            row(items::SEAM_CRYSTAL, 1, 3, 10),
            row(items::LOAF, 3, 6, 12),
            row(items::CINDER_ARROW, 6, 12, 10),
            gear(items::GLIMMER_PICK, 5, 35),
            gear(items::GLIMMER_SWORD, 5, 35),
            gear(items::GLIMMER_CUIRASS, 4, 30),
            row(items::REEL_PLAINS, 1, 1, 6),
            row(items::REEL_COURT, 1, 1, 6),
        ],
    },
    LootTableDef {
        id: LootTable::Temple,
        name: "Trap Temple",
        rolls: (4, 6),
        entries: &[
            row(items::GLIMMER, 2, 5, 16),
            row(items::CORESTONE, 1, 3, 12),
            row(items::STAR_GRIT, 2, 5, 14),
            row(items::IRON_BAR, 3, 6, 14),
            row(items::REPEATER, 2, 4, 10),
            row(items::SIGNAL_TORCH, 2, 5, 10),
            row(items::GLIMMER_ARROW, 6, 12, 10),
            gear(items::GLIMMER_SWORD, 5, 35),
            gear(items::CORESTONE_PICK, 4, 40),
            gear(items::GLIMMER_HELM, 4, 30),
            row(items::REEL_STARLIGHT, 1, 1, 6),
            row(items::REEL_EMBER, 1, 1, 6),
        ],
    },
    LootTableDef {
        id: LootTable::TrapArrows,
        name: "Trap Dropper",
        rolls: (1, 2),
        entries: &[
            row(items::ARROW, 8, 16, 20),
            row(items::CINDER_ARROW, 4, 8, 6),
        ],
    },
];

/// Roll deterministic loot for a crate at `(tile, layer)` in a world with `seed`.
pub fn roll_loot(seed: u64, tile: u32, layer: i32, table: LootTable, cap: usize) -> Vec<Option<Stack>> {
    let mut slots = vec![None; cap];
    if cap == 0 {
        return slots;
    }
    let def = table.def();
    let total_weight: u64 = def.entries.iter().map(|e| e.weight as u64).sum();
    if total_weight == 0 {
        return slots;
    }
    let mut state = splitmix(
        seed ^ ((tile as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ ((layer as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
            ^ ((table as u64).wrapping_mul(0x94D0_49BB_1331_11EB)),
    );
    let mut next = || {
        state = splitmix(state.wrapping_add(0x9E37_79B9_7F4A_7C15));
        state
    };
    let span = (def.rolls.1 - def.rolls.0) as u64 + 1;
    let rolls = (def.rolls.0 as usize + (next() % span) as usize).min(cap);
    for _ in 0..rolls {
        let mut pick = next() % total_weight;
        let mut chosen = def.entries[0];
        for &e in def.entries {
            if pick < e.weight as u64 {
                chosen = e;
                break;
            }
            pick -= e.weight as u64;
        }
        let qty = chosen.min + (next() % ((chosen.max - chosen.min) as u64 + 1)) as u16;
        let Some(mut stack) = Stack::new(chosen.item, qty) else { continue };
        if chosen.item == items::BOOK { stack.book = notes::note(next()); }
        if chosen.boon_chance > 0 && (next() % 100) < chosen.boon_chance as u64 {
            let mut offers = boon::offers(next(), chosen.item);
            if let Some(mut mark) = offers.next() {
                mark.rank = if chosen.boon_chance == 100 { 3 } else { mark.rank.min(2) };
                stack.mark = Some(mark);
            }
        }
        // Place in a deterministic empty slot so crates look naturally scattered.
        let start = (next() as usize) % cap;
        for step in 0..cap {
            let idx = (start + step) % cap;
            if slots[idx].is_none() {
                slots[idx] = Some(stack);
                break;
            }
        }
    }
    slots
}

pub fn check() -> Result<(), String> {
    ensure!(LOOT_TABLES.len() == LootTable::ALL.len(), "loot table count mismatch");
    for (i, t) in LOOT_TABLES.iter().enumerate() {
        ensure!(t.id as usize == i + 1, "{}: loot table order mismatch", t.name);
        ensure!(!t.name.is_empty(), "loot table {i} has no name");
        ensure!(t.rolls.0 >= 1 && t.rolls.0 <= t.rolls.1, "{}: bad roll range", t.name);
        ensure!(!t.entries.is_empty(), "{}: empty loot table", t.name);
        for e in t.entries {
            ensure!((e.item.0 as usize) < items::ITEMS.len() && e.item != items::NOTHING, "{}: unknown loot item", t.name);
            let d = e.item.def();
            ensure!(e.weight > 0, "{}: zero weight for {}", t.name, d.name);
            ensure!(e.min >= 1 && e.min <= e.max && e.max <= d.max_stack, "{}: bad stack count for {}", t.name, d.name);
            ensure!(
                e.boon_chance == 0 || (e.boon_chance <= 100 && d.durability > 0 && d.max_stack == 1),
                "{}: boon on non-gear item {}",
                t.name,
                d.name
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loot_is_deterministic_per_seed_and_varies_across_seeds() {
        for &table in LootTable::ALL {
            let a = roll_loot(12345, 777, 24, table, 18);
            let b = roll_loot(12345, 777, 24, table, 18);
            assert_eq!(a, b, "same seed and cell must match");
            assert!(a.iter().any(Option::is_some), "crate must not be empty");
            let diff = (1u64..16).any(|s| roll_loot(12345 + s * 99991, 777, 24, table, 18) != a);
            assert!(diff, "different seeds must vary for {}", table.def().name);
        }
    }

    #[test]
    fn loot_occasionally_produces_valid_boon_gear() {
        let mut saw_boon = false;
        for tile in 0..400u32 {
            let slots = roll_loot(20261225, tile, 20, LootTable::Vault, 18);
            for st in slots.into_iter().flatten() {
                if let Some(m) = st.mark {
                    assert!((1..=2).contains(&m.rank));
                    assert!(st.item.def().durability > 0 && st.item.def().max_stack == 1);
                    saw_boon = true;
                }
            }
        }
        assert!(saw_boon, "expected at least one boon-marked item across 400 rolls");
    }
}
