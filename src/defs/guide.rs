//! The guide book's pages (`game::guide`), and the key tables shared with
//! the help screen. Every word the guide shows is in this file. A page's
//! place in `PAGES` is saved per player as a bit, so add a page at the end.
use super::blocks;
use super::creatures::Kind;
use super::goals;
use super::items::*;
use super::tutorial::{BlockMatch, MobMatch};

/// When a page opens.
#[derive(Clone, Copy, Debug)]
pub enum Unlock {
    Always,
    /// the player carries any of these
    Has(&'static [Item]),
    /// a matching block is near the player
    NearBlock(BlockMatch),
    /// a matching creature is near the player
    NearMob(MobMatch),
    /// the player earned this goal
    Goal(u8),
}

/// A table drawn below a page's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Nothing,
    /// every effect's symbol and name
    Effects,
    /// every key and what it does
    Keys,
}

#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub title: &'static str,
    /// the picture on the page's contents tab
    pub tab: Item,
    /// pictures across the top of the page
    pub items: &'static [Item],
    /// recipe pictures, by result
    pub recipes: &'static [Item],
    /// one to three plain sentences
    pub text: &'static [&'static str],
    pub unlock: Unlock,
    /// where the thing is found, shown while the page is locked
    pub found: &'static str,
    pub extra: Extra,
}

const fn page(title: &'static str, tab: Item, items: &'static [Item], text: &'static [&'static str], unlock: Unlock, found: &'static str) -> Page {
    Page { title, tab, items, recipes: &[], text, unlock, found, extra: Extra::Nothing }
}

const fn with_recipes(p: Page, recipes: &'static [Item]) -> Page {
    Page { recipes, ..p }
}

/// Every page, in book order. Page 0 is the basics page and the last is
/// the keys page. Both are always open.
pub const PAGES: [Page; 22] = [
    page("Basics", LOG, &[LOG, STONE, DIRT, WOOD_PICK, PITCH_TORCH], &[
        "Some blocks drop nothing unless you dig them with a strong enough tool.",
        "A red-framed picture next to the dig bar shows the weakest tool that works.",
        "You can sprint only while your food is above 70.",
    ], Unlock::Always, ""),
    with_recipes(page("Crafting", PLANKS, &[LOG, PLANKS, STICK, FURNACE, STEEPER, FACET_BENCH], &[
        "The grid has a centre cell and six cells around it.",
        "A shaped recipe works in any of its six turns, and a mix works in any order.",
        "Benches work from up to six blocks away.",
    ], Unlock::Goal(goals::FIRST_LOG), "punch a tree"), &[PLANKS, STICK, FURNACE]),
    with_recipes(page("Tools", IRON_PICK, &[WOOD_PICK, STONE_PICK, COPPER_PICK, IRON_PICK, GLIMMER_PICK, CORESTONE_PICK], &[
        "Pick tiers are wood 1, stone and copper 2, iron 3, glimmer 4 and corestone 5.",
        "Iron ore needs tier 2, glimmer ore tier 3 and corestone ore tier 4.",
        "Tools wear out, and a wood pick lasts 60 uses.",
    ], Unlock::Goal(goals::FIRST_TOOL), "craft a pick"), &[STONE_PICK, IRON_PICK]),
    with_recipes(page("Food", GRAIN, &[SEEDS, WOOD_HOE, GRAIN, ROOT, POD, ROAST], &[
        "A hoe turns soil into a furrow if the cell above is empty, and the furrow is wet if water is near.",
        "Crops grow only with enough light, and faster on wet soil and in their home biome.",
        "With no food you lose one health every five seconds, down to three.",
    ], Unlock::Has(&[SEEDS, RAW_MEAT]), "in tall grass"), &[WOOD_HOE, ROAST]),
    with_recipes(page("Animals", SADDLE, &[RAW_MEAT, DART, SADDLE, LEAD, NAME_TAG, BUCKET], &[
        "Feed a dog raw meat or a cat a reed dart to try to tame it.",
        "A dog tames about one feeding in three, and a cat a little less often.",
        "A tame horse does not move until it wears a saddle.",
    ], Unlock::NearMob(MobMatch::Kind(Kind::Horse)), "in grassland"), &[SADDLE, LEAD]),
    with_recipes(page("Light", PITCH_TORCH, &[PITCHCOAL, PITCH_TORCH, LAMP, LANTERN, BED], &[
        "Hostile creatures do not appear where the light is above 7.",
        "A lamp gives light 15 and a pitch torch gives 13.",
        "No hostile creature appears within 24 blocks of a spawn point.",
    ], Unlock::Has(&[PITCHCOAL, PITCH_TORCH]), "dig pitchcoal"), &[PITCH_TORCH, LANTERN, BED]),
    with_recipes(page("Storage", CRATE, &[CRATE, COFFER, CARRYSACK, HAUL_CRATE, KINCHEST, BAGS], &[
        "A crate holds 18 stacks and an iron coffer holds 36.",
        "A haul crate keeps its contents when you break it.",
        "Kinchests with the same three dye marks share one store of 18 slots.",
    ], Unlock::Has(&[CRATE, COFFER, CARRYSACK, HAUL_CRATE, KINCHEST]), "craft a crate"), &[CRATE, COFFER, KINCHEST]),
    with_recipes(page("Courts", SUN_CAKE, &[GLIMMER, LANTERN, DELVING_BELL, LOAF, SUN_CAKE, COURT_BELL], &[
        "Two glimmer buy a lantern, three times in each court.",
        "After that, two corestone buy a delving bell.",
        "Trading raises your standing, and taking from a food bin lowers it.",
    ], Unlock::NearMob(MobMatch::Resident), "near a court"), &[COURT_BELL]),
    page("Raids", RAID_BANNER, &[RAID_BANNER, COURT_BELL, CALL_HEXREAVER, CALL_SLINGRAIDER, CALL_RAID_CAPTAIN, GLIMMER], &[
        "Entering a court with a raid banner, or after beating a captain, starts three to five waves.",
        "A court bell sends residents indoors.",
        "A win lowers prices for ten minutes, and the court cannot be raided for two days.",
    ], Unlock::NearMob(MobMatch::Kind(Kind::RaidCaptain)), "near raid captains"),
    with_recipes(page("Signals", WIRE, &[WIRE, LEVER, REPEATER, PUSHER, FUNNEL, READER], &[
        "Wire carries a signal up to 12 columns.",
        "A funnel pushes one item at a time into the store it points at, and stops while powered.",
        "A reader gives 0 to 12 by how full the store behind it is.",
    ], Unlock::Has(&[WIRE, LEVER, BUTTON, TRACK_RAIL]), "made from copper"), &[WIRE, LEVER, FUNNEL]),
    with_recipes(page("Travel", RAFT, &[RAFT, TRACK_RAIL, POWERED_RAIL, RIDE_CART, CRATE_CART, SAILWING], &[
        "A raft seats two.",
        "A rider drives a mine cart at up to 5.5 blocks a second.",
        "Hold Space while falling in a sailwing to glide, and each second wears it one point.",
    ], Unlock::Has(&[RAFT, RIDE_CART, TRACK_RAIL, SAILWING]), "craft from planks"), &[RAFT, TRACK_RAIL, RIDE_CART]),
    with_recipes(page("Wells", WELLSTONE, &[WELLSTONE, DELVING_BELL, WAYGLASS, CINDER, CINDER_ROCK, HEARTH_EMBER], &[
        "Ring a delving bell at a full ring of wellstone to light the well.",
        "Step into the light to go to its partner well in the other realm.",
        "Light all three braziers with cinders at the same time to kindle the hearth for good.",
    ], Unlock::NearBlock(BlockMatch::Is(blocks::WELLSTONE)), "near ruined wells"), &[WELLSTONE, WAYGLASS]),
    with_recipes(page("Hollowheart", HEARTKEY, &[HEARTKEY, HEARTSEEKER, CHALKSTONE, SKYQUILL, VEIL_SILK, KEEPER_TROPHY], &[
        "A heart gate opens when all three of its sockets hold a heartkey.",
        "The keeper's plates turn blows aside unless its core is open.",
        "The first win also gives the keeper's crown and a sailwing.",
    ], Unlock::NearBlock(BlockMatch::Is(blocks::GATE_SOCKET)), "in Cinderdeep"), &[HEARTKEY, HEARTSEEKER]),
    with_recipes(page("Quakeback", QUAKESTONE, &[QUAKESTONE, CINDER_BRICK, RAID_BANNER, QUAKE_TUSK, QUAKEPICK, SEAM_CRYSTAL], &[
        "Put a cinder brick on all six sides of a quakestone, and keep two cells of air above it.",
        "Set a raid banner on the quakestone to call the Quakeback.",
        "If no player is within 48 blocks for 15 seconds, it burrows away and drops the banner.",
    ], Unlock::Has(&[QUAKESTONE]), "craft a quakestone"), &[QUAKESTONE, QUAKEPICK]),
    Page { extra: Extra::Effects, ..with_recipes(page("Tonics", WATER_FLASK, &[FLASK_EMPTY, WATER_FLASK, STEEPER, SKYBELL, ASH, STAR_GRIT], &[
        "Steep a water flask with one ingredient to make a tonic.",
        "A dose lasts 40 seconds, a strong dose 20 seconds and a long dose 90 seconds.",
        "Add pitchcoal to make a burst that reaches everyone within 3.25 blocks.",
    ], Unlock::NearBlock(BlockMatch::Is(blocks::STEEPER)), "in some courts"), &[FLASK_EMPTY, STEEPER]) },
    with_recipes(page("Boons", FACET_BENCH, &[FACET_BENCH, STAR_GRIT, SEAM_CRYSTAL, MENDING_BENCH, TEMPER_BENCH, EMBERSTEEL_BAR], &[
        "A Facet bench puts one boon on gear that has none.",
        "A boon costs one star grit and one level more than its rank.",
        "The boons offered depend on the world seed and the item.",
    ], Unlock::Has(&[STAR_GRIT]), "in loot crates"), &[FACET_BENCH, STAR_GRIT, MENDING_BENCH]),
    with_recipes(page("Fishing", LINE, &[LINE, FIN, SEARED_FISH, HONEY, HONEYCOMB, SMOKE_POT], &[
        "Reel in while the float dips to land a catch.",
        "Fish bite sooner in rain and in open water.",
        "A full hive gives two honey and a honeycomb, and a smoke pot keeps the bees calm.",
    ], Unlock::Has(&[LINE, FIN, HONEY, HONEYCOMB]), "craft a line"), &[LINE, SMOKE_POT, HIVE_BOX]),
    with_recipes(page("Sea and caves", DIVING_HELM, &[KELP, CORAL_ROSE, DIVING_HELM, SEA_SPONGE, RAINMOSS, HUSH_FELT], &[
        "A diving helm makes your breath last twice as long underwater.",
        "Cave floors at layer 26 and below are hush felt, where the Stilljaw lives.",
        "A Stilljaw hears you only when you move fast or jump.",
    ], Unlock::NearBlock(BlockMatch::Is(blocks::KELP)), "in the sea"), &[DIVING_HELM, SEA_LAMP]),
    with_recipes(page("Maps", CHART, &[REED_PAPER, WAYGLASS, CHART, WIDE_CHART, FAR_CHART, MARKER], &[
        "A Waychart shows 48 blocks each way, a Wide chart 128 and a Far chart 320.",
        "A chart fills in only while you hold it on the surface.",
        "Craft a chart with one reed paper to make a copy.",
    ], Unlock::Has(&[REED_PAPER, WAYGLASS, CHART]), "craft from reeds"), &[REED_PAPER, CHART, WIDE_CHART]),
    page("Rules", DAYWHEEL, &[DAYWHEEL, CARRYSACK, SHIELD], &[
        "The Rules page in the pause menu turns eight rules on or off and sets the difficulty.",
        "Difficulty changes the damage you take, how fast you get hungry and how often creatures spawn.",
        "Only a single player or the host can open Rules or type commands such as /give, /mode and /rule.",
    ], Unlock::Goal(goals::FIRST_LOG), "punch a tree"),
    page("LAN play", NAME_TAG, &[NAME_TAG, BED, MARKER], &[
        "One player picks Host LAN on the start screen, and the others pick Join LAN.",
        "Up to 8 players can play together.",
        "Games use port 47800, and other computers find them on port 47801.",
    ], Unlock::Always, ""),
    Page { extra: Extra::Keys, ..page("Keys", SIGN, &[], &[
        "Press F1 to open this guide and F2 to hide or show the tutorial panel.",
    ], Unlock::Always, "") },
];

/// Keys for play, in the help screen's left column and on the keys page.
pub const KEYS_WORLD: &[(&str, &str)] = &[
    ("Click / mouse", "Capture / look"),
    ("WASD", "Move"),
    ("WW / Ctrl / R", "Sprint"),
    ("Space", "Jump / swim / rise"),
    ("Shift", "Descend / get off"),
    ("Left click", "Hit / dig (hold)"),
    ("Right click", "Place / use / trade"),
    ("  on an animal", "Feed / fit / ride"),
    ("Shift right", "Bags / remove tack"),
    ("Hold right", "Eat / draw / guard"),
    ("1-9 / wheel", "Select slot"),
    ("Q / Shift Q", "Drop one / stack"),
    ("E / C", "Inventory / craft"),
    ("T / Tab", "Chat / players"),
    ("Sign Tab", "Next line"),
    ("Esc", "Pause menu"),
    ("G", "Mode (solo / host)"),
];
/// Keys inside panels and for settings, in the right column.
pub const KEYS_PANELS: &[(&str, &str)] = &[
    ("Arrows / WASD", "Navigate"),
    ("Tab", "Slots / grid / book"),
    ("Click / Enter", "Pick / place / take"),
    ("Right click / X", "Split / clear"),
    ("1-9", "Swap hotbar"),
    ("Wheel", "Recipes"),
    ("E / C / Esc", "Close"),
    ("F", "Flight"),
    ("O", "Orbit"),
    ("M", "Sound"),
    ("Hold B", "Fast time"),
    ("P", "Save"),
    ("V", "Settings"),
    ("F1 / F2", "Guide / tutorial"),
    ("F3 / F5", "Debug / view"),
    ("Z / X", "Swap hands / goals"),
    ("H / Esc", "Close help"),
];

/// At most this many sentences on one page.
pub const MAX_SENTENCES: usize = 3;
/// At most this many pictures and recipes across one page.
pub const MAX_ITEMS: usize = 6;
pub const MAX_RECIPES: usize = 3;

/// One bit per page, as saved.
pub const ALL_PAGES: u64 = (1 << PAGES.len()) - 1;

pub fn check() -> Result<(), String> {
    ensure!(PAGES.len() < 64, "too many guide pages");
    ensure!(matches!(PAGES[0].unlock, Unlock::Always) && PAGES.last().is_some_and(|p| matches!(p.unlock, Unlock::Always)), "the basics and keys pages must be open from the start");
    for (i, p) in PAGES.iter().enumerate() {
        ensure!(!p.text.is_empty() && p.text.len() <= MAX_SENTENCES, "guide page {i} needs one to three sentences");
        ensure!(p.items.len() <= MAX_ITEMS && p.recipes.len() <= MAX_RECIPES, "guide page {i} has too many pictures");
        ensure!(p.title.split_whitespace().count() <= 3, "guide page {i} title is too long");
        ensure!(p.found.split_whitespace().count() <= 3, "guide page {i} hint is too long");
        ensure!(matches!(p.unlock, Unlock::Always) == p.found.is_empty(), "guide page {i} needs a hint while locked, and only then");
        for &r in p.recipes {
            ensure!(super::recipes::RECIPES.iter().any(|x| x.output.0 == r), "guide page {i} shows a recipe that does not exist");
        }
    }
    Ok(())
}
