//! The item table: everything that can be held in the inventory. Item ids
//! are separate from block ids; an item that can be placed names its block
//! in `places`. See `defs/mod.rs` for how to add an item.

use super::blocks::{self, Block, ToolClass};
use super::looks::{self, Material};
use super::shots::Shot;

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
}

/// How the inventory icon is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    /// a square in the placed block's icon colour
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
}

#[derive(Clone, Copy, Debug)]
pub struct ItemDef {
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
    pub icon: Icon,
    /// seconds to draw it fully when it is a launcher, 0 otherwise
    pub draw: f32,
    /// what it flies as when a launcher throws it
    pub ammo: Option<Shot>,
    /// where it is worn when it is armour
    pub wear: Option<Wear>,
}

const PLAIN: ItemDef = ItemDef {
    name: "",
    cast:None,compost:false,bucket:None, nutrition:0, returns:None,
    sows: None,
    places: None,
    tool: None,
    damage: 2.0,
    attack_cooldown: 0.30,
    knockback: 6.0,
    max_stack: 64,
    durability: 0,
    icon: Icon::Block,
    draw: 0.0,
    ammo: None,
    wear: None,
};

const fn block_item(name: &'static str, b: Block) -> ItemDef {
    ItemDef { name, places: Some(b), ..PLAIN }
}

const fn tool(name: &'static str, icon: Icon, class: ToolClass, tier: u8, speeds: &'static [(ToolClass, f32)], damage: f32, durability: u16) -> ItemDef {
    ItemDef { name, tool: Some(Tool { class, tier, speeds }), damage, max_stack: 1, durability, icon, ..PLAIN }
}

const fn sword(name: &'static str, colour: [f32; 3], tier: u8, damage: f32, durability: u16, knockback: f32) -> ItemDef {
    ItemDef {
        name,
        tool: Some(Tool { class: ToolClass::Sword, tier, speeds: &[] }),
        damage,
        attack_cooldown: 0.45,
        knockback,
        max_stack: 1,
        durability,
        icon: Icon::Sword(colour),
        ..PLAIN
    }
}

const fn armour(name: &'static str, slot: ArmourSlot, colour: [f32; 3], look: Material, defence: f32, durability: u16) -> ItemDef {
    ItemDef { name, max_stack: 1, durability, icon: Icon::Armour(slot, colour), wear: Some(Wear { slot, defence, look }), ..PLAIN }
}

/// Defines a constant per item and the `ITEMS` table in id order, like
/// `blocks!` in blocks.rs.
macro_rules! items {
    ($($id:literal $name:ident $def:expr;)*) => {
        $(pub const $name: Item = Item($id);)*
        pub static ITEMS: &[ItemDef] = &[$($def),*];
        const _: () = {
            let ids = [$($id),*];
            let mut i = 0;
            while i < ids.len() {
                assert!(ids[i] as usize == i, "item ids must be 0, 1, 2, ... in table order");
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
use ArmourSlot::{Body, Feet, Head, Legs};

items! {
    0 NOTHING ItemDef { name: "Empty hand", ..PLAIN };
    1 STONE block_item("Stone", blocks::STONE);
    2 DIRT block_item("Dirt", blocks::DIRT);
    3 SAND block_item("Sand", blocks::SAND);
    4 WATER block_item("Water", blocks::WATER);
    5 LOG block_item("Log", blocks::LOG);
    6 LEAVES block_item("Leaves", blocks::LEAVES);
    7 SNOW block_item("Snow", blocks::SNOW);
    8 PLANKS block_item("Planks", blocks::PLANKS);
    9 BRICK block_item("Brick", blocks::BRICK);
    10 LAMP block_item("Lamp", blocks::LAMP);
    11 LAVA block_item("Lava", blocks::LAVA);
    12 STICK ItemDef { name: "Stick", icon: Icon::Stick, ..PLAIN };
    13 WOOD_PICK tool("Wood pick", Icon::Pick(WOOD_COLOUR), ToolClass::Pick, 1, &[(ToolClass::Pick, 2.0)], 3.0, 60);
    14 STONE_PICK tool("Stone pick", Icon::Pick(STONE_COLOUR), ToolClass::Pick, 2, &[(ToolClass::Pick, 3.5)], 3.5, 130);
    15 GLIMMER_PICK tool("Glimmer pick", Icon::Pick(GLIMMER_COLOUR), ToolClass::Pick, 4, &[(ToolClass::Pick, 7.5), (ToolClass::Shovel, 1.5)], 5.0, 400);
    16 WOOD_SHOVEL tool("Wood shovel", Icon::Shovel(WOOD_COLOUR), ToolClass::Shovel, 1, &[(ToolClass::Shovel, 2.5)], 2.5, 60);
    17 GLIMMER ItemDef { name: "Glimmer", icon: Icon::Gem(GLIMMER_COLOUR), ..PLAIN };
    18 RAW_IRON ItemDef { name: "Raw iron", icon: Icon::Chunk([0.78, 0.56, 0.42]), ..PLAIN };
    19 IRON_BAR ItemDef { name: "Iron bar", icon: Icon::Ingot(IRON_COLOUR), ..PLAIN };
    20 IRON_PICK tool("Iron pick", Icon::Pick(IRON_COLOUR), ToolClass::Pick, 3, &[(ToolClass::Pick, 5.5)], 4.0, 250);
    21 STONE_SHOVEL tool("Stone shovel", Icon::Shovel(STONE_COLOUR), ToolClass::Shovel, 2, &[(ToolClass::Shovel, 4.0)], 3.0, 130);
    22 IRON_SHOVEL tool("Iron shovel", Icon::Shovel(IRON_COLOUR), ToolClass::Shovel, 3, &[(ToolClass::Shovel, 6.0)], 3.5, 250);
    23 GLIMMER_SHOVEL tool("Glimmer shovel", Icon::Shovel(GLIMMER_COLOUR), ToolClass::Shovel, 4, &[(ToolClass::Shovel, 8.0)], 4.0, 400);
    24 WOOD_AXE tool("Wood axe", Icon::Axe(WOOD_COLOUR), ToolClass::Axe, 1, &[(ToolClass::Axe, 2.5)], 4.0, 60);
    25 STONE_AXE tool("Stone axe", Icon::Axe(STONE_COLOUR), ToolClass::Axe, 2, &[(ToolClass::Axe, 4.0)], 5.0, 130);
    26 IRON_AXE tool("Iron axe", Icon::Axe(IRON_COLOUR), ToolClass::Axe, 3, &[(ToolClass::Axe, 6.0)], 6.0, 250);
    27 GLIMMER_AXE tool("Glimmer axe", Icon::Axe(GLIMMER_COLOUR), ToolClass::Axe, 4, &[(ToolClass::Axe, 8.0)], 7.0, 400);
    28 WOOD_SWORD sword("Wood sword", WOOD_COLOUR, 1, 5.0, 60, 8.0);
    29 STONE_SWORD sword("Stone sword", STONE_COLOUR, 2, 6.5, 130, 8.5);
    30 IRON_SWORD sword("Iron sword", IRON_COLOUR, 3, 8.0, 250, 9.0);
    31 GLIMMER_SWORD sword("Glimmer sword", GLIMMER_COLOUR, 4, 10.0, 400, 9.5);
    32 FURNACE block_item("Furnace", blocks::FURNACE);
    33 RAW_MEAT ItemDef { nutrition:7,  name: "Raw meat", icon: Icon::Chunk([0.92,0.28,0.26]), ..PLAIN };
    34 LEATHER ItemDef { name: "Leather", icon: Icon::Chunk([0.57,0.3,0.13]), ..PLAIN };
    35 WOOL ItemDef { name: "Wool", icon: Icon::Chunk([0.94,0.88,0.76]), ..PLAIN };
    36 FEATHER ItemDef { name: "Feather", icon: Icon::Chunk([0.86,0.94,1.]), ..PLAIN };
    37 PEAT ItemDef { name: "Peat", icon: Icon::Chunk([0.24,0.17,0.1]), ..PLAIN };
    38 SHARD ItemDef { name: "Shard", icon: Icon::Gem([0.6,0.95,1.]), ..PLAIN };
    39 SLING ItemDef { name: "Sling", icon: Icon::Sling([0.57,0.3,0.13]), draw: 0.8, max_stack: 1, durability: 150, ..PLAIN };
    40 SLING_STONE ItemDef { name: "Sling stone", icon: Icon::Chunk([0.6,0.6,0.63]), ammo: Some(Shot::SlingStone), ..PLAIN };
    41 CINDER ItemDef { name: "Cinder", icon: Icon::Gem([0.95,0.45,0.12]), ..PLAIN };
    42 CINDER_SHOT ItemDef { name: "Cinder shot", icon: Icon::Chunk([0.8,0.32,0.1]), ammo: Some(Shot::Cinder), ..PLAIN };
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
    55 BED block_item("Bed", blocks::BED);
    56 RED_SAND block_item("Ochre sand", blocks::RED_SAND);
    57 SANDSTONE block_item("Sandstone", blocks::SANDSTONE);
    58 BASALT block_item("Hex basalt", blocks::BASALT);
    59 CLAY_MUD block_item("Silt", blocks::CLAY_MUD);
    60 SEEDS ItemDef { sows: Some(blocks::GRAIN), name: "Wild seeds", icon: Icon::Seed([0.64, 0.76, 0.30]), ..PLAIN };
    61 SUNPETAL block_item("Sunpetal", blocks::SUNPETAL);
    62 SKYBELL block_item("Skybell", blocks::SKYBELL);
    63 REEDS block_item("Reeds", blocks::REEDS);
    64 PITCHCOAL ItemDef { name: "Pitchcoal", icon: Icon::Chunk([0.16, 0.16, 0.19]), ..PLAIN };
    65 RAW_COPPER ItemDef { name: "Raw copper", icon: Icon::Chunk([0.84, 0.46, 0.24]), ..PLAIN };
    66 COPPER_BAR ItemDef { name: "Copper bar", icon: Icon::Ingot(COPPER_COLOUR), ..PLAIN };
    67 COPPER_PICK tool("Copper pick", Icon::Pick(COPPER_COLOUR), ToolClass::Pick, 2, &[(ToolClass::Pick, 4.5)], 3.75, 190);
    68 COPPER_SHOVEL tool("Copper shovel", Icon::Shovel(COPPER_COLOUR), ToolClass::Shovel, 2, &[(ToolClass::Shovel, 5.0)], 3.25, 190);
    69 COPPER_AXE tool("Copper axe", Icon::Axe(COPPER_COLOUR), ToolClass::Axe, 2, &[(ToolClass::Axe, 5.0)], 5.5, 190);
    70 COPPER_SWORD sword("Copper sword", COPPER_COLOUR, 2, 7.25, 190, 8.75);
    71 CORESTONE ItemDef { name: "Corestone", icon: Icon::Gem(CORE_COLOUR), ..PLAIN };
    72 CORESTONE_PICK tool("Corestone pick", Icon::Pick(CORE_COLOUR), ToolClass::Pick, 5, &[(ToolClass::Pick, 11.0), (ToolClass::Shovel, 3.0), (ToolClass::Axe, 2.0)], 6.0, 750);
    73 CORESTONE_SWORD sword("Corestone sword", CORE_COLOUR, 5, 13.0, 750, 10.5);
    74 CORESTONE_CUIRASS armour("Corestone cuirass", Body, CORE_COLOUR, looks::CORE_WORN, 10., 500);
    75 WOOD_HOE tool("Wood hoe",Icon::Pick(WOOD_COLOUR),ToolClass::Hoe,1,&[(ToolClass::Hoe,2.)],2.,103);
    76 STONE_HOE tool("Stone hoe",Icon::Pick(STONE_COLOUR),ToolClass::Hoe,2,&[(ToolClass::Hoe,2.)],2.,151);
    77 COPPER_HOE tool("Copper hoe",Icon::Pick(COPPER_COLOUR),ToolClass::Hoe,2,&[(ToolClass::Hoe,2.)],2.,151);
    78 IRON_HOE tool("Iron hoe",Icon::Pick(IRON_COLOUR),ToolClass::Hoe,3,&[(ToolClass::Hoe,2.)],2.,199);
    79 GLIMMER_HOE tool("Glimmer hoe",Icon::Pick(GLIMMER_COLOUR),ToolClass::Hoe,4,&[(ToolClass::Hoe,2.)],2.,247);
    80 CORE_HOE tool("Core hoe",Icon::Pick(CORE_COLOUR),ToolClass::Hoe,5,&[(ToolClass::Hoe,2.)],2.,295);
    81 GRAIN ItemDef { nutrition:4, name:"Amber sheaf",icon:Icon::Chunk([0.98,0.72,0.13]),..PLAIN};
    82 ROOT ItemDef { nutrition:12, name:"Rose bulb",icon:Icon::Chunk([0.96,0.26,0.52]),..PLAIN};
    83 POD ItemDef { nutrition:9, name:"Pool pod",icon:Icon::Chunk([0.26,0.93,0.94]),..PLAIN};
    84 MELON ItemDef { nutrition:16, name:"Ember pear",icon:Icon::Chunk([1.,0.42,0.12]),..PLAIN};
    85 ROOT_SEED ItemDef {name:"Rose bulb seeds",icon:Icon::Seed([0.96,0.26,0.52]),sows:Some(blocks::ROOT),..PLAIN};
    86 POD_SEED ItemDef {name:"Pool pod seeds",icon:Icon::Seed([0.26,0.93,0.94]),sows:Some(blocks::POD),..PLAIN};
    87 PEAR_SEED ItemDef {name:"Ember pear seeds",icon:Icon::Seed([1.,0.42,0.12]),sows:Some(blocks::MELON),..PLAIN};
    88 BROAD_SAPLING ItemDef {name:"Broad sapling",icon:Icon::Seed([0.2,0.7,0.12]),sows:Some(blocks::BROAD_SAPLING),..PLAIN};
    89 PINE_SAPLING ItemDef {name:"Pine sapling",icon:Icon::Seed([0.2,0.7,0.3]),sows:Some(blocks::PINE_SAPLING),..PLAIN};
    90 SCRUB_SAPLING ItemDef {name:"Scrub sapling",icon:Icon::Seed([0.2,0.7,0.48]),sows:Some(blocks::SCRUB_SAPLING),..PLAIN};
    91 FEN_SAPLING ItemDef {name:"Fen sapling",icon:Icon::Seed([0.2,0.7,0.66]),sows:Some(blocks::FEN_SAPLING),..PLAIN};
    92 PRISM_SAPLING ItemDef {name:"Prism sapling",icon:Icon::Seed([0.2,0.7,0.84]),sows:Some(blocks::PRISM_SAPLING),..PLAIN};
    93 FENCE block_item("Rail fence",blocks::FENCE);
    94 GATE block_item("Swing gate",blocks::GATE);
    95 BUCKET ItemDef {bucket:Some(blocks::AIR),name:"Copper bucket",icon:Icon::Ingot(COPPER_COLOUR),max_stack:1,..PLAIN};
    96 MILK ItemDef { nutrition:14, returns:Some(BUCKET),name:"Milk",icon:Icon::Ingot([0.98,0.95,0.82]),max_stack:1,..PLAIN};
    97 ROAST ItemDef {name:"Roast meat",nutrition:32,icon:Icon::Chunk([0.65,0.23,0.12]),..PLAIN};
    98 LOAF ItemDef {name:"Amber loaf",nutrition:21,icon:Icon::Chunk([0.92,0.61,0.18]),..PLAIN};
    99 BAKED ItemDef {name:"Baked bulb",nutrition:24,icon:Icon::Chunk([0.85,0.34,0.25]),..PLAIN};
    100 CRISP ItemDef {name:"Pear crisp",nutrition:28,icon:Icon::Chunk([0.92,0.42,0.08]),..PLAIN};
    101 SALAD ItemDef {name:"Fen salad",nutrition:34,icon:Icon::Chunk([0.42,0.82,0.36]),..PLAIN};
    102 WRAP ItemDef {name:"Field wrap",nutrition:55,icon:Icon::Chunk([0.83,0.73,0.41]),..PLAIN};
    103 WATER_PAIL ItemDef {name:"Water bucket",bucket:Some(blocks::WATER),max_stack:1,icon:Icon::Ingot([0.24,0.53,0.97]),..PLAIN};
    104 LAVA_PAIL ItemDef {name:"Lava bucket",bucket:Some(blocks::LAVA),max_stack:1,icon:Icon::Ingot([1.,0.36,0.04]),..PLAIN};
    105 LINE ItemDef {name:"Fishing line",draw:0.65,cast:Some(Shot::Float),durability:95,max_stack:1,icon:Icon::Sling([0.19,0.83,0.95]),..PLAIN};
    106 FIN ItemDef {name:"Blue fin",nutrition:19,icon:Icon::Chunk([0.27,0.77,0.92]),..PLAIN};
    107 DART ItemDef {name:"Reed dart",nutrition:16,icon:Icon::Chunk([0.47,0.76,0.3]),..PLAIN};
    108 CHAR ItemDef {name:"Snow char",nutrition:23,icon:Icon::Chunk([0.95,0.57,0.53]),..PLAIN};
    109 COMPOST ItemDef {name:"Leaf compost",compost:true,icon:Icon::Seed([0.47,0.31,0.17]),..PLAIN};
    110 PITCH_TORCH block_item("Pitch torch", blocks::PITCH_TORCH);
    111 LANTERN block_item("Lantern", blocks::LANTERN);
    112 GLASS block_item("Glass", blocks::GLASS);
    113 WINDOW block_item("Window", blocks::WINDOW);
    114 LOOP_LINE ItemDef {name:"Loop line",draw:0.34,cast:Some(Shot::Float),durability:180,max_stack:1,icon:Icon::Sling([0.98,0.48,0.66]),..PLAIN};
    115 SUN_CAKE ItemDef {name:"Sun cake",nutrition:66,icon:Icon::Chunk([0.98,0.73,0.15]),..PLAIN};
    116 STAR_PICK tool("Star pick",Icon::Pick([0.21,0.86,1.]),ToolClass::Pick,4,&[(ToolClass::Pick,6.),(ToolClass::Shovel,5.)],4.,370);
    117 FOG_ROLL ItemDef {name:"Mist roll",nutrition:72,icon:Icon::Chunk([0.45,0.88,0.72]),..PLAIN};
    118 PETAL_CAP armour("Petal cap",Head,[0.87,0.32,0.55],looks::ROSE,3.,210);
    119 FORK_AXE tool("Fork axe",Icon::Axe([1.,0.41,0.16]),ToolClass::Axe,3,&[(ToolClass::Axe,7.),(ToolClass::Pick,3.)],6.,300);
    // from the core realm, Cinderdeep
    120 CINDER_ROCK block_item("Cinder rock", blocks::CINDER_ROCK);
    121 ASH block_item("Ash", blocks::ASH);
    122 HEARTSTONE ItemDef { name: "Heartstone", icon: Icon::Gem(HEART_COLOUR), ..PLAIN };
    123 SEAM_CRYSTAL ItemDef { name: "Seam crystal", icon: Icon::Gem([1.0, 0.76, 0.34]), ..PLAIN };
    124 SHARD_STALK block_item("Shard stalk", blocks::SHARD_STALK);
    125 CINDER_PEARL ItemDef { name: "Cinder pearl", icon: Icon::Chunk([0.92, 0.86, 0.80]), ..PLAIN };
    126 CINDER_BRICK block_item("Cinder brick", blocks::CINDER_BRICK);
    127 SEAM_LAMP block_item("Seam lamp", blocks::SEAM_LAMP);
    128 HEARTSTONE_PICK tool("Heartstone pick", Icon::Pick(HEART_COLOUR), ToolClass::Pick, 6, &[(ToolClass::Pick, 14.0), (ToolClass::Shovel, 4.0), (ToolClass::Axe, 3.0)], 7.0, 1100);
    129 HEARTSTONE_SWORD sword("Heartstone sword", HEART_COLOUR, 6, 15.0, 1100, 11.0);
    130 HEARTSTONE_MANTLE armour("Heartstone mantle", Body, HEART_COLOUR, looks::HEART_WORN, 12., 700);
    131 WAYGLASS ItemDef { name: "Wayglass", icon: Icon::Gem([0.62, 0.95, 0.88]), max_stack: 1, ..PLAIN };
    132 WELLSTONE block_item("Wellstone", blocks::WELLSTONE);
    // rung at a ring of wellstone, a bell lights the well and is used up; only
    // the Hexfolk make them, once their lens is built
    133 DELVING_BELL ItemDef { name: "Delving bell", icon: Icon::Ingot([0.86, 0.70, 0.32]), max_stack: 4, ..PLAIN };
}

pub const GOODS: [(Item, Item); 6] = [
    (WOOL, LOOP_LINE),
    (SEEDS, SUN_CAKE),
    (GLASS, STAR_PICK),
    (RAW_MEAT, FOG_ROLL),
    (SUNPETAL, PETAL_CAP),
    (RAW_COPPER, FORK_AXE),
];

impl Item {
    #[inline]
    pub fn def(self) -> &'static ItemDef {
        &ITEMS[self.0 as usize]
    }
    pub fn name(self) -> &'static str {
        self.def().name
    }
    pub fn is_sword(self) -> bool {
        self.def().tool.is_some_and(|t| t.class == ToolClass::Sword)
    }
    /// The item with this id, if this version has it.
    pub fn known(id: u16) -> Option<Item> {
        ((id as usize) < ITEMS.len()).then_some(Item(id))
    }
    /// The item that places block `b`, if there is one.
    pub fn placing(b: Block) -> Option<Item> {
        ITEMS.iter().position(|d| d.places == Some(b)).map(|i| Item(i as u16))
    }
    /// Dig speed multiplier of this item on blocks of `class`.
    pub fn dig_speed(self, class: ToolClass) -> f32 {
        let speeds = self.def().tool.map_or(&[][..], |t| t.speeds);
        speeds.iter().find(|(c, _)| *c == class).map_or(1.0, |(_, s)| *s)
    }
}

/// Checks that each row is consistent; the error names the first bad row.
pub fn check() -> Result<(), String> {
    for (item,fluid) in [(BUCKET,blocks::AIR),(WATER_PAIL,blocks::WATER),(LAVA_PAIL,blocks::LAVA)] {
        ensure!(item.def().bucket==Some(fluid) && item.def().max_stack==1,"invalid bucket contents");
    }
    ensure!(NOTHING.def().places.is_none() && NOTHING.def().tool.is_none(), "item 0 must be the empty hand");
    for (i, d) in ITEMS.iter().enumerate() {
        let n = d.name;
        ensure!(!n.is_empty(), "item {i} has no name");
        ensure!(ITEMS.iter().filter(|o| o.name == n).count() == 1, "{n}: item names must be unique");
        ensure!(d.max_stack >= 1, "{n}: max stack must be at least 1");
        ensure!(d.damage > 0.0, "{n}: damage must be positive");
        ensure!(d.attack_cooldown > 0.0, "{n}: attack cooldown must be positive");
        ensure!(d.knockback > 0.0, "{n}: knockback must be positive");
        if let Some(b) = d.places {
            ensure!((b.0 as usize) < blocks::BLOCKS.len() && b != blocks::AIR, "{n}: places no block");
            ensure!(Item::placing(b) == Some(Item(i as u16)), "{n}: another item places the same block");
            ensure!(d.icon == Icon::Block && d.tool.is_none(), "{n}: a placeable item shows its block and is not a tool");
        }
        match d.tool {
            Some(t) => {
                ensure!(d.max_stack == 1 && d.durability > 0, "{n}: tools do not stack and wear out");
                ensure!(t.tier >= 1, "{n}: tool tiers start at 1");
                if t.class == ToolClass::Sword {
                    ensure!(d.damage > PLAIN.damage, "{n}: a sword deals more damage than a bare hand");
                } else {
                    ensure!(t.speeds.iter().any(|(c, s)| *c == t.class && *s > 1.0), "{n}: a tool digs its own class faster");
                }
            }
            None => ensure!(d.durability == 0 || d.draw > 0.0 || d.wear.is_some(), "{n}: only tools, launchers and armour wear out"),
        }
        if d.draw > 0.0 {
            ensure!(d.max_stack == 1 && d.durability > 0 && d.tool.is_none(), "{n}: a launcher does not stack and wears out");
        }
        ensure!(d.ammo.is_none() || (d.max_stack > 1 && d.places.is_none()), "{n}: ammunition stacks and places nothing");
        if let Some(w) = d.wear {
            ensure!(d.max_stack == 1 && d.durability > 0 && d.tool.is_none() && w.defence > 0.0, "{n}: armour does not stack, wears out and defends");
            ensure!(looks::FIGURE_LOOKS.iter().any(|(m, _)| *m == w.look), "{n}: armour has no look");
        }
    }
    Ok(())
}
