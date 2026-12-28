//! Add a row like pattern([STICK, STONE, E, E, STICK, E, E], STONE_SHOVEL).
//! Centre first, then clockwise from north. E is empty. mix() ignores
//! positions. Kiln cells are input then fuel. Keep indices stable for LAN.
use super::blocks::{self, Block};
use super::items::*;

pub type Cells = [Item; 7];
const E: Item = NOTHING;
pub const EMPTY: Cells = [E; 7];

#[derive(Clone, Copy)]
pub struct Recipe {
    pub cells: Cells,
    pub output: (Item, u32),
    pub station: Option<Block>,
    shapeless: bool,
}

const fn pattern(cells: Cells, item: Item) -> Recipe {
    Recipe { cells, output: (item, 1), station: None, shapeless: false }
}
const fn mix(cells: Cells, output: (Item, u32)) -> Recipe {
    Recipe { cells, output, station: None, shapeless: true }
}
const fn kiln(input: Item, fuel: Item, item: Item) -> Recipe {
    Recipe { station: Some(blocks::FURNACE), ..pattern([input, fuel, E, E, E, E, E], item) }
}
const fn pick(m: Item, out: Item) -> Recipe {
    pattern([STICK, m, m, E, STICK, E, m], out)
}
const fn shovel(m: Item, out: Item) -> Recipe {
    pattern([STICK, m, E, E, STICK, E, E], out)
}
const fn axe(m: Item, out: Item) -> Recipe {
    pattern([STICK, m, m, m, STICK, E, E], out)
}
// Armour shapes: an arch of three for the head, a ring with the centre
// for the body, four in a row round the ring for the legs, and two
// opposite cells for the feet.
const fn hood(m: Item, out: Item) -> Recipe {
    pattern([E, m, m, E, E, E, m], out)
}
const fn jerkin(m: Item, out: Item) -> Recipe {
    pattern([m, m, m, E, m, m, m], out)
}
const fn leggings(m: Item, out: Item) -> Recipe {
    pattern([E, m, m, m, m, E, E], out)
}
const fn boots(m: Item, out: Item) -> Recipe {
    pattern([E, m, E, E, m, E, E], out)
}
const fn sword(m: Item, out: Item) -> Recipe {
    pattern([m, m, E, E, STICK, E, E], out)
}

const HAND_AND_KILN: &[Recipe] = &[
    mix([LOG, E, E, E, E, E, E], (PLANKS, 4)),
    mix([PLANKS, PLANKS, E, E, E, E, E], (STICK, 4)),
    pick(PLANKS, WOOD_PICK),
    shovel(PLANKS, WOOD_SHOVEL),
    pick(STONE, STONE_PICK),
    pick(GLIMMER, GLIMMER_PICK),
    mix([DIRT, SAND, E, DIRT, SAND, E, E], (BRICK, 2)),
    mix([GLIMMER, E, E, E, PLANKS, E, E], (LAMP, 2)),
    mix([SNOW, E, SNOW, E, SNOW, E, SNOW], (WATER, 1)),
    mix([GLIMMER, E, STONE, STONE, E, STONE, STONE], (LAVA, 1)),
    axe(PLANKS, WOOD_AXE),
    sword(PLANKS, WOOD_SWORD),
    shovel(STONE, STONE_SHOVEL),
    axe(STONE, STONE_AXE),
    sword(STONE, STONE_SWORD),
    pattern([E, STONE, STONE, STONE, STONE, STONE, STONE], FURNACE),
    kiln(RAW_IRON, PLANKS, IRON_BAR),
    pick(IRON_BAR, IRON_PICK),
    shovel(IRON_BAR, IRON_SHOVEL),
    axe(IRON_BAR, IRON_AXE),
    sword(IRON_BAR, IRON_SWORD),
    shovel(GLIMMER, GLIMMER_SHOVEL),
    axe(GLIMMER, GLIMMER_AXE),
    sword(GLIMMER, GLIMMER_SWORD),
    kiln(RAW_IRON, PEAT, IRON_BAR),
    mix([SHARD, PLANKS, E, E, E, E, E], (LAMP, 1)),
    pattern([LEATHER, WOOL, E, E, WOOL, E, E], SLING),
    mix([STONE, STONE, E, E, E, E, E], (SLING_STONE, 4)),
    mix([CINDER, STONE, E, E, E, E, E], (CINDER_SHOT, 4)),
    pattern([E, WOOL, WOOL, PLANKS, PLANKS, PLANKS, WOOL], BED),
    hood(LEATHER, LEATHER_HOOD),
    jerkin(LEATHER, LEATHER_JERKIN),
    leggings(LEATHER, LEATHER_LEGGINGS),
    boots(LEATHER, LEATHER_BOOTS),
    hood(IRON_BAR, IRON_HELM),
    jerkin(IRON_BAR, IRON_CUIRASS),
    leggings(IRON_BAR, IRON_GREAVES),
    boots(IRON_BAR, IRON_BOOTS),
    hood(GLIMMER, GLIMMER_HELM),
    jerkin(GLIMMER, GLIMMER_CUIRASS),
    leggings(GLIMMER, GLIMMER_GREAVES),
    boots(GLIMMER, GLIMMER_BOOTS),
    kiln(RAW_IRON, PITCHCOAL, IRON_BAR),
    kiln(RAW_COPPER, PLANKS, COPPER_BAR),
    kiln(RAW_COPPER, PEAT, COPPER_BAR),
    kiln(RAW_COPPER, PITCHCOAL, COPPER_BAR),
    mix([PITCHCOAL, STICK, E, E, E, E, E], (PITCH_TORCH, 4)),
    pick(COPPER_BAR, COPPER_PICK),
    shovel(COPPER_BAR, COPPER_SHOVEL),
    axe(COPPER_BAR, COPPER_AXE),
    sword(COPPER_BAR, COPPER_SWORD),
    pick(CORESTONE, CORESTONE_PICK),
    sword(CORESTONE, CORESTONE_SWORD),
    jerkin(CORESTONE, CORESTONE_CUIRASS),
    pattern([STICK,PLANKS,PLANKS,E,STICK,E,E],WOOD_HOE),
    pattern([STICK,STONE,STONE,E,STICK,E,E],STONE_HOE),
    pattern([STICK,COPPER_BAR,COPPER_BAR,E,STICK,E,E],COPPER_HOE),
    pattern([STICK,IRON_BAR,IRON_BAR,E,STICK,E,E],IRON_HOE),
    pattern([STICK,GLIMMER,GLIMMER,E,STICK,E,E],GLIMMER_HOE),
    pattern([STICK,CORESTONE,CORESTONE,E,STICK,E,E],CORE_HOE),
    mix([SKYBELL,SEEDS,E,E,E,E,E],(ROOT_SEED,3)),
    mix([REEDS,SEEDS,E,E,E,E,E],(POD_SEED,3)),
    mix([SUNPETAL,SEEDS,E,E,E,E,E],(PEAR_SEED,3)),
    mix([STICK,PLANKS,STICK,PLANKS,STICK,E,E],(FENCE,4)),
    mix([FENCE,FENCE,COPPER_BAR,E,E,E,E],(GATE,1)),
    mix([COPPER_BAR,COPPER_BAR,COPPER_BAR,STICK,E,E,E],(BUCKET,1)),
    kiln(RAW_MEAT,PLANKS,ROAST),
    kiln(RAW_MEAT,PITCHCOAL,ROAST),
    kiln(RAW_MEAT,PEAT,ROAST),
    kiln(RAW_MEAT,LOG,ROAST),
    kiln(FIN,PLANKS,SEARED_FISH),
    kiln(FIN,PITCHCOAL,SEARED_FISH),
    kiln(FIN,PEAT,SEARED_FISH),
    kiln(FIN,LOG,SEARED_FISH),
    kiln(DART,PLANKS,SEARED_FISH),
    kiln(DART,PITCHCOAL,SEARED_FISH),
    kiln(DART,PEAT,SEARED_FISH),
    kiln(DART,LOG,SEARED_FISH),
    kiln(CHAR,PLANKS,SEARED_FISH),
    kiln(CHAR,PITCHCOAL,SEARED_FISH),
    kiln(CHAR,PEAT,SEARED_FISH),
    kiln(CHAR,LOG,SEARED_FISH),
    kiln(GRAIN,PLANKS,LOAF),
    kiln(GRAIN,PITCHCOAL,LOAF),
    kiln(GRAIN,PEAT,LOAF),
    kiln(GRAIN,LOG,LOAF),
    kiln(ROOT,PLANKS,BAKED),
    kiln(ROOT,PITCHCOAL,BAKED),
    kiln(ROOT,PEAT,BAKED),
    kiln(ROOT,LOG,BAKED),
    kiln(MELON,PLANKS,CRISP),
    kiln(MELON,PITCHCOAL,CRISP),
    kiln(MELON,PEAT,CRISP),
    kiln(MELON,LOG,CRISP),
    mix([ROOT,POD,MELON,E,E,E,E],(SALAD,1)),
    mix([LOAF,ROAST,POD,E,E,E,E],(WRAP,1)),
    mix([STICK,WOOL,FEATHER,COPPER_BAR,E,E,E],(LINE,1)),
    mix([LEAVES,LEAVES,SEEDS,DIRT,E,E,E],(COMPOST,2)),
    kiln(SAND,PLANKS,GLASS),
    kiln(SAND,PITCHCOAL,GLASS),
    kiln(SAND,PEAT,GLASS),
    kiln(SAND,LOG,GLASS),
    mix([GLASS,PLANKS,E,E,E,E,E],(WINDOW,2)),
    mix([PITCH_TORCH,GLASS,IRON_BAR,E,E,E,E],(LANTERN,1)),
    // from the core realm's materials
    mix([CINDER_ROCK,CINDER_ROCK,ASH,ASH,E,E,E],(CINDER_BRICK,4)),
    mix([SEAM_CRYSTAL,CINDER_BRICK,E,E,E,E,E],(SEAM_LAMP,2)),
    pick(HEARTSTONE,HEARTSTONE_PICK),
    sword(HEARTSTONE,HEARTSTONE_SWORD),
    jerkin(HEARTSTONE,HEARTSTONE_MANTLE),
    mix([SEAM_CRYSTAL,GLASS,SHARD_STALK,E,E,E,E],(WAYGLASS,1)),
    mix([CORESTONE,STONE,STONE,GLIMMER,E,E,E],(WELLSTONE,2)),
    pattern([E,PLANKS,PLANKS,PLANKS,PLANKS,PLANKS,PLANKS],CRATE),
    pattern([CRATE,IRON_BAR,E,IRON_BAR,E,IRON_BAR,E],COFFER),
    Recipe { output: (LADDER, 3), ..pattern([STICK,E,STICK,STICK,E,STICK,STICK],LADDER) },
    Recipe { output: (ROPE, 4), ..pattern([WOOL,WOOL,E,E,WOOL,E,E],ROPE) },
    Recipe { output: (PLANK_SLAB, 6), ..pattern([PLANKS,PLANKS,E,E,PLANKS,E,E],PLANK_SLAB) },
    Recipe { output: (STONE_SLAB, 6), ..pattern([STONE,STONE,E,E,STONE,E,E],STONE_SLAB) },
    Recipe { output: (BRICK_SLAB, 6), ..pattern([BRICK,BRICK,E,E,BRICK,E,E],BRICK_SLAB) },
    Recipe { output: (PLANK_STEP, 4), ..pattern([PLANKS,PLANKS,PLANKS,PLANKS,E,E,E],PLANK_STEP) },
    Recipe { output: (STONE_STEP, 4), ..pattern([STONE,STONE,STONE,STONE,E,E,E],STONE_STEP) },
    Recipe { output: (BRICK_STEP, 4), ..pattern([BRICK,BRICK,BRICK,BRICK,E,E,E],BRICK_STEP) },
    pattern([STICK,E,PLANKS,PLANKS,PLANKS,PLANKS,PLANKS],RAFT),
    Recipe { output: (HATCH, 2), ..pattern([STICK,PLANKS,PLANKS,E,PLANKS,PLANKS,E],HATCH) },
    Recipe { output: (MARKER, 2), ..pattern([STICK,WOOL,E,E,STICK,E,E],MARKER) },
    mix([SUNPETAL,E,E,E,E,E,E],(GOLD_DYE,2)),
    mix([SKYBELL,E,E,E,E,E,E],(SKY_DYE,2)),
    mix([ROOT,E,E,E,E,E,E],(ROSE_DYE,2)),
    mix([POD,E,E,E,E,E,E],(MINT_DYE,2)),
    mix([MELON,E,E,E,E,E,E],(EMBER_DYE,2)),
    // signal parts (game/signal)
    mix([COPPER_BAR,E,E,E,E,E,E],(WIRE,8)),
    pattern([STICK,E,E,E,STONE,E,E],LEVER),
    mix([STONE,E,E,E,E,E,E],(BUTTON,2)),
    mix([PLANKS,STONE,E,E,E,E,E],(PLATE,1)),
    mix([GLASS,COPPER_BAR,STONE,E,E,E,E],(SENSOR,1)),
    mix([COPPER_BAR,STICK,E,E,E,E,E],(SIGNAL_TORCH,2)),
    pattern([COPPER_BAR,STONE,E,E,STONE,E,E],REPEATER),
    mix([LAMP,COPPER_BAR,E,E,E,E,E],(SIGNAL_LAMP,1)),
    pattern([COPPER_BAR,PLANKS,PLANKS,STONE,STONE,STONE,PLANKS],PUSHER),
    mix([PUSHER,WOOL,E,E,E,E,E],(PULLER,1)),
    pattern([COPPER_BAR,STONE,STONE,STONE,E,STONE,STONE],DROPPER),
    mix([IRON_BAR,COPPER_BAR,STICK,E,E,E,E],(CHIME,1)),
    mix([PLANKS,PLANKS,COPPER_BAR,GLIMMER,E,E,E],(TUNE_BOX,1)),
    mix([PLANKS,PLANKS,IRON_BAR,COPPER_BAR,GLIMMER,E,E],(REEL_BOX,1)),
    mix([PLANKS,PLANKS,PLANKS,STICK,E,E,E],(SIGN,1)),
    mix([CINDER_ROCK,CINDER_ROCK,CINDER_ROCK,GLIMMER,GLIMMER,IRON_BAR,E],(FACET_BENCH,1)),
    mix([SEAM_CRYSTAL,GLIMMER,E,E,E,E,E],(STAR_GRIT,4)),
    mix([LEATHER,COPPER_BAR,WOOL,E,E,E,E],(NAME_TAG,1)),
    mix([ROPE,ROPE,LEATHER,E,E,E,E],(LEAD,2)),
    pattern([LEATHER,LEATHER,E,IRON_BAR,LEATHER,IRON_BAR,E],SADDLE),
    mix([PLANKS,PLANKS,PLANKS,PLANKS,IRON_BAR,E,E],(SHIELD,1)),
    mix([STICK,STICK,STICK,ROPE,E,E,E],(BOW,1)),
    mix([IRON_BAR,IRON_BAR,PLANKS,PLANKS,ROPE,COPPER_BAR,E],(CRANK_BOW,1)),
    pattern([SEAM_CRYSTAL,IRON_BAR,SEAM_CRYSTAL,E,STICK,E,STICK],TIDE_SPEAR),
    mix([STICK,STONE,FEATHER,E,E,E,E],(ARROW,4)),
    mix([ARROW,ARROW,ARROW,ARROW,CINDER,E,E],(CINDER_ARROW,4)),
    mix([ARROW,ARROW,ARROW,ARROW,GLIMMER,E,E],(GLIMMER_ARROW,4)),
    mix([LEATHER,LEATHER,CRATE,E,E,E,E],(BAGS,1)),
    mix([REEDS,REEDS,REEDS,E,E,E,E],(REED_PAPER,3)),
    // the heart gates and Hollowheart
    mix([WAYGLASS,HEARTH_EMBER,E,E,E,E,E],(HEARTSEEKER,1)),
    mix([HEARTSTONE,SEAM_CRYSTAL,CINDER_PEARL,HEARTH_EMBER,GLIMMER,DELVING_BELL,E],(HEARTKEY,1)),
    mix([CHALKSTONE,CHALKSTONE,CHALKSTONE,CHALKSTONE,E,E,E],(CHALK_BRICK,4)),
    mix([SKYQUILL,CHIMESTONE,E,E,E,E,E],(QUILL_LAMP,2)),
    // a worn sailwing comes back whole
    mix([SAILWING,VEIL_SILK,VEIL_SILK,SKYQUILL,E,E,E],(SAILWING,1)),
    mix([REED_PAPER,REED_PAPER,REED_PAPER,WAYGLASS,E,E,E],(CHART,1)),
    pattern([CHART,REED_PAPER,REED_PAPER,REED_PAPER,REED_PAPER,REED_PAPER,REED_PAPER],WIDE_CHART),
    pattern([WIDE_CHART,REED_PAPER,REED_PAPER,REED_PAPER,REED_PAPER,REED_PAPER,REED_PAPER],FAR_CHART),
    mix([CHART,REED_PAPER,E,E,E,E,E],(CHART,2)),
    mix([WIDE_CHART,REED_PAPER,E,E,E,E,E],(WIDE_CHART,2)),
    mix([FAR_CHART,REED_PAPER,E,E,E,E,E],(FAR_CHART,2)),
    mix([GLASS, GLASS, GLASS, E, E, E, E], (FLASK_EMPTY, 3)),
    mix([REED_PAPER, REED_PAPER, REED_PAPER, LEATHER, E, E, E], (BOOK, 1)),
    mix([PITCHCOAL, ASH, E, E, E, E, E], (INK, 2)),
    mix([FEATHER, INK, E, E, E, E, E], (QUILL, 1)),
    pattern([PITCH_TORCH, COPPER_BAR, STONE, COPPER_BAR, STONE, COPPER_BAR, STONE], WAKER_HEAD),
    mix([IRON_BAR, IRON_BAR, IRON_BAR, CINDER_BRICK, CINDER_BRICK, CINDER_BRICK, GLIMMER], (TEMPER_BENCH, 1)),
    kiln(CINDERSLAG, PLANKS, EMBERSTEEL_BAR),
    kiln(CINDERSLAG, PEAT, EMBERSTEEL_BAR),
    kiln(CINDERSLAG, PITCHCOAL, EMBERSTEEL_BAR),
    kiln(CINDERSLAG, DRIED_KELP, EMBERSTEEL_BAR),
    mix([BOOK, BOOK, E, E, E, E, E], (BOOK, 2)),
    mix([PLANKS, PLANKS, PLANKS, BOOK, BOOK, E, E], (SHELF, 1)),
    mix([PLANKS, PLANKS, STICK, STICK, COPPER_BAR, E, E], (READING_STAND, 1)),
    steep(WATER_FLASK, DEW_SALT, tonics::Tonic { kind: crate::effects::Effect::Mend, rank: 2, thrown: false }.item()),
    steep(WATER_FLASK, LENS_DUST, tonics::Tonic { kind: crate::effects::Effect::Sight, rank: 1, thrown: false }.item()),
    mix([COPPER_BAR, COPPER_BAR, BRICK, BRICK, CINDER, E, E], (STEEPER, 1)),
    // Sea materials, dried kelp food & fuel, coral building and diving helm
    kiln(KELP, PLANKS, DRIED_KELP),
    kiln(KELP, PEAT, DRIED_KELP),
    kiln(KELP, PITCHCOAL, DRIED_KELP),
    kiln(KELP, LOG, DRIED_KELP),
    kiln(KELP, KELP_BUNDLE, DRIED_KELP),
    kiln(RAW_IRON, DRIED_KELP, IRON_BAR),
    kiln(RAW_COPPER, DRIED_KELP, COPPER_BAR),
    kiln(SAND, DRIED_KELP, GLASS),
    kiln(RAW_MEAT, DRIED_KELP, ROAST),
    kiln(WET_SPONGE, PLANKS, SEA_SPONGE),
    kiln(WET_SPONGE, PEAT, SEA_SPONGE),
    kiln(WET_SPONGE, PITCHCOAL, SEA_SPONGE),
    kiln(WET_SPONGE, DRIED_KELP, SEA_SPONGE),
    pattern([E, DRIED_KELP, DRIED_KELP, DRIED_KELP, DRIED_KELP, DRIED_KELP, DRIED_KELP], KELP_BUNDLE),
    mix([CORAL_ROSE, CORAL_ROSE, STONE, STONE, E, E, E], (CORAL_BRICK, 4)),
    mix([CORAL_AMBER, CORAL_AMBER, STONE, STONE, E, E, E], (CORAL_BRICK, 4)),
    mix([CORAL_TEAL, CORAL_TEAL, STONE, STONE, E, E, E], (CORAL_BRICK, 4)),
    mix([CORAL_DEAD, CORAL_DEAD, STONE, STONE, E, E, E], (CORAL_BRICK, 4)),
    mix([CORAL_ROSE, E, E, E, E, E, E], (ROSE_DYE, 2)),
    mix([CORAL_AMBER, E, E, E, E, E, E], (GOLD_DYE, 2)),
    mix([CORAL_TEAL, E, E, E, E, E, E], (MINT_DYE, 2)),
    mix([BRINE_BULB, BRINE_BULB, GLASS, GLASS, E, E, E], (SEA_LAMP, 2)),
    mix([COPPER_BAR, COPPER_BAR, COPPER_BAR, GLASS, KELP, KELP, E], (DIVING_HELM, 1)),
    mix([INK_SAC, E, E, E, E, E, E], (INK, 2)),
    mix([COPPER_BAR, COPPER_BAR, COPPER_BAR, WIRE, E, E, E], (LIGHTNING_ROD, 1)),
    mix([IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR, STICK, STICK, E], (TRACK_RAIL, 16)),
    mix([COPPER_BAR, COPPER_BAR, WIRE, WIRE, TRACK_RAIL, TRACK_RAIL, E], (POWERED_RAIL, 4)),
    mix([IRON_BAR, IRON_BAR, PLATE, TRACK_RAIL, TRACK_RAIL, E, E], (DETECTOR_RAIL, 4)),
    mix([IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR, PLANKS, E, E], (RIDE_CART, 1)),
    mix([RIDE_CART, CRATE, E, E, E, E, E], (CRATE_CART, 1)),
    mix([RIDE_CART, FURNACE, E, E, E, E, E], (FUEL_CART, 1)),
    mix([COPPER_BAR, PITCHCOAL, LEAVES, E, E, E, E], (SMOKE_POT, 1)),
    mix([PLANKS, PLANKS, PLANKS, PLANKS, HONEYCOMB, E, E], (HIVE_BOX, 1)),
    mix([HONEY, HONEY, HONEY, HONEY, E, E, E], (HONEY_BLOCK, 1)),
    mix([HONEY_BLOCK, E, E, E, E, E, E], (HONEY, 4)),
    // six sticks round a leather back
    pattern([LEATHER, STICK, STICK, STICK, STICK, STICK, STICK], HEX_FRAME),
    // a stick body with stick arms and a planks head on a stone slab
    pattern([STICK, PLANKS, STICK, E, STONE_SLAB, E, STICK], GEAR_STAND),
    // three bricks in a bowl
    pattern([E, E, E, BRICK, BRICK, BRICK, E], BLOOM_POT),
    // five plank slabs in a ring open on one side
    pattern([E, E, PLANK_SLAB, PLANK_SLAB, PLANK_SLAB, PLANK_SLAB, PLANK_SLAB], COMPOST_BIN),
    // five iron bars forming a funnel around a crate, open at the top
    pattern([CRATE, E, IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR], FUNNEL),
    mix([REPEATER, GLIMMER, COPPER_BAR, E, E, E, E], (READER, 1)),
    mix([STONE, STONE, COPPER_BAR, GLASS, GLIMMER, E, E], (WATCHER, 1)),
    mix([COPPER_BAR, COPPER_BAR, IRON_BAR, STICK, PLANKS, E, E], (COURT_BELL, 1)),
    mix([RAID_BANNER, E, E, E, E, E, E], (WOOL, 3)),
    // solid metal blocks for stepped Heartspire bases, and the Heartspire itself
    pattern([E, COPPER_BAR, COPPER_BAR, COPPER_BAR, COPPER_BAR, COPPER_BAR, COPPER_BAR], COPPER_BLOCK),
    mix([COPPER_BLOCK, E, E, E, E, E, E], (COPPER_BAR, 6)),
    pattern([E, IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR, IRON_BAR], IRON_BLOCK),
    mix([IRON_BLOCK, E, E, E, E, E, E], (IRON_BAR, 6)),
    mix([KEEPER_TROPHY, VEILGLASS, VEILGLASS, HEARTSTONE, E, E, E], (HEARTSPIRE, 1)),
    mix([SKYQUILL, SKYQUILL, SKYQUILL, VEIL_SILK, VEIL_SILK, VEILGLASS, HEARTSTONE], (HEARTSPIRE, 1)),
    // three iron bars and three planks with a leather pad
    mix([IRON_BAR, IRON_BAR, IRON_BAR, PLANKS, PLANKS, PLANKS, LEATHER], (MENDING_BENCH, 1)),
];

const fn steep(base: Item, ingredient: Item, result: Item) -> Recipe {
    Recipe { station: Some(blocks::STEEPER), ..pattern([base, ingredient, E, E, E, E, E], result) }
}

/// Builder's blocks in each dye colour, after the tonics so older indices keep their place.
const DECOR: &[Recipe] = &[
    // six glass round a dye make six tintglass; six glass in a ring make sixteen sheerpanes
    Recipe { output: (SHEERPANE, 16), ..pattern([E, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], SHEERPANE) },
    Recipe { output: (GOLD_TINTGLASS, 6), ..pattern([GOLD_DYE, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], GOLD_TINTGLASS) },
    Recipe { output: (SKY_TINTGLASS, 6), ..pattern([SKY_DYE, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], SKY_TINTGLASS) },
    Recipe { output: (ROSE_TINTGLASS, 6), ..pattern([ROSE_DYE, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], ROSE_TINTGLASS) },
    Recipe { output: (MINT_TINTGLASS, 6), ..pattern([MINT_DYE, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], MINT_TINTGLASS) },
    Recipe { output: (EMBER_TINTGLASS, 6), ..pattern([EMBER_DYE, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], EMBER_TINTGLASS) },
    Recipe { output: (BLACK_TINTGLASS, 6), ..pattern([INK, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS], BLACK_TINTGLASS) },
    // six tintglass in a ring make sixteen sheerpanes of that colour
    Recipe { output: (GOLD_SHEERPANE, 16), ..pattern([E, GOLD_TINTGLASS, GOLD_TINTGLASS, GOLD_TINTGLASS, GOLD_TINTGLASS, GOLD_TINTGLASS, GOLD_TINTGLASS], GOLD_SHEERPANE) },
    Recipe { output: (SKY_SHEERPANE, 16), ..pattern([E, SKY_TINTGLASS, SKY_TINTGLASS, SKY_TINTGLASS, SKY_TINTGLASS, SKY_TINTGLASS, SKY_TINTGLASS], SKY_SHEERPANE) },
    Recipe { output: (ROSE_SHEERPANE, 16), ..pattern([E, ROSE_TINTGLASS, ROSE_TINTGLASS, ROSE_TINTGLASS, ROSE_TINTGLASS, ROSE_TINTGLASS, ROSE_TINTGLASS], ROSE_SHEERPANE) },
    Recipe { output: (MINT_SHEERPANE, 16), ..pattern([E, MINT_TINTGLASS, MINT_TINTGLASS, MINT_TINTGLASS, MINT_TINTGLASS, MINT_TINTGLASS, MINT_TINTGLASS], MINT_SHEERPANE) },
    Recipe { output: (EMBER_SHEERPANE, 16), ..pattern([E, EMBER_TINTGLASS, EMBER_TINTGLASS, EMBER_TINTGLASS, EMBER_TINTGLASS, EMBER_TINTGLASS, EMBER_TINTGLASS], EMBER_SHEERPANE) },
    Recipe { output: (BLACK_SHEERPANE, 16), ..pattern([E, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS], BLACK_SHEERPANE) },
    // a dye with four sand and two stone make six siltmix
    mix([GOLD_DYE, SAND, SAND, SAND, SAND, STONE, STONE], (GOLD_SILTMIX, 6)),
    mix([SKY_DYE, SAND, SAND, SAND, SAND, STONE, STONE], (SKY_SILTMIX, 6)),
    mix([ROSE_DYE, SAND, SAND, SAND, SAND, STONE, STONE], (ROSE_SILTMIX, 6)),
    mix([MINT_DYE, SAND, SAND, SAND, SAND, STONE, STONE], (MINT_SILTMIX, 6)),
    mix([EMBER_DYE, SAND, SAND, SAND, SAND, STONE, STONE], (EMBER_SILTMIX, 6)),
    mix([INK, SAND, SAND, SAND, SAND, STONE, STONE], (BLACK_SILTMIX, 6)),
    // a dye with two wool make three floorweaves, and a dye turns a bed its colour
    mix([GOLD_DYE, WOOL, WOOL, E, E, E, E], (GOLD_FLOORWEAVE, 3)),
    mix([SKY_DYE, WOOL, WOOL, E, E, E, E], (SKY_FLOORWEAVE, 3)),
    mix([ROSE_DYE, WOOL, WOOL, E, E, E, E], (ROSE_FLOORWEAVE, 3)),
    mix([MINT_DYE, WOOL, WOOL, E, E, E, E], (MINT_FLOORWEAVE, 3)),
    mix([EMBER_DYE, WOOL, WOOL, E, E, E, E], (EMBER_FLOORWEAVE, 3)),
    mix([INK, WOOL, WOOL, E, E, E, E], (BLACK_FLOORWEAVE, 3)),
    mix([GOLD_DYE, BED, E, E, E, E, E], (GOLD_BED, 1)),
    mix([SKY_DYE, BED, E, E, E, E, E], (SKY_BED, 1)),
    mix([ROSE_DYE, BED, E, E, E, E, E], (ROSE_BED, 1)),
    mix([MINT_DYE, BED, E, E, E, E, E], (MINT_BED, 1)),
    mix([EMBER_DYE, BED, E, E, E, E, E], (EMBER_BED, 1)),
    mix([INK, BED, E, E, E, E, E], (BLACK_BED, 1)),
    // a honeycomb and wool make two combwicks, and three iron bars in a line six hangchains
    mix([HONEYCOMB, WOOL, E, E, E, E, E], (COMBWICK, 2)),
    Recipe { output: (HANGCHAIN, 6), ..pattern([IRON_BAR, IRON_BAR, E, E, IRON_BAR, E, E], HANGCHAIN) },
    // three sticks in a line make four rigpoles, and three plank slabs in a line six rigplanks
    Recipe { output: (RIGPOLE, 4), ..pattern([STICK, STICK, E, E, STICK, E, E], RIGPOLE) },
    Recipe { output: (RIGPLANK, 6), ..pattern([PLANK_SLAB, PLANK_SLAB, E, E, PLANK_SLAB, E, E], RIGPLANK) },
    // wool in a ring of sticks makes a hexcanvas
    pattern([WOOL, STICK, STICK, STICK, STICK, STICK, STICK], HEXCANVAS),
    // a log in a ring of stones and sticks makes a firering
    pattern([LOG, STONE, STICK, STONE, STICK, STONE, STICK], FIRERING),
    // seven amber sheaves make a sheaf bale, and a bale gives them back
    pattern([GRAIN, GRAIN, GRAIN, GRAIN, GRAIN, GRAIN, GRAIN], SHEAF_BALE),
    mix([SHEAF_BALE, E, E, E, E, E, E], (GRAIN, 7)),
    // copper between two glass makes a farglass
    pattern([COPPER_BAR, GLASS, E, E, GLASS, E, E], FARGLASS),
    // a glimmer inside three copper bars makes a daywheel, inside three iron bars a homeneedle
    pattern([GLIMMER, COPPER_BAR, E, COPPER_BAR, E, COPPER_BAR, E], DAYWHEEL),
    pattern([GLIMMER, IRON_BAR, E, IRON_BAR, E, IRON_BAR, E], HOMENEEDLE),
    // wool inside three leather makes a carrysack
    pattern([WOOL, LEATHER, E, LEATHER, E, LEATHER, E], CARRYSACK),
    // a hex crate inside three leather straps makes a haul crate
    pattern([CRATE, LEATHER, E, LEATHER, E, LEATHER, E], HAUL_CRATE),
    // a hex crate inside three glimmer makes two kinchests
    Recipe { output: (KINCHEST, 2), ..pattern([CRATE, GLIMMER, E, GLIMMER, E, GLIMMER, E], KINCHEST) },
    // a seam crystal ringed by abyssal shale and chimestone, turn about
    pattern([SEAM_CRYSTAL, ABYSS_STONE, CHIMESTONE, ABYSS_STONE, CHIMESTONE, ABYSS_STONE, CHIMESTONE], QUAKESTONE),
    // a pick whose head is a quake tusk between two heartstones
    pattern([STICK, QUAKE_TUSK, HEARTSTONE, E, STICK, E, HEARTSTONE], QUAKEPICK),
    mix([COPPER_BAR,REED_PAPER,REED_PAPER,E,E,E,E], (SKY_TUBE,3)),
    mix([SKY_TUBE,PITCHCOAL,GOLD_DYE,ROPE,E,E,E], (GOLD_RING,1)),
    mix([SKY_TUBE,PITCHCOAL,GOLD_DYE,SUNPETAL,E,E,E], (GOLD_BLOOM,1)),
    mix([SKY_TUBE,PITCHCOAL,SKY_DYE,ROPE,E,E,E], (SKY_RING,1)),
    mix([SKY_TUBE,PITCHCOAL,SKY_DYE,SUNPETAL,E,E,E], (SKY_BLOOM,1)),
    mix([SKY_TUBE,PITCHCOAL,ROSE_DYE,ROPE,E,E,E], (ROSE_RING,1)),
    mix([SKY_TUBE,PITCHCOAL,ROSE_DYE,SUNPETAL,E,E,E], (ROSE_BLOOM,1)),
    mix([SKY_TUBE,PITCHCOAL,MINT_DYE,ROPE,E,E,E], (MINT_RING,1)),
    mix([SKY_TUBE,PITCHCOAL,MINT_DYE,SUNPETAL,E,E,E], (MINT_BLOOM,1)),
    mix([SKY_TUBE,PITCHCOAL,EMBER_DYE,ROPE,E,E,E], (EMBER_RING,1)),
    mix([SKY_TUBE,PITCHCOAL,EMBER_DYE,SUNPETAL,E,E,E], (EMBER_BLOOM,1)),
    mix([SKY_TUBE,PITCHCOAL,INK,ROPE,E,E,E], (BLACK_RING,1)),
    mix([SKY_TUBE,PITCHCOAL,INK,SUNPETAL,E,E,E], (BLACK_BLOOM,1)),
    mix([NIGHT_PLUME,E,E,E,E,E,E], (FEATHER,1)),
    mix([CLASP_THREAD,E,E,E,E,E,E], (ROPE,1)),
    mix([OCHRE_SCALE,E,E,E,E,E,E], (LEATHER,1)),
    mix([PIT_TOOTH,E,E,E,E,E,E], (SHARD,1)),
    mix([FOLD_HIDE,E,E,E,E,E,E], (LEATHER,1)),
    mix([REED_JELLY,E,E,E,E,E,E], (POD,1)),
    mix([WICK_DROP,E,E,E,E,E,E], (GLIMMER,1)),
    mix([PETAL_DUST,E,E,E,E,E,E], (SUNPETAL,1)),
];

const COUNT: usize = HAND_AND_KILN.len() + 6 * tonics::BREWS.len() + DECOR.len();
pub const RECIPES: &[Recipe] = &recipes();

const fn recipes() -> [Recipe; COUNT] {
    let mut out = [HAND_AND_KILN[0]; COUNT];
    let mut i = 0;
    while i < HAND_AND_KILN.len() {
        out[i] = HAND_AND_KILN[i];
        i += 1;
    }
    let mut row = 0;
    while row < tonics::BREWS.len() {
        let brew = &tonics::BREWS[row];
        let base = tonics::plain(brew.kind);
        out[i] = steep(brew.base, brew.ingredient, base);
        out[i + 1] = steep(base, STAR_GRIT, Item(base.0 + 1));
        out[i + 2] = steep(base, SEAM_CRYSTAL, Item(base.0 + 2));
        let mut form = 0;
        while form < 3 {
            out[i + 3 + form] = steep(Item(base.0 + form as u16), PITCHCOAL, Item(base.0 + 3 + form as u16));
            form += 1;
        }
        i += 6;
        row += 1;
    }
    let mut d = 0;
    while d < DECOR.len() {
        out[i] = DECOR[d];
        i += 1;
        d += 1;
    }
    out
}

impl Recipe {
    // Derive quantities from the drawing so host and preview cannot drift.
    pub fn inputs(&self) -> impl Iterator<Item = (Item, u32)> + '_ {
        self.cells.iter().enumerate().filter_map(|(k, &item)| {
            if item == E || self.cells[..k].contains(&item) {
                return None;
            }
            Some((item, self.cells[k..].iter().filter(|&&i| i == item).count() as u32))
        })
    }
    fn matches(&self, mut cells: Cells) -> bool {
        if self.station.is_some() {
            return cells == self.cells;
        }
        if self.shapeless {
            let mut wanted = self.cells;
            wanted.sort_unstable();
            cells.sort_unstable();
            return cells == wanted;
        }
        self.cells[0] == cells[0] && (0..6).any(|turn| (0..6).all(|i| cells[i + 1] == self.cells[1 + (i + turn) % 6]))
    }
}

/// Whether some recipe needs block `b` nearby, so using it opens its recipes.
pub fn is_station(b: Block) -> bool {
    RECIPES.iter().any(|r| r.station == Some(b))
}

pub fn matching(cells: Cells, station: Option<Block>) -> Option<usize> {
    RECIPES.iter().position(|r| r.station == station && r.matches(cells))
}

pub fn check() -> Result<(), String> {
    for (n, r) in RECIPES.iter().enumerate() {
        let real = |i: Item| i != E && (i.0 as usize) < ITEMS.len();
        ensure!(r.cells != EMPTY && r.output.1 > 0 && real(r.output.0), "recipe {n} makes nothing");
        ensure!(r.inputs().all(|(i, _)| real(i)), "recipe {n} has an invalid input");
        if r.station.is_some() {
            ensure!(real(r.cells[0]) && real(r.cells[1]) && r.cells[2..] == [E; 5], "invalid furnace recipe {n}");
        }
        // Checking both directions also catches shapeless vs shaped overlap.
        for other in &RECIPES[..n] {
            ensure!(other.station != r.station || !(other.matches(r.cells) || r.matches(other.cells)), "ambiguous recipe {n}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_orientation_has_exactly_one_result() {
        for (id, r) in RECIPES.iter().enumerate() {
            let mut cells = r.cells;
            for _ in 0..6 {
                assert_eq!(matching(cells, r.station), Some(id));
                assert_eq!(RECIPES.iter().filter(|other| other.station == r.station && other.matches(cells)).count(), 1);
                if r.station.is_none() {
                    cells[1..].rotate_right(1);
                }
            }
        }
    }
    #[test]
    fn every_hostile_drop_has_a_use() {
        for &kind in crate::mobs::Kind::ALL.iter().filter(|k| k.hostile()) {
            for &(item, _, _) in kind.def().drops {
                assert!(RECIPES.iter().any(|r| r.inputs().any(|(i, _)| i == item)), "{} from {kind:?} is used in no recipe", item.name());
            }
        }
    }
    #[test]
    fn the_kiln_and_steeper_have_recipes_but_workshop_tables_do_not() {
        assert!(is_station(blocks::FURNACE) && is_station(blocks::STEEPER));
        assert!(!is_station(blocks::LOOM) && !is_station(blocks::STONE));
    }
    #[test]
    fn mixtures_ignore_position_but_count_duplicates_and_reject_extras() {
        let mut cells = [E, SAND, DIRT, E, SAND, E, DIRT];
        assert_eq!(matching(cells, None), Some(6));
        cells[0] = STONE;
        assert_eq!(matching(cells, None), None);
        cells[0] = E;
        cells[1] = DIRT;
        assert_eq!(matching(cells, None), None);
        assert_eq!(matching(RECIPES[16].cells, None), None);
        assert_eq!(matching([PLANKS, RAW_IRON, E, E, E, E, E], Some(blocks::FURNACE)), None);
    }
    #[test]
    fn builders_blocks_come_from_their_recipes() {
        let made = |cells| matching(cells, None).map(|i| RECIPES[i].output);
        assert_eq!(made([MINT_DYE, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS]), Some((MINT_TINTGLASS, 6)));
        assert_eq!(made([E, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS]), Some((SHEERPANE, 16)));
        let ring = [E, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS, BLACK_TINTGLASS];
        assert_eq!(made(ring), Some((BLACK_SHEERPANE, 16)));
        assert_eq!(made([STONE, SAND, GOLD_DYE, SAND, STONE, SAND, SAND]), Some((GOLD_SILTMIX, 6)));
        assert_eq!(made([WOOL, E, ROSE_DYE, E, WOOL, E, E]), Some((ROSE_FLOORWEAVE, 3)));
        assert_eq!(made([E, BED, E, E, INK, E, E]), Some((BLACK_BED, 1)));
        assert_eq!(made([E, E, WOOL, HONEYCOMB, E, E, E]), Some((COMBWICK, 2)));
        assert_eq!(made([IRON_BAR, E, IRON_BAR, E, E, IRON_BAR, E]), Some((HANGCHAIN, 6)));
        assert_eq!(made([STICK, E, STICK, E, E, STICK, E]), Some((RIGPOLE, 4)));
        assert_eq!(made([PLANK_SLAB, E, E, PLANK_SLAB, E, E, PLANK_SLAB]), Some((RIGPLANK, 6)));
        assert_eq!(made([WOOL, STICK, STICK, STICK, STICK, STICK, STICK]), Some((HEXCANVAS, 1)));
        assert_eq!(made([LOG, STICK, STONE, STICK, STONE, STICK, STONE]), Some((FIRERING, 1)));
        assert_eq!(made([GRAIN; 7]), Some((SHEAF_BALE, 1)));
        assert_eq!(made([E, E, E, SHEAF_BALE, E, E, E]), Some((GRAIN, 7)));
        assert_eq!(made([COPPER_BAR, E, GLASS, E, E, GLASS, E]), Some((FARGLASS, 1)));
        assert_eq!(made([GLIMMER, E, COPPER_BAR, E, COPPER_BAR, E, COPPER_BAR]), Some((DAYWHEEL, 1)));
        assert_eq!(made([GLIMMER, IRON_BAR, E, IRON_BAR, E, IRON_BAR, E]), Some((HOMENEEDLE, 1)));
        assert_eq!(made([WOOL, E, LEATHER, E, LEATHER, E, LEATHER]), Some((CARRYSACK, 1)));
        assert_eq!(made([CRATE, E, LEATHER, E, LEATHER, E, LEATHER]), Some((HAUL_CRATE, 1)));
        assert_eq!(made([CRATE, GLIMMER, E, GLIMMER, E, GLIMMER, E]), Some((KINCHEST, 2)));
        // each dye makes its own colour of every dyed block
        let dyes = [GOLD_DYE, SKY_DYE, ROSE_DYE, MINT_DYE, EMBER_DYE, INK];
        let beds = [GOLD_BED, SKY_BED, ROSE_BED, MINT_BED, EMBER_BED, BLACK_BED];
        let rugs = [GOLD_FLOORWEAVE, SKY_FLOORWEAVE, ROSE_FLOORWEAVE, MINT_FLOORWEAVE, EMBER_FLOORWEAVE, BLACK_FLOORWEAVE];
        for (d, dye) in dyes.into_iter().enumerate() {
            assert_eq!(made([dye, BED, E, E, E, E, E]), Some((beds[d], 1)));
            assert_eq!(made([dye, WOOL, WOOL, E, E, E, E]), Some((rugs[d], 3)));
            let glass = made([dye, GLASS, GLASS, GLASS, GLASS, GLASS, GLASS]).unwrap().0;
            assert_eq!(made([E, glass, glass, glass, glass, glass, glass]).unwrap().0.def().places.unwrap().def().colour, blocks::DYES[d]);
            let silt = made([dye, SAND, SAND, SAND, SAND, STONE, STONE]).unwrap().0.def().places.unwrap();
            assert_eq!(silt.def().hardens.unwrap().def().colour, blocks::DYES[d]);
            assert!(beds[d].def().places.unwrap().def().bed);
        }
    }
}
