//! The block table: one row per block with everything the game asks about
//! a block. See the module comment in `defs/mod.rs` for how to add one.

use super::looks::{Look, Material, Pattern, FIGURE_MATERIAL_BASE};
use super::items::{self, Item};
use super::realms::RealmId;

mod signal;
pub use signal::{reader_side, reader_strength, valid_pipe_state, RailKind, Signal, SIGNAL_RANGE};
use signal::{machine, part, COPPER, DARK_STONE, SIGNAL_GLOW};

/// A block id. Ids are saved in world files, so a block keeps its id
/// forever; new blocks take the next free id.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(transparent)]
pub struct Block(pub u16);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fluid {
    Water,
    Lava,
}

/// Which kind of tool digs a block faster.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolClass {
    None,
    Pick,
    Shovel,
    Axe,
    Sword,
    Hoe,
}

/// How a block sounds when stepped on or broken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Soft,
    Sand,
    Wood,
    Stone,
}

impl Sound {
    /// Brightness passed to the synthesized step and break sounds.
    pub fn brightness(self) -> f32 {
        match self {
            Sound::Soft => 0.1,
            Sound::Sand => 0.35,
            Sound::Wood => 0.6,
            Sound::Stone => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Tick {
    Cave,
    /// dirt turns to grass beside grass where it has light
    Spread,
    /// grass turns to dirt under a block that stops light
    Smother,
    Moisture,
    Grow { home: super::biomes::Biome, produce: Item, aquatic: bool },
    Tree(super::biomes::Biome),
    /// a lit fire goes out and the cell becomes the block given
    Burnout(Block),
    /// living coral turns to dead coral when not touching water
    CoralDry(Block),
    /// a full compost bin turns ready (`compost::BIN_READY`)
    Compost,
    /// a rigpole or rigplank checks what holds it up (`world::rig`)
    Rig,
}

/// How a block can be climbed when the player touches its cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Climb {
    /// Mounted on one side wall of the column (state 1..=sides).
    Wall,
    /// Hangs down from a ceiling, wall lip or another hanging rope (state 0..=sides).
    Hang,
    /// A post up the middle of the column that stands on a solid block or
    /// another post (state 0).
    Pole,
}

/// Geometric shape of a solid block within its prism cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Full,
    /// Half-height slab: state 0 lower [0, 0.5], 1 upper [0.5, 1], 2 double [0, 1].
    Half,
    /// Two-tier step: lower [0, 0.5] across the cell, upper [0.5, 1] opposite edge `state`.
    Step,
    /// Horizontal hinged lid across the top of the cell: state 0 closed [0.78, 1], 1 open.
    Hatch,
    /// Thin see-through wall through the middle of the cell, at right
    /// angles to edge `state`; it blocks movement like a full block.
    Pane,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockDef {
    /// Earliest delay in simulation steps, random extra delay, operation.
    pub tick: Option<(u32, u32, Tick)>,
    pub name: &'static str,
    /// blocks movement and can be targeted and dug
    pub solid: bool,
    /// hides the faces of neighbouring blocks
    pub opaque: bool,
    pub fluid: Option<Fluid>,
    /// seconds to dig by hand; `UNBREAKABLE` for blocks that cannot be dug
    pub hardness: f32,
    pub tool: ToolClass,
    /// minimum tier of `tool` needed to get `drop` (0 = anything, including bare hand)
    pub min_tier: u8,
    /// what breaking it gives
    pub drop: Option<Item>,
    pub rail: bool,
    pub gate: bool,
    /// a gate that only a signal opens or shuts, not a hand
    pub signal_only: bool,
    /// Material displayed on the upper tray of a three-legged bench.
    pub tray: Option<Block>,
    pub sapling: Option<Item>,
    /// probability (0..=1) of yielding `drop` when harvested
    pub drop_chance: f32,
    /// light given off, 0 to 15; `look.glow` decides whether the block is drawn at full brightness
    pub light: u8,
    /// light lost passing into this block on top of the one level every
    /// step loses; `BLOCKS_LIGHT` (15) stops light. Sky light falls through
    /// blocks with 0 at full strength.
    pub dim: u8,
    /// drawn see-through, blended over what is behind it after every
    /// opaque face
    pub translucent: bool,
    pub look: Look,
    /// main colour, used for its particles
    pub colour: [f32; 3],
    pub sound: Sound,
    /// players and creatures may spawn standing on it
    pub spawn_on: bool,
    /// trees and soil-rooted plants may grow on it
    pub soil: bool,
    /// drawn as a small post, see `Fixture`
    pub fixture: Option<Fixture>,
    /// damage a second to a player standing on it
    pub scalds: f32,
    /// the item that lights this block and the block it becomes when lit
    pub kindle: Option<(Item, Block)>,
    /// the inventory icon shows a dark opening with a fire of this colour
    pub icon_fire: Option<[f32; 3]>,
    /// storage slots when opened as a container (0 for non-containers)
    pub storage: u8,
    pub books_only: bool,
    /// climbable ladder or hanging rope
    pub climb: Option<Climb>,
    /// full block, half-height slab, or stepped prism
    pub shape: Shape,
    /// dyeable base marker post shown on the wayglass
    pub marker: bool,
    /// what it does in a signal circuit (`game::signal`)
    pub signal: Option<Signal>,
    /// the block it turns into when its signal changes, such as a lamp
    /// and the same lamp lit
    pub flip: Option<Block>,
    /// a click with the first item takes one and gives the second, as a
    /// cinder held to the kindled hearth comes away as a hearth ember
    pub forge: Option<(Item, Item)>,
    /// underwater plant or growth that occupies a water cell without creating an air pocket
    pub submerged: bool,
    /// the light of a journey that leads to this realm, as a gate's does;
    /// well light leads wherever its realm's wells lead (`RealmDef::wells_to`)
    pub leads: Option<RealmId>,
    /// a fire whose smoke calms the bees of a hive up to three cells above
    pub smokes: bool,
    /// shows an item or gear it holds (`defs::blocks::display`)
    pub display: Option<Display>,
    /// sleeping in it sets the spawn point (`game::rest`)
    pub bed: bool,
    /// the block it turns into when it touches water, as siltmix sets into setstone
    pub hardens: Option<Block>,
    /// drawn as a thin decoration (`defs::blocks::decor`)
    pub decor: Option<Decor>,
    /// a thin floor held up by rigpoles; its state is how many tiles it is
    /// from one (`defs::blocks::rig`)
    pub walkway: bool,
    /// a picture on a wall this many cells tall, 0 for other blocks
    /// (`defs::blocks::canvas`)
    pub canvas: u8,
    /// a fire that cooks the food put on it (`game::firering`)
    pub cooks: bool,
}

/// A small light fitting such as a torch: a stem with a head on top. A
/// state of 0 stands it on the block below; 1 + n fixes it to the side of
/// neighbour n; `HANG` hangs it from the block or hangchain above when
/// `hangs` is set. It goes when the block holding it goes (`world::fixture`).
#[derive(Clone, Copy, Debug)]
pub struct Fixture {
    /// half width and height of the stem, as fractions of a cell
    pub stem: (f32, f32),
    /// half width and height of the head
    pub head: (f32, f32),
    /// the stem is drawn with this block's look, the head with the fixture's
    pub stem_look: Block,
    /// it may hang from a ceiling or a hangchain
    pub hangs: bool,
}

/// The fixture state of one that hangs from the cell above.
pub const HANG: u8 = 13;

pub const UNBREAKABLE: f32 = f32::INFINITY;
/// `dim` of a block that no light passes through.
pub const BLOCKS_LIGHT: u8 = 15;

impl BlockDef {
    pub fn breakable(&self) -> bool {
        self.hardness.is_finite()
    }
    /// True if breaking this block with `held` yields its drop.
    pub fn can_harvest(&self, held: Item) -> bool {
        if self.min_tier == 0 {
            return true;
        }
        held.def().tool.is_some_and(|t| t.class == self.tool && t.tier >= self.min_tier)
    }
}

/// Defaults for a row; rows override what differs.
const SOLID: BlockDef = BlockDef {
    tick: None,
    name: "",
    solid: true,
    opaque: true,
    fluid: None,
    hardness: 1.0,
    tool: ToolClass::None,
    min_tier: 0,
    drop: None,
    rail: false, gate:false, signal_only:false, tray:None,
    sapling: None,
    drop_chance: 1.0,
    light: 0,
    dim: BLOCKS_LIGHT,
    translucent: false,
    look: Look::flat([1.0, 0.0, 1.0]),
    colour: [1.0, 0.0, 1.0],
    sound: Sound::Soft,
    spawn_on: true,
    soil: false,
    fixture: None,
    scalds: 0.0,
    kindle: None,
    icon_fire: None,
    storage: 0,
    books_only: false,
    climb: None,
    shape: Shape::Full,
    marker: false,
    signal: None,
    flip: None,
    forge: None,
    submerged: false,
    leads: None,
    smokes: false,
    display: None,
    bed: false,
    hardens: None,
    decor: None,
    walkway: false,
    canvas: 0,
    cooks: false,
};
const FLUID: BlockDef = BlockDef { solid: false, opaque: false, spawn_on: false, ..SOLID };
// Fixtures are taken by hand at once, like plants, and let light past.
const FIXTURE: BlockDef = BlockDef { solid: false, opaque: false, hardness: 0.01, spawn_on: false, dim: 0, sound: Sound::Wood, ..SOLID };
// Plants dim nothing: any dimming would leave a dark patch on the ground under every tuft.
const PLANT: BlockDef = BlockDef { solid: false, opaque: false, hardness: 0.01, spawn_on: false, dim: 0, ..SOLID };

/// Defines a constant per block and the `BLOCKS` table in id order. The
/// ids are written out so that a row moved by mistake fails to compile
/// instead of renumbering saved worlds.
macro_rules! blocks {
    ($($id:literal $name:ident $def:expr;)*) => {
        $(pub const $name: Block = Block($id);)*
        pub static BLOCKS: &[BlockDef] = &[$($def),*];
        const _: () = {
            let ids = [$($id),*];
            let mut i = 0;
            while i < ids.len() {
                assert!(ids[i] as usize == i, "block ids must be 0, 1, 2, ... in table order");
                i += 1;
            }
        };
    };
}

const STONE_GREY: [f32; 3] = [0.50, 0.50, 0.52];
const CINDER_RED: [f32; 3] = [0.36, 0.20, 0.16];
const HEART_RED: [f32; 3] = [1.0, 0.24, 0.30];
const SEAM_GOLD: [f32; 3] = [1.0, 0.76, 0.34];
/// the glow of a lit well, its light and the wayglass
pub const WELL_GLOW: [f32; 3] = [0.45, 1.0, 0.82];
/// dye colours for placed Marker posts (state 0..6): ivory, gold, sky, rose, mint, ember
pub const MARKER_COLORS: [[f32; 3]; 6] = [
    [0.95, 0.94, 0.88],
    [0.98, 0.78, 0.18],
    [0.32, 0.68, 0.98],
    [0.94, 0.24, 0.42],
    [0.24, 0.92, 0.72],
    [1.00, 0.42, 0.14],
];
/// The glowing block whose look lights the top of a Tune box playing each
/// of its pieces, so each piece has its own colour: red, gold, teal,
/// violet and pale pink.
pub const TUNE_LIGHTS: [Block; 5] = [WIRE_LIT, SEAM_LAMP, SEA_LAMP, SHARD_BLOOM, GATE_LIGHT];
const DIRT_BROWN: [f32; 3] = [0.47, 0.33, 0.22];

const fn plant(name: &'static str, seed: Item, colour: [f32;3], shape: f32, tick: (u32,u32,Tick)) -> BlockDef {
    BlockDef { name, drop: Some(seed), tick: Some(tick), colour,
        look: Look::speckle([0.25,0.62,0.21],0.84,0.22).with(Pattern::Plant,colour,[shape,0.,0.]), ..PLANT }
}
const fn furrow(name: &'static str, colour: [f32;3]) -> BlockDef {
    BlockDef {name, tick:Some((180,0,Tick::Moisture)), drop:Some(items::DIRT), tool:ToolClass::Shovel,
        look: Look::speckle(colour,0.68,0.5), colour, ..SOLID}
}
use super::biomes;

mod bees;
mod caverns;
mod building;
mod compost;
pub use compost::*;
mod decor;
pub use decor::*;
mod canvas;
pub use canvas::*;
mod rig;
pub use rig::*;
mod display;
pub use display::*;
mod handy;
pub use handy::*;
mod circuits;
mod plants;
mod realms;
mod sea;
mod terrain;

blocks! {
    0 AIR terrain::ROW_AIR;
    1 STONE terrain::ROW_STONE;
    2 DIRT terrain::ROW_DIRT;
    3 GRASS terrain::ROW_GRASS;
    4 SAND terrain::ROW_SAND;
    5 WATER terrain::ROW_WATER;
    6 LOG plants::ROW_LOG;
    7 LEAVES plants::ROW_LEAVES;
    8 SNOW terrain::ROW_SNOW;
    9 BEDROCK terrain::ROW_BEDROCK;
    10 PLANKS building::ROW_PLANKS;
    11 BRICK building::ROW_BRICK;
    12 ORE terrain::ROW_ORE;
    13 LAMP building::ROW_LAMP;
    14 LAVA terrain::ROW_LAVA;
    15 IRON_ORE terrain::ROW_IRON_ORE;
    16 FURNACE building::ROW_FURNACE;
    17 BED building::ROW_BED;
    18 FROST_GRASS terrain::ROW_FROST_GRASS;
    19 DRY_GRASS terrain::ROW_DRY_GRASS;
    20 PEAT_TURF terrain::ROW_PEAT_TURF;
    21 CLAY_MUD terrain::ROW_CLAY_MUD;
    22 RED_SAND terrain::ROW_RED_SAND;
    23 SANDSTONE terrain::ROW_SANDSTONE;
    24 FROST_ICE terrain::ROW_FROST_ICE;
    25 BASALT terrain::ROW_BASALT;
    26 PRISM_TURF terrain::ROW_PRISM_TURF;
    27 PINE_LOG plants::ROW_PINE_LOG;
    28 PINE_NEEDLES plants::ROW_PINE_NEEDLES;
    29 SCRUB_LOG plants::ROW_SCRUB_LOG;
    30 SCRUB_LEAVES plants::ROW_SCRUB_LEAVES;
    31 FEN_LEAVES plants::ROW_FEN_LEAVES;
    32 PRISM_CRYSTAL plants::ROW_PRISM_CRYSTAL;
    33 TALL_GRASS plants::ROW_TALL_GRASS;
    34 SUNPETAL plants::ROW_SUNPETAL;
    35 SKYBELL plants::ROW_SKYBELL;
    36 REEDS plants::ROW_REEDS;
    37 THORNBUSH plants::ROW_THORNBUSH;
    38 FROST_TUFT plants::ROW_FROST_TUFT;
    39 PRISM_SPROUT plants::ROW_PRISM_SPROUT;
    40 COAL_ORE terrain::ROW_COAL_ORE;
    41 COPPER_ORE terrain::ROW_COPPER_ORE;
    42 ASTRAL_ORE terrain::ROW_ASTRAL_ORE;
    43 TILLED plants::ROW_TILLED;
    44 WET plants::ROW_WET;
    45 GRAIN plants::ROW_GRAIN;
    46 ROOT plants::ROW_ROOT;
    47 POD plants::ROW_POD;
    48 MELON plants::ROW_MELON;
    49 BROAD_SAPLING plants::ROW_BROAD_SAPLING;
    50 PINE_SAPLING plants::ROW_PINE_SAPLING;
    51 SCRUB_SAPLING plants::ROW_SCRUB_SAPLING;
    52 FEN_SAPLING plants::ROW_FEN_SAPLING;
    53 PRISM_SAPLING plants::ROW_PRISM_SAPLING;
    54 FENCE building::ROW_FENCE;
    55 GATE building::ROW_GATE;
    56 PITCH_TORCH building::ROW_PITCH_TORCH;
    57 LANTERN building::ROW_LANTERN;
    58 GLASS building::ROW_GLASS;
    59 WINDOW building::ROW_WINDOW;
    60 SHUTTER building::ROW_SHUTTER;
    61 SUN_TILE building::ROW_SUN_TILE;
    62 TIDE_TILE building::ROW_TIDE_TILE;
    63 CACHE building::ROW_CACHE;
    64 LOOM building::ROW_LOOM;
    65 PRESS building::ROW_PRESS;
    66 LENS building::ROW_LENS;
    67 RACK building::ROW_RACK;
    68 DYE building::ROW_DYE;
    69 CINDER_ROCK realms::ROW_CINDER_ROCK;
    70 ASH realms::ROW_ASH;
    71 VENT_ROCK realms::ROW_VENT_ROCK;
    72 HEARTSTONE_ORE realms::ROW_HEARTSTONE_ORE;
    73 SEAM_ORE realms::ROW_SEAM_ORE;
    74 SHARD_STALK realms::ROW_SHARD_STALK;
    75 SHARD_BLOOM realms::ROW_SHARD_BLOOM;
    76 EMBER_MOSS realms::ROW_EMBER_MOSS;
    77 ASH_REED realms::ROW_ASH_REED;
    78 SCALD_VENT realms::ROW_SCALD_VENT;
    79 CINDER_BRICK realms::ROW_CINDER_BRICK;
    80 SEAM_LAMP realms::ROW_SEAM_LAMP;
    81 WELLSTONE realms::ROW_WELLSTONE;
    82 WELL_LIGHT realms::ROW_WELL_LIGHT;
    83 BRAZIER realms::ROW_BRAZIER;
    84 BRAZIER_LIT realms::ROW_BRAZIER_LIT;
    85 BRAZIER_KINDLED realms::ROW_BRAZIER_KINDLED;
    86 HEARTH realms::ROW_HEARTH;
    87 HEARTH_LIT realms::ROW_HEARTH_LIT;
    88 CRATE building::ROW_CRATE;
    89 COFFER building::ROW_COFFER;
    90 LADDER building::ROW_LADDER;
    91 ROPE building::ROW_ROPE;
    92 PLANK_SLAB building::ROW_PLANK_SLAB;
    93 STONE_SLAB building::ROW_STONE_SLAB;
    94 BRICK_SLAB building::ROW_BRICK_SLAB;
    95 PLANK_STEP building::ROW_PLANK_STEP;
    96 STONE_STEP building::ROW_STONE_STEP;
    97 BRICK_STEP building::ROW_BRICK_STEP;
    98 HATCH building::ROW_HATCH;
    99 MARKER building::ROW_MARKER;
    100 WIRE circuits::ROW_WIRE;
    101 WIRE_LIT circuits::ROW_WIRE_LIT;
    102 LEVER circuits::ROW_LEVER;
    103 BUTTON circuits::ROW_BUTTON;
    104 PLATE circuits::ROW_PLATE;
    105 SENSOR circuits::ROW_SENSOR;
    106 NIGHT_SENSOR circuits::ROW_NIGHT_SENSOR;
    107 SIGNAL_TORCH circuits::ROW_SIGNAL_TORCH;
    108 SIGNAL_TORCH_OFF circuits::ROW_SIGNAL_TORCH_OFF;
    109 REPEATER circuits::ROW_REPEATER;
    110 SIGNAL_LAMP circuits::ROW_SIGNAL_LAMP;
    111 SIGNAL_LAMP_LIT circuits::ROW_SIGNAL_LAMP_LIT;
    112 PUSHER circuits::ROW_PUSHER;
    113 PULLER circuits::ROW_PULLER;
    114 PUSH_ARM circuits::ROW_PUSH_ARM;
    115 DROPPER circuits::ROW_DROPPER;
    116 CHIME circuits::ROW_CHIME;
    117 SIGN building::ROW_SIGN;
    118 FACET_BENCH building::ROW_FACET_BENCH;
    119 NEST building::ROW_NEST;
    120 TUNE_BOX building::ROW_TUNE_BOX;
    121 CHALKSTONE realms::ROW_CHALKSTONE;
    122 LUMEN_MOSS realms::ROW_LUMEN_MOSS;
    123 CHALK_BRICK realms::ROW_CHALK_BRICK;
    124 CHIMESTONE realms::ROW_CHIMESTONE;
    125 LANTERN_BULB realms::ROW_LANTERN_BULB;
    126 VEILGLASS realms::ROW_VEILGLASS;
    127 SKYQUILL_ORE realms::ROW_SKYQUILL_ORE;
    128 GATE_STONE realms::ROW_GATE_STONE;
    129 GATE_SOCKET realms::ROW_GATE_SOCKET;
    130 GATE_SOCKET_SET realms::ROW_GATE_SOCKET_SET;
    131 GATE_LIGHT realms::ROW_GATE_LIGHT;
    132 HOME_LIGHT realms::ROW_HOME_LIGHT;
    133 TETHER_STONE realms::ROW_TETHER_STONE;
    134 TETHER_SPENT realms::ROW_TETHER_SPENT;
    135 HEART_ALTAR realms::ROW_HEART_ALTAR;
    136 HEART_ALTAR_SET realms::ROW_HEART_ALTAR_SET;
    137 KEEPER_TROPHY realms::ROW_KEEPER_TROPHY;
    138 QUILL_LAMP realms::ROW_QUILL_LAMP;
    139 STEEPER building::ROW_STEEPER;
    140 SHELF building::ROW_SHELF;
    141 READING_STAND building::ROW_STAND;
    142 SEA_GRASS sea::ROW_SEA_GRASS;
    143 KELP sea::ROW_KELP;
    144 KELP_BUNDLE sea::ROW_KELP_BUNDLE;
    145 CORAL_ROSE sea::ROW_CORAL_ROSE;
    146 CORAL_AMBER sea::ROW_CORAL_AMBER;
    147 CORAL_TEAL sea::ROW_CORAL_TEAL;
    148 CORAL_DEAD sea::ROW_CORAL_DEAD;
    149 CORAL_BRICK sea::ROW_CORAL_BRICK;
    150 ABYSS_STONE sea::ROW_ABYSS_STONE;
    151 BRINE_BULB sea::ROW_BRINE_BULB;
    152 BRINE_VENT sea::ROW_BRINE_VENT;
    153 SEA_LAMP sea::ROW_SEA_LAMP;
    154 SEA_SPONGE sea::ROW_SEA_SPONGE;
    155 WET_SPONGE sea::ROW_WET_SPONGE;
    156 TURTLE_EGG sea::ROW_TURTLE_EGG;
    157 LIGHTNING_ROD circuits::ROW_LIGHTNING_ROD;
    158 LIGHTNING_ROD_LIT circuits::ROW_LIGHTNING_ROD_LIT;
    159 SPARK_FIRE circuits::ROW_SPARK_FIRE;
    160 TRACK_RAIL circuits::ROW_TRACK_RAIL;
    161 POWERED_RAIL circuits::ROW_POWERED_RAIL;
    162 POWERED_RAIL_LIT circuits::ROW_POWERED_RAIL_LIT;
    163 DETECTOR_RAIL circuits::ROW_DETECTOR_RAIL;
    164 DETECTOR_RAIL_LIT circuits::ROW_DETECTOR_RAIL_LIT;
    165 WILD_HIVE bees::ROW_WILD_HIVE;
    166 HIVE_BOX bees::ROW_HIVE_BOX;
    167 HONEY_BLOCK bees::ROW_HONEY_BLOCK;
    168 HEX_FRAME display::ROW_HEX_FRAME;
    169 GEAR_STAND display::ROW_GEAR_STAND;
    170 BLOOM_POT display::ROW_BLOOM_POT;
    171 COMPOST_BIN compost::ROW_COMPOST_BIN;
    172 FUNNEL circuits::ROW_FUNNEL;
    173 READER circuits::ROW_READER;
    174 READER_HIGH circuits::ROW_READER_HIGH;
    175 WATCHER circuits::ROW_WATCHER;
    176 WATCHER_LIT circuits::ROW_WATCHER_LIT;
    177 COURT_BELL circuits::ROW_COURT_BELL;
    178 HEARTSPIRE realms::ROW_HEARTSPIRE;
    179 COPPER_BLOCK building::ROW_COPPER_BLOCK;
    180 IRON_BLOCK building::ROW_IRON_BLOCK;
    181 MENDING_BENCH building::ROW_MENDING_BENCH;
    182 GOLD_TINTGLASS decor::tintglass("Gold tintglass", items::GOLD_TINTGLASS, 0);
    183 SKY_TINTGLASS decor::tintglass("Sky tintglass", items::SKY_TINTGLASS, 1);
    184 ROSE_TINTGLASS decor::tintglass("Rose tintglass", items::ROSE_TINTGLASS, 2);
    185 MINT_TINTGLASS decor::tintglass("Mint tintglass", items::MINT_TINTGLASS, 3);
    186 EMBER_TINTGLASS decor::tintglass("Ember tintglass", items::EMBER_TINTGLASS, 4);
    187 BLACK_TINTGLASS decor::tintglass("Black tintglass", items::BLACK_TINTGLASS, 5);
    188 SHEERPANE decor::ROW_SHEERPANE;
    189 GOLD_SHEERPANE decor::sheerpane("Gold sheerpane", items::GOLD_SHEERPANE, 0);
    190 SKY_SHEERPANE decor::sheerpane("Sky sheerpane", items::SKY_SHEERPANE, 1);
    191 ROSE_SHEERPANE decor::sheerpane("Rose sheerpane", items::ROSE_SHEERPANE, 2);
    192 MINT_SHEERPANE decor::sheerpane("Mint sheerpane", items::MINT_SHEERPANE, 3);
    193 EMBER_SHEERPANE decor::sheerpane("Ember sheerpane", items::EMBER_SHEERPANE, 4);
    194 BLACK_SHEERPANE decor::sheerpane("Black sheerpane", items::BLACK_SHEERPANE, 5);
    195 GOLD_SILTMIX decor::siltmix("Gold siltmix", items::GOLD_SILTMIX, 0, GOLD_SETSTONE);
    196 SKY_SILTMIX decor::siltmix("Sky siltmix", items::SKY_SILTMIX, 1, SKY_SETSTONE);
    197 ROSE_SILTMIX decor::siltmix("Rose siltmix", items::ROSE_SILTMIX, 2, ROSE_SETSTONE);
    198 MINT_SILTMIX decor::siltmix("Mint siltmix", items::MINT_SILTMIX, 3, MINT_SETSTONE);
    199 EMBER_SILTMIX decor::siltmix("Ember siltmix", items::EMBER_SILTMIX, 4, EMBER_SETSTONE);
    200 BLACK_SILTMIX decor::siltmix("Black siltmix", items::BLACK_SILTMIX, 5, BLACK_SETSTONE);
    201 GOLD_SETSTONE decor::setstone("Gold setstone", items::GOLD_SETSTONE, 0);
    202 SKY_SETSTONE decor::setstone("Sky setstone", items::SKY_SETSTONE, 1);
    203 ROSE_SETSTONE decor::setstone("Rose setstone", items::ROSE_SETSTONE, 2);
    204 MINT_SETSTONE decor::setstone("Mint setstone", items::MINT_SETSTONE, 3);
    205 EMBER_SETSTONE decor::setstone("Ember setstone", items::EMBER_SETSTONE, 4);
    206 BLACK_SETSTONE decor::setstone("Black setstone", items::BLACK_SETSTONE, 5);
    207 GOLD_FLOORWEAVE decor::floorweave("Gold floorweave", items::GOLD_FLOORWEAVE, 0);
    208 SKY_FLOORWEAVE decor::floorweave("Sky floorweave", items::SKY_FLOORWEAVE, 1);
    209 ROSE_FLOORWEAVE decor::floorweave("Rose floorweave", items::ROSE_FLOORWEAVE, 2);
    210 MINT_FLOORWEAVE decor::floorweave("Mint floorweave", items::MINT_FLOORWEAVE, 3);
    211 EMBER_FLOORWEAVE decor::floorweave("Ember floorweave", items::EMBER_FLOORWEAVE, 4);
    212 BLACK_FLOORWEAVE decor::floorweave("Black floorweave", items::BLACK_FLOORWEAVE, 5);
    213 GOLD_BED decor::bed("Gold bed", items::GOLD_BED, 0);
    214 SKY_BED decor::bed("Sky bed", items::SKY_BED, 1);
    215 ROSE_BED decor::bed("Rose bed", items::ROSE_BED, 2);
    216 MINT_BED decor::bed("Mint bed", items::MINT_BED, 3);
    217 EMBER_BED decor::bed("Ember bed", items::EMBER_BED, 4);
    218 BLACK_BED decor::bed("Black bed", items::BLACK_BED, 5);
    219 COMBWICK decor::ROW_COMBWICK;
    220 COMBWICK_LIT decor::ROW_COMBWICK_LIT;
    221 HANGCHAIN decor::ROW_HANGCHAIN;
    222 RIGPOLE rig::ROW_RIGPOLE;
    223 RIGPLANK rig::ROW_RIGPLANK;
    224 HEXCANVAS canvas::ROW_HEXCANVAS;
    225 TALL_HEXCANVAS canvas::ROW_TALL_HEXCANVAS;
    226 FIRERING rig::ROW_FIRERING;
    227 FIRERING_COLD rig::ROW_FIRERING_COLD;
    228 SHEAF_BALE rig::ROW_SHEAF_BALE;
    229 HAUL_CRATE handy::ROW_HAUL_CRATE;
    230 KINCHEST handy::kinchest("Kinchest");
    231 KINCHEST_GOLD handy::kinchest("Gold kinchest");
    232 KINCHEST_SKY handy::kinchest("Sky kinchest");
    233 KINCHEST_ROSE handy::kinchest("Rose kinchest");
    234 KINCHEST_MINT handy::kinchest("Mint kinchest");
    235 KINCHEST_EMBER handy::kinchest("Ember kinchest");
    236 KINCHEST_BLACK handy::kinchest("Black kinchest");
    237 QUAKESTONE realms::ROW_QUAKESTONE;
    238 QUAKESTONE_LIT realms::ROW_QUAKESTONE_LIT;
    239 RAINMOSS caverns::RAINMOSS;
    240 LANTERN_VINE caverns::LANTERN_VINE;
    241 LIME_SHELF caverns::LIME_SHELF;
    242 ROOF_FANG caverns::ROOF_FANG;
    243 FLOOR_FANG caverns::FLOOR_FANG;
    244 CHOIR_SEED caverns::CHOIR_SEED;
    245 CHOIR_CRYSTAL caverns::CHOIR_CRYSTAL;
    246 HUSH_FELT caverns::HUSH_FELT;
    247 HUSH_FROND caverns::HUSH_FROND;
    248 PITSTONE caverns::PITSTONE;
    249 WAKER_HEAD decor::ROW_WAKER_HEAD;
    250 RIME_TRACE decor::ROW_RIME_TRACE;
    251 SILT_TRACE decor::ROW_SILT_TRACE;
    252 SLAG_ORE realms::ROW_SLAG_ORE;
    253 TEMPER_BENCH building::ROW_TEMPER_BENCH;
    254 REEL_BOX building::ROW_REEL_BOX;
    255 VAULT_SHUTTER building::ROW_VAULT_SHUTTER;
}

const CHALK: [f32; 3] = [0.86, 0.82, 0.78];
const LUMEN: [f32; 3] = [0.52, 0.90, 0.82];
const QUILL_BLUE: [f32; 3] = [0.62, 0.92, 1.0];
const GATE_GOLD: [f32; 3] = [0.92, 0.74, 0.36];
/// the glow of an open heart gate's light
pub const GATE_GLOW: [f32; 3] = [1.0, 0.82, 0.96];
/// the glow of the light that leads home from Hollowheart
pub const HOME_GLOW: [f32; 3] = [0.80, 1.0, 0.62];

/// The row every travel light is made from.
const WELL_LIGHT_ROW: BlockDef = BlockDef {name:"",solid:false,opaque:false,translucent:true,spawn_on:false,dim:0,light:15,hardness:UNBREAKABLE,look:Look::flat(WELL_GLOW).with(Pattern::Pane,WELL_GLOW,[0.;3]).glowing(),colour:WELL_GLOW,..SOLID};

impl BlockDef {
    /// This row drawn and lit in colour `glow`.
    const fn lit(self, glow: [f32; 3]) -> BlockDef {
        BlockDef { look: Look::flat(glow).with(Pattern::Pane, glow, [0.; 3]).glowing(), colour: glow, ..self }
    }
}

impl Block {
    #[inline]
    pub fn def(self) -> &'static BlockDef {
        &BLOCKS[self.0 as usize]
    }
    pub fn name(self) -> &'static str {
        self.def().name
    }
    #[inline]
    pub fn is_solid(self) -> bool {
        self.def().solid
    }
    #[inline]
    pub fn is_opaque(self) -> bool {
        self.def().opaque
    }
    #[inline]
    pub fn is_plant(self) -> bool {
        self.def().look.pattern == Pattern::Plant
    }
    /// Palette entry the shader draws this block with.
    pub fn material(self) -> Material {
        self.0 as Material
    }
    /// Average top-face sRGB colour for coarse distant terrain, derived from `def().look`.
    #[inline]
    pub fn coarse_color(self) -> [f32; 3] {
        self.def().look.coarse_color()
    }
    /// Average side-face sRGB colour for steep coarse terrain slopes.
    #[inline]
    pub fn coarse_side_color(self) -> [f32; 3] {
        self.def().look.coarse_side_color()
    }
    /// True if coarse terrain should draw this block as self-lit.
    #[inline]
    pub fn coarse_emissive(self) -> bool {
        self.def().look.glow
    }
}

impl std::fmt::Display for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Checks that each row is consistent; the error names the first bad row.
pub fn check() -> Result<(), String> {
    ensure!(BLOCKS[AIR.0 as usize].name == "Air", "block 0 must be air");
    for (i, d) in BLOCKS.iter().enumerate() {
        let n = d.name;
        ensure!(!n.is_empty(), "block {i} has no name");
        ensure!(i < FIGURE_MATERIAL_BASE, "{n}: id {i} does not fit the shader palette");
        ensure!(BLOCKS.iter().filter(|o| o.name == n).count() == 1, "{n}: block names must be unique");
        ensure!(d.light <= 15, "{n}: light above 15");
        ensure!(d.dim <= BLOCKS_LIGHT, "{n}: dim above {BLOCKS_LIGHT}");
        ensure!(d.opaque || d.dim < BLOCKS_LIGHT, "{n}: a see-through block must let light through");
        ensure!(!(d.opaque && d.translucent), "{n}: an opaque block cannot be drawn see-through");
        ensure!(d.fixture.is_none() || !(d.solid || d.rail || d.translucent), "{n}: a fixture is drawn as a post you can walk through");
        ensure!(d.hardness > 0.0, "{n}: hardness must be positive");
        ensure!((0.0..=1.0).contains(&d.drop_chance), "{n}: drop_chance out of range");
        ensure!(!d.opaque || d.solid, "{n}: opaque blocks must be solid");
        ensure!(!d.spawn_on || d.solid, "{n}: spawning needs a solid block");
        ensure!(d.fluid.is_none() || (!d.solid && d.drop.is_none()), "{n}: fluids are not solid and drop nothing");
        ensure!(d.breakable() || d.drop.is_none(), "{n}: unbreakable blocks drop nothing");
        ensure!(d.min_tier == 0 || (d.tool != ToolClass::None && d.drop.is_some()), "{n}: min_tier needs a tool class and a drop");
        match d.display {
            Some(Display::Frame) => ensure!(d.storage == 1 && !d.solid && d.fixture.is_none(), "{n}: a frame holds one item and hangs on a wall without being a fixture"),
            Some(Display::Stand) => ensure!(d.storage as usize == STAND_SLOTS && d.solid && !d.opaque, "{n}: a gear stand is a solid see-through block with a slot for each armour piece and the hand"),
            Some(Display::Pot) => ensure!(d.storage == 0 && !d.solid && d.fixture.is_none(), "{n}: a bloom pot keeps its plant in its state and stands on the ground"),
            None if d.cooks => ensure!(d.storage == FIRE_SLOTS && d.solid, "{n}: a firering is solid with a slot for each food"),
            None => ensure!(d.storage == 0 || (d.solid && d.storage <= 36 && (d.storage.is_multiple_of(9) || (d.books_only && d.storage == 1))), "{n}: storage must be a solid block with rows of nine or one book slot"),
        }
        ensure!(d.climb.is_none() || (!d.solid && !d.opaque && d.dim == 0 && d.fixture.is_none()), "{n}: climbable blocks are walk-through and let light pass");
        ensure!(d.shape == Shape::Full || (d.solid && !d.opaque && d.dim < BLOCKS_LIGHT), "{n}: half-height slabs and steps are solid non-opaque blocks");
        ensure!(!d.marker || (!d.solid && !d.opaque && d.dim == 0 && d.fixture.is_none()), "{n}: marker posts are walk-through and let light pass");
        ensure!(d.signal.is_some() || d.flip.is_none(), "{n}: only signal parts flip");
        if let Some(other) = d.flip {
            let o = BLOCKS.get(other.0 as usize).ok_or(format!("{n}: flips to an unknown block"))?;
            ensure!(o.flip == Some(Block(i as u16)) && o.drop == d.drop && o.solid == d.solid, "{n}: a block and its flipped form turn into each other and drop the same item");
        }
        ensure!(d.signal.is_none() || (d.fixture.is_none() && d.climb.is_none() && !d.marker && d.shape == Shape::Full), "{n}: signal parts are drawn by the signal mesher");
        ensure!(d.leads.is_none() || (!d.solid && !d.breakable()), "{n}: a travel light can be walked into and not dug");
        decor::check(d)?;
        rig::check(d)?;
        if let Some(item) = d.drop {
            ensure!((item.0 as usize) < items::ITEMS.len(), "{n}: drops an unknown item");
        }
    }
    for state in 1..=POT_PLANTS.len() as u8 {
        ensure!(pot_block(state).is_some_and(Block::is_plant), "pot plant {state}: places no plant block");
    }
    for (n, &(item, fill)) in BIN_MATTER.iter().enumerate() {
        ensure!(fill > 0 && fill <= BIN_FULL && BIN_MATTER[..n].iter().all(|o| o.0 != item), "compost matter {n}: adds nothing or is listed twice");
    }
    Ok(())
}
