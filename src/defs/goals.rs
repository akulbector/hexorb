//! Picture-only progression goals (40 nodes arranged as a 5-branch tree).
//! Each goal is identified by its stable bit index (0..40) and drawn solely by
//! its item or callstone icon, with a small sign in the corner when the
//! goal is an action such as a fight, a trade or entering a place.
use super::items::{self, tonics, Item};
use super::sprites::{Sprite, signs};
use crate::effects::Effect;

pub const COLS: usize = 8;
pub const ROWS: usize = 5;

#[derive(Clone, Copy)]
pub struct GoalDef {
    pub id: u8,
    pub icon: Item,
    pub parent: Option<u8>,
    pub row: u8,
    pub col: u8,
}

const fn g(id: u8, icon: Item, parent: Option<u8>, row: u8, col: u8) -> GoalDef {
    GoalDef { id, icon, parent, row, col }
}

// Branch 0: Craft & Forge
pub const FIRST_LOG: u8 = 0;
pub const FIRST_TOOL: u8 = 1;
pub const STONE_AGE: u8 = 2;
pub const FIRST_FURNACE: u8 = 3;
pub const COPPER_BAR: u8 = 4;
pub const IRON_BAR: u8 = 5;
pub const IRON_ARMOUR: u8 = 6;
pub const GLIMMER_TOOL: u8 = 7;

// Branch 1: Build, Farm & Brew
pub const FIRST_CRATE: u8 = 8;
pub const FIRST_BED: u8 = 9;
pub const FIRST_CROP: u8 = 10;
pub const COMPOST_BIN: u8 = 11;
pub const HARVEST_HONEY: u8 = 12;
pub const FIRST_STEEPER: u8 = 13;
pub const BREW_TONIC: u8 = 14;
pub const FACET_IMPRINT: u8 = 15;

// Branch 2: Explore, Sea & Machines
pub const FIRST_CHART: u8 = 16;
pub const SAIL_RAFT: u8 = 17;
pub const CATCH_FISH: u8 = 18;
pub const DIVING_HELM: u8 = 19;
pub const RIDE_CART: u8 = 20;
pub const SIGNAL_WIRE: u8 = 21;
pub const FIRST_FUNNEL: u8 = 22;
pub const FIRST_READER: u8 = 23;

// Branch 3: Creatures & Courts
pub const TAME_DOG: u8 = 24;
pub const TAME_CAT: u8 = 25;
pub const TAME_HORSE: u8 = 26;
pub const FIRST_HUNT: u8 = 27;
pub const COURT_TRADE: u8 = 28;
pub const COURT_CROWN: u8 = 29;
pub const CAPTAIN_DOWN: u8 = 30;
pub const WIN_RAID: u8 = 31;

// Branch 4: Realms & Endgame
pub const ENTER_CINDERDEEP: u8 = 32;
pub const KINDLE_HEARTH: u8 = 33;
pub const HEARTSTONE_GEAR: u8 = 34;
pub const CRAFT_HEARTKEY: u8 = 35;
pub const ENTER_HOLLOWHEART: u8 = 36;
pub const DEFEAT_KEEPER: u8 = 37;
pub const GLIDE_WING: u8 = 38;
pub const BUILD_BEACON: u8 = 39;

pub const GOALS: [GoalDef; 40] = [
    // Row 0: Craft & Forge
    g(FIRST_LOG, items::LOG, None, 0, 0),
    g(FIRST_TOOL, items::WOOD_PICK, Some(FIRST_LOG), 0, 1),
    g(STONE_AGE, items::STONE_PICK, Some(FIRST_TOOL), 0, 2),
    g(FIRST_FURNACE, items::FURNACE, Some(STONE_AGE), 0, 3),
    g(COPPER_BAR, items::COPPER_BAR, Some(FIRST_FURNACE), 0, 4),
    g(IRON_BAR, items::IRON_BAR, Some(COPPER_BAR), 0, 5),
    g(IRON_ARMOUR, items::IRON_CUIRASS, Some(IRON_BAR), 0, 6),
    g(GLIMMER_TOOL, items::GLIMMER_PICK, Some(IRON_ARMOUR), 0, 7),
    // Row 1: Build, Farm & Brew
    g(FIRST_CRATE, items::CRATE, Some(FIRST_LOG), 1, 0),
    g(FIRST_BED, items::BED, Some(FIRST_CRATE), 1, 1),
    g(FIRST_CROP, items::GRAIN, Some(FIRST_BED), 1, 2),
    g(COMPOST_BIN, items::COMPOST, Some(FIRST_CROP), 1, 3),
    g(HARVEST_HONEY, items::HONEY, Some(COMPOST_BIN), 1, 4),
    g(FIRST_STEEPER, items::STEEPER, Some(FIRST_FURNACE), 1, 5),
    g(BREW_TONIC, tonics::plain(Effect::Mend), Some(FIRST_STEEPER), 1, 6),
    g(FACET_IMPRINT, items::FACET_BENCH, Some(BREW_TONIC), 1, 7),
    // Row 2: Explore, Sea & Machines
    g(FIRST_CHART, items::CHART, Some(FIRST_CRATE), 2, 0),
    g(SAIL_RAFT, items::RAFT, Some(FIRST_CHART), 2, 1),
    g(CATCH_FISH, items::FIN, Some(SAIL_RAFT), 2, 2),
    g(DIVING_HELM, items::DIVING_HELM, Some(CATCH_FISH), 2, 3),
    g(RIDE_CART, items::RIDE_CART, Some(DIVING_HELM), 2, 4),
    g(SIGNAL_WIRE, items::WIRE, Some(RIDE_CART), 2, 5),
    g(FIRST_FUNNEL, items::FUNNEL, Some(SIGNAL_WIRE), 2, 6),
    g(FIRST_READER, items::READER, Some(FIRST_FUNNEL), 2, 7),
    // Row 3: Creatures & Courts
    g(TAME_DOG, items::CALL_DOG, Some(FIRST_CHART), 3, 0),
    g(TAME_CAT, items::CALL_CAT, Some(TAME_DOG), 3, 1),
    g(TAME_HORSE, items::CALL_HORSE, Some(TAME_CAT), 3, 2),
    g(FIRST_HUNT, items::CALL_GLOOMSTALKER, Some(TAME_HORSE), 3, 3),
    g(COURT_TRADE, items::CALL_CORD_SPINNER, Some(FIRST_HUNT), 3, 4),
    g(COURT_CROWN, items::DELVING_BELL, Some(COURT_TRADE), 3, 5),
    g(CAPTAIN_DOWN, items::CALL_RAID_CAPTAIN, Some(COURT_CROWN), 3, 6),
    g(WIN_RAID, items::RAID_BANNER, Some(CAPTAIN_DOWN), 3, 7),
    // Row 4: Realms & Endgame
    g(ENTER_CINDERDEEP, items::CINDER_ROCK, Some(COURT_CROWN), 4, 0),
    g(KINDLE_HEARTH, items::HEARTH_EMBER, Some(ENTER_CINDERDEEP), 4, 1),
    g(HEARTSTONE_GEAR, items::HEARTSTONE, Some(KINDLE_HEARTH), 4, 2),
    g(CRAFT_HEARTKEY, items::HEARTKEY, Some(HEARTSTONE_GEAR), 4, 3),
    g(ENTER_HOLLOWHEART, items::CHALKSTONE, Some(CRAFT_HEARTKEY), 4, 4),
    g(DEFEAT_KEEPER, items::KEEPER_TROPHY, Some(ENTER_HOLLOWHEART), 4, 5),
    g(GLIDE_WING, items::SAILWING, Some(DEFEAT_KEEPER), 4, 6),
    g(BUILD_BEACON, items::HEARTSPIRE, Some(GLIDE_WING), 4, 7),
];

/// The small sign drawn in the corner of goal `id` when its picture shows
/// a thing and the goal is to do something with it.
pub fn sign(id: u8) -> Option<Sprite> {
    Some(match id {
        FACET_IMPRINT => signs::SPARK,
        SAIL_RAFT | RIDE_CART | GLIDE_WING => signs::GO,
        CATCH_FISH => signs::HOOK,
        TAME_DOG | TAME_CAT | TAME_HORSE => signs::HEART,
        FIRST_HUNT | CAPTAIN_DOWN | WIN_RAID | DEFEAT_KEEPER => signs::FIGHT,
        COURT_TRADE => signs::SWAP,
        ENTER_CINDERDEEP | ENTER_HOLLOWHEART => signs::ENTER,
        _ => return None,
    })
}

pub const ALL_MASK: u64 = (1u64 << GOALS.len()) - 1;

pub fn check() -> Result<(), String> {
    let mut grid = [[false; COLS]; ROWS];
    for (i, goal) in GOALS.iter().enumerate() {
        ensure!(goal.id as usize == i, "goal {i} id mismatch");
        ensure!(Item::known(goal.icon.0).is_some() && goal.icon != items::NOTHING, "goal {i} bad icon");
        ensure!((goal.row as usize) < ROWS && (goal.col as usize) < COLS, "goal {i} out of grid");
        ensure!(!grid[goal.row as usize][goal.col as usize], "goal {i} overlaps cell");
        grid[goal.row as usize][goal.col as usize] = true;
        if let Some(p) = goal.parent {
            ensure!((p as usize) < i, "goal {i} parent must precede it");
        }
    }
    Ok(())
}

/// One action per goal in saved ID order.
pub const HINTS: [&str; GOALS.len()] = [
    "Gather wood", "Make a tool", "Make stone tools", "Build a furnace",
    "Smelt copper", "Smelt iron", "Make iron armour", "Make glimmer tools",
    "Make a crate", "Make a bed", "Harvest a crop", "Make compost",
    "Harvest honey", "Build a Steeper", "Brew a tonic", "Imprint a boon",
    "Make a chart", "Sail a raft", "Catch a fish", "Make a diving helm",
    "Ride a cart", "Make signal wire", "Build a funnel", "Build a reader",
    "Tame a dog", "Tame a cat", "Tame a horse", "Defeat a hostile",
    "Trade with Hexfolk", "Get a Delving bell", "Defeat a captain", "Win a raid",
    "Enter Cinderdeep", "Kindle the hearth", "Gather heartstone", "Make a heartkey",
    "Enter Hollowheart", "Defeat the Heartkeeper", "Glide with sailwings", "Build a Heartspire",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_pictured_by_a_creature_or_a_place_show_what_to_do() {
        for goal in &GOALS {
            let callstone = goal.icon.def().summons.is_some();
            let place = matches!(goal.icon, items::CINDER_ROCK | items::CHALKSTONE);
            if callstone || place {
                assert!(sign(goal.id).is_some(), "goal {} has no sign", goal.id);
            }
        }
    }
}
