//! The item table: everything that can be held in the inventory. Item ids
//! are separate from block ids; an item that can be placed names its block
//! in `places`. See `defs/mod.rs` for how to add an item.

use super::blocks::{self, Block, ToolClass};
use super::looks::{self, Material};
use super::shots::Shot;
use super::creatures::Kind;
use super::sprites::{self as sp, Sprite};

/// An item id. Ids are saved in world files, so an item keeps its id
/// forever; new items take the next free id.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Item(pub u16);

/// Digging properties of a tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool {
    pub class: ToolClass,
    /// 1 wood, 2 stone, 3 iron, 4 glimmer, 5 corestone, 6 heartstone
    pub tier: u8,
    /// dig speed multiplier for blocks of each tool class; 1 for others
    pub speeds: &'static [(ToolClass, f32)],
}

/// Where a piece of armour is worn. The order is the order of the armour
/// slots in the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmourSlot {
    Head,
    Body,
    Legs,
    Feet,
}

/// A piece of armour. `combat::absorb` turns the defence of everything
/// worn into a share of each hit that is taken away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    pub slot: ArmourSlot,
    pub defence: f32,
    /// how it looks on the player figure
    pub look: Material,
    /// extra underwater breath multiplier added to 1.0 (e.g. 1.5 gives 2.5x breath)
    pub breath: f32,
}

/// The 3D shape of the item when it is held in the hand or lies on the
/// ground. The colour is the colour of its main part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// a small cube of the placed block
    Block,
    /// a bare handle
    Stick,
    /// handle with a pick head of this colour
    Pick([f32; 3]),
    /// handle with a shovel blade of this colour
    Shovel([f32; 3]),
    /// handle with an axe head of this colour
    Axe([f32; 3]),
    /// hilt and blade of this colour
    Sword([f32; 3]),
    /// a cross-shaped gem of this colour
    Gem([f32; 3]),
    /// a rough lump of raw ore
    Chunk([f32; 3]),
    /// a smelted metal bar
    Ingot([f32; 3]),
    /// a cord with a pouch of this colour
    Sling([f32; 3]),
    /// small scattered seeds of this colour
    Seed([f32; 3]),
    /// a piece of armour of this colour, shaped for its slot
    Armour(ArmourSlot, [f32; 3]),
    /// a lashed timber raft of this colour
    Raft([f32; 3]),
}

/// What an item does when it is used on a creature.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fitting {
    /// gives the creature a name, which also keeps it from despawning
    NameTag,
    /// ties a creature that is not hostile to its holder or a fence post
    Lead,
    /// lets the owner of a tame mount steer it
    Saddle,
    Bags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Group {
    #[default]
    Blocks, Tools, Armour, Food, Farm, Creatures, Folk, Realm, Signals,
}

const fn call(name: &'static str, kind: Kind) -> ItemDef {
    builder(Group::Creatures, ItemDef {
        name, summons: Some(kind), max_stack: 1, model: Model::Gem(GLIMMER_COLOUR), ..PLAIN
    })
}

/// A placeable item, or a piece of armour, pictured by its own sprite.
const fn pictured(item: ItemDef, sprite: Sprite) -> ItemDef {
    ItemDef { sprite: Some(sprite), ..item }
}

/// A signal part with its own sprite.
const fn signal(name: &'static str, b: Block, grid: &'static sp::Grid) -> ItemDef {
    pictured(grouped(Group::Signals, block_item(name, b)), sp::drawn(grid, sp::SIGNAL_PAL))
}

const fn builder(group: Group, item: ItemDef) -> ItemDef {
    ItemDef { creative_only: true, ..grouped(group, item) }
}

const fn grouped(group: Group, item: ItemDef) -> ItemDef {
    ItemDef { group: Some(group), ..item }
}

#[derive(Clone, Copy, Debug)]
pub struct ItemDef {
    pub tonic: Option<tonics::Tonic>,
    group: Option<Group>,
    pub creative_only: bool,
    pub summons: Option<Kind>,
    pub name: &'static str,
    /// Air denotes an empty bucket.
    pub cast:Option<Shot>,
    pub compost:bool,
    pub bucket:Option<Block>,
    pub nutrition: u8,
    pub returns: Option<Item>,
    pub sows: Option<Block>,
    pub places: Option<Block>,
    pub tool: Option<Tool>,
    /// damage dealt when hitting with it
    pub damage: f32,
    /// seconds between swings when attacking with it
    pub attack_cooldown: f32,
    /// horizontal knockback impulse applied to hit creatures
    pub knockback: f32,
    /// largest stack in one slot
    pub max_stack: u16,
    /// uses before it breaks, 0 if it never wears out
    pub durability: u16,
    pub model: Model,
    /// inventory picture; without one, a placeable item shows its block
    pub sprite: Option<Sprite>,
    /// seconds to draw it fully when it is a launcher, 0 otherwise
    pub draw: f32,
    pub off_hand: bool,
    pub shield: bool,
    pub bow: bool,
    /// what it flies as when a launcher throws it
    pub ammo: Option<Shot>,
    /// where it is worn when it is armour
    pub wear: Option<Wear>,
    /// dye colour index (0..6) when applied to a marker post
    pub dye: Option<u8>,
    /// what it does when used on a creature
    pub fitting: Option<Fitting>,
    /// regional map scale (`0` local, `1` wide, `2` far) if this item is a held chart
    pub map_scale: Option<u8>,
    /// worn, it lets its wearer glide down from heights (player::glide)
    pub glides: bool,
    /// held, it points at the nearest heart gate or the keep (game::gates)
    pub seeks: bool,
    /// held, it calms bees while their hive is emptied (game::bees)
    pub calms: bool,
    /// a block dug with it takes the blocks just above and below it too (game::dig)
    pub cleaves: bool,
    /// does not burn when dropped into lava (game::drops)
    pub fireproof: bool,
}

pub mod tonics;
mod bees;
mod decor;
mod display;
mod handy;
mod quake;
mod rig;
mod rules;
pub use rules::check;

const PLAIN: ItemDef = ItemDef {
    tonic: None,
    name: "",
    group: None,
    creative_only: false,
    summons: None,
    cast:None,compost:false,bucket:None, nutrition:0, returns:None,
    sows: None,
    places: None,
    tool: None,
    damage: 2.0,
    attack_cooldown: 0.30,
    knockback: 6.0,
    max_stack: 64,
    durability: 0,
    model: Model::Block,
    sprite: None,
    draw: 0.0,
    off_hand: false,
    shield: false,
    bow: false,
    ammo: None,
    wear: None,
    dye: None,
    fitting: None,
    map_scale: None,
    glides: false,
    seeks: false,
    calms: false,
    cleaves: false,
    fireproof: false,
};

mod tools;
mod wildlife;
pub mod festival;
use tools::*;

/// Defines a constant per item and the `ITEMS` table in id order, like
/// `blocks!` in blocks.rs.
macro_rules! items {
    ($($id:literal $name:ident $def:expr;)*) => {
        $(pub const $name: Item = Item($id);)*
        const BASE: &[ItemDef] = &[$($def),*];
        pub static ITEMS: &[ItemDef] = &tonics::extend::<{BASE.len() + 6 * tonics::BREWS.len()}>(BASE);
        const _: () = {
            let ids = [$($name.0),*];
            let mut i = 0;
            while i < ids.len() {
                let offset = if i < tonics::FIRST as usize { 0 } else { tonics::BREWS.len() * 6 };
                assert!(ids[i] as usize == i + offset, "item ids must follow table order");
                i += 1;
            }
        };
    };
}

const WOOD_COLOUR: [f32; 3] = [0.74, 0.58, 0.36];
const STONE_COLOUR: [f32; 3] = [0.55, 0.55, 0.58];
const COPPER_COLOUR: [f32; 3] = [0.90, 0.52, 0.28];
const IRON_COLOUR: [f32; 3] = [0.80, 0.82, 0.85];
const GLIMMER_COLOUR: [f32; 3] = [0.45, 0.85, 0.95];
const CORE_COLOUR: [f32; 3] = [0.95, 0.56, 0.98];
const LEATHER_COLOUR: [f32; 3] = [0.57, 0.3, 0.13];
const HEART_COLOUR: [f32; 3] = [1.0, 0.24, 0.30];
const EMBER_COLOUR: [f32; 3] = [0.40, 0.24, 0.42];
const fn fireproof(item: ItemDef) -> ItemDef {
    ItemDef { fireproof: true, ..item }
}
const BULB_COLOUR: [f32; 3] = [0.96, 0.26, 0.52];
const POD_COLOUR: [f32; 3] = [0.26, 0.93, 0.94];
const PEAR_COLOUR: [f32; 3] = [1.0, 0.42, 0.12];
// leaf colours of the saplings, one per kind of tree
const BROAD_LEAF: [f32; 3] = [0.23, 0.72, 0.34];
const PINE_LEAF: [f32; 3] = [0.20, 0.58, 0.36];
const SCRUB_LEAF: [f32; 3] = [0.58, 0.62, 0.28];
const FEN_LEAF: [f32; 3] = [0.24, 0.48, 0.22];
const PRISM_LEAF: [f32; 3] = [0.40, 0.82, 0.92];
use ArmourSlot::{Body, Feet, Head, Legs};

items! {
    0 NOTHING ItemDef { name: "Empty hand", ..PLAIN };
    1 STONE block_item("Stone", blocks::STONE);
    2 DIRT block_item("Dirt", blocks::DIRT);
    3 SAND block_item("Sand", blocks::SAND);
    4 WATER pictured(block_item("Water", blocks::WATER), sp::tinted(&sp::DROP, [0.24, 0.53, 0.97]));
    5 LOG block_item("Log", blocks::LOG);
    6 LEAVES block_item("Leaves", blocks::LEAVES);
    7 SNOW block_item("Snow", blocks::SNOW);
    8 PLANKS block_item("Planks", blocks::PLANKS);
    9 BRICK block_item("Brick", blocks::BRICK);
    10 LAMP block_item("Lamp", blocks::LAMP);
    11 LAVA pictured(block_item("Lava", blocks::LAVA), sp::drawn(&sp::LAVA, sp::LAVA_PAL));
    12 STICK ItemDef { sprite: Some(sp::tinted(&sp::STICK, WOOD_COLOUR)), name: "Stick", model: Model::Stick, ..PLAIN };
    13 WOOD_PICK tool("Wood pick", Model::Pick(WOOD_COLOUR), ToolClass::Pick, 1, &[(ToolClass::Pick, 2.0)], 3.0, 60);
    14 STONE_PICK tool("Stone pick", Model::Pick(STONE_COLOUR), ToolClass::Pick, 2, &[(ToolClass::Pick, 3.5)], 3.5, 130);
    15 GLIMMER_PICK tool("Glimmer pick", Model::Pick(GLIMMER_COLOUR), ToolClass::Pick, 4, &[(ToolClass::Pick, 7.5), (ToolClass::Shovel, 1.5)], 5.0, 400);
    16 WOOD_SHOVEL tool("Wood shovel", Model::Shovel(WOOD_COLOUR), ToolClass::Shovel, 1, &[(ToolClass::Shovel, 2.5)], 2.5, 60);
    17 GLIMMER ItemDef { sprite: Some(sp::tinted(&sp::GEM, GLIMMER_COLOUR)), name: "Glimmer", model: Model::Gem(GLIMMER_COLOUR), ..PLAIN };
    18 RAW_IRON ItemDef { sprite: Some(sp::sprite(&sp::RAW, sp::RAW_PAL, [0.78, 0.56, 0.42])), name: "Raw iron", model: Model::Chunk([0.78, 0.56, 0.42]), ..PLAIN };
    19 IRON_BAR ItemDef { sprite: Some(sp::tinted(&sp::INGOT, IRON_COLOUR)), name: "Iron bar", model: Model::Ingot(IRON_COLOUR), ..PLAIN };
    20 IRON_PICK tool("Iron pick", Model::Pick(IRON_COLOUR), ToolClass::Pick, 3, &[(ToolClass::Pick, 5.5)], 4.0, 250);
    21 STONE_SHOVEL tool("Stone shovel", Model::Shovel(STONE_COLOUR), ToolClass::Shovel, 2, &[(ToolClass::Shovel, 4.0)], 3.0, 130);
    22 IRON_SHOVEL tool("Iron shovel", Model::Shovel(IRON_COLOUR), ToolClass::Shovel, 3, &[(ToolClass::Shovel, 6.0)], 3.5, 250);
    23 GLIMMER_SHOVEL tool("Glimmer shovel", Model::Shovel(GLIMMER_COLOUR), ToolClass::Shovel, 4, &[(ToolClass::Shovel, 8.0)], 4.0, 400);
    24 WOOD_AXE tool("Wood axe", Model::Axe(WOOD_COLOUR), ToolClass::Axe, 1, &[(ToolClass::Axe, 2.5)], 4.0, 60);
    25 STONE_AXE tool("Stone axe", Model::Axe(STONE_COLOUR), ToolClass::Axe, 2, &[(ToolClass::Axe, 4.0)], 5.0, 130);
    26 IRON_AXE tool("Iron axe", Model::Axe(IRON_COLOUR), ToolClass::Axe, 3, &[(ToolClass::Axe, 6.0)], 6.0, 250);
    27 GLIMMER_AXE tool("Glimmer axe", Model::Axe(GLIMMER_COLOUR), ToolClass::Axe, 4, &[(ToolClass::Axe, 8.0)], 7.0, 400);
    28 WOOD_SWORD sword("Wood sword", WOOD_COLOUR, 1, 5.0, 60, 8.0);
    29 STONE_SWORD sword("Stone sword", STONE_COLOUR, 2, 6.5, 130, 8.5);
    30 IRON_SWORD sword("Iron sword", IRON_COLOUR, 3, 8.0, 250, 9.0);
    31 GLIMMER_SWORD sword("Glimmer sword", GLIMMER_COLOUR, 4, 10.0, 400, 9.5);
    32 FURNACE block_item("Furnace", blocks::FURNACE);
    33 RAW_MEAT ItemDef { sprite: Some(sp::drawn(&sp::CHOP, sp::RAW_MEAT_PAL)), nutrition:7,  name: "Raw meat", model: Model::Chunk([0.92,0.28,0.26]), ..PLAIN };
    34 LEATHER ItemDef { sprite: Some(sp::drawn(&sp::HIDE, sp::LEATHER_PAL)), name: "Leather", model: Model::Chunk([0.57,0.3,0.13]), ..PLAIN };
    35 WOOL ItemDef { sprite: Some(sp::drawn(&sp::YARN, sp::WOOL_PAL)), name: "Wool", model: Model::Chunk([0.94,0.88,0.76]), ..PLAIN };
    36 FEATHER ItemDef { sprite: Some(sp::drawn(&sp::FEATHER, sp::FEATHER_PAL)), name: "Feather", model: Model::Chunk([0.86,0.94,1.]), ..PLAIN };
    37 PEAT ItemDef { sprite: Some(sp::drawn(&sp::PEAT, sp::PEAT_PAL)), name: "Peat", model: Model::Chunk([0.24,0.17,0.1]), ..PLAIN };
    38 SHARD ItemDef { sprite: Some(sp::tinted(&sp::SHARD, [0.6, 0.95, 1.0])), name: "Shard", model: Model::Gem([0.6,0.95,1.]), ..PLAIN };
    39 SLING ItemDef { sprite: Some(sp::sprite(&sp::SLING, sp::SLING_PAL, LEATHER_COLOUR)), name: "Sling", model: Model::Sling([0.57,0.3,0.13]), draw: 0.8, max_stack: 1, durability: 150, ..PLAIN };
    40 SLING_STONE ItemDef { sprite: Some(sp::drawn(&sp::PEBBLE, sp::STONE_PAL)), name: "Sling stone", model: Model::Chunk([0.6,0.6,0.63]), ammo: Some(Shot::SlingStone), ..PLAIN };
    41 CINDER ItemDef { sprite: Some(sp::drawn(&sp::EMBER, sp::CINDER_PAL)), name: "Cinder", model: Model::Gem([0.95,0.45,0.12]), ..PLAIN };
    42 CINDER_SHOT ItemDef { sprite: Some(sp::drawn(&sp::FIREBALL, sp::CINDER_PAL)), name: "Cinder shot", model: Model::Chunk([0.8,0.32,0.1]), ammo: Some(Shot::Cinder), ..PLAIN };
    43 LEATHER_HOOD armour("Leather hood", Head, LEATHER_COLOUR, looks::LEATHER_WORN, 1., 80);
    44 LEATHER_JERKIN armour("Leather jerkin", Body, LEATHER_COLOUR, looks::LEATHER_WORN, 3., 80);
    45 LEATHER_LEGGINGS armour("Leather leggings", Legs, LEATHER_COLOUR, looks::LEATHER_WORN, 2., 80);
    46 LEATHER_BOOTS armour("Leather boots", Feet, LEATHER_COLOUR, looks::LEATHER_WORN, 1., 80);
    47 IRON_HELM armour("Iron helm", Head, IRON_COLOUR, looks::IRON_WORN, 2., 180);
    48 IRON_CUIRASS armour("Iron cuirass", Body, IRON_COLOUR, looks::IRON_WORN, 6., 180);
    49 IRON_GREAVES armour("Iron greaves", Legs, IRON_COLOUR, looks::IRON_WORN, 5., 180);
    50 IRON_BOOTS armour("Iron boots", Feet, IRON_COLOUR, looks::IRON_WORN, 2., 180);
    51 GLIMMER_HELM armour("Glimmer helm", Head, GLIMMER_COLOUR, looks::GLIMMER_WORN, 3., 320);
    52 GLIMMER_CUIRASS armour("Glimmer cuirass", Body, GLIMMER_COLOUR, looks::GLIMMER_WORN, 8., 320);
    53 GLIMMER_GREAVES armour("Glimmer greaves", Legs, GLIMMER_COLOUR, looks::GLIMMER_WORN, 6., 320);
    54 GLIMMER_BOOTS armour("Glimmer boots", Feet, GLIMMER_COLOUR, looks::GLIMMER_WORN, 3., 320);
    55 BED pictured(block_item("Bed", blocks::BED), sp::drawn(&sp::BED, sp::BED_PAL));
    56 RED_SAND block_item("Ochre sand", blocks::RED_SAND);
    57 SANDSTONE block_item("Sandstone", blocks::SANDSTONE);
    58 BASALT block_item("Hex basalt", blocks::BASALT);
    59 CLAY_MUD block_item("Silt", blocks::CLAY_MUD);
    60 SEEDS ItemDef { sprite: Some(sp::sprite(&sp::SEEDS, sp::SEED_PAL, [0.64, 0.76, 0.30])), sows: Some(blocks::GRAIN), name: "Wild seeds", model: Model::Seed([0.64, 0.76, 0.30]), ..PLAIN };
    61 SUNPETAL pictured(block_item("Sunpetal", blocks::SUNPETAL), sp::drawn(&sp::SUNFLOWER, sp::FLOWER_Y_PAL));
    62 SKYBELL pictured(block_item("Skybell", blocks::SKYBELL), sp::drawn(&sp::BELLFLOWER, sp::FLOWER_B_PAL));
    63 REEDS pictured(block_item("Reeds", blocks::REEDS), sp::drawn(&sp::REEDS, sp::REEDS_PAL));
    64 PITCHCOAL ItemDef { sprite: Some(sp::drawn(&sp::COAL, sp::COAL_PAL)), name: "Pitchcoal", model: Model::Chunk([0.16, 0.16, 0.19]), ..PLAIN };
    65 RAW_COPPER ItemDef { sprite: Some(sp::sprite(&sp::RAW, sp::RAW_PAL, [0.84, 0.46, 0.24])), name: "Raw copper", model: Model::Chunk([0.84, 0.46, 0.24]), ..PLAIN };
    66 COPPER_BAR ItemDef { sprite: Some(sp::tinted(&sp::INGOT, [0.78, 0.42, 0.22])), name: "Copper bar", model: Model::Ingot(COPPER_COLOUR), ..PLAIN };
    67 COPPER_PICK tool("Copper pick", Model::Pick(COPPER_COLOUR), ToolClass::Pick, 2, &[(ToolClass::Pick, 4.5)], 3.75, 190);
    68 COPPER_SHOVEL tool("Copper shovel", Model::Shovel(COPPER_COLOUR), ToolClass::Shovel, 2, &[(ToolClass::Shovel, 5.0)], 3.25, 190);
    69 COPPER_AXE tool("Copper axe", Model::Axe(COPPER_COLOUR), ToolClass::Axe, 2, &[(ToolClass::Axe, 5.0)], 5.5, 190);
    70 COPPER_SWORD sword("Copper sword", COPPER_COLOUR, 2, 7.25, 190, 8.75);
    71 CORESTONE ItemDef { sprite: Some(sp::tinted(&sp::ORB, CORE_COLOUR)), name: "Corestone", model: Model::Gem(CORE_COLOUR), ..PLAIN };
    72 CORESTONE_PICK tool("Corestone pick", Model::Pick(CORE_COLOUR), ToolClass::Pick, 5, &[(ToolClass::Pick, 11.0), (ToolClass::Shovel, 3.0), (ToolClass::Axe, 2.0)], 6.0, 750);
    73 CORESTONE_SWORD sword("Corestone sword", CORE_COLOUR, 5, 13.0, 750, 10.5);
    74 CORESTONE_CUIRASS armour("Corestone cuirass", Body, CORE_COLOUR, looks::CORE_WORN, 10., 500);
    75 WOOD_HOE tool("Wood hoe",Model::Pick(WOOD_COLOUR),ToolClass::Hoe,1,&[(ToolClass::Hoe,2.)],2.,103);
    76 STONE_HOE tool("Stone hoe",Model::Pick(STONE_COLOUR),ToolClass::Hoe,2,&[(ToolClass::Hoe,2.)],2.,151);
    77 COPPER_HOE tool("Copper hoe",Model::Pick(COPPER_COLOUR),ToolClass::Hoe,2,&[(ToolClass::Hoe,2.)],2.,151);
    78 IRON_HOE tool("Iron hoe",Model::Pick(IRON_COLOUR),ToolClass::Hoe,3,&[(ToolClass::Hoe,2.)],2.,199);
    79 GLIMMER_HOE tool("Glimmer hoe",Model::Pick(GLIMMER_COLOUR),ToolClass::Hoe,4,&[(ToolClass::Hoe,2.)],2.,247);
    80 CORE_HOE tool("Core hoe",Model::Pick(CORE_COLOUR),ToolClass::Hoe,5,&[(ToolClass::Hoe,2.)],2.,295);
    81 GRAIN ItemDef { sprite: Some(sp::drawn(&sp::SHEAF, sp::WHEAT_PAL)), nutrition:4, name:"Amber sheaf",model:Model::Chunk([0.98,0.72,0.13]),..PLAIN};
    82 ROOT ItemDef { sprite: Some(sp::sprite(&sp::BULB, sp::LEAF_PAL, BULB_COLOUR)), nutrition:12, name:"Rose bulb",model:Model::Chunk([0.96,0.26,0.52]),..PLAIN};
    83 POD ItemDef { sprite: Some(sp::sprite(&sp::POD, sp::POD_PAL, POD_COLOUR)), nutrition:9, name:"Pool pod",model:Model::Chunk([0.26,0.93,0.94]),..PLAIN};
    84 MELON ItemDef { sprite: Some(sp::sprite(&sp::PEAR, sp::LEAF_PAL, PEAR_COLOUR)), nutrition:16, name:"Ember pear",model:Model::Chunk([1.,0.42,0.12]),..PLAIN};
    85 ROOT_SEED ItemDef { sprite: Some(sp::sprite(&sp::SEEDS, sp::SEED_PAL, BULB_COLOUR)), name:"Rose bulb seeds",model:Model::Seed([0.96,0.26,0.52]),sows:Some(blocks::ROOT),..PLAIN};
    86 POD_SEED ItemDef { sprite: Some(sp::sprite(&sp::SEEDS, sp::SEED_PAL, POD_COLOUR)), name:"Pool pod seeds",model:Model::Seed([0.26,0.93,0.94]),sows:Some(blocks::POD),..PLAIN};
    87 PEAR_SEED ItemDef { sprite: Some(sp::sprite(&sp::SEEDS, sp::SEED_PAL, PEAR_COLOUR)), name:"Ember pear seeds",model:Model::Seed([1.,0.42,0.12]),sows:Some(blocks::MELON),..PLAIN};
    88 BROAD_SAPLING ItemDef { sprite: Some(sp::tinted(&sp::SAPLING, BROAD_LEAF)), name:"Broad sapling",model:Model::Seed([0.2,0.7,0.12]),sows:Some(blocks::BROAD_SAPLING),..PLAIN};
    89 PINE_SAPLING ItemDef { sprite: Some(sp::tinted(&sp::PINE_SAPLING, PINE_LEAF)), name:"Pine sapling",model:Model::Seed([0.2,0.7,0.3]),sows:Some(blocks::PINE_SAPLING),..PLAIN};
    90 SCRUB_SAPLING ItemDef { sprite: Some(sp::tinted(&sp::SAPLING, SCRUB_LEAF)), name:"Scrub sapling",model:Model::Seed([0.2,0.7,0.48]),sows:Some(blocks::SCRUB_SAPLING),..PLAIN};
    91 FEN_SAPLING ItemDef { sprite: Some(sp::tinted(&sp::SAPLING, FEN_LEAF)), name:"Fen sapling",model:Model::Seed([0.2,0.7,0.66]),sows:Some(blocks::FEN_SAPLING),..PLAIN};
    92 PRISM_SAPLING ItemDef { sprite: Some(sp::tinted(&sp::SAPLING, PRISM_LEAF)), name:"Prism sapling",model:Model::Seed([0.2,0.7,0.84]),sows:Some(blocks::PRISM_SAPLING),..PLAIN};
    93 FENCE pictured(block_item("Rail fence",blocks::FENCE), sp::drawn(&sp::FENCE, sp::FENCE_PAL));
    94 GATE pictured(block_item("Swing gate",blocks::GATE), sp::drawn(&sp::GATE, sp::FENCE_PAL));
    95 BUCKET ItemDef { sprite: Some(sp::sprite(&sp::BUCKET, sp::BUCKET_PAL, [0.24, 0.14, 0.10])), bucket:Some(blocks::AIR),name:"Copper bucket",model:Model::Ingot(COPPER_COLOUR),max_stack:1,..PLAIN};
    96 MILK ItemDef { sprite: Some(sp::sprite(&sp::BUCKET, sp::BUCKET_PAL, [0.98, 0.96, 0.90])), nutrition:14, returns:Some(BUCKET),name:"Milk",model:Model::Ingot([0.98,0.95,0.82]),max_stack:1,..PLAIN};
    97 ROAST ItemDef { sprite: Some(sp::drawn(&sp::CHOP, sp::ROAST_PAL)), name:"Roast meat",nutrition:32,model:Model::Chunk([0.65,0.23,0.12]),..PLAIN};
    98 LOAF ItemDef { sprite: Some(sp::drawn(&sp::LOAF, sp::LOAF_PAL)), name:"Amber loaf",nutrition:21,model:Model::Chunk([0.92,0.61,0.18]),..PLAIN};
    99 BAKED ItemDef { sprite: Some(sp::sprite(&sp::BULB, sp::LEAF_PAL, [0.62, 0.38, 0.20])), name:"Baked bulb",nutrition:24,model:Model::Chunk([0.85,0.34,0.25]),..PLAIN};
    100 CRISP ItemDef { sprite: Some(sp::drawn(&sp::PIE, sp::CRISP_PAL)), name:"Pear crisp",nutrition:28,model:Model::Chunk([0.92,0.42,0.08]),..PLAIN};
    101 SALAD ItemDef { sprite: Some(sp::drawn(&sp::SALAD, sp::SALAD_PAL)), name:"Fen salad",nutrition:34,model:Model::Chunk([0.42,0.82,0.36]),..PLAIN};
    102 WRAP ItemDef { sprite: Some(sp::drawn(&sp::WRAP, sp::WRAP_PAL)), name:"Field wrap",nutrition:55,model:Model::Chunk([0.83,0.73,0.41]),..PLAIN};
    103 WATER_PAIL ItemDef { sprite: Some(sp::sprite(&sp::BUCKET, sp::BUCKET_PAL, [0.24, 0.53, 0.97])), name:"Water bucket",bucket:Some(blocks::WATER),max_stack:1,model:Model::Ingot([0.24,0.53,0.97]),..PLAIN};
    104 LAVA_PAIL ItemDef { sprite: Some(sp::sprite(&sp::BUCKET, sp::BUCKET_PAL, [1.0, 0.36, 0.04])), name:"Lava bucket",bucket:Some(blocks::LAVA),max_stack:1,model:Model::Ingot([1.,0.36,0.04]),..PLAIN};
    105 LINE ItemDef { sprite: Some(sp::sprite(&sp::ROD, sp::ROD_PAL, [0.19, 0.83, 0.95])), name:"Fishing line",draw:0.65,cast:Some(Shot::Float),durability:95,max_stack:1,model:Model::Sling([0.19,0.83,0.95]),..PLAIN};
    106 FIN ItemDef { sprite: Some(sp::tinted(&sp::FISH, [0.27, 0.6, 0.92])), name:"Blue fin",nutrition:19,model:Model::Chunk([0.27,0.77,0.92]),..PLAIN};
    107 DART ItemDef { sprite: Some(sp::tinted(&sp::FISH, [0.47, 0.76, 0.3])), name:"Reed dart",nutrition:16,model:Model::Chunk([0.47,0.76,0.3]),..PLAIN};
    108 CHAR ItemDef { sprite: Some(sp::tinted(&sp::FISH, [0.95, 0.57, 0.53])), name:"Snow char",nutrition:23,model:Model::Chunk([0.95,0.57,0.53]),..PLAIN};
    109 COMPOST ItemDef { sprite: Some(sp::drawn(&sp::COMPOST, sp::COMPOST_PAL)), name:"Leaf compost",compost:true,model:Model::Seed([0.47,0.31,0.17]),..PLAIN};
    110 PITCH_TORCH pictured(ItemDef { off_hand: true, ..block_item("Pitch torch", blocks::PITCH_TORCH) }, sp::drawn(&sp::TORCH, sp::TORCH_PAL));
    111 LANTERN pictured(block_item("Lantern", blocks::LANTERN), sp::drawn(&sp::LANTERN, sp::LANTERN_PAL));
    112 GLASS pictured(block_item("Glass", blocks::GLASS), sp::drawn(&sp::GLASS, sp::GLASS_PAL));
    113 WINDOW pictured(block_item("Window", blocks::WINDOW), sp::drawn(&sp::WINDOW, sp::WINDOW_PAL));
    114 LOOP_LINE grouped(Group::Folk, ItemDef { sprite: Some(sp::sprite(&sp::ROD, sp::ROD_PAL, [0.98, 0.48, 0.66])), name:"Loop line",draw:0.34,cast:Some(Shot::Float),durability:180,max_stack:1,model:Model::Sling([0.98,0.48,0.66]),..PLAIN});
    115 SUN_CAKE grouped(Group::Folk, ItemDef { sprite: Some(sp::drawn(&sp::CAKE, sp::CAKE_PAL)), name:"Sun cake",nutrition:66,model:Model::Chunk([0.98,0.73,0.15]),..PLAIN});
    116 STAR_PICK grouped(Group::Folk, tool("Star pick",Model::Pick([0.21,0.86,1.]),ToolClass::Pick,4,&[(ToolClass::Pick,6.),(ToolClass::Shovel,5.)],4.,370));
    117 FOG_ROLL grouped(Group::Folk, ItemDef { sprite: Some(sp::drawn(&sp::SWIRL, sp::ROLL_PAL)), name:"Mist roll",nutrition:72,model:Model::Chunk([0.45,0.88,0.72]),..PLAIN});
    118 PETAL_CAP pictured(grouped(Group::Folk, armour("Petal cap",Head,[0.87,0.32,0.55],looks::ROSE,3.,210)), sp::drawn(&sp::PETAL_CAP, sp::PETAL_PAL));
    119 FORK_AXE grouped(Group::Folk, tool("Fork axe",Model::Axe([1.,0.41,0.16]),ToolClass::Axe,3,&[(ToolClass::Axe,7.),(ToolClass::Pick,3.)],6.,300));
    // from the core realm, Cinderdeep
    120 CINDER_ROCK grouped(Group::Realm, block_item("Cinder rock", blocks::CINDER_ROCK));
    121 ASH grouped(Group::Realm, block_item("Ash", blocks::ASH));
    122 HEARTSTONE grouped(Group::Realm, ItemDef { sprite: Some(sp::tinted(&sp::HEART, HEART_COLOUR)), name: "Heartstone", model: Model::Gem(HEART_COLOUR), ..PLAIN });
    123 SEAM_CRYSTAL grouped(Group::Realm, ItemDef { sprite: Some(sp::tinted(&sp::CRYSTALS, [1.0, 0.76, 0.34])), name: "Seam crystal", model: Model::Gem([1.0, 0.76, 0.34]), ..PLAIN });
    124 SHARD_STALK grouped(Group::Realm, block_item("Shard stalk", blocks::SHARD_STALK));
    125 CINDER_PEARL grouped(Group::Realm, ItemDef { sprite: Some(sp::drawn(&sp::PEARL, sp::PEARL_PAL)), name: "Cinder pearl", model: Model::Chunk([0.92, 0.86, 0.80]), ..PLAIN });
    126 CINDER_BRICK grouped(Group::Realm, block_item("Cinder brick", blocks::CINDER_BRICK));
    127 SEAM_LAMP pictured(grouped(Group::Realm, block_item("Seam lamp", blocks::SEAM_LAMP)), sp::drawn(&sp::SEAM_LAMP, sp::SEAM_LAMP_PAL));
    128 HEARTSTONE_PICK grouped(Group::Realm, tool("Heartstone pick", Model::Pick(HEART_COLOUR), ToolClass::Pick, 6, &[(ToolClass::Pick, 14.0), (ToolClass::Shovel, 4.0), (ToolClass::Axe, 3.0)], 7.0, 1100));
    129 HEARTSTONE_SWORD grouped(Group::Realm, sword("Heartstone sword", HEART_COLOUR, 6, 15.0, 1100, 11.0));
    130 HEARTSTONE_MANTLE grouped(Group::Realm, armour("Heartstone mantle", Body, HEART_COLOUR, looks::HEART_WORN, 12., 700));
    131 WAYGLASS grouped(Group::Realm, ItemDef { sprite: Some(sp::drawn(&sp::WAYGLASS, sp::WAYGLASS_PAL)), name: "Wayglass", model: Model::Gem([0.62, 0.95, 0.88]), max_stack: 1, ..PLAIN });
    132 WELLSTONE pictured(grouped(Group::Realm, block_item("Wellstone", blocks::WELLSTONE)), sp::drawn(&sp::WELLSTONE, sp::WELLSTONE_PAL));
    // rung at a ring of wellstone, a bell lights the well and is used up; only
    // the Hexfolk make them, once their lens is built
    133 DELVING_BELL grouped(Group::Realm, ItemDef { sprite: Some(sp::drawn(&sp::BELL, sp::BELL_PAL)), name: "Delving bell", model: Model::Ingot([0.86, 0.70, 0.32]), max_stack: 4, ..PLAIN });
    134 PLACE_GRASS builder(Group::Blocks, block_item("Grass", blocks::GRASS));
    135 PLACE_BEDROCK builder(Group::Blocks, block_item("Bedrock", blocks::BEDROCK));
    136 PLACE_ORE builder(Group::Blocks, block_item("Glimmer ore", blocks::ORE));
    137 PLACE_IRON_ORE builder(Group::Blocks, block_item("Iron ore", blocks::IRON_ORE));
    138 PLACE_FROST_GRASS builder(Group::Blocks, block_item("Frost turf", blocks::FROST_GRASS));
    139 PLACE_DRY_GRASS builder(Group::Blocks, block_item("Scrub turf", blocks::DRY_GRASS));
    140 PLACE_PEAT_TURF builder(Group::Blocks, block_item("Fen turf", blocks::PEAT_TURF));
    141 PLACE_FROST_ICE builder(Group::Blocks, block_item("Glacier ice", blocks::FROST_ICE));
    142 PLACE_PRISM_TURF builder(Group::Blocks, block_item("Prism turf", blocks::PRISM_TURF));
    143 PLACE_PINE_LOG builder(Group::Blocks, block_item("Frostpine log", blocks::PINE_LOG));
    144 PLACE_PINE_NEEDLES pictured(builder(Group::Blocks, block_item("Frostpine needles", blocks::PINE_NEEDLES)), sp::drawn(&sp::PINE_SPRIG, sp::PINE_SPRIG_PAL));
    145 PLACE_SCRUB_LOG builder(Group::Blocks, block_item("Scrub log", blocks::SCRUB_LOG));
    146 PLACE_SCRUB_LEAVES builder(Group::Blocks, block_item("Scrub leaves", blocks::SCRUB_LEAVES));
    147 PLACE_FEN_LEAVES builder(Group::Blocks, block_item("Fen leaves", blocks::FEN_LEAVES));
    148 PLACE_PRISM_CRYSTAL builder(Group::Blocks, block_item("Prism crystal", blocks::PRISM_CRYSTAL));
    149 PLACE_TALL_GRASS pictured(builder(Group::Blocks, block_item("Tall grass", blocks::TALL_GRASS)), sp::drawn(&sp::TUFT, sp::GRASS_PAL));
    150 PLACE_THORNBUSH pictured(builder(Group::Blocks, block_item("Thornbush", blocks::THORNBUSH)), sp::drawn(&sp::THORNS, sp::THORN_PAL));
    151 PLACE_FROST_TUFT pictured(builder(Group::Blocks, block_item("Frost tuft", blocks::FROST_TUFT)), sp::drawn(&sp::TUFT, sp::FROST_PAL));
    152 PLACE_PRISM_SPROUT pictured(builder(Group::Blocks, block_item("Prism sprout", blocks::PRISM_SPROUT)), sp::sprite(&sp::SPROUT, sp::SPROUT_PAL, [0.82, 0.58, 1.0]));
    153 PLACE_COAL_ORE builder(Group::Blocks, block_item("Pitchcoal ore", blocks::COAL_ORE));
    154 PLACE_COPPER_ORE builder(Group::Blocks, block_item("Copper ore", blocks::COPPER_ORE));
    155 PLACE_ASTRAL_ORE builder(Group::Blocks, block_item("Corestone ore", blocks::ASTRAL_ORE));
    156 PLACE_TILLED pictured(builder(Group::Farm, block_item("Dry furrow", blocks::TILLED)), sp::drawn(&sp::FURROW, sp::DRY_FURROW_PAL));
    157 PLACE_WET pictured(builder(Group::Farm, block_item("Wet furrow", blocks::WET)), sp::drawn(&sp::FURROW, sp::WET_FURROW_PAL));
    158 PLACE_GRAIN pictured(builder(Group::Farm, block_item("Amber sheaf plant", blocks::GRAIN)), sp::drawn(&sp::CROP_WHEAT, sp::WHEAT_PAL));
    159 PLACE_ROOT pictured(builder(Group::Farm, block_item("Rose bulb plant", blocks::ROOT)), sp::sprite(&sp::CROP_BULB, sp::LEAF_PAL, BULB_COLOUR));
    160 PLACE_POD pictured(builder(Group::Farm, block_item("Pool pod plant", blocks::POD)), sp::sprite(&sp::CROP_POD, sp::POD_PLANT_PAL, POD_COLOUR));
    161 PLACE_MELON pictured(builder(Group::Farm, block_item("Ember pear plant", blocks::MELON)), sp::sprite(&sp::CROP_PEAR, sp::LEAF_PAL, PEAR_COLOUR));
    162 PLACE_BROAD_SAPLING pictured(builder(Group::Farm, block_item("Broad sapling plant", blocks::BROAD_SAPLING)), sp::tinted(&sp::SAPLING_PLANTED, BROAD_LEAF));
    163 PLACE_PINE_SAPLING pictured(builder(Group::Farm, block_item("Pine sapling plant", blocks::PINE_SAPLING)), sp::tinted(&sp::PINE_PLANTED, PINE_LEAF));
    164 PLACE_SCRUB_SAPLING pictured(builder(Group::Farm, block_item("Scrub sapling plant", blocks::SCRUB_SAPLING)), sp::tinted(&sp::SAPLING_PLANTED, SCRUB_LEAF));
    165 PLACE_FEN_SAPLING pictured(builder(Group::Farm, block_item("Fen sapling plant", blocks::FEN_SAPLING)), sp::tinted(&sp::SAPLING_PLANTED, FEN_LEAF));
    166 PLACE_PRISM_SAPLING pictured(builder(Group::Farm, block_item("Prism sapling plant", blocks::PRISM_SAPLING)), sp::tinted(&sp::SAPLING_PLANTED, PRISM_LEAF));
    167 PLACE_SHUTTER pictured(builder(Group::Folk, block_item("Fold door", blocks::SHUTTER)), sp::drawn(&sp::DOOR, sp::DOOR_PAL));
    168 PLACE_SUN_TILE builder(Group::Folk, block_item("Sun tile", blocks::SUN_TILE));
    169 PLACE_TIDE_TILE builder(Group::Folk, block_item("Tide tile", blocks::TIDE_TILE));
    170 PLACE_CACHE pictured(builder(Group::Folk, block_item("Food bin", blocks::CACHE)), sp::drawn(&sp::FOOD_BIN, sp::BIN_PAL));
    171 PLACE_LOOM pictured(builder(Group::Folk, block_item("Cord wheel", blocks::LOOM)), sp::drawn(&sp::WHEEL, sp::WHEEL_PAL));
    172 PLACE_PRESS pictured(builder(Group::Folk, block_item("Oil press", blocks::PRESS)), sp::drawn(&sp::PRESS, sp::PRESS_PAL));
    173 PLACE_LENS pictured(builder(Group::Folk, block_item("Lens table", blocks::LENS)), sp::drawn(&sp::LENS, sp::LENS_PAL));
    174 PLACE_RACK pictured(builder(Group::Folk, block_item("Drying rack", blocks::RACK)), sp::drawn(&sp::RACK, sp::RACK_PAL));
    175 PLACE_DYE pictured(builder(Group::Folk, block_item("Dye bath", blocks::DYE)), sp::sprite(&sp::TUB, sp::TUB_PAL, [0.52, 0.2, 0.77]));
    176 PLACE_VENT_ROCK builder(Group::Realm, block_item("Vent rock", blocks::VENT_ROCK));
    177 PLACE_HEARTSTONE_ORE builder(Group::Realm, block_item("Heartstone ore", blocks::HEARTSTONE_ORE));
    178 PLACE_SEAM_ORE builder(Group::Realm, block_item("Seam ore", blocks::SEAM_ORE));
    179 PLACE_SHARD_BLOOM pictured(builder(Group::Realm, block_item("Shard bloom", blocks::SHARD_BLOOM)), sp::sprite(&sp::BLOOM, sp::BLOOM_PAL, [0.86, 0.52, 0.98]));
    180 PLACE_EMBER_MOSS pictured(builder(Group::Realm, block_item("Ember moss", blocks::EMBER_MOSS)), sp::drawn(&sp::MOSS, sp::MOSS_PAL));
    181 PLACE_ASH_REED pictured(builder(Group::Realm, block_item("Ash reed", blocks::ASH_REED)), sp::drawn(&sp::ASH_REED, sp::ASH_REED_PAL));
    182 PLACE_SCALD_VENT pictured(builder(Group::Realm, block_item("Scald vent", blocks::SCALD_VENT)), sp::drawn(&sp::SCALD_VENT, sp::SCALD_VENT_PAL));
    183 PLACE_WELL_LIGHT pictured(builder(Group::Realm, block_item("Well light", blocks::WELL_LIGHT)), sp::sprite(&sp::WELL_LIGHT, sp::LIGHT_PAL, blocks::WELL_GLOW));
    184 PLACE_BRAZIER pictured(builder(Group::Realm, block_item("Brazier", blocks::BRAZIER)), sp::drawn(&sp::BRAZIER_COLD, sp::BRAZIER_PAL));
    185 PLACE_BRAZIER_LIT pictured(builder(Group::Realm, block_item("Lit brazier", blocks::BRAZIER_LIT)), sp::sprite(&sp::BRAZIER_FIRE, sp::BRAZIER_PAL, [1.0, 0.55, 0.15]));
    186 PLACE_BRAZIER_KINDLED pictured(builder(Group::Realm, block_item("Kindled brazier", blocks::BRAZIER_KINDLED)), sp::sprite(&sp::BRAZIER_FIRE, sp::BRAZIER_PAL, [1.0, 0.88, 0.5]));
    187 PLACE_HEARTH pictured(builder(Group::Realm, block_item("Cold hearth", blocks::HEARTH)), sp::drawn(&sp::HEARTH_COLD, sp::HEARTH_PAL));
    188 PLACE_HEARTH_LIT pictured(builder(Group::Realm, block_item("Kindled hearth", blocks::HEARTH_LIT)), sp::sprite(&sp::HEARTH_LIT, sp::HEARTH_PAL, [1.0, 0.55, 0.2]));
    189 CALL_MOSSBACK call("Mossback callstone", Kind::Mossback);
    190 CALL_GLOOMSTALKER call("Gloomstalker callstone", Kind::Gloomstalker);
    191 CALL_COW call("Cow callstone", Kind::Cow);
    192 CALL_SHEEP call("Sheep callstone", Kind::Sheep);
    193 CALL_PIG call("Pig callstone", Kind::Pig);
    194 CALL_CHICKEN call("Chicken callstone", Kind::Chicken);
    195 CALL_MIREHULK call("Mirehulk callstone", Kind::Mirehulk);
    196 CALL_SHARDBLOOM call("Shardbloom callstone", Kind::Shardbloom);
    197 CALL_CINDERSTILT call("Cinderstilt callstone", Kind::Cinderstilt);
    198 CALL_FROSTHARE call("Frosthare callstone", Kind::Frosthare);
    199 CALL_DUNESTRIDER call("Dunestrider callstone", Kind::Dunestrider);
    200 CALL_CORD_SPINNER call("Cord spinner callstone", Kind::CordSpinner);
    201 CALL_SEED_PRESSER call("Seed presser callstone", Kind::SeedPresser);
    202 CALL_SKY_FOCUSER call("Sky focuser callstone", Kind::SkyFocuser);
    203 CALL_MIST_CURER call("Mist curer callstone", Kind::MistCurer);
    204 CALL_BLOOM_DYER call("Bloom dyer callstone", Kind::BloomDyer);
    205 CALL_HEARTH_BINDER call("Hearth binder callstone", Kind::HearthBinder);
    206 CALL_ASHWADER call("Ashwader callstone", Kind::Ashwader);
    207 CALL_SLAG_RAM call("Slag ram callstone", Kind::SlagRam);
    208 CALL_SHARDSHELL call("Shardshell callstone", Kind::Shardshell);
    209 CALL_CINDERMITE call("Cindermite callstone", Kind::Cindermite);
    210 CRATE pictured(block_item("Hex crate", blocks::CRATE), sp::drawn(&sp::CRATE, sp::CRATE_PAL));
    211 COFFER pictured(block_item("Iron coffer", blocks::COFFER), sp::drawn(&sp::COFFER, sp::COFFER_PAL));
    212 LADDER pictured(block_item("Hex ladder", blocks::LADDER), sp::drawn(&sp::LADDER, &[]));
    213 ROPE pictured(block_item("Climb rope", blocks::ROPE), sp::drawn(&sp::ROPE, sp::ROPE_PAL));
    214 PLANK_SLAB block_item("Plank slab", blocks::PLANK_SLAB);
    215 STONE_SLAB block_item("Stone slab", blocks::STONE_SLAB);
    216 BRICK_SLAB block_item("Brick slab", blocks::BRICK_SLAB);
    217 PLANK_STEP block_item("Plank step", blocks::PLANK_STEP);
    218 STONE_STEP block_item("Stone step", blocks::STONE_STEP);
    219 BRICK_STEP block_item("Brick step", blocks::BRICK_STEP);
    220 RAFT pictured(grouped(Group::Tools, ItemDef { name: "Hex raft", max_stack: 1, model: Model::Raft(WOOD_COLOUR), ..PLAIN }), sp::sprite(&sp::RAFT, sp::RAFT_PAL, WOOD_COLOUR));
    221 HATCH pictured(block_item("Hex hatch", blocks::HATCH), sp::drawn(&sp::HATCH, sp::HATCH_PAL));
    222 MARKER pictured(block_item("Marker post", blocks::MARKER), sp::drawn(&sp::MARKER, sp::MARKER_PAL));
    223 GOLD_DYE ItemDef { sprite: Some(sp::sprite(&sp::DYE, sp::BOWL_PAL, blocks::MARKER_COLORS[1])), name: "Gold dye", dye: Some(1), model: Model::Seed(blocks::MARKER_COLORS[1]), ..PLAIN };
    224 SKY_DYE ItemDef { sprite: Some(sp::sprite(&sp::DYE, sp::BOWL_PAL, blocks::MARKER_COLORS[2])), name: "Sky dye", dye: Some(2), model: Model::Seed(blocks::MARKER_COLORS[2]), ..PLAIN };
    225 ROSE_DYE ItemDef { sprite: Some(sp::sprite(&sp::DYE, sp::BOWL_PAL, blocks::MARKER_COLORS[3])), name: "Rose dye", dye: Some(3), model: Model::Seed(blocks::MARKER_COLORS[3]), ..PLAIN };
    226 MINT_DYE ItemDef { sprite: Some(sp::sprite(&sp::DYE, sp::BOWL_PAL, blocks::MARKER_COLORS[4])), name: "Mint dye", dye: Some(4), model: Model::Seed(blocks::MARKER_COLORS[4]), ..PLAIN };
    227 EMBER_DYE ItemDef { sprite: Some(sp::sprite(&sp::DYE, sp::BOWL_PAL, blocks::MARKER_COLORS[5])), name: "Ember dye", dye: Some(5), model: Model::Seed(blocks::MARKER_COLORS[5]), ..PLAIN };
    228 WIRE signal("Signal wire", blocks::WIRE, &sp::WIRE);
    229 LEVER signal("Lever", blocks::LEVER, &sp::LEVER);
    230 BUTTON signal("Push button", blocks::BUTTON, &sp::BUTTON);
    231 PLATE signal("Pressure plate", blocks::PLATE, &sp::PLATE);
    232 SENSOR signal("Light sensor", blocks::SENSOR, &sp::SENSOR);
    233 SIGNAL_TORCH signal("Signal torch", blocks::SIGNAL_TORCH, &sp::SIGNAL_TORCH);
    234 REPEATER signal("Repeater", blocks::REPEATER, &sp::REPEATER);
    235 SIGNAL_LAMP signal("Signal lamp", blocks::SIGNAL_LAMP, &sp::SIGNAL_LAMP);
    236 PUSHER signal("Pusher", blocks::PUSHER, &sp::PUSHER);
    237 PULLER signal("Puller", blocks::PULLER, &sp::PULLER);
    238 DROPPER signal("Dropper", blocks::DROPPER, &sp::DROPPER);
    239 CHIME signal("Chime", blocks::CHIME, &sp::CHIME);
    240 SIGN pictured(block_item("Sign", blocks::SIGN), sp::drawn(&sp::SIGN, sp::SIGNAL_PAL));
    241 FACET_BENCH pictured(block_item("Facet bench", blocks::FACET_BENCH), sp::drawn(&sp::FACET_BENCH, sp::FACET_PAL));
    242 STAR_GRIT ItemDef { name: "Star grit", sprite: Some(sp::tinted(&sp::CRYSTALS,[0.80,0.48,1.])), model: Model::Gem([0.80,0.48,1.]), ..PLAIN };
    243 PLACE_NEST builder(Group::Creatures, block_item("Creature nest", blocks::NEST));
    244 CALL_DOG call("Dog callstone", Kind::Dog);
    245 CALL_CAT call("Cat callstone", Kind::Cat);
    246 NAME_TAG grouped(Group::Creatures, ItemDef { name: "Name tag", fitting: Some(Fitting::NameTag), sprite: Some(sp::drawn(&sp::NAME_TAG, sp::TACK_PAL)), model: Model::Chunk([0.86,0.76,0.56]), max_stack: 16, ..PLAIN });
    247 LEAD grouped(Group::Creatures, ItemDef { name: "Lead", fitting: Some(Fitting::Lead), sprite: Some(sp::drawn(&sp::LEAD, sp::TACK_PAL)), model: Model::Sling([0.69,0.34,0.23]), max_stack: 16, ..PLAIN });
    248 CALL_HORSE call("Horse callstone", Kind::Horse);
    249 SADDLE grouped(Group::Creatures, ItemDef { name: "Saddle", fitting: Some(Fitting::Saddle), sprite: Some(sp::drawn(&sp::SADDLE, sp::TACK_PAL)), model: Model::Chunk([0.57,0.3,0.13]), max_stack: 1, ..PLAIN });
    250 BAGS grouped(Group::Creatures, ItemDef { name: "Saddlebags", fitting: Some(Fitting::Bags), sprite: Some(sp::drawn(&sp::BAGS, sp::TACK_PAL)), model: Model::Chunk(LEATHER_COLOUR), max_stack: 1, ..PLAIN });
    251 SHIELD ItemDef { name: "Shield", off_hand: true, shield: true, durability: 320, max_stack: 1,
        sprite: Some(sp::drawn(&sp::SHIELD, sp::TACK_PAL)), model: Model::Chunk(WOOD_COLOUR), ..PLAIN };
    252 BOW ItemDef { name: "Bow", bow: true, draw: 1.1, durability: 220, max_stack: 1,
        sprite: Some(sp::drawn(&sp::BOW, sp::TACK_PAL)), model: Model::Sling(WOOD_COLOUR), ..PLAIN };
    253 ARROW arrow("Arrow", Shot::Arrow, IRON_COLOUR);
    254 CINDER_ARROW arrow("Cinder arrow", Shot::FireArrow, [1., 0.32, 0.06]);
    255 GLIMMER_ARROW arrow("Glimmer arrow", Shot::GlowArrow, [0.18, 0.94, 1.]);
    256 TUNE_BOX signal("Tune box", blocks::TUNE_BOX, &sp::TUNE_BOX);
    257 REED_PAPER ItemDef {
        name: "Reed paper",
        model: Model::Chunk([0.88, 0.82, 0.66]),
        sprite: Some(sp::drawn(&sp::PAPER, sp::PAPER_PAL)),
        ..PLAIN
    };
    258 CHART ItemDef {
        name: "Waychart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(0),
        model: Model::Chunk([0.84, 0.76, 0.56]),
        sprite: Some(sp::sprite(&sp::CHART, sp::CHART_PAL, [0.80, 0.64, 0.36])),
        ..PLAIN
    };
    259 WIDE_CHART ItemDef {
        name: "Wide chart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(1),
        model: Model::Chunk([0.78, 0.72, 0.56]),
        sprite: Some(sp::sprite(&sp::CHART, sp::CHART_PAL, [0.42, 0.74, 0.88])),
        ..PLAIN
    };
    260 FAR_CHART ItemDef {
        name: "Far chart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(2),
        model: Model::Chunk([0.76, 0.68, 0.58]),
        sprite: Some(sp::sprite(&sp::CHART, sp::CHART_PAL, [0.86, 0.52, 0.90])),
        ..PLAIN
    };
    // Hollowheart and the heart gates
    261 CHALKSTONE grouped(Group::Realm, block_item("Chalkstone", blocks::CHALKSTONE));
    262 CHALK_BRICK grouped(Group::Realm, block_item("Chalk brick", blocks::CHALK_BRICK));
    263 CHIMESTONE grouped(Group::Realm, block_item("Chimestone", blocks::CHIMESTONE));
    264 VEILGLASS grouped(Group::Realm, block_item("Veilglass", blocks::VEILGLASS));
    265 SKYQUILL grouped(Group::Realm, ItemDef { sprite: Some(sp::tinted(&sp::QUILL, QUILL_COLOUR)), name: "Skyquill", model: Model::Gem(QUILL_COLOUR), ..PLAIN });
    // a cinder held to the kindled hearth
    266 HEARTH_EMBER grouped(Group::Realm, ItemDef { sprite: Some(sp::drawn(&sp::HEARTH_EMBER, sp::HEARTH_EMBER_PAL)), name: "Hearth ember", model: Model::Gem([1.0, 0.62, 0.20]), max_stack: 16, ..PLAIN });
    // set into a socket of a heart gate, or into the heart altar
    267 HEARTKEY grouped(Group::Realm, ItemDef { sprite: Some(sp::sprite(&sp::KEY, sp::KEY_PAL, KEY_COLOUR)), name: "Heartkey", model: Model::Ingot(KEY_COLOUR), max_stack: 8, ..PLAIN });
    268 HEARTSEEKER grouped(Group::Realm, ItemDef { sprite: Some(sp::sprite(&sp::SEEKER, sp::SEEKER_PAL, KEY_COLOUR)), name: "Heartseeker", model: Model::Gem([0.98, 0.86, 0.50]), max_stack: 1, seeks: true, ..PLAIN });
    // the Heartkeeper's gift: worn in place of a cuirass, it glides
    269 SAILWING ItemDef { sprite: Some(sp::tinted(&sp::SAILWING, SAIL_COLOUR)), glides: true, ..grouped(Group::Realm, armour("Sailwing", Body, SAIL_COLOUR, looks::SAIL_WORN, 2., 900)) };
    270 VEIL_SILK grouped(Group::Realm, ItemDef { sprite: Some(sp::tinted(&sp::SPOOL, [0.80, 0.72, 0.98])), name: "Veil silk", model: Model::Chunk([0.80, 0.72, 0.98]), ..PLAIN });
    271 KEEPER_TROPHY pictured(grouped(Group::Realm, block_item("Keeper's crown", blocks::KEEPER_TROPHY)), sp::sprite(&sp::CROWN, sp::CROWN_PAL, KEY_COLOUR));
    272 QUILL_LAMP grouped(Group::Realm, block_item("Quill lamp", blocks::QUILL_LAMP));
    273 PLACE_LUMEN_MOSS builder(Group::Realm, block_item("Lumen moss", blocks::LUMEN_MOSS));
    274 PLACE_LANTERN_BULB pictured(builder(Group::Realm, block_item("Lantern bulb", blocks::LANTERN_BULB)), sp::drawn(&sp::GLOWBULB, sp::GLOWBULB_PAL));
    275 PLACE_SKYQUILL_ORE builder(Group::Realm, block_item("Skyquill ore", blocks::SKYQUILL_ORE));
    276 PLACE_GATE_STONE builder(Group::Realm, block_item("Gate stone", blocks::GATE_STONE));
    277 PLACE_GATE_SOCKET builder(Group::Realm, block_item("Empty socket", blocks::GATE_SOCKET));
    278 PLACE_GATE_LIGHT pictured(builder(Group::Realm, block_item("Gate light", blocks::GATE_LIGHT)), sp::sprite(&sp::GATE_LIGHT, sp::LIGHT_PAL, blocks::GATE_GLOW));
    279 PLACE_HOME_LIGHT pictured(builder(Group::Realm, block_item("Homeward light", blocks::HOME_LIGHT)), sp::tinted(&sp::GLOW, blocks::HOME_GLOW));
    280 PLACE_TETHER_STONE builder(Group::Realm, block_item("Tether stone", blocks::TETHER_STONE));
    281 PLACE_HEART_ALTAR builder(Group::Realm, block_item("Heart altar", blocks::HEART_ALTAR));
    282 CALL_VEILBACK call("Veilback callstone", Kind::Veilback);
    283 CALL_HUSHHOUND call("Hushhound callstone", Kind::Hushhound);
    284 PLACE_GATE_SOCKET_SET builder(Group::Realm, block_item("Set socket", blocks::GATE_SOCKET_SET));
    285 PLACE_HEART_ALTAR_SET builder(Group::Realm, block_item("Set heart altar", blocks::HEART_ALTAR_SET));
    286 PLACE_TETHER_SPENT builder(Group::Realm, block_item("Spent tether stone", blocks::TETHER_SPENT));
    287 FLASK_EMPTY tonics::flask("Glass flask", [0.82, 0.90, 0.95], 0, None);
    288 WATER_FLASK tonics::flask("Water flask", [0.18, 0.32, 0.86], 0, None);
    289 STEEPER block_item("Steeper", blocks::STEEPER);
    // 290..362 are the six forms of each brew in tonics.rs.
    362 BOOK ItemDef { name: "Book", max_stack: 1, sprite: Some(sp::tinted(&sp::BOOK, [0.59, 0.22, 0.12])), model: Model::Ingot([0.59, 0.22, 0.12]), ..PLAIN };
    363 QUILL ItemDef { name: "Ink quill", sprite: Some(sp::tinted(&sp::QUILL, [0.32, 0.28, 0.47])), model: Model::Stick, ..PLAIN };
    364 INK ItemDef { name: "Black dye", sprite: Some(sp::sprite(&sp::DYE, sp::BOWL_PAL, [0.15, 0.12, 0.19])), model: Model::Chunk([0.16, 0.13, 0.22]), ..PLAIN };
    365 SHELF block_item("Bookshelf", blocks::SHELF);
    366 READING_STAND block_item("Reading stand", blocks::READING_STAND);
    367 DEW_SALT grouped(Group::Realm, ItemDef { name: "Dew salt", sprite: Some(sp::tinted(&sp::CRYSTALS,[0.42,0.97,0.69])), model: Model::Gem([0.42,0.97,0.69]), ..PLAIN });
    368 LENS_DUST grouped(Group::Realm, ItemDef { name: "Lens dust", sprite: Some(sp::tinted(&sp::CRYSTALS,[1.,0.47,0.61])), model: Model::Gem([1.,0.47,0.61]), ..PLAIN });
    369 CALL_BELLCRAB call("Bellcrab callstone", Kind::Bellcrab);
    // Sea biomes, flora, coral and diving gear
    370 KELP pictured(block_item("Kelp", blocks::KELP), sp::drawn(&sp::KELP, sp::KELP_PAL));
    371 DRIED_KELP ItemDef { name: "Dried kelp", nutrition: 14, model: Model::Chunk([0.22, 0.36, 0.18]), sprite: Some(sp::drawn(&sp::DRIED_KELP, sp::DRIED_KELP_PAL)), ..PLAIN };
    372 KELP_BUNDLE block_item("Kelp bundle", blocks::KELP_BUNDLE);
    373 CORAL_ROSE block_item("Rose coral", blocks::CORAL_ROSE);
    374 CORAL_AMBER block_item("Amber coral", blocks::CORAL_AMBER);
    375 CORAL_TEAL block_item("Teal coral", blocks::CORAL_TEAL);
    376 CORAL_DEAD block_item("Grey coral", blocks::CORAL_DEAD);
    377 CORAL_BRICK block_item("Coral brick", blocks::CORAL_BRICK);
    378 ABYSS_STONE block_item("Abyssal shale", blocks::ABYSS_STONE);
    379 BRINE_BULB pictured(block_item("Brine bulb", blocks::BRINE_BULB), sp::drawn(&sp::BRINE_BULB, sp::BRINE_BULB_PAL));
    380 SEA_LAMP block_item("Sea lamp", blocks::SEA_LAMP);
    381 SEA_SPONGE block_item("Sea sponge", blocks::SEA_SPONGE);
    382 WET_SPONGE block_item("Wet sponge", blocks::WET_SPONGE);
    383 DIVING_HELM ItemDef {
        name: "Diving helm",
        max_stack: 1,
        durability: 240,
        model: Model::Armour(Head, [0.78, 0.50, 0.24]),
        sprite: Some(sp::drawn(&sp::DIVING_HELM, sp::DIVING_HELM_PAL)),
        wear: Some(Wear { slot: Head, defence: 2.5, look: looks::DIVING_WORN, breath: 1.0 }),
        ..PLAIN
    };
    384 PLACE_BRINE_VENT builder(Group::Blocks, block_item("Brine vent", blocks::BRINE_VENT));
    385 PLACE_SEA_GRASS pictured(builder(Group::Blocks, block_item("Sea grass", blocks::SEA_GRASS)), sp::drawn(&sp::SEA_GRASS, sp::SEA_GRASS_PAL));
    386 TURTLE_EGG pictured(block_item("Turtle eggs", blocks::TURTLE_EGG), sp::drawn(&sp::TURTLE_EGG, sp::TURTLE_EGG_PAL));
    387 INK_SAC ItemDef { name: "Ink sac", model: Model::Chunk([0.18, 0.12, 0.28]), sprite: Some(sp::drawn(&sp::INK_SAC, sp::INK_SAC_PAL)), ..PLAIN };
    388 CALL_SHOAL_FIN call("Shoal fin callstone", Kind::ShoalFin);
    389 CALL_INK_SQUID call("Ink squid callstone", Kind::InkSquid);
    390 CALL_SAND_TURTLE call("Sand turtle callstone", Kind::SandTurtle);
    391 CALL_TIDE_RUNNER call("Tide runner callstone", Kind::TideRunner);
    392 CALL_TRENCH_MAW call("Trench maw callstone", Kind::TrenchMaw);
    393 LIGHTNING_ROD pictured(grouped(Group::Signals, block_item("Lightning rod", blocks::LIGHTNING_ROD)), sp::drawn(&sp::LIGHTNING_ROD, sp::SIGNAL_PAL));
    394 PLACE_SPARK_FIRE pictured(builder(Group::Blocks, block_item("Storm fire", blocks::SPARK_FIRE)), sp::drawn(&sp::SPARK_FIRE, sp::SIGNAL_PAL));
    395 TRACK_RAIL pictured(grouped(Group::Signals, block_item("Track rail", blocks::TRACK_RAIL)), sp::drawn(&sp::TRACK_RAIL, sp::SIGNAL_PAL));
    396 POWERED_RAIL pictured(grouped(Group::Signals, block_item("Powered rail", blocks::POWERED_RAIL)), sp::drawn(&sp::POWERED_RAIL, sp::SIGNAL_PAL));
    397 DETECTOR_RAIL pictured(grouped(Group::Signals, block_item("Detector rail", blocks::DETECTOR_RAIL)), sp::drawn(&sp::DETECTOR_RAIL, sp::SIGNAL_PAL));
    398 RIDE_CART pictured(grouped(Group::Signals, ItemDef { name: "Mine cart", max_stack: 1, model: Model::Ingot(IRON_COLOUR), ..PLAIN }), sp::drawn(&sp::RIDE_CART, sp::SIGNAL_PAL));
    399 CRATE_CART pictured(grouped(Group::Signals, ItemDef { name: "Crate cart", max_stack: 1, model: Model::Ingot(WOOD_COLOUR), ..PLAIN }), sp::drawn(&sp::CRATE_CART, sp::SIGNAL_PAL));
    400 FUEL_CART pictured(grouped(Group::Signals, ItemDef { name: "Push cart", max_stack: 1, model: Model::Ingot(STONE_COLOUR), ..PLAIN }), sp::drawn(&sp::FUEL_CART, sp::SIGNAL_PAL));
    401 SEARED_FISH ItemDef { sprite: Some(sp::drawn(&sp::SEARED_FISH, sp::SEARED_PAL)), name: "Seared fish", nutrition: 30, model: Model::Chunk([0.75, 0.47, 0.22]), ..PLAIN };
    402 HONEYCOMB bees::HONEYCOMB;
    403 PLACE_WILD_HIVE bees::PLACE_WILD_HIVE;
    404 CALL_BEE bees::CALL_BEE;
    405 HONEY bees::HONEY;
    406 SMOKE_POT bees::SMOKE_POT;
    407 HIVE_BOX bees::HIVE_BOX;
    408 HONEY_BLOCK bees::HONEY_BLOCK;
    409 HEX_FRAME display::HEX_FRAME;
    410 GEAR_STAND display::GEAR_STAND;
    411 BLOOM_POT display::BLOOM_POT;
    412 COMPOST_BIN pictured(block_item("Compost bin", blocks::COMPOST_BIN), sp::drawn(&sp::COMPOST_BIN, sp::COMPOST_BIN_PAL));
    413 CALL_FLASK_STEEPER call("Flask steeper callstone", Kind::FlaskSteeper);
    414 CALL_MURKBREWER call("Murkbrewer callstone", Kind::Murkbrewer);
    415 FUNNEL signal("Funnel", blocks::FUNNEL, &sp::FUNNEL);
    416 READER signal("Signal reader", blocks::READER, &sp::READER);
    417 WATCHER signal("Block watcher", blocks::WATCHER, &sp::WATCHER);
    418 COURT_BELL pictured(grouped(Group::Folk, block_item("Court bell", blocks::COURT_BELL)), sp::drawn(&sp::COURT_BELL, sp::SIGNAL_PAL));
    419 RAID_BANNER pictured(grouped(Group::Folk, ItemDef { name: "Raid banner", max_stack: 1, model: Model::Chunk([0.82, 0.16, 0.14]), ..PLAIN }), sp::drawn(&sp::RAID_BANNER, sp::SIGNAL_PAL));
    420 CALL_HEXREAVER call("Hexreaver callstone", Kind::Hexreaver);
    421 CALL_SLINGRAIDER call("Slingraider callstone", Kind::Slingraider);
    422 CALL_RAID_CAPTAIN call("Raid captain callstone", Kind::RaidCaptain);
    423 HEARTSPIRE pictured(grouped(Group::Realm, block_item("Heartspire", blocks::HEARTSPIRE)), sp::drawn(&sp::HEARTSPIRE, sp::HEARTSPIRE_PAL));
    424 COPPER_BLOCK pictured(block_item("Copper block", blocks::COPPER_BLOCK), sp::tinted(&sp::METAL_BLOCK, COPPER_COLOUR));
    425 IRON_BLOCK pictured(block_item("Iron block", blocks::IRON_BLOCK), sp::tinted(&sp::METAL_BLOCK, IRON_COLOUR));
    426 MENDING_BENCH pictured(block_item("Mending bench", blocks::MENDING_BENCH), sp::drawn(&sp::MENDING_BENCH, sp::MENDING_PAL));
    427 GOLD_TINTGLASS decor::dyed("Gold tintglass", blocks::GOLD_TINTGLASS, &sp::TINTGLASS, 0);
    428 SKY_TINTGLASS decor::dyed("Sky tintglass", blocks::SKY_TINTGLASS, &sp::TINTGLASS, 1);
    429 ROSE_TINTGLASS decor::dyed("Rose tintglass", blocks::ROSE_TINTGLASS, &sp::TINTGLASS, 2);
    430 MINT_TINTGLASS decor::dyed("Mint tintglass", blocks::MINT_TINTGLASS, &sp::TINTGLASS, 3);
    431 EMBER_TINTGLASS decor::dyed("Ember tintglass", blocks::EMBER_TINTGLASS, &sp::TINTGLASS, 4);
    432 BLACK_TINTGLASS decor::dyed("Black tintglass", blocks::BLACK_TINTGLASS, &sp::TINTGLASS, 5);
    433 SHEERPANE decor::SHEERPANE;
    434 GOLD_SHEERPANE decor::dyed("Gold sheerpane", blocks::GOLD_SHEERPANE, &sp::SHEERPANE, 0);
    435 SKY_SHEERPANE decor::dyed("Sky sheerpane", blocks::SKY_SHEERPANE, &sp::SHEERPANE, 1);
    436 ROSE_SHEERPANE decor::dyed("Rose sheerpane", blocks::ROSE_SHEERPANE, &sp::SHEERPANE, 2);
    437 MINT_SHEERPANE decor::dyed("Mint sheerpane", blocks::MINT_SHEERPANE, &sp::SHEERPANE, 3);
    438 EMBER_SHEERPANE decor::dyed("Ember sheerpane", blocks::EMBER_SHEERPANE, &sp::SHEERPANE, 4);
    439 BLACK_SHEERPANE decor::dyed("Black sheerpane", blocks::BLACK_SHEERPANE, &sp::SHEERPANE, 5);
    440 GOLD_SILTMIX decor::dyed("Gold siltmix", blocks::GOLD_SILTMIX, &sp::SILTMIX, 0);
    441 SKY_SILTMIX decor::dyed("Sky siltmix", blocks::SKY_SILTMIX, &sp::SILTMIX, 1);
    442 ROSE_SILTMIX decor::dyed("Rose siltmix", blocks::ROSE_SILTMIX, &sp::SILTMIX, 2);
    443 MINT_SILTMIX decor::dyed("Mint siltmix", blocks::MINT_SILTMIX, &sp::SILTMIX, 3);
    444 EMBER_SILTMIX decor::dyed("Ember siltmix", blocks::EMBER_SILTMIX, &sp::SILTMIX, 4);
    445 BLACK_SILTMIX decor::dyed("Black siltmix", blocks::BLACK_SILTMIX, &sp::SILTMIX, 5);
    446 GOLD_SETSTONE block_item("Gold setstone", blocks::GOLD_SETSTONE);
    447 SKY_SETSTONE block_item("Sky setstone", blocks::SKY_SETSTONE);
    448 ROSE_SETSTONE block_item("Rose setstone", blocks::ROSE_SETSTONE);
    449 MINT_SETSTONE block_item("Mint setstone", blocks::MINT_SETSTONE);
    450 EMBER_SETSTONE block_item("Ember setstone", blocks::EMBER_SETSTONE);
    451 BLACK_SETSTONE block_item("Black setstone", blocks::BLACK_SETSTONE);
    452 GOLD_FLOORWEAVE decor::dyed("Gold floorweave", blocks::GOLD_FLOORWEAVE, &sp::FLOORWEAVE, 0);
    453 SKY_FLOORWEAVE decor::dyed("Sky floorweave", blocks::SKY_FLOORWEAVE, &sp::FLOORWEAVE, 1);
    454 ROSE_FLOORWEAVE decor::dyed("Rose floorweave", blocks::ROSE_FLOORWEAVE, &sp::FLOORWEAVE, 2);
    455 MINT_FLOORWEAVE decor::dyed("Mint floorweave", blocks::MINT_FLOORWEAVE, &sp::FLOORWEAVE, 3);
    456 EMBER_FLOORWEAVE decor::dyed("Ember floorweave", blocks::EMBER_FLOORWEAVE, &sp::FLOORWEAVE, 4);
    457 BLACK_FLOORWEAVE decor::dyed("Black floorweave", blocks::BLACK_FLOORWEAVE, &sp::FLOORWEAVE, 5);
    458 GOLD_BED decor::dyed("Gold bed", blocks::GOLD_BED, &sp::DYED_BED, 0);
    459 SKY_BED decor::dyed("Sky bed", blocks::SKY_BED, &sp::DYED_BED, 1);
    460 ROSE_BED decor::dyed("Rose bed", blocks::ROSE_BED, &sp::DYED_BED, 2);
    461 MINT_BED decor::dyed("Mint bed", blocks::MINT_BED, &sp::DYED_BED, 3);
    462 EMBER_BED decor::dyed("Ember bed", blocks::EMBER_BED, &sp::DYED_BED, 4);
    463 BLACK_BED decor::dyed("Black bed", blocks::BLACK_BED, &sp::DYED_BED, 5);
    464 COMBWICK decor::COMBWICK;
    465 HANGCHAIN decor::HANGCHAIN;
    466 RIGPOLE rig::RIGPOLE;
    467 RIGPLANK rig::RIGPLANK;
    468 HEXCANVAS rig::HEXCANVAS;
    469 FIRERING rig::FIRERING;
    470 SHEAF_BALE block_item("Sheaf bale", blocks::SHEAF_BALE);
    471 FARGLASS handy::FARGLASS;
    472 DAYWHEEL handy::DAYWHEEL;
    473 HOMENEEDLE handy::HOMENEEDLE;
    474 CARRYSACK handy::CARRYSACK;
    475 HAUL_CRATE handy::HAUL_CRATE;
    476 KINCHEST handy::KINCHEST;
    477 CALL_WAYFARER call("Wayfarer callstone", Kind::Wayfarer);
    478 CALL_HAULHORN call("Haulhorn callstone", Kind::Haulhorn);
    479 QUAKESTONE quake::QUAKESTONE;
    480 QUAKE_TUSK quake::QUAKE_TUSK;
    481 QUAKEPICK quake::QUAKEPICK;
    482 PLACE_QUAKESTONE_LIT quake::PLACE_QUAKESTONE_LIT;
    483 RAINMOSS block_item("Rainmoss", blocks::RAINMOSS);
    484 LANTERN_VINE builder(Group::Farm, pictured(block_item("Lantern vine", blocks::LANTERN_VINE), sp::caverns::LANTERN_VINE));
    485 LIME_SHELF block_item("Lime shelf", blocks::LIME_SHELF);
    486 ROOF_FANG pictured(block_item("Roof fang", blocks::ROOF_FANG), sp::caverns::ROOF_FANG);
    487 FLOOR_FANG pictured(block_item("Floor fang", blocks::FLOOR_FANG), sp::caverns::FLOOR_FANG);
    488 CHOIR_SEED block_item("Choir seed", blocks::CHOIR_SEED);
    489 CHOIR_CRYSTAL pictured(block_item("Choir crystal", blocks::CHOIR_CRYSTAL), sp::caverns::CHOIR_CRYSTAL);
    490 HUSH_FELT block_item("Hush felt", blocks::HUSH_FELT);
    491 HUSH_FROND pictured(block_item("Hush frond", blocks::HUSH_FROND), sp::caverns::HUSH_FROND);
    492 POOLSKIP_PAIL ItemDef { name: "Poolskip pail", max_stack: 1, model: Model::Ingot(COPPER_COLOUR), sprite: Some(sp::caverns::PAIL), ..PLAIN };
    493 CALL_POOLSKIP call("Poolskip callstone", Kind::Poolskip);
    494 CALL_LIMECRAWLER call("Limecrawler callstone", Kind::Limecrawler);
    495 CALL_CHIMEWING call("Chimewing callstone", Kind::Chimewing);
    496 CALL_STILLJAW call("Stilljaw callstone", Kind::Stilljaw);
    497 CALL_VEILHOOK call("Veilhook callstone", Kind::Veilhook);
    498 CALL_CRAGCLASP call("Cragclasp callstone", Kind::Cragclasp);
    499 CALL_SANDFIN call("Sandfin callstone", Kind::Sandfin);
    500 CALL_PITMOTE call("Pitmote callstone", Kind::Pitmote);
    501 CALL_FOLDBAT call("Foldbat callstone", Kind::Foldbat);
    502 CALL_REEDFROG call("Reedfrog callstone", Kind::Reedfrog);
    503 CALL_WICKFLY call("Wickfly callstone", Kind::Wickfly);
    504 CALL_PETALWING call("Petalwing callstone", Kind::Petalwing);
    505 NIGHT_PLUME wildlife::drawn_part("Night plume", sp::wild::NIGHT_PLUME, [0.6,0.4,1.]);
    506 CLASP_THREAD wildlife::part("Clasp thread", &sp::SPOOL, [0.73,0.86,0.74]);
    507 OCHRE_SCALE wildlife::part("Ochre scale", &sp::SCALE, [1.,0.56,0.19]);
    508 PIT_TOOTH wildlife::part("Pit tooth", &sp::TOOTH, [0.97,0.9,0.68]);
    509 FOLD_HIDE wildlife::part("Fold hide", &sp::HIDE, [0.4,0.29,0.42]);
    510 REED_JELLY wildlife::drawn_part("Reed jelly", sp::wild::REED_JELLY, [0.46,0.92,0.33]);
    511 WICK_DROP wildlife::drawn_part("Wick drop", sp::wild::WICK_DROP, [1.,0.89,0.17]);
    512 PETAL_DUST wildlife::drawn_part("Petal dust", sp::wild::PETAL_DUST, [0.99,0.36,0.67]);
    513 PITSTONE builder(Group::Blocks, block_item("Pitstone", blocks::PITSTONE));
    514 SKY_TUBE festival::TUBE;
    515 GOLD_RING festival::charge("Gold ring charge", 0, false);
    516 GOLD_BLOOM festival::charge("Gold bloom charge", 0, true);
    517 SKY_RING festival::charge("Sky ring charge", 1, false);
    518 SKY_BLOOM festival::charge("Sky bloom charge", 1, true);
    519 ROSE_RING festival::charge("Rose ring charge", 2, false);
    520 ROSE_BLOOM festival::charge("Rose bloom charge", 2, true);
    521 MINT_RING festival::charge("Mint ring charge", 3, false);
    522 MINT_BLOOM festival::charge("Mint bloom charge", 3, true);
    523 EMBER_RING festival::charge("Ember ring charge", 4, false);
    524 EMBER_BLOOM festival::charge("Ember bloom charge", 4, true);
    525 BLACK_RING festival::charge("Black ring charge", 5, false);
    526 BLACK_BLOOM festival::charge("Black bloom charge", 5, true);
    527 WAKER_HEAD pictured(grouped(Group::Blocks, block_item("Waker mask", blocks::WAKER_HEAD)), sp::drawn(&sp::WAKER_MASK, sp::WAKER_PAL));
    528 CALL_IRON_WARDEN call("Iron warden callstone", Kind::IronWarden);
    529 CALL_DRIFTLING call("Driftling callstone", Kind::Driftling);
    530 TREASURE_CHART ItemDef {
        name: "Treasure chart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(0),
        model: Model::Chunk([0.84, 0.76, 0.56]),
        sprite: Some(sp::drawn(&sp::TREASURE_MAP, sp::CHART_PAL)),
        ..PLAIN
    };
    531 CINDERSLAG fireproof(grouped(Group::Realm, ItemDef {
        sprite: Some(sp::drawn(&sp::SLAG_SCRAP, sp::SLAG_PAL)),
        name: "Cinderslag",
        model: Model::Chunk(EMBER_COLOUR),
        ..PLAIN
    }));
    532 EMBERSTEEL_BAR fireproof(grouped(Group::Realm, ItemDef {
        sprite: Some(sp::sprite(&sp::EMBER_BAR, sp::EMBER_BAR_PAL, EMBER_COLOUR)),
        name: "Embersteel bar",
        model: Model::Ingot(EMBER_COLOUR),
        ..PLAIN
    }));
    533 TEMPER_BENCH pictured(block_item("Tempering bench", blocks::TEMPER_BENCH), sp::drawn(&sp::TEMPER_BENCH, sp::TEMPER_PAL));
    534 PLACE_SLAG_ORE builder(Group::Realm, block_item("Cinderslag vein", blocks::SLAG_ORE));
    535 EMBERSTEEL_PICK fireproof(grouped(Group::Tools, tool("Embersteel pick", Model::Pick(EMBER_COLOUR), ToolClass::Pick, 7, &[(ToolClass::Pick, 17.5), (ToolClass::Shovel, 4.5), (ToolClass::Axe, 3.5)], 8.5, 1600)));
    536 EMBERSTEEL_SHOVEL fireproof(grouped(Group::Tools, tool("Embersteel shovel", Model::Shovel(EMBER_COLOUR), ToolClass::Shovel, 7, &[(ToolClass::Shovel, 12.0)], 5.5, 1200)));
    537 EMBERSTEEL_AXE fireproof(grouped(Group::Tools, tool("Embersteel axe", Model::Axe(EMBER_COLOUR), ToolClass::Axe, 7, &[(ToolClass::Axe, 12.0)], 10.0, 1200)));
    538 EMBERSTEEL_HOE fireproof(grouped(Group::Tools, tool("Embersteel hoe", Model::Pick(EMBER_COLOUR), ToolClass::Hoe, 7, &[(ToolClass::Hoe, 3.5)], 3.5, 800)));
    539 EMBERSTEEL_SWORD fireproof(grouped(Group::Tools, sword("Embersteel sword", EMBER_COLOUR, 7, 18.0, 1600, 12.0)));
    540 EMBERSTEEL_HELM fireproof(grouped(Group::Armour, armour("Embersteel helm", Head, EMBER_COLOUR, looks::EMBER_WORN, 4.5, 650)));
    541 EMBERSTEEL_CUIRASS fireproof(grouped(Group::Armour, armour("Embersteel mantle", Body, EMBER_COLOUR, looks::EMBER_WORN, 14.0, 950)));
    542 EMBERSTEEL_GREAVES fireproof(grouped(Group::Armour, armour("Embersteel greaves", Legs, EMBER_COLOUR, looks::EMBER_WORN, 8.0, 650)));
    543 EMBERSTEEL_BOOTS fireproof(grouped(Group::Armour, armour("Embersteel boots", Feet, EMBER_COLOUR, looks::EMBER_WORN, 4.5, 650)));
    544 REEL_BOX pictured(grouped(Group::Signals, block_item("Reel box", blocks::REEL_BOX)), sp::reels::BOX_ICON);
    545 REEL_HORIZON reel("Horizon reel", 0, [0.94, 0.78, 0.38]);
    546 REEL_PLAINS reel("Sunlit plains reel", 1, [0.46, 0.82, 0.38]);
    547 REEL_STARLIGHT reel("Starlight drift reel", 2, [0.36, 0.52, 0.88]);
    548 REEL_HOLLOW reel("Hollow stone reel", 3, [0.48, 0.78, 0.86]);
    549 REEL_EMBER reel("Ember vault reel", 4, [0.96, 0.52, 0.18]);
    550 REEL_COURT reel("Lantern court reel", 5, [0.92, 0.76, 0.30]);
    551 REEL_HEARTLIGHT reel("Heartlight reel", 6, [0.92, 0.50, 0.80]);
    552 REEL_KEEPER reel("Keeper's round reel", 7, [0.84, 0.22, 0.30]);
    553 CRANK_BOW grouped(Group::Tools, ItemDef {
        name: "Crank bow",
        bow: true,
        draw: 1.85,
        durability: 320,
        max_stack: 1,
        sprite: Some(sp::drawn(&sp::CRANK_BOW, sp::CRANK_PAL)),
        model: Model::Sling(IRON_COLOUR),
        ..PLAIN
    });
    554 TIDE_SPEAR grouped(Group::Tools, ItemDef {
        name: "Tide spear",
        damage: 9.0,
        attack_cooldown: 0.45,
        knockback: 7.0,
        draw: 0.9,
        cast: Some(Shot::Spear),
        durability: 280,
        max_stack: 1,
        sprite: Some(sp::drawn(&sp::TIDE_SPEAR, sp::SPEAR_PAL)),
        model: Model::Sword([0.32, 0.80, 0.84]),
        ..PLAIN
    });
    555 GUIDE_BOOK ItemDef { name: "Guide book", max_stack: 1, sprite: Some(sp::tinted(&sp::BOOK, [0.18, 0.46, 0.40])), model: Model::Ingot([0.18, 0.46, 0.40]), ..PLAIN };
    556 PLACE_VAULT_SHUTTER pictured(builder(Group::Signals, block_item("Vault shutter", blocks::VAULT_SHUTTER)), sp::drawn(&sp::DOOR, sp::VAULT_DOOR_PAL));
}

const fn reel(name: &'static str, index: usize, colour: [f32; 3]) -> ItemDef {
    ItemDef {
        name,
        group: Some(Group::Signals),
        max_stack: 1,
        model: Model::Chunk(colour),
        sprite: Some(sp::reels::REEL_ICONS[index]),
        ..PLAIN
    }
}

/// Collectible music reels in exact piece-index order (`0..sound::music::PIECE_COUNT`).
pub const REELS: [Item; 8] = [
    REEL_HORIZON,
    REEL_PLAINS,
    REEL_STARLIGHT,
    REEL_HOLLOW,
    REEL_EMBER,
    REEL_COURT,
    REEL_HEARTLIGHT,
    REEL_KEEPER,
];

/// Piece index (`0..8`) for a music reel item, or `None` for any other item.
pub fn reel_piece(item: Item) -> Option<u8> {
    REELS.iter().position(|&r| r == item).map(|i| i as u8)
}

/// The collectible reel item for piece index `0..8`.
pub fn piece_reel(piece: u8) -> Option<Item> {
    REELS.get(piece as usize).copied()
}

mod goods;
pub use goods::*;
