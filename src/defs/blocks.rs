//! The block table: one row per block with everything the game asks about
//! a block. See the module comment in `defs/mod.rs` for how to add one.

use super::looks::{Look, Material, Pattern, FIGURE_MATERIAL_BASE};
use super::items::{self, Item};
use super::realms::RealmId;

mod signal;
pub use signal::{Signal, SIGNAL_RANGE};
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
    /// dirt turns to grass beside grass where it has light
    Spread,
    /// grass turns to dirt under a block that stops light
    Smother,
    Moisture,
    Grow { home: super::biomes::Biome, produce: Item, aquatic: bool },
    Tree(super::biomes::Biome),
    /// a lit fire goes out and the cell becomes the block given
    Burnout(Block),
}

/// How a block can be climbed when the player touches its cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Climb {
    /// Mounted on one side wall of the column (state 1..=sides).
    Wall,
    /// Hangs down from a ceiling, wall lip or another hanging rope (state 0..=sides).
    Hang,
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
    /// the light of a journey that leads to this realm, as a gate's does;
    /// well light leads wherever its realm's wells lead (`RealmDef::wells_to`)
    pub leads: Option<RealmId>,
}

/// A small light fitting such as a torch: a stem with a head on top. A
/// state of 0 stands it on the block below; 1 + n fixes it to the side of
/// neighbour n. It goes when the block holding it goes (`world::fixture`).
#[derive(Clone, Copy, Debug)]
pub struct Fixture {
    /// half width and height of the stem, as fractions of a cell
    pub stem: (f32, f32),
    /// half width and height of the head
    pub head: (f32, f32),
    /// the stem is drawn with this block's look, the head with the fixture's
    pub stem_look: Block,
}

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
    rail: false, gate:false, tray:None,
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
    climb: None,
    shape: Shape::Full,
    marker: false,
    signal: None,
    flip: None,
    forge: None,
    leads: None,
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
blocks! {
    0 AIR BlockDef { name: "Air", solid: false, opaque: false, spawn_on: false, dim: 0, ..SOLID };
    1 STONE BlockDef { name: "Stone", drop: Some(items::STONE), hardness: 3.0, tool: ToolClass::Pick, min_tier: 1, look: Look::speckle(STONE_GREY, 0.85, 0.25), colour: STONE_GREY, sound: Sound::Stone, ..SOLID };
    2 DIRT BlockDef { tick: Some((300, 900, Tick::Spread)), name: "Dirt", drop: Some(items::DIRT), hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle(DIRT_BROWN, 0.85, 0.25), colour: DIRT_BROWN, soil: true, ..SOLID };
    3 GRASS BlockDef {
        tick: Some((40, 80, Tick::Smother)),
        name: "Grass",
        hardness: 0.75,
        tool: ToolClass::Shovel,
        drop: Some(items::DIRT),
        look: Look::speckle([0.33, 0.62, 0.25], 0.85, 0.25).with(Pattern::Capped, [0.33, 0.60, 0.25], DIRT_BROWN),
        colour: [0.33, 0.62, 0.25],
        soil: true,
        ..SOLID
    };
    4 SAND BlockDef { name: "Sand", drop: Some(items::SAND), hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle([0.86, 0.80, 0.55], 0.92, 0.12), colour: [0.86, 0.80, 0.55], sound: Sound::Sand, ..SOLID };
    5 WATER BlockDef { name: "Water", fluid: Some(Fluid::Water), dim: 1, translucent: true, look: Look::flat([0.20, 0.40, 0.80]), colour: [0.20, 0.40, 0.80], ..FLUID };
    6 LOG BlockDef {
        name: "Log",
        drop: Some(items::LOG),
        hardness: 1.5,
        tool: ToolClass::Axe,
        look: Look::speckle([0.42, 0.30, 0.17], 1.0, 0.0).with(Pattern::Rings, [0.72, 0.56, 0.34], [0.55, 0.40, 0.22]),
        colour: [0.45, 0.32, 0.18],
        sound: Sound::Wood,
        spawn_on: false,
        ..SOLID
    };
    7 LEAVES BlockDef { sapling:Some(items::BROAD_SAPLING), dim: 1, name: "Leaves", drop: Some(items::LEAVES), hardness: 0.3, look: Look::speckle([0.20, 0.48, 0.18], 0.6, 0.5), colour: [0.20, 0.48, 0.18], spawn_on: false, ..SOLID };
    8 SNOW BlockDef { name: "Snow", drop: Some(items::SNOW), hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle([0.93, 0.95, 0.98], 0.95, 0.06), colour: [0.95, 0.96, 0.98], sound: Sound::Sand, ..SOLID };
    9 BEDROCK BlockDef { name: "Bedrock", hardness: UNBREAKABLE, look: Look::speckle([0.15, 0.15, 0.16], 0.6, 0.6), colour: [0.15, 0.15, 0.16], sound: Sound::Stone, ..SOLID };
    10 PLANKS BlockDef {
        name: "Planks",
        drop: Some(items::PLANKS),
        hardness: 1.5,
        tool: ToolClass::Axe,
        look: Look::speckle([0.74, 0.58, 0.36], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
        colour: [0.74, 0.58, 0.36],
        sound: Sound::Wood,
        ..SOLID
    };
    11 BRICK BlockDef {
        name: "Brick",
        drop: Some(items::BRICK),
        hardness: 3.5,
        tool: ToolClass::Pick,
        min_tier: 1,
        look: Look::speckle([0.66, 0.28, 0.22], 0.9, 0.15).with(Pattern::Bricks, [0.75, 0.73, 0.68], [0.0; 3]),
        colour: [0.66, 0.28, 0.22],
        sound: Sound::Stone,
        ..SOLID
    };
    12 ORE BlockDef {
        name: "Glimmer ore",
        hardness: 4.5,
        tool: ToolClass::Pick,
        min_tier: 3,
        drop: Some(items::GLIMMER),
        // faint, so a vein shows in a dark cave without being drawn self-lit
        light: 5,
        look: Look::speckle(STONE_GREY, 0.85, 0.25).with(Pattern::Flecks, [0.45, 0.88, 0.98], [0.0; 3]),
        colour: [0.40, 0.55, 0.60],
        sound: Sound::Stone,
        ..SOLID
    };
    13 LAMP BlockDef {
        name: "Lamp",
        drop: Some(items::LAMP),
        hardness: 0.8,
        tool: ToolClass::Pick,
        light: 15,
        look: Look::speckle([1.0, 0.86, 0.45], 0.9, 0.1).glowing(),
        colour: [1.0, 0.86, 0.45],
        sound: Sound::Stone,
        ..SOLID
    };
    14 LAVA BlockDef {
        name: "Lava",
        fluid: Some(Fluid::Lava),
        light: 15,
        dim: 2,
        look: Look::flat([0.85, 0.22, 0.03]).with(Pattern::Molten, [1.0, 0.75, 0.2], [0.0; 3]).glowing(),
        colour: [1.0, 0.45, 0.10],
        ..FLUID
    };
    15 IRON_ORE BlockDef {
        name: "Iron ore",
        hardness: 4.0,
        tool: ToolClass::Pick,
        min_tier: 2,
        drop: Some(items::RAW_IRON),
        look: Look::speckle(STONE_GREY, 0.85, 0.25).with(Pattern::Flecks, [0.78, 0.56, 0.42], [0.0; 3]),
        colour: [0.62, 0.50, 0.44],
        sound: Sound::Stone,
        ..SOLID
    };
    16 FURNACE BlockDef {
        name: "Furnace",
        hardness: 3.0,
        tool: ToolClass::Pick,
        min_tier: 1,
        drop: Some(items::FURNACE),
        look: Look::speckle([0.40, 0.40, 0.44], 0.85, 0.25).with(Pattern::Bricks, [0.75, 0.35, 0.12], [0.0; 3]),
        colour: [0.42, 0.40, 0.42],
        icon_fire: Some([1.0, 0.55, 0.15]),
        sound: Sound::Stone,
        ..SOLID
    };
    17 BED BlockDef {
        name: "Bed",
        hardness: 0.8,
        tool: ToolClass::Axe,
        drop: Some(items::BED),
        look: Look::speckle([0.62, 0.16, 0.14], 0.85, 0.2).with(Pattern::Capped, [0.92, 0.9, 0.84], [0.6, 0.45, 0.28]),
        colour: [0.62, 0.16, 0.14],
        sound: Sound::Soft,
        ..SOLID
    };
    18 FROST_GRASS BlockDef {
        name: "Frost turf",
        hardness: 0.75,
        tool: ToolClass::Shovel,
        drop: Some(items::DIRT),
        look: Look::speckle([0.24, 0.46, 0.36], 0.85, 0.22).with(Pattern::Capped, [0.24, 0.44, 0.35], DIRT_BROWN),
        colour: [0.24, 0.46, 0.36],
        soil: true,
        ..SOLID
    };
    19 DRY_GRASS BlockDef {
        name: "Scrub turf",
        hardness: 0.75,
        tool: ToolClass::Shovel,
        drop: Some(items::DIRT),
        look: Look::speckle([0.58, 0.54, 0.23], 0.85, 0.22).with(Pattern::Capped, [0.55, 0.50, 0.22], DIRT_BROWN),
        colour: [0.58, 0.54, 0.23],
        soil: true,
        ..SOLID
    };
    20 PEAT_TURF BlockDef {
        name: "Fen turf",
        hardness: 0.75,
        tool: ToolClass::Shovel,
        drop: Some(items::DIRT),
        look: Look::speckle([0.23, 0.36, 0.18], 0.82, 0.28).with(Pattern::Capped, [0.22, 0.34, 0.17], [0.34, 0.31, 0.26]),
        colour: [0.23, 0.36, 0.18],
        soil: true,
        ..SOLID
    };
    21 CLAY_MUD BlockDef {
        name: "Silt",
        hardness: 0.85,
        tool: ToolClass::Shovel,
        drop: Some(items::CLAY_MUD),
        look: Look::speckle([0.39, 0.36, 0.32], 0.86, 0.20),
        colour: [0.39, 0.36, 0.32],
        soil: true,
        ..SOLID
    };
    22 RED_SAND BlockDef {
        name: "Ochre sand",
        hardness: 0.75,
        tool: ToolClass::Shovel,
        drop: Some(items::RED_SAND),
        look: Look::speckle([0.84, 0.56, 0.30], 0.90, 0.15),
        colour: [0.84, 0.56, 0.30],
        sound: Sound::Sand,
        ..SOLID
    };
    23 SANDSTONE BlockDef {
        name: "Sandstone",
        hardness: 2.2,
        tool: ToolClass::Pick,
        min_tier: 1,
        drop: Some(items::SANDSTONE),
        look: Look::speckle([0.82, 0.68, 0.44], 0.90, 0.14).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
        colour: [0.82, 0.68, 0.44],
        sound: Sound::Stone,
        ..SOLID
    };
    24 FROST_ICE BlockDef {
        name: "Glacier ice",
        hardness: 1.5,
        tool: ToolClass::Pick,
        min_tier: 1,
        drop: Some(items::SNOW),
        look: Look::speckle([0.74, 0.88, 0.97], 0.92, 0.10),
        colour: [0.74, 0.88, 0.97],
        sound: Sound::Stone,
        ..SOLID
    };
    25 BASALT BlockDef {
        name: "Hex basalt",
        hardness: 3.2,
        tool: ToolClass::Pick,
        min_tier: 1,
        drop: Some(items::BASALT),
        look: Look::speckle([0.24, 0.24, 0.30], 0.82, 0.26),
        colour: [0.24, 0.24, 0.30],
        sound: Sound::Stone,
        ..SOLID
    };
    26 PRISM_TURF BlockDef {
        name: "Prism turf",
        hardness: 0.85,
        tool: ToolClass::Shovel,
        drop: Some(items::DIRT),
        look: Look::speckle([0.24, 0.56, 0.60], 0.85, 0.24).with(Pattern::Capped, [0.38, 0.42, 0.70], [0.24, 0.24, 0.30]),
        colour: [0.24, 0.56, 0.60],
        soil: true,
        ..SOLID
    };
    27 PINE_LOG BlockDef {
        name: "Frostpine log",
        drop: Some(items::LOG),
        hardness: 1.5,
        tool: ToolClass::Axe,
        look: Look::speckle([0.30, 0.20, 0.14], 1.0, 0.0).with(Pattern::Rings, [0.60, 0.45, 0.28], [0.42, 0.29, 0.17]),
        colour: [0.30, 0.20, 0.14],
        sound: Sound::Wood,
        spawn_on: false,
        ..SOLID
    };
    28 PINE_NEEDLES BlockDef { sapling:Some(items::PINE_SAPLING), dim: 1,
        name: "Frostpine needles",
        drop: Some(items::LEAVES),
        hardness: 0.3,
        look: Look::speckle([0.14, 0.36, 0.26], 0.65, 0.45),
        colour: [0.14, 0.36, 0.26],
        spawn_on: false,
        ..SOLID
    };
    29 SCRUB_LOG BlockDef {
        name: "Scrub log",
        drop: Some(items::LOG),
        hardness: 1.5,
        tool: ToolClass::Axe,
        look: Look::speckle([0.56, 0.44, 0.30], 1.0, 0.0).with(Pattern::Rings, [0.78, 0.66, 0.46], [0.62, 0.50, 0.34]),
        colour: [0.56, 0.44, 0.30],
        sound: Sound::Wood,
        spawn_on: false,
        ..SOLID
    };
    30 SCRUB_LEAVES BlockDef { sapling:Some(items::SCRUB_SAPLING), dim: 1,
        name: "Scrub leaves",
        drop: Some(items::LEAVES),
        hardness: 0.3,
        look: Look::speckle([0.42, 0.48, 0.18], 0.65, 0.45),
        colour: [0.42, 0.48, 0.18],
        spawn_on: false,
        ..SOLID
    };
    31 FEN_LEAVES BlockDef { sapling:Some(items::FEN_SAPLING), dim: 1,
        name: "Fen leaves",
        drop: Some(items::LEAVES),
        hardness: 0.3,
        look: Look::speckle([0.18, 0.34, 0.16], 0.62, 0.48),
        colour: [0.18, 0.34, 0.16],
        spawn_on: false,
        ..SOLID
    };
    32 PRISM_CRYSTAL BlockDef { sapling:Some(items::PRISM_SAPLING), dim: 1,
        name: "Prism crystal",
        drop: Some(items::SHARD),
        drop_chance: 0.5,
        hardness: 1.2,
        tool: ToolClass::Pick,
        light: 6,
        look: Look::speckle([0.40, 0.82, 0.92], 0.85, 0.25).with(Pattern::Flecks, [0.80, 0.55, 1.00], [0.0; 3]).glowing(),
        colour: [0.48, 0.78, 0.94],
        sound: Sound::Stone,
        spawn_on: false,
        ..SOLID
    };
    33 TALL_GRASS BlockDef {
        name: "Tall grass",
        drop: Some(items::SEEDS),
        drop_chance: 0.25,
        look: Look::speckle([0.28, 0.58, 0.22], 0.85, 0.25).with(Pattern::Plant, [0.44, 0.72, 0.28], [0.0, 0.0, 0.0]),
        colour: [0.30, 0.60, 0.22],
        ..PLANT
    };
    34 SUNPETAL BlockDef {
        name: "Sunpetal",
        drop: Some(items::SUNPETAL),
        look: Look::speckle([0.24, 0.52, 0.20], 0.9, 0.15).with(Pattern::Plant, [0.98, 0.78, 0.18], [1.0, 0.0, 0.0]),
        colour: [0.98, 0.78, 0.18],
        ..PLANT
    };
    35 SKYBELL BlockDef {
        name: "Skybell",
        drop: Some(items::SKYBELL),
        look: Look::speckle([0.22, 0.48, 0.24], 0.9, 0.15).with(Pattern::Plant, [0.46, 0.70, 0.98], [1.0, 0.0, 0.0]),
        colour: [0.46, 0.70, 0.98],
        ..PLANT
    };
    36 REEDS BlockDef {
        name: "Reeds",
        drop: Some(items::REEDS),
        look: Look::speckle([0.36, 0.54, 0.24], 0.88, 0.20).with(Pattern::Plant, [0.56, 0.42, 0.22], [2.0, 0.0, 0.0]),
        colour: [0.40, 0.56, 0.24],
        ..PLANT
    };
    37 THORNBUSH BlockDef {
        name: "Thornbush",
        drop: Some(items::STICK),
        drop_chance: 0.5,
        look: Look::speckle([0.52, 0.38, 0.22], 0.85, 0.22).with(Pattern::Plant, [0.76, 0.62, 0.38], [3.0, 0.0, 0.0]),
        colour: [0.56, 0.42, 0.24],
        ..PLANT
    };
    38 FROST_TUFT BlockDef {
        name: "Frost tuft",
        drop: Some(items::SEEDS),
        drop_chance: 0.2,
        look: Look::speckle([0.38, 0.56, 0.58], 0.88, 0.18).with(Pattern::Plant, [0.88, 0.95, 1.00], [4.0, 0.0, 0.0]),
        colour: [0.60, 0.78, 0.84],
        ..PLANT
    };
    39 PRISM_SPROUT BlockDef {
        name: "Prism sprout",
        drop: Some(items::SHARD),
        drop_chance: 0.25,
        look: Look::speckle([0.34, 0.72, 0.84], 0.9, 0.15).with(Pattern::Plant, [0.82, 0.58, 1.00], [5.0, 0.0, 0.0]).glowing(),
        colour: [0.60, 0.68, 0.96],
        ..PLANT
    };
    40 COAL_ORE BlockDef {
        name: "Pitchcoal ore",
        hardness: 3.2,
        tool: ToolClass::Pick,
        min_tier: 1,
        drop: Some(items::PITCHCOAL),
        look: Look::speckle(STONE_GREY, 0.85, 0.25).with(Pattern::Flecks, [0.12, 0.12, 0.15], [0.0; 3]),
        colour: [0.30, 0.30, 0.33],
        sound: Sound::Stone,
        ..SOLID
    };
    41 COPPER_ORE BlockDef {
        name: "Copper ore",
        hardness: 3.6,
        tool: ToolClass::Pick,
        min_tier: 1,
        drop: Some(items::RAW_COPPER),
        look: Look::speckle(STONE_GREY, 0.85, 0.25).with(Pattern::Flecks, [0.88, 0.48, 0.24], [0.0; 3]),
        colour: [0.66, 0.48, 0.38],
        sound: Sound::Stone,
        ..SOLID
    };
    42 ASTRAL_ORE BlockDef {
        name: "Corestone ore",
        hardness: 5.5,
        tool: ToolClass::Pick,
        min_tier: 4,
        drop: Some(items::CORESTONE),
        light: 4,
        look: Look::speckle([0.32, 0.30, 0.36], 0.85, 0.22).with(Pattern::Flecks, [0.95, 0.56, 0.98], [0.0; 3]).glowing(),
        colour: [0.74, 0.46, 0.78],
        sound: Sound::Stone,
        ..SOLID
    };
    43 TILLED furrow("Dry furrow",[0.62,0.39,0.19]);
    44 WET furrow("Wet furrow",[0.31,0.17,0.12]);
    45 GRAIN plant("Amber sheaf",items::SEEDS,[0.98,0.72,0.13],6.,(300,300,Tick::Grow {home:biomes::MEADOW,produce:items::GRAIN,aquatic:false}));
    46 ROOT plant("Rose bulb",items::ROOT_SEED,[0.96,0.26,0.52],7.,(380,380,Tick::Grow {home:biomes::BOREAL,produce:items::ROOT,aquatic:false}));
    47 POD plant("Pool pod",items::POD_SEED,[0.26,0.93,0.94],8.,(220,220,Tick::Grow {home:biomes::MIRE_FEN,produce:items::POD,aquatic:true}));
    48 MELON plant("Ember pear",items::PEAR_SEED,[1.,0.42,0.12],9.,(410,410,Tick::Grow {home:biomes::SUN_DUNES,produce:items::MELON,aquatic:false}));
    49 BROAD_SAPLING plant("Broad sapling",items::BROAD_SAPLING,[0.23,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::MEADOW)));
    50 PINE_SAPLING plant("Pine sapling",items::PINE_SAPLING,[0.34,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::BOREAL)));
    51 SCRUB_SAPLING plant("Scrub sapling",items::SCRUB_SAPLING,[0.45,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::OCHRE_SCRUB)));
    52 FEN_SAPLING plant("Fen sapling",items::FEN_SAPLING,[0.56,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::MIRE_FEN)));
    53 PRISM_SAPLING plant("Prism sapling",items::PRISM_SAPLING,[0.67,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::PRISM_REACH)));
    54 FENCE BlockDef {name:"Rail fence",rail:true,opaque:false,dim:0,spawn_on:false,tool:ToolClass::Axe,drop:Some(items::FENCE),look:Look::flat([0.54,0.32,0.17]),colour:[0.54,0.32,0.17],sound:Sound::Wood,..SOLID};
    55 GATE BlockDef {name:"Swing gate",gate:true,rail:true,opaque:false,dim:0,spawn_on:false,tool:ToolClass::Axe,drop:Some(items::GATE),look:Look::flat([0.82,0.49,0.21]),colour:[0.82,0.49,0.21],sound:Sound::Wood,..SOLID};
    56 PITCH_TORCH BlockDef {
        name: "Pitch torch",
        drop: Some(items::PITCH_TORCH),
        light: 13,
        fixture: Some(Fixture { stem: (0.05, 0.42), head: (0.08, 0.13), stem_look: LOG }),
        look: Look::flat([1.0, 0.66, 0.22]).with(Pattern::Molten, [1.0, 0.86, 0.45], [0.0; 3]).glowing(),
        colour: [1.0, 0.66, 0.22],
        ..FIXTURE
    };
    57 LANTERN BlockDef {
        name: "Lantern",
        drop: Some(items::LANTERN),
        light: 15,
        fixture: Some(Fixture { stem: (0.12, 0.05), head: (0.2, 0.36), stem_look: BASALT }),
        look: Look::speckle([1.0, 0.84, 0.5], 0.92, 0.1).with(Pattern::Bricks, [0.16, 0.15, 0.17], [0.0; 3]).glowing(),
        colour: [1.0, 0.84, 0.5],
        sound: Sound::Stone,
        ..FIXTURE
    };
    58 GLASS BlockDef {
        name: "Glass",
        drop: Some(items::GLASS),
        hardness: 0.4,
        dim: 0,
        opaque: false,
        translucent: true,
        spawn_on: false,
        look: Look::flat([0.80, 0.92, 0.96]).with(Pattern::Pane, [0.92, 0.97, 1.0], [0.04, 0.0, 0.0]),
        colour: [0.80, 0.92, 0.96],
        sound: Sound::Stone,
        ..SOLID
    };
    59 WINDOW BlockDef {
        name: "Window",
        drop: Some(items::WINDOW),
        hardness: 0.6,
        dim: 0,
        opaque: false,
        translucent: true,
        spawn_on: false,
        tool: ToolClass::Axe,
        look: Look::flat([0.80, 0.92, 0.96]).with(Pattern::Pane, [0.54, 0.36, 0.2], [0.1, 1.0, 0.0]),
        colour: [0.54, 0.36, 0.2],
        sound: Sound::Wood,
        ..SOLID
    };
    60 SHUTTER BlockDef {name:"Fold door",gate:true,rail:true,opaque:false,dim:1,spawn_on:false,tool:ToolClass::Axe,drop:Some(items::PLANKS),look:Look::flat([0.88,0.45,0.18]),colour:[0.88,0.45,0.18],sound:Sound::Wood,..SOLID};
    61 SUN_TILE BlockDef {name:"Sun tile",drop:Some(items::BRICK),look:Look::speckle([0.85,0.28,0.12],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.85,0.28,0.12],..SOLID};
    62 TIDE_TILE BlockDef {name:"Tide tile",drop:Some(items::BRICK),look:Look::speckle([0.08,0.48,0.55],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.08,0.48,0.55],..SOLID};
    63 CACHE BlockDef {name:"Food bin",drop:Some(items::WRAP),look:Look::speckle([0.70,0.53,0.18],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.70,0.53,0.18],..SOLID};
    64 LOOM BlockDef {tray:Some(BED),opaque:false,spawn_on:false,dim:2,name:"Cord wheel",drop:Some(items::WOOL),look:Look::speckle([0.8,0.4,0.6],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.8,0.4,0.6],..SOLID};
    65 PRESS BlockDef {tray:Some(PLANKS),opaque:false,spawn_on:false,dim:2,name:"Oil press",drop:Some(items::PLANKS),look:Look::speckle([0.54,0.67,0.18],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.54,0.67,0.18],..SOLID};
    66 LENS BlockDef {tray:Some(PRISM_CRYSTAL),opaque:false,spawn_on:false,dim:2,name:"Lens table",drop:Some(items::GLASS),look:Look::speckle([0.20,0.56,0.94],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.20,0.56,0.94],..SOLID};
    67 RACK BlockDef {tray:Some(LOG),opaque:false,spawn_on:false,dim:2,name:"Drying rack",drop:Some(items::PLANKS),look:Look::speckle([0.68,0.33,0.16],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.68,0.33,0.16],..SOLID};
    68 DYE BlockDef {tray:Some(TIDE_TILE),opaque:false,spawn_on:false,dim:2,name:"Dye bath",drop:Some(items::BRICK),look:Look::speckle([0.52,0.2,0.77],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.52,0.2,0.77],..SOLID};
    // The core realm, Cinderdeep (see world/core.rs).
    69 CINDER_ROCK BlockDef {name:"Cinder rock",drop:Some(items::CINDER_ROCK),hardness:2.6,tool:ToolClass::Pick,min_tier:1,look:Look::speckle(CINDER_RED,0.86,0.16),colour:CINDER_RED,sound:Sound::Stone,..SOLID};
    70 ASH BlockDef {name:"Ash",drop:Some(items::ASH),hardness:0.6,tool:ToolClass::Shovel,look:Look::speckle([0.55,0.52,0.50],0.9,0.16),colour:[0.55,0.52,0.50],sound:Sound::Sand,..SOLID};
    71 VENT_ROCK BlockDef {name:"Vent rock",drop:Some(items::CINDER_ROCK),hardness:3.4,tool:ToolClass::Pick,min_tier:1,look:Look::speckle([0.22,0.19,0.21],0.8,0.3).with(Pattern::Flecks,[0.62,0.26,0.12],[0.;3]),colour:[0.22,0.19,0.21],sound:Sound::Stone,..SOLID};
    72 HEARTSTONE_ORE BlockDef {name:"Heartstone ore",hardness:6.0,tool:ToolClass::Pick,min_tier:4,drop:Some(items::HEARTSTONE),light:5,look:Look::speckle([0.22,0.19,0.21],0.85,0.2).with(Pattern::Flecks,HEART_RED,[0.;3]).glowing(),colour:HEART_RED,sound:Sound::Stone,..SOLID};
    73 SEAM_ORE BlockDef {name:"Seam ore",hardness:4.0,tool:ToolClass::Pick,min_tier:2,drop:Some(items::SEAM_CRYSTAL),light:8,look:Look::speckle(CINDER_RED,0.8,0.25).with(Pattern::Flecks,SEAM_GOLD,[0.;3]).glowing(),colour:SEAM_GOLD,sound:Sound::Stone,..SOLID};
    74 SHARD_STALK BlockDef {name:"Shard stalk",drop:Some(items::SHARD_STALK),hardness:1.8,tool:ToolClass::Axe,light:4,spawn_on:false,look:Look::speckle([0.38,0.22,0.52],0.85,0.2).with(Pattern::Rings,[0.70,0.48,0.92],[0.5,0.3,0.7]).glowing(),colour:[0.45,0.28,0.62],sound:Sound::Stone,..SOLID};
    75 SHARD_BLOOM BlockDef {name:"Shard bloom",drop:Some(items::SHARD_STALK),drop_chance:0.2,hardness:0.4,light:9,dim:1,opaque:false,spawn_on:false,look:Look::speckle([0.86,0.52,0.98],0.7,0.4).glowing(),colour:[0.86,0.52,0.98],sound:Sound::Stone,..SOLID};
    76 EMBER_MOSS BlockDef {name:"Ember moss",light:5,look:Look::speckle([0.3,0.1,0.06],0.84,0.22).with(Pattern::Plant,[1.0,0.42,0.12],[6.,0.,0.]).glowing(),colour:[1.0,0.42,0.12],..PLANT};
    77 ASH_REED BlockDef {name:"Ash reed",drop:Some(items::CINDER_PEARL),drop_chance:0.25,look:Look::speckle([0.46,0.44,0.42],0.84,0.22).with(Pattern::Plant,[0.78,0.74,0.70],[7.,0.,0.]),colour:[0.78,0.74,0.70],..PLANT};
    78 SCALD_VENT BlockDef {name:"Scald vent",hardness:3.0,tool:ToolClass::Pick,light:6,spawn_on:false,scalds:2.0,look:Look::flat([0.95,0.45,0.12]).with(Pattern::Molten,[1.0,0.78,0.40],[0.;3]).glowing(),colour:[0.95,0.45,0.12],sound:Sound::Stone,..SOLID};
    79 CINDER_BRICK BlockDef {name:"Cinder brick",drop:Some(items::CINDER_BRICK),hardness:4.0,tool:ToolClass::Pick,min_tier:1,look:Look::speckle(CINDER_RED,0.9,0.1).with(Pattern::Bricks,[0.16,0.10,0.09],[0.;3]),colour:CINDER_RED,sound:Sound::Stone,..SOLID};
    80 SEAM_LAMP BlockDef {name:"Seam lamp",drop:Some(items::SEAM_LAMP),hardness:1.2,light:15,look:Look::speckle(SEAM_GOLD,0.92,0.1).with(Pattern::Bricks,[0.30,0.14,0.08],[0.;3]).glowing(),colour:SEAM_GOLD,sound:Sound::Stone,..SOLID};
    // A ring of wellstone round one open cell is a well; a bell lights it (game/wells.rs).
    81 WELLSTONE BlockDef {name:"Wellstone",drop:Some(items::WELLSTONE),hardness:5.0,tool:ToolClass::Pick,min_tier:2,look:Look::speckle([0.34,0.40,0.42],0.86,0.14).with(Pattern::Bricks,[0.14,0.20,0.22],[0.;3]),colour:[0.34,0.40,0.42],sound:Sound::Stone,..SOLID};
    82 WELL_LIGHT BlockDef {name:"Well light",..WELL_LIGHT_ROW};
    83 BRAZIER BlockDef {name:"Brazier",hardness:UNBREAKABLE,light:5,kindle:Some((items::CINDER,BRAZIER_LIT)),look:Look::flat([0.20,0.07,0.04]).with(Pattern::Molten,[0.85,0.36,0.10],[0.;3]).glowing(),colour:[0.22,0.17,0.15],sound:Sound::Stone,..SOLID};
    // a lit brazier burns for 1200 steps, twenty seconds
    84 BRAZIER_LIT BlockDef {name:"Lit brazier",hardness:UNBREAKABLE,light:14,tick:Some((1200,0,Tick::Burnout(BRAZIER))),look:Look::flat([0.95,0.40,0.10]).with(Pattern::Molten,[1.0,0.80,0.36],[0.;3]).glowing(),colour:[0.95,0.40,0.10],sound:Sound::Stone,..SOLID};
    85 BRAZIER_KINDLED BlockDef {name:"Kindled brazier",hardness:UNBREAKABLE,light:15,look:Look::flat([1.0,0.70,0.25]).with(Pattern::Molten,[1.0,0.93,0.62],[0.;3]).glowing(),colour:[1.0,0.70,0.25],sound:Sound::Stone,..SOLID};
    86 HEARTH BlockDef {name:"Cold hearth",hardness:UNBREAKABLE,look:Look::speckle([0.30,0.12,0.12],0.75,0.35).with(Pattern::Flecks,[0.62,0.24,0.16],[0.;3]),colour:[0.30,0.12,0.12],sound:Sound::Stone,..SOLID};
    87 HEARTH_LIT BlockDef {name:"Kindled hearth",forge:Some((items::CINDER,items::HEARTH_EMBER)),hardness:UNBREAKABLE,light:15,look:Look::flat([1.0,0.52,0.20]).with(Pattern::Molten,[1.0,0.95,0.70],[0.;3]).glowing(),colour:[1.0,0.52,0.20],sound:Sound::Stone,..SOLID};
    88 CRATE BlockDef {
        name: "Hex crate",
        drop: Some(items::CRATE),
        hardness: 1.8,
        tool: ToolClass::Axe,
        storage: 18,
        look: Look::speckle([0.66, 0.46, 0.25], 0.90, 0.14).with(Pattern::Pane, [0.38, 0.24, 0.12], [0.14, 1.0, 0.0]),
        colour: [0.66, 0.46, 0.25],
        sound: Sound::Wood,
        ..SOLID
    };
    89 COFFER BlockDef {
        name: "Iron coffer",
        drop: Some(items::COFFER),
        hardness: 3.2,
        tool: ToolClass::Pick,
        min_tier: 1,
        storage: 36,
        look: Look::speckle([0.36, 0.30, 0.26], 0.88, 0.16).with(Pattern::Pane, [0.74, 0.78, 0.84], [0.16, 1.0, 0.0]),
        colour: [0.46, 0.44, 0.46],
        sound: Sound::Stone,
        ..SOLID
    };
    90 LADDER BlockDef {
        name: "Hex ladder",
        drop: Some(items::LADDER),
        hardness: 0.5,
        tool: ToolClass::Axe,
        climb: Some(Climb::Wall),
        look: Look::speckle([0.70, 0.50, 0.28], 0.88, 0.16).with(Pattern::Boards, [0.46, 0.30, 0.14], [0.0; 3]),
        colour: [0.70, 0.50, 0.28],
        sound: Sound::Wood,
        ..FIXTURE
    };
    91 ROPE BlockDef {
        name: "Climb rope",
        drop: Some(items::ROPE),
        hardness: 0.25,
        climb: Some(Climb::Hang),
        look: Look::speckle([0.64, 0.56, 0.36], 0.86, 0.18).with(Pattern::Rings, [0.50, 0.43, 0.26], [0.74, 0.66, 0.46]),
        colour: [0.64, 0.56, 0.36],
        sound: Sound::Soft,
        ..FIXTURE
    };
    92 PLANK_SLAB BlockDef {
        name: "Plank slab",
        drop: Some(items::PLANK_SLAB),
        hardness: 1.5,
        tool: ToolClass::Axe,
        opaque: false,
        dim: 1,
        shape: Shape::Half,
        look: Look::speckle([0.72, 0.55, 0.34], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
        colour: [0.72, 0.55, 0.34],
        sound: Sound::Wood,
        ..SOLID
    };
    93 STONE_SLAB BlockDef {
        name: "Stone slab",
        drop: Some(items::STONE_SLAB),
        hardness: 3.0,
        tool: ToolClass::Pick,
        min_tier: 1,
        opaque: false,
        dim: 1,
        shape: Shape::Half,
        look: Look::speckle([0.52, 0.52, 0.55], 0.85, 0.25),
        colour: [0.52, 0.52, 0.55],
        sound: Sound::Stone,
        ..SOLID
    };
    94 BRICK_SLAB BlockDef {
        name: "Brick slab",
        drop: Some(items::BRICK_SLAB),
        hardness: 3.5,
        tool: ToolClass::Pick,
        min_tier: 1,
        opaque: false,
        dim: 1,
        shape: Shape::Half,
        look: Look::speckle([0.64, 0.27, 0.21], 0.9, 0.15).with(Pattern::Bricks, [0.73, 0.71, 0.66], [0.0; 3]),
        colour: [0.64, 0.27, 0.21],
        sound: Sound::Stone,
        ..SOLID
    };
    95 PLANK_STEP BlockDef {
        name: "Plank step",
        drop: Some(items::PLANK_STEP),
        hardness: 1.5,
        tool: ToolClass::Axe,
        opaque: false,
        dim: 1,
        shape: Shape::Step,
        look: Look::speckle([0.70, 0.53, 0.32], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
        colour: [0.70, 0.53, 0.32],
        sound: Sound::Wood,
        ..SOLID
    };
    96 STONE_STEP BlockDef {
        name: "Stone step",
        drop: Some(items::STONE_STEP),
        hardness: 3.0,
        tool: ToolClass::Pick,
        min_tier: 1,
        opaque: false,
        dim: 1,
        shape: Shape::Step,
        look: Look::speckle([0.48, 0.48, 0.51], 0.85, 0.25),
        colour: [0.48, 0.48, 0.51],
        sound: Sound::Stone,
        ..SOLID
    };
    97 BRICK_STEP BlockDef {
        name: "Brick step",
        drop: Some(items::BRICK_STEP),
        hardness: 3.5,
        tool: ToolClass::Pick,
        min_tier: 1,
        opaque: false,
        dim: 1,
        shape: Shape::Step,
        look: Look::speckle([0.62, 0.25, 0.19], 0.9, 0.15).with(Pattern::Bricks, [0.71, 0.69, 0.64], [0.0; 3]),
        colour: [0.62, 0.25, 0.19],
        sound: Sound::Stone,
        ..SOLID
    };
    98 HATCH BlockDef {
        name: "Hex hatch",
        drop: Some(items::HATCH),
        hardness: 1.4,
        tool: ToolClass::Axe,
        gate: true,
        opaque: false,
        dim: 1,
        spawn_on: false,
        shape: Shape::Hatch,
        look: Look::speckle([0.64, 0.44, 0.24], 0.90, 0.14).with(Pattern::Pane, [0.44, 0.29, 0.15], [0.18, 0.0, 0.0]),
        colour: [0.64, 0.44, 0.24],
        sound: Sound::Wood,
        ..SOLID
    };
    99 MARKER BlockDef {
        name: "Marker post",
        drop: Some(items::MARKER),
        hardness: 0.5,
        tool: ToolClass::Axe,
        light: 5,
        marker: true,
        look: Look::speckle([0.92, 0.90, 0.82], 0.92, 0.12).with(Pattern::Capped, [0.95, 0.94, 0.88], [0.48, 0.34, 0.20]),
        colour: [0.95, 0.94, 0.88],
        sound: Sound::Wood,
        ..FIXTURE
    };
    // Signal parts (game/signal). Lit forms drop the item of the unlit one.
    100 WIRE BlockDef { flip: Some(WIRE_LIT), ..part("Signal wire", items::WIRE, Signal::Wire, Look::speckle(COPPER, 0.85, 0.2)) };
    101 WIRE_LIT BlockDef { flip: Some(WIRE), ..part("Lit signal wire", items::WIRE, Signal::Wire, Look::flat(SIGNAL_GLOW).glowing()) };
    102 LEVER part("Lever", items::LEVER, Signal::Lever, Look::speckle(DARK_STONE, 0.85, 0.2));
    103 BUTTON part("Push button", items::BUTTON, Signal::Button, Look::speckle([0.62, 0.60, 0.58], 0.85, 0.2));
    104 PLATE part("Pressure plate", items::PLATE, Signal::Plate, Look::speckle([0.64, 0.50, 0.32], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]));
    105 SENSOR BlockDef { flip: Some(NIGHT_SENSOR), ..machine("Light sensor", items::SENSOR, Signal::Sensor { night: false }, Look::speckle([0.92, 0.80, 0.42], 0.9, 0.1).with(Pattern::Capped, [0.98, 0.86, 0.40], DARK_STONE)) };
    106 NIGHT_SENSOR BlockDef { flip: Some(SENSOR), ..machine("Night sensor", items::SENSOR, Signal::Sensor { night: true }, Look::speckle([0.24, 0.30, 0.56], 0.9, 0.1).with(Pattern::Capped, [0.26, 0.32, 0.62], DARK_STONE)) };
    107 SIGNAL_TORCH BlockDef { flip: Some(SIGNAL_TORCH_OFF), light: 7, ..part("Signal torch", items::SIGNAL_TORCH, Signal::Torch { lit: true }, Look::flat(SIGNAL_GLOW).glowing()) };
    108 SIGNAL_TORCH_OFF BlockDef { flip: Some(SIGNAL_TORCH), ..part("Unlit signal torch", items::SIGNAL_TORCH, Signal::Torch { lit: false }, Look::speckle([0.36, 0.16, 0.12], 0.85, 0.2)) };
    109 REPEATER part("Repeater", items::REPEATER, Signal::Repeater, Look::speckle([0.70, 0.70, 0.72], 0.88, 0.16));
    110 SIGNAL_LAMP BlockDef { flip: Some(SIGNAL_LAMP_LIT), ..machine("Signal lamp", items::SIGNAL_LAMP, Signal::Lamp { lit: false }, Look::speckle([0.46, 0.34, 0.22], 0.85, 0.2).with(Pattern::Pane, [0.30, 0.20, 0.12], [0.16, 0.0, 0.0])) };
    111 SIGNAL_LAMP_LIT BlockDef { flip: Some(SIGNAL_LAMP), light: 15, ..machine("Lit signal lamp", items::SIGNAL_LAMP, Signal::Lamp { lit: true }, Look::speckle([1.0, 0.78, 0.40], 0.92, 0.1).with(Pattern::Bricks, [0.60, 0.36, 0.16], [0.0; 3]).glowing()) };
    112 PUSHER machine("Pusher", items::PUSHER, Signal::Pusher { pull: false }, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Capped, [0.74, 0.58, 0.36], DARK_STONE));
    113 PULLER machine("Puller", items::PULLER, Signal::Pusher { pull: true }, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Capped, [0.40, 0.70, 0.36], DARK_STONE));
    114 PUSH_ARM BlockDef { name: "Pusher arm", hardness: UNBREAKABLE, opaque: false, dim: 0, spawn_on: false, signal: Some(Signal::Arm), look: Look::speckle([0.74, 0.58, 0.36], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]), colour: [0.74, 0.58, 0.36], sound: Sound::Wood, ..SOLID };
    115 DROPPER BlockDef { storage: 9, ..machine("Dropper", items::DROPPER, Signal::Dropper, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Bricks, [0.20, 0.20, 0.22], [0.0; 3])) };
    116 CHIME machine("Chime", items::CHIME, Signal::Chime, Look::speckle([0.78, 0.80, 0.84], 0.9, 0.12).with(Pattern::Rings, [0.86, 0.66, 0.30], [0.60, 0.62, 0.66]));
    117 SIGN BlockDef {
        name: "Sign", drop: Some(items::SIGN),
        fixture: Some(Fixture { stem: (0.05, 0.24), head: (0.48, 0.26), stem_look: LOG }),
        look: Look::flat([0.94, 0.74, 0.44]), colour: [0.94, 0.74, 0.44], ..FIXTURE
    };
    118 FACET_BENCH BlockDef {
        name: "Facet bench", drop: Some(items::FACET_BENCH), hardness: 2.4, tool: ToolClass::Pick,
        look: Look::speckle([0.22,0.14,0.32],0.85,0.15).with(Pattern::Capped,[0.46,0.90,0.89],[0.62,0.32,0.65]),
        colour: [0.32,0.22,0.42], ..SOLID
    };
    119 NEST BlockDef {
        name: "Creature nest", drop: Some(items::STAR_GRIT), hardness: 4.5, tool: ToolClass::Pick, min_tier: 1,
        look: Look::speckle([0.16, 0.13, 0.20], 0.80, 0.25).with(Pattern::Bricks, [0.76, 0.22, 0.28], [0.0; 3]),
        colour: [0.22, 0.14, 0.24], sound: Sound::Stone, spawn_on: false, ..SOLID
    };
    120 TUNE_BOX BlockDef {
        sound: Sound::Wood,
        tool: ToolClass::Axe,
        ..machine(
            "Tune box",
            items::TUNE_BOX,
            Signal::MusicBox,
            Look::speckle([0.52, 0.34, 0.20], 0.85, 0.16).with(Pattern::Rings, [0.90, 0.72, 0.32], [0.36, 0.22, 0.12]),
        )
    };
    // Hollowheart (world/hollow.rs) and the heart gates of Cinderdeep.
    121 CHALKSTONE BlockDef { name: "Chalkstone", drop: Some(items::CHALKSTONE), hardness: 2.2, tool: ToolClass::Pick, min_tier: 1,
        look: Look::speckle(CHALK, 0.88, 0.14), colour: CHALK, sound: Sound::Stone, ..SOLID };
    122 LUMEN_MOSS BlockDef { name: "Lumen moss", drop: Some(items::CHALKSTONE), hardness: 0.8, tool: ToolClass::Shovel, light: 3,
        look: Look::speckle(LUMEN, 0.82, 0.3).with(Pattern::Capped, LUMEN, CHALK), colour: LUMEN, ..SOLID };
    123 CHALK_BRICK BlockDef { name: "Chalk brick", drop: Some(items::CHALK_BRICK), hardness: 3.0, tool: ToolClass::Pick, min_tier: 1,
        look: Look::speckle([0.90, 0.86, 0.80], 0.92, 0.1).with(Pattern::Bricks, [0.62, 0.56, 0.66], [0.0; 3]), colour: [0.90, 0.86, 0.80], sound: Sound::Stone, ..SOLID };
    124 CHIMESTONE BlockDef { name: "Chimestone", drop: Some(items::CHIMESTONE), hardness: 2.4, tool: ToolClass::Pick, min_tier: 1, light: 4,
        look: Look::speckle([0.66, 0.58, 0.86], 0.88, 0.12).with(Pattern::Rings, [0.86, 0.80, 0.98], [0.56, 0.46, 0.80]), colour: [0.66, 0.58, 0.86], sound: Sound::Stone, ..SOLID };
    125 LANTERN_BULB BlockDef { name: "Lantern bulb", light: 10,
        look: Look::speckle([0.34, 0.62, 0.58], 0.84, 0.22).with(Pattern::Plant, [1.0, 0.90, 0.56], [4., 0., 0.]).glowing(), colour: [1.0, 0.90, 0.56], ..PLANT };
    126 VEILGLASS BlockDef { name: "Veilglass", drop: Some(items::VEILGLASS), hardness: 1.6, tool: ToolClass::Pick, light: 2,
        look: Look::speckle([0.70, 0.84, 0.94], 0.9, 0.12).with(Pattern::Flecks, [0.96, 0.98, 1.0], [0.0; 3]), colour: [0.70, 0.84, 0.94], sound: Sound::Stone, ..SOLID };
    127 SKYQUILL_ORE BlockDef { name: "Skyquill ore", drop: Some(items::SKYQUILL), hardness: 4.2, tool: ToolClass::Pick, min_tier: 3, light: 7,
        look: Look::speckle(CHALK, 0.85, 0.2).with(Pattern::Flecks, QUILL_BLUE, [0.0; 3]).glowing(), colour: QUILL_BLUE, sound: Sound::Stone, ..SOLID };
    128 GATE_STONE BlockDef { name: "Gate stone", hardness: UNBREAKABLE,
        look: Look::speckle([0.16, 0.13, 0.30], 0.86, 0.14).with(Pattern::Bricks, GATE_GOLD, [0.0; 3]), colour: [0.16, 0.13, 0.30], sound: Sound::Stone, ..SOLID };
    129 GATE_SOCKET BlockDef { name: "Empty socket", hardness: UNBREAKABLE, light: 4, kindle: Some((items::HEARTKEY, GATE_SOCKET_SET)),
        look: Look::speckle([0.10, 0.08, 0.20], 0.8, 0.2).with(Pattern::Rings, GATE_GOLD, [0.05, 0.04, 0.10]).glowing(), colour: [0.16, 0.13, 0.30], sound: Sound::Stone, ..SOLID };
    130 GATE_SOCKET_SET BlockDef { name: "Set socket", hardness: UNBREAKABLE, light: 13,
        look: Look::flat([1.0, 0.90, 0.62]).with(Pattern::Rings, [1.0, 0.98, 0.86], [0.86, 0.62, 0.96]).glowing(), colour: [1.0, 0.90, 0.62], sound: Sound::Stone, ..SOLID };
    131 GATE_LIGHT BlockDef { name: "Gate light", leads: Some(RealmId::HOLLOW), ..WELL_LIGHT_ROW.lit(GATE_GLOW) };
    132 HOME_LIGHT BlockDef { name: "Homeward light", leads: Some(RealmId::SURFACE), ..WELL_LIGHT_ROW.lit(HOME_GLOW) };
    133 TETHER_STONE BlockDef { name: "Tether stone", hardness: UNBREAKABLE, light: 12,
        look: Look::flat([0.98, 0.86, 0.52]).with(Pattern::Molten, [1.0, 0.98, 0.90], [0.0; 3]).glowing(), colour: [0.98, 0.86, 0.52], sound: Sound::Stone, ..SOLID };
    134 TETHER_SPENT BlockDef { name: "Spent tether stone", hardness: UNBREAKABLE, tick: Some((1800, 0, Tick::Burnout(TETHER_STONE))),
        look: Look::speckle([0.36, 0.32, 0.40], 0.85, 0.2).with(Pattern::Flecks, [0.70, 0.62, 0.42], [0.0; 3]), colour: [0.36, 0.32, 0.40], sound: Sound::Stone, ..SOLID };
    135 HEART_ALTAR BlockDef { name: "Heart altar", hardness: UNBREAKABLE, light: 6, kindle: Some((items::HEARTKEY, HEART_ALTAR_SET)),
        look: Look::speckle([0.86, 0.82, 0.92], 0.9, 0.1).with(Pattern::Capped, [0.98, 0.84, 0.50], [0.36, 0.30, 0.50]).glowing(), colour: [0.86, 0.82, 0.92], sound: Sound::Stone, ..SOLID };
    136 HEART_ALTAR_SET BlockDef { name: "Lit heart altar", hardness: UNBREAKABLE, light: 15,
        look: Look::flat([1.0, 0.92, 0.66]).with(Pattern::Molten, [1.0, 1.0, 0.92], [0.0; 3]).glowing(), colour: [1.0, 0.92, 0.66], sound: Sound::Stone, ..SOLID };
    137 KEEPER_TROPHY BlockDef { name: "Keeper's crown", drop: Some(items::KEEPER_TROPHY), hardness: 1.5, tool: ToolClass::Pick, light: 11,
        look: Look::flat([0.96, 0.84, 0.46]).with(Pattern::Rings, [1.0, 0.96, 0.80], [0.70, 0.52, 0.90]).glowing(), colour: [0.96, 0.84, 0.46], sound: Sound::Stone, ..SOLID };
    138 QUILL_LAMP BlockDef { name: "Quill lamp", drop: Some(items::QUILL_LAMP), hardness: 0.8, tool: ToolClass::Pick, light: 15,
        look: Look::speckle(QUILL_BLUE, 0.9, 0.1).with(Pattern::Bricks, [0.90, 0.86, 0.80], [0.0; 3]).glowing(), colour: QUILL_BLUE, sound: Sound::Stone, ..SOLID };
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
        ensure!(d.storage == 0 || (d.solid && d.storage <= 36 && d.storage.is_multiple_of(9)), "{n}: storage must be a solid block with 9..=36 slots");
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
        if let Some(item) = d.drop {
            ensure!((item.0 as usize) < items::ITEMS.len(), "{n}: drops an unknown item");
        }
    }
    Ok(())
}
