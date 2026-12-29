//! Slot inventory, crafting and digging speed. The item, block and recipe
//! tables are in `defs`.

pub use crate::defs::items::*;
pub use crate::defs::recipes::*;
pub use inventory::{Inventory, Stack};
use crate::world::{Block, World};

pub mod boon;
pub mod book;
mod inventory;
pub mod mend;
pub mod packed;

/// Hotbar slots (indices 0..HOTBAR_SLOTS).
pub const HOTBAR_SLOTS: usize = 9;
/// Storage rows below/above the hotbar.
pub const STORAGE_ROWS: usize = 3;
/// Slots that hold anything: the hotbar and the storage rows.
pub const INV_SLOTS: usize = HOTBAR_SLOTS + STORAGE_ROWS * HOTBAR_SLOTS;
/// Armour slots come after them, one per `ArmourSlot` in its order.
pub const ARMOUR_SLOTS: usize = 4;
/// Every slot of a player inventory.
pub const OFF_HAND: usize = INV_SLOTS + ARMOUR_SLOTS;
pub const SLOTS: usize = OFF_HAND + 1;

/// The inventory slot for armour worn at `slot`.
pub fn armour_slot(slot: ArmourSlot) -> usize {
    INV_SLOTS + slot as usize
}

pub fn recipe_text(r: &Recipe) -> String {
    let ins: Vec<String> = r.inputs().map(|(i, n)| format!("{n} {}", i.name())).collect();
    match r.station {
        Some(st) => format!("{} {} <- {} [{}]", r.output.1, r.output.0.name(), ins.join(" + "), st.name()),
        None => format!("{} {} <- {}", r.output.1, r.output.0.name(), ins.join(" + ")),
    }
}

/// Blocks from a player's chest to a bench, furnace or steeper they can
/// open and use. Opening and using check the same distance.
pub const BENCH_REACH: f32 = 6.0;

/// True if the bench at `(t, k)` is within `BENCH_REACH` of a player
/// standing at `(tile, y)`.
pub fn station_in_reach(world: &World, tile: u32, y: f32, (t, k): (u32, i32)) -> bool {
    let spec = world.spec();
    let chest = world.grid.center(tile) * spec.radius(y + 1.5);
    let at = world.grid.center(t) * spec.radius(k as f32 + 0.5);
    at.distance(chest) <= BENCH_REACH * (spec.radius(y + 1.0) - spec.radius(y))
}

/// True if block `station` is placed within `BENCH_REACH` of `(tile, y)`.
pub fn has_station_near(world: &World, tile: u32, y: f32, station: Block) -> bool {
    let reach = BENCH_REACH.ceil() as i32;
    let y0 = (y.floor() as i32 + 1 - reach).max(0);
    let y1 = (y.floor() as i32 + 2 + reach).min(world.spec().layers - 1);
    world.grid.ring(tile, reach as usize).into_iter().any(|t| (y0..=y1).any(|k| world.get(t, k) == station && station_in_reach(world, tile, y, (t, k))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftError {
    MissingMaterials,
    MissingStation(Block),
    InventoryFull,
}

impl CraftError {
    /// Short player-facing notice for a failed craft, shared by single player and host.
    pub fn notice(self) -> String {
        match self {
            CraftError::MissingMaterials => "Missing materials".into(),
            CraftError::MissingStation(st) => format!("Needs {}", st.name()),
            CraftError::InventoryFull => "Inventory full".into(),
        }
    }
}

/// Seconds to dig block `b` with item `held` in hand.
pub fn dig_time(b: Block, held: Item) -> f32 {
    let def = b.def();
    def.hardness / held.dig_speed(def.tool)
}

/// The weakest tool that gets a drop from block `b`, when `held` does not.
pub fn tool_needed(b: Block, held: Item) -> Option<Item> {
    let def = b.def();
    if def.drop.is_none() || def.can_harvest(held) {
        return None;
    }
    let tier = |i: &Item| i.def().tool.map_or(u8::MAX, |t| t.tier);
    (0..ITEMS.len() as u16).filter_map(Item::known).filter(|&i| def.can_harvest(i)).min_by_key(tier)
}

/// What breaking block `b` with `held` drops when the drop roll succeeds.
#[cfg(test)]
pub fn block_drop(b: Block, held: Item) -> Option<Item> {
    block_drop_rolled(b, held, 0.0)
}

/// What breaking block `b` with `held` drops, rolling against `def.drop_chance` (`roll` in `0..1`).
pub fn block_drop_rolled(b: Block, held: Item, roll: f32) -> Option<Item> {
    let def = b.def();
    if def.can_harvest(held) && roll < def.drop_chance { def.drop } else { None }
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
            for (i, n) in r.inputs() {
                assert_eq!(inv.add(i, n), 0);
            }
            // one input short: must fail
            let (i0, _) = r.inputs().next().unwrap();
            assert!(inv.remove(i0, 1));
            assert!(!inv.can_craft_with(r, |_| true));
            assert_eq!(inv.add(i0, 1), 0);
            if r.output == (BOOK, 2) {
                assert!(!inv.can_craft_with(r, |_| true));
                let mut b = book::Book::BLANK;
                assert!(b.write_page(0, "Copy this"));
                assert!(b.sign("Original"));
                inv.add(QUILL, 1);
                assert!(inv.write_book(0, b));
                inv.remove(QUILL, 1);
            }
            assert_eq!(inv.craft_with(r, |_| true), Ok(()), "could not craft {}", recipe_text(r));
            assert_eq!(inv.count(r.output.0), r.output.1);
            for (i, _) in r.inputs() {
                if i != r.output.0 {
                    assert_eq!(inv.count(i), 0, "inputs used up for {}", recipe_text(r));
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
        assert!(dig_time(crate::world::STONE, COPPER_PICK) < dig_time(crate::world::STONE, STONE_PICK));
        assert!(dig_time(crate::world::STONE, IRON_PICK) < dig_time(crate::world::STONE, COPPER_PICK));
        assert!(dig_time(crate::world::STONE, GLIMMER_PICK) < dig_time(crate::world::STONE, IRON_PICK));
        assert!(dig_time(crate::world::STONE, CORESTONE_PICK) < dig_time(crate::world::STONE, GLIMMER_PICK));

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
        // corestone ore needs at least a glimmer pick (tier 4); coal and copper need tier 1
        assert_eq!(block_drop(crate::world::COAL_ORE, WOOD_PICK), Some(PITCHCOAL));
        assert_eq!(block_drop(crate::world::COPPER_ORE, WOOD_PICK), Some(RAW_COPPER));
        assert_eq!(block_drop(crate::world::ASTRAL_ORE, IRON_PICK), None);
        assert_eq!(block_drop(crate::world::ASTRAL_ORE, GLIMMER_PICK), Some(CORESTONE));
        // the HUD pictures the weakest pick that would work
        assert_eq!(tool_needed(IRON_ORE, WOOD_PICK), Some(STONE_PICK));
        assert_eq!(tool_needed(crate::world::ASTRAL_ORE, NOTHING), Some(GLIMMER_PICK));
        assert_eq!(tool_needed(IRON_ORE, IRON_PICK), None);
        assert_eq!(tool_needed(DIRT, NOTHING), None);
        // tall grass breaks at once and sometimes drops wild seeds
        assert!(dig_time(crate::world::TALL_GRASS, NOTHING) < 0.02);
        assert!(!crate::world::TALL_GRASS.is_solid());
        assert_eq!(block_drop_rolled(crate::world::TALL_GRASS, NOTHING, 0.1), Some(SEEDS));
        assert_eq!(block_drop_rolled(crate::world::TALL_GRASS, NOTHING, 0.9), None);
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
        let mut world = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()), 50);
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
        use crate::world::{
            ASTRAL_ORE, BASALT as B_BASALT, CLAY_MUD as B_CLAY_MUD, COAL_ORE, COPPER_ORE, DIRT as B_DIRT, GRASS, IRON_ORE,
            LEAVES as B_LEAVES, LOG as B_LOG, ORE, RED_SAND as B_RED_SAND, REEDS as B_REEDS, SAND as B_SAND, SANDSTONE as B_SANDSTONE,
            SKYBELL as B_SKYBELL, SNOW as B_SNOW, STONE as B_STONE, SUNPETAL as B_SUNPETAL, TALL_GRASS,
        };
        use std::collections::HashSet;

        let natural_blocks = [
            B_DIRT, GRASS, B_SAND, B_RED_SAND, B_SANDSTONE, B_BASALT, B_CLAY_MUD, B_LOG, B_LEAVES, B_SNOW, B_STONE, COAL_ORE, COPPER_ORE,
            IRON_ORE, ORE, ASTRAL_ORE, TALL_GRASS, B_SUNPETAL, B_SKYBELL, B_REEDS,
            crate::defs::blocks::CINDER_ROCK, crate::defs::blocks::ASH, crate::defs::blocks::VENT_ROCK, crate::defs::blocks::HEARTSTONE_ORE,
            crate::defs::blocks::SEAM_ORE, crate::defs::blocks::SHARD_STALK, crate::defs::blocks::ASH_REED,
            crate::defs::blocks::KELP, crate::defs::blocks::CORAL_ROSE, crate::defs::blocks::CORAL_AMBER, crate::defs::blocks::CORAL_TEAL,
            crate::defs::blocks::ABYSS_STONE, crate::defs::blocks::BRINE_BULB, crate::defs::blocks::SEA_SPONGE, crate::defs::blocks::TURTLE_EGG,
            crate::defs::blocks::WILD_HIVE,
            crate::world::RAINMOSS, crate::world::LANTERN_VINE, crate::world::LIME_SHELF,
            crate::world::ROOF_FANG, crate::world::FLOOR_FANG, crate::world::CHOIR_SEED,
            crate::world::CHOIR_CRYSTAL, crate::world::HUSH_FELT, crate::world::HUSH_FROND,
            crate::world::PITSTONE, crate::world::SLAG_ORE,
        ];
        // Hollowheart's ground, open once a gate can be opened
        let hollow_blocks = {
            use crate::defs::blocks::*;
            [CHALKSTONE, LUMEN_MOSS, CHIMESTONE, VEILGLASS, SKYQUILL_ORE, LANTERN_BULB]
        };
        // every new player is given a guide book
        let mut have: HashSet<Item> = HashSet::from([NOTHING, GUIDE_BOOK]);
        for kind in crate::mobs::Kind::ALL {
            have.extend(kind.def().drops.iter().filter(|d| d.2 > 0.0).map(|d| d.0));
        }
        for table in [
            crate::defs::loot::LootTable::Mine,
            crate::defs::loot::LootTable::Vault,
            crate::defs::loot::LootTable::Wreck,
            crate::defs::loot::LootTable::Tower,
            crate::defs::loot::LootTable::Shrine,
            crate::defs::loot::LootTable::Trench,
            crate::defs::loot::LootTable::Cache,
            crate::defs::loot::LootTable::Temple,
        ] {
            for entry in table.def().entries {
                have.insert(entry.item);
            }
        }
        let mut stations: HashSet<Block> = HashSet::new();
        let mut reached = vec![false; RECIPES.len()];

        loop {
            let mut progress = false;
            let gate = have.contains(&crate::defs::items::HEARTKEY);
            // beating the Heartkeeper, which needs a gate opened
            if gate {
                for table in [crate::defs::loot::LootTable::Lens, crate::defs::loot::LootTable::Stacks] {
                    for entry in table.def().entries { progress |= have.insert(entry.item); }
                }
                for prize in [crate::defs::items::SAILWING, crate::defs::items::KEEPER_TROPHY] {
                    progress |= have.insert(prize);
                }
            }
            // beating the Quakeback, called up at a cairn with a raid banner
            if [crate::defs::items::QUAKESTONE, crate::defs::items::CINDER_BRICK, crate::defs::items::RAID_BANNER].iter().all(|i| have.contains(i)) {
                progress |= have.insert(crate::defs::items::QUAKE_TUSK);
            }
            for &b in natural_blocks.iter().chain(hollow_blocks.iter().filter(|_| gate)) {
                if let Some(drop) = b.def().drop
                    && !have.contains(&drop)
                    && have.iter().any(|&tool| b.def().can_harvest(tool))
                {
                    have.insert(drop);
                    progress = true;
                }
            }
            for &(want,give) in GOODS.iter().chain(&STEEPED) {
                if have.contains(&want) {progress |= have.insert(give);}
            }
            // the lens deal takes glimmer; once the lens is built, bells cost corestone (barter.rs)
            if have.contains(&GLIMMER) && have.contains(&CORESTONE) {progress |= have.insert(DELVING_BELL);}
            if have.contains(&LINE) {
                for b in crate::defs::biomes::BIOMES.iter().filter(|b| b.fish != NOTHING) {progress|=have.insert(b.fish);}
            }
            if have.contains(&FLASK_EMPTY) { progress |= have.insert(WATER_FLASK); }
            // emptying a full wild hive gives honey as well as comb
            if have.contains(&HONEYCOMB) { progress |= have.insert(HONEY); }
            if have.contains(&CORAL_ROSE) { progress |= have.insert(CORAL_DEAD); }
            if have.contains(&SEA_SPONGE) { progress |= have.insert(WET_SPONGE); }
            if have.contains(&BUCKET) {
                progress |= have.insert(POOLSKIP_PAIL);
                for (i,d) in ITEMS.iter().enumerate() {
                    if d.bucket.is_some_and(crate::world::is_fluid) {progress |= have.insert(Item(i as u16));}
                }
            }
            for kind in crate::mobs::Kind::ALL {
                if let Some((need,out))=kind.def().farm.as_ref().and_then(|f|f.collect) && have.contains(&need) {
                    progress |= have.insert(out);
                }
            }
            for b in crate::defs::BLOCKS {
                if let Some(s) = b.sapling { progress |= have.insert(s); }
                if let Some((fuel, made)) = b.forge && have.contains(&fuel) { progress |= have.insert(made); }
                // siltmix sets into setstone in water
                if let (Some(set), Some(silt)) = (b.hardens, b.drop) && have.contains(&silt) && let Some(stone) = set.def().drop {
                    progress |= have.insert(stone);
                }
                if let Some((_,_,crate::defs::Tick::Grow { produce,.. })) = b.tick
                    && b.drop.is_some_and(|s| have.contains(&s))
                    && have.iter().any(|i| i.def().tool.is_some_and(|t| t.class == crate::defs::ToolClass::Hoe)) {
                    progress |= have.insert(produce);
                }
            }
            for &item in &have {
                if let Some(b) = item.def().places
                    && stations.insert(b)
                {
                    progress = true;
                }
            }
            for (idx, r) in RECIPES.iter().enumerate() {
                if reached[idx] {
                    continue;
                }
                let ok_station = r.station.is_none_or(|st| stations.contains(&st));
                let ok_inputs = r.inputs().all(|(i, _)| have.contains(&i));
                if ok_station && ok_inputs {
                    reached[idx] = true;
                    have.insert(r.output.0);
                    progress = true;
                }
            }
            if stations.contains(&crate::defs::blocks::TEMPER_BENCH) && have.contains(&EMBERSTEEL_BAR) {
                let upgraded: Vec<Item> = have.iter().filter_map(|&i| crate::game::upgrade::embersteel_target(i)).collect();
                for out in upgraded {
                    progress |= have.insert(out);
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
            assert_eq!(have.contains(&item), !item.def().creative_only, "wrong survival availability for {}", item.name());
        }
    }
}
