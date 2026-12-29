//! The item table: everything that can be held in the inventory. Item ids
//! are separate from block ids; an item that can be placed names its block
//! in `places` and its 16x16 PNG icon under `assets/` in `icon`. See
//! `defs/mod.rs` for how to add an item.

use super::blocks::{self, Block, ToolClass};
use super::creatures::Kind;
use super::looks::{self, Material};
use super::shots::Shot;

pub mod tonics;
mod bees;
mod decor;
mod display;
pub mod festival;
mod goods;
mod handy;
mod quake;
mod rig;
mod rules;
mod tools;
mod types;
mod wildlife;

pub use goods::*;
pub use rules::check;
pub use types::*;
use tools::*;

const fn call(name: &'static str, kind: Kind) -> ItemDef {
    builder(Group::Creatures, ItemDef {
        name, summons: Some(kind), max_stack: 1, model: Model::Gem(GLIMMER_COLOUR), ..PLAIN
    })
}

/// A signal part with its own icon.
const fn signal(name: &'static str, icon: &'static str, b: Block) -> ItemDef {
    grouped(Group::Signals, block_item(name, icon, b))
}

const fn builder(group: Group, item: ItemDef) -> ItemDef {
    ItemDef { creative_only: true, ..grouped(group, item) }
}

const fn grouped(group: Group, item: ItemDef) -> ItemDef {
    ItemDef { group: Some(group), ..item }
}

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
use ArmourSlot::{Body, Feet, Head, Legs};

items! {
    0 NOTHING ItemDef { name: "Empty hand", ..PLAIN };
    1 STONE block_item("Stone", "icons/blocks/stone.png", blocks::STONE);
    2 DIRT block_item("Dirt", "icons/blocks/dirt.png", blocks::DIRT);
    3 SAND block_item("Sand", "icons/blocks/sand.png", blocks::SAND);
    4 WATER block_item("Water", "icons/blocks/water.png", blocks::WATER);
    5 LOG block_item("Log", "icons/blocks/log.png", blocks::LOG);
    6 LEAVES block_item("Leaves", "icons/blocks/leaves.png", blocks::LEAVES);
    7 SNOW block_item("Snow", "icons/blocks/snow.png", blocks::SNOW);
    8 PLANKS block_item("Planks", "icons/blocks/planks.png", blocks::PLANKS);
    9 BRICK block_item("Brick", "icons/blocks/brick.png", blocks::BRICK);
    10 LAMP block_item("Lamp", "icons/blocks/lamp.png", blocks::LAMP);
    11 LAVA block_item("Lava", "icons/blocks/lava.png", blocks::LAVA);
    12 STICK ItemDef { icon: Some("icons/items/stick.png"), name: "Stick", model: Model::Stick, ..PLAIN };
    13 WOOD_PICK tool("Wood pick", "icons/items/wood_pick.png", Model::Pick(WOOD_COLOUR), ToolClass::Pick, 1, &[(ToolClass::Pick, 2.0)], 3.0, 60);
    14 STONE_PICK tool("Stone pick", "icons/items/stone_pick.png", Model::Pick(STONE_COLOUR), ToolClass::Pick, 2, &[(ToolClass::Pick, 3.5)], 3.5, 130);
    15 GLIMMER_PICK tool("Glimmer pick", "icons/items/glimmer_pick.png", Model::Pick(GLIMMER_COLOUR), ToolClass::Pick, 4, &[(ToolClass::Pick, 7.5), (ToolClass::Shovel, 1.5)], 5.0, 400);
    16 WOOD_SHOVEL tool("Wood shovel", "icons/items/wood_shovel.png", Model::Shovel(WOOD_COLOUR), ToolClass::Shovel, 1, &[(ToolClass::Shovel, 2.5)], 2.5, 60);
    17 GLIMMER ItemDef { icon: Some("icons/items/glimmer.png"), name: "Glimmer", model: Model::Gem(GLIMMER_COLOUR), ..PLAIN };
    18 RAW_IRON ItemDef { icon: Some("icons/items/raw_iron.png"), name: "Raw iron", model: Model::Chunk([0.78, 0.56, 0.42]), ..PLAIN };
    19 IRON_BAR ItemDef { icon: Some("icons/items/iron_bar.png"), name: "Iron bar", model: Model::Ingot(IRON_COLOUR), ..PLAIN };
    20 IRON_PICK tool("Iron pick", "icons/items/iron_pick.png", Model::Pick(IRON_COLOUR), ToolClass::Pick, 3, &[(ToolClass::Pick, 5.5)], 4.0, 250);
    21 STONE_SHOVEL tool("Stone shovel", "icons/items/stone_shovel.png", Model::Shovel(STONE_COLOUR), ToolClass::Shovel, 2, &[(ToolClass::Shovel, 4.0)], 3.0, 130);
    22 IRON_SHOVEL tool("Iron shovel", "icons/items/iron_shovel.png", Model::Shovel(IRON_COLOUR), ToolClass::Shovel, 3, &[(ToolClass::Shovel, 6.0)], 3.5, 250);
    23 GLIMMER_SHOVEL tool("Glimmer shovel", "icons/items/glimmer_shovel.png", Model::Shovel(GLIMMER_COLOUR), ToolClass::Shovel, 4, &[(ToolClass::Shovel, 8.0)], 4.0, 400);
    24 WOOD_AXE tool("Wood axe", "icons/items/wood_axe.png", Model::Axe(WOOD_COLOUR), ToolClass::Axe, 1, &[(ToolClass::Axe, 2.5)], 4.0, 60);
    25 STONE_AXE tool("Stone axe", "icons/items/stone_axe.png", Model::Axe(STONE_COLOUR), ToolClass::Axe, 2, &[(ToolClass::Axe, 4.0)], 5.0, 130);
    26 IRON_AXE tool("Iron axe", "icons/items/iron_axe.png", Model::Axe(IRON_COLOUR), ToolClass::Axe, 3, &[(ToolClass::Axe, 6.0)], 6.0, 250);
    27 GLIMMER_AXE tool("Glimmer axe", "icons/items/glimmer_axe.png", Model::Axe(GLIMMER_COLOUR), ToolClass::Axe, 4, &[(ToolClass::Axe, 8.0)], 7.0, 400);
    28 WOOD_SWORD sword("Wood sword", "icons/items/wood_sword.png", WOOD_COLOUR, 1, 5.0, 60, 8.0);
    29 STONE_SWORD sword("Stone sword", "icons/items/stone_sword.png", STONE_COLOUR, 2, 6.5, 130, 8.5);
    30 IRON_SWORD sword("Iron sword", "icons/items/iron_sword.png", IRON_COLOUR, 3, 8.0, 250, 9.0);
    31 GLIMMER_SWORD sword("Glimmer sword", "icons/items/glimmer_sword.png", GLIMMER_COLOUR, 4, 10.0, 400, 9.5);
    32 FURNACE block_item("Furnace", "icons/blocks/furnace.png", blocks::FURNACE);
    33 RAW_MEAT ItemDef { icon: Some("icons/items/raw_meat.png"), nutrition:7,  name: "Raw meat", model: Model::Chunk([0.92,0.28,0.26]), ..PLAIN };
    34 LEATHER ItemDef { icon: Some("icons/items/leather.png"), name: "Leather", model: Model::Chunk([0.57,0.3,0.13]), ..PLAIN };
    35 WOOL ItemDef { icon: Some("icons/items/wool.png"), name: "Wool", model: Model::Chunk([0.94,0.88,0.76]), ..PLAIN };
    36 FEATHER ItemDef { icon: Some("icons/items/feather.png"), name: "Feather", model: Model::Chunk([0.86,0.94,1.]), ..PLAIN };
    37 PEAT ItemDef { icon: Some("icons/items/peat.png"), name: "Peat", model: Model::Chunk([0.24,0.17,0.1]), ..PLAIN };
    38 SHARD ItemDef { icon: Some("icons/items/shard.png"), name: "Shard", model: Model::Gem([0.6,0.95,1.]), ..PLAIN };
    39 SLING ItemDef { icon: Some("icons/items/sling.png"), name: "Sling", model: Model::Sling([0.57,0.3,0.13]), draw: 0.8, max_stack: 1, durability: 150, ..PLAIN };
    40 SLING_STONE ItemDef { icon: Some("icons/items/sling_stone.png"), name: "Sling stone", model: Model::Chunk([0.6,0.6,0.63]), ammo: Some(Shot::SlingStone), ..PLAIN };
    41 CINDER ItemDef { icon: Some("icons/items/cinder.png"), name: "Cinder", model: Model::Gem([0.95,0.45,0.12]), ..PLAIN };
    42 CINDER_SHOT ItemDef { icon: Some("icons/items/cinder_shot.png"), name: "Cinder shot", model: Model::Chunk([0.8,0.32,0.1]), ammo: Some(Shot::Cinder), ..PLAIN };
    43 LEATHER_HOOD armour("Leather hood", "icons/items/leather_hood.png", Head, LEATHER_COLOUR, looks::LEATHER_WORN, 1., 80);
    44 LEATHER_JERKIN armour("Leather jerkin", "icons/items/leather_jerkin.png", Body, LEATHER_COLOUR, looks::LEATHER_WORN, 3., 80);
    45 LEATHER_LEGGINGS armour("Leather leggings", "icons/items/leather_leggings.png", Legs, LEATHER_COLOUR, looks::LEATHER_WORN, 2., 80);
    46 LEATHER_BOOTS armour("Leather boots", "icons/items/leather_boots.png", Feet, LEATHER_COLOUR, looks::LEATHER_WORN, 1., 80);
    47 IRON_HELM armour("Iron helm", "icons/items/iron_helm.png", Head, IRON_COLOUR, looks::IRON_WORN, 2., 180);
    48 IRON_CUIRASS armour("Iron cuirass", "icons/items/iron_cuirass.png", Body, IRON_COLOUR, looks::IRON_WORN, 6., 180);
    49 IRON_GREAVES armour("Iron greaves", "icons/items/iron_greaves.png", Legs, IRON_COLOUR, looks::IRON_WORN, 5., 180);
    50 IRON_BOOTS armour("Iron boots", "icons/items/iron_boots.png", Feet, IRON_COLOUR, looks::IRON_WORN, 2., 180);
    51 GLIMMER_HELM armour("Glimmer helm", "icons/items/glimmer_helm.png", Head, GLIMMER_COLOUR, looks::GLIMMER_WORN, 3., 320);
    52 GLIMMER_CUIRASS armour("Glimmer cuirass", "icons/items/glimmer_cuirass.png", Body, GLIMMER_COLOUR, looks::GLIMMER_WORN, 8., 320);
    53 GLIMMER_GREAVES armour("Glimmer greaves", "icons/items/glimmer_greaves.png", Legs, GLIMMER_COLOUR, looks::GLIMMER_WORN, 6., 320);
    54 GLIMMER_BOOTS armour("Glimmer boots", "icons/items/glimmer_boots.png", Feet, GLIMMER_COLOUR, looks::GLIMMER_WORN, 3., 320);
    55 BED block_item("Bed", "icons/blocks/bed.png", blocks::BED);
    56 RED_SAND block_item("Ochre sand", "icons/blocks/ochre_sand.png", blocks::RED_SAND);
    57 SANDSTONE block_item("Sandstone", "icons/blocks/sandstone.png", blocks::SANDSTONE);
    58 BASALT block_item("Hex basalt", "icons/blocks/hex_basalt.png", blocks::BASALT);
    59 CLAY_MUD block_item("Silt", "icons/blocks/silt.png", blocks::CLAY_MUD);
    60 SEEDS ItemDef { icon: Some("icons/items/wild_seeds.png"), sows: Some(blocks::GRAIN), name: "Wild seeds", model: Model::Seed([0.64, 0.76, 0.30]), ..PLAIN };
    61 SUNPETAL block_item("Sunpetal", "icons/blocks/sunpetal.png", blocks::SUNPETAL);
    62 SKYBELL block_item("Skybell", "icons/blocks/skybell.png", blocks::SKYBELL);
    63 REEDS block_item("Reeds", "icons/blocks/reeds.png", blocks::REEDS);
    64 PITCHCOAL ItemDef { icon: Some("icons/items/pitchcoal.png"), name: "Pitchcoal", model: Model::Chunk([0.16, 0.16, 0.19]), ..PLAIN };
    65 RAW_COPPER ItemDef { icon: Some("icons/items/raw_copper.png"), name: "Raw copper", model: Model::Chunk([0.84, 0.46, 0.24]), ..PLAIN };
    66 COPPER_BAR ItemDef { icon: Some("icons/items/copper_bar.png"), name: "Copper bar", model: Model::Ingot(COPPER_COLOUR), ..PLAIN };
    67 COPPER_PICK tool("Copper pick", "icons/items/copper_pick.png", Model::Pick(COPPER_COLOUR), ToolClass::Pick, 2, &[(ToolClass::Pick, 4.5)], 3.75, 190);
    68 COPPER_SHOVEL tool("Copper shovel", "icons/items/copper_shovel.png", Model::Shovel(COPPER_COLOUR), ToolClass::Shovel, 2, &[(ToolClass::Shovel, 5.0)], 3.25, 190);
    69 COPPER_AXE tool("Copper axe", "icons/items/copper_axe.png", Model::Axe(COPPER_COLOUR), ToolClass::Axe, 2, &[(ToolClass::Axe, 5.0)], 5.5, 190);
    70 COPPER_SWORD sword("Copper sword", "icons/items/copper_sword.png", COPPER_COLOUR, 2, 7.25, 190, 8.75);
    71 CORESTONE ItemDef { icon: Some("icons/items/corestone.png"), name: "Corestone", model: Model::Gem(CORE_COLOUR), ..PLAIN };
    72 CORESTONE_PICK tool("Corestone pick", "icons/items/corestone_pick.png", Model::Pick(CORE_COLOUR), ToolClass::Pick, 5, &[(ToolClass::Pick, 11.0), (ToolClass::Shovel, 3.0), (ToolClass::Axe, 2.0)], 6.0, 750);
    73 CORESTONE_SWORD sword("Corestone sword", "icons/items/corestone_sword.png", CORE_COLOUR, 5, 13.0, 750, 10.5);
    74 CORESTONE_CUIRASS armour("Corestone cuirass", "icons/items/corestone_cuirass.png", Body, CORE_COLOUR, looks::CORE_WORN, 10., 500);
    75 WOOD_HOE tool("Wood hoe", "icons/items/wood_hoe.png",Model::Pick(WOOD_COLOUR),ToolClass::Hoe,1,&[(ToolClass::Hoe,2.)],2.,103);
    76 STONE_HOE tool("Stone hoe", "icons/items/stone_hoe.png",Model::Pick(STONE_COLOUR),ToolClass::Hoe,2,&[(ToolClass::Hoe,2.)],2.,151);
    77 COPPER_HOE tool("Copper hoe", "icons/items/copper_hoe.png",Model::Pick(COPPER_COLOUR),ToolClass::Hoe,2,&[(ToolClass::Hoe,2.)],2.,151);
    78 IRON_HOE tool("Iron hoe", "icons/items/iron_hoe.png",Model::Pick(IRON_COLOUR),ToolClass::Hoe,3,&[(ToolClass::Hoe,2.)],2.,199);
    79 GLIMMER_HOE tool("Glimmer hoe", "icons/items/glimmer_hoe.png",Model::Pick(GLIMMER_COLOUR),ToolClass::Hoe,4,&[(ToolClass::Hoe,2.)],2.,247);
    80 CORE_HOE tool("Core hoe", "icons/items/core_hoe.png",Model::Pick(CORE_COLOUR),ToolClass::Hoe,5,&[(ToolClass::Hoe,2.)],2.,295);
    81 GRAIN ItemDef { icon: Some("icons/items/amber_sheaf.png"), nutrition:4, name:"Amber sheaf",model:Model::Chunk([0.98,0.72,0.13]),..PLAIN};
    82 ROOT ItemDef { icon: Some("icons/items/rose_bulb.png"), nutrition:12, name:"Rose bulb",model:Model::Chunk([0.96,0.26,0.52]),..PLAIN};
    83 POD ItemDef { icon: Some("icons/items/pool_pod.png"), nutrition:9, name:"Pool pod",model:Model::Chunk([0.26,0.93,0.94]),..PLAIN};
    84 MELON ItemDef { icon: Some("icons/items/ember_pear.png"), nutrition:16, name:"Ember pear",model:Model::Chunk([1.,0.42,0.12]),..PLAIN};
    85 ROOT_SEED ItemDef { icon: Some("icons/items/rose_bulb_seeds.png"), name:"Rose bulb seeds",model:Model::Seed([0.96,0.26,0.52]),sows:Some(blocks::ROOT),..PLAIN};
    86 POD_SEED ItemDef { icon: Some("icons/items/pool_pod_seeds.png"), name:"Pool pod seeds",model:Model::Seed([0.26,0.93,0.94]),sows:Some(blocks::POD),..PLAIN};
    87 PEAR_SEED ItemDef { icon: Some("icons/items/ember_pear_seeds.png"), name:"Ember pear seeds",model:Model::Seed([1.,0.42,0.12]),sows:Some(blocks::MELON),..PLAIN};
    88 BROAD_SAPLING ItemDef { icon: Some("icons/items/broad_sapling.png"), name:"Broad sapling",model:Model::Seed([0.2,0.7,0.12]),sows:Some(blocks::BROAD_SAPLING),..PLAIN};
    89 PINE_SAPLING ItemDef { icon: Some("icons/items/pine_sapling.png"), name:"Pine sapling",model:Model::Seed([0.2,0.7,0.3]),sows:Some(blocks::PINE_SAPLING),..PLAIN};
    90 SCRUB_SAPLING ItemDef { icon: Some("icons/items/scrub_sapling.png"), name:"Scrub sapling",model:Model::Seed([0.2,0.7,0.48]),sows:Some(blocks::SCRUB_SAPLING),..PLAIN};
    91 FEN_SAPLING ItemDef { icon: Some("icons/items/fen_sapling.png"), name:"Fen sapling",model:Model::Seed([0.2,0.7,0.66]),sows:Some(blocks::FEN_SAPLING),..PLAIN};
    92 PRISM_SAPLING ItemDef { icon: Some("icons/items/prism_sapling.png"), name:"Prism sapling",model:Model::Seed([0.2,0.7,0.84]),sows:Some(blocks::PRISM_SAPLING),..PLAIN};
    93 FENCE block_item("Rail fence", "icons/blocks/rail_fence.png",blocks::FENCE);
    94 GATE block_item("Swing gate", "icons/blocks/swing_gate.png",blocks::GATE);
    95 BUCKET ItemDef { icon: Some("icons/items/copper_bucket.png"), bucket:Some(blocks::AIR),name:"Copper bucket",model:Model::Ingot(COPPER_COLOUR),max_stack:1,..PLAIN};
    96 MILK ItemDef { icon: Some("icons/items/milk.png"), nutrition:14, returns:Some(BUCKET),name:"Milk",model:Model::Ingot([0.98,0.95,0.82]),max_stack:1,..PLAIN};
    97 ROAST ItemDef { icon: Some("icons/items/roast_meat.png"), name:"Roast meat",nutrition:32,model:Model::Chunk([0.65,0.23,0.12]),..PLAIN};
    98 LOAF ItemDef { icon: Some("icons/items/amber_loaf.png"), name:"Amber loaf",nutrition:21,model:Model::Chunk([0.92,0.61,0.18]),..PLAIN};
    99 BAKED ItemDef { icon: Some("icons/items/baked_bulb.png"), name:"Baked bulb",nutrition:24,model:Model::Chunk([0.85,0.34,0.25]),..PLAIN};
    100 CRISP ItemDef { icon: Some("icons/items/pear_crisp.png"), name:"Pear crisp",nutrition:28,model:Model::Chunk([0.92,0.42,0.08]),..PLAIN};
    101 SALAD ItemDef { icon: Some("icons/items/fen_salad.png"), name:"Fen salad",nutrition:34,model:Model::Chunk([0.42,0.82,0.36]),..PLAIN};
    102 WRAP ItemDef { icon: Some("icons/items/field_wrap.png"), name:"Field wrap",nutrition:55,model:Model::Chunk([0.83,0.73,0.41]),..PLAIN};
    103 WATER_PAIL ItemDef { icon: Some("icons/items/water_bucket.png"), name:"Water bucket",bucket:Some(blocks::WATER),max_stack:1,model:Model::Ingot([0.24,0.53,0.97]),..PLAIN};
    104 LAVA_PAIL ItemDef { icon: Some("icons/items/lava_bucket.png"), name:"Lava bucket",bucket:Some(blocks::LAVA),max_stack:1,model:Model::Ingot([1.,0.36,0.04]),..PLAIN};
    105 LINE ItemDef { icon: Some("icons/items/fishing_line.png"), name:"Fishing line",draw:0.65,cast:Some(Shot::Float),durability:95,max_stack:1,model:Model::Sling([0.19,0.83,0.95]),..PLAIN};
    106 FIN ItemDef { icon: Some("icons/items/blue_fin.png"), name:"Blue fin",nutrition:19,model:Model::Chunk([0.27,0.77,0.92]),..PLAIN};
    107 DART ItemDef { icon: Some("icons/items/reed_dart.png"), name:"Reed dart",nutrition:16,model:Model::Chunk([0.47,0.76,0.3]),..PLAIN};
    108 CHAR ItemDef { icon: Some("icons/items/snow_char.png"), name:"Snow char",nutrition:23,model:Model::Chunk([0.95,0.57,0.53]),..PLAIN};
    109 COMPOST ItemDef { icon: Some("icons/items/leaf_compost.png"), name:"Leaf compost",compost:true,model:Model::Seed([0.47,0.31,0.17]),..PLAIN};
    110 PITCH_TORCH ItemDef { off_hand: true, ..block_item("Pitch torch", "icons/blocks/pitch_torch.png", blocks::PITCH_TORCH) };
    111 LANTERN block_item("Lantern", "icons/blocks/lantern.png", blocks::LANTERN);
    112 GLASS block_item("Glass", "icons/blocks/glass.png", blocks::GLASS);
    113 WINDOW block_item("Window", "icons/blocks/window.png", blocks::WINDOW);
    114 LOOP_LINE grouped(Group::Folk, ItemDef { icon: Some("icons/items/loop_line.png"), name:"Loop line",draw:0.34,cast:Some(Shot::Float),durability:180,max_stack:1,model:Model::Sling([0.98,0.48,0.66]),..PLAIN});
    115 SUN_CAKE grouped(Group::Folk, ItemDef { icon: Some("icons/items/sun_cake.png"), name:"Sun cake",nutrition:66,model:Model::Chunk([0.98,0.73,0.15]),..PLAIN});
    116 STAR_PICK grouped(Group::Folk, tool("Star pick", "icons/items/star_pick.png",Model::Pick([0.21,0.86,1.]),ToolClass::Pick,4,&[(ToolClass::Pick,6.),(ToolClass::Shovel,5.)],4.,370));
    117 FOG_ROLL grouped(Group::Folk, ItemDef { icon: Some("icons/items/mist_roll.png"), name:"Mist roll",nutrition:72,model:Model::Chunk([0.45,0.88,0.72]),..PLAIN});
    118 PETAL_CAP grouped(Group::Folk, armour("Petal cap", "icons/items/petal_cap.png",Head,[0.87,0.32,0.55],looks::ROSE,3.,210));
    119 FORK_AXE grouped(Group::Folk, tool("Fork axe", "icons/items/fork_axe.png",Model::Axe([1.,0.41,0.16]),ToolClass::Axe,3,&[(ToolClass::Axe,7.),(ToolClass::Pick,3.)],6.,300));
    // from the core realm, Cinderdeep
    120 CINDER_ROCK grouped(Group::Realm, block_item("Cinder rock", "icons/blocks/cinder_rock.png", blocks::CINDER_ROCK));
    121 ASH grouped(Group::Realm, block_item("Ash", "icons/blocks/ash.png", blocks::ASH));
    122 HEARTSTONE grouped(Group::Realm, ItemDef { icon: Some("icons/items/heartstone.png"), name: "Heartstone", model: Model::Gem(HEART_COLOUR), ..PLAIN });
    123 SEAM_CRYSTAL grouped(Group::Realm, ItemDef { icon: Some("icons/items/seam_crystal.png"), name: "Seam crystal", model: Model::Gem([1.0, 0.76, 0.34]), ..PLAIN });
    124 SHARD_STALK grouped(Group::Realm, block_item("Shard stalk", "icons/blocks/shard_stalk.png", blocks::SHARD_STALK));
    125 CINDER_PEARL grouped(Group::Realm, ItemDef { icon: Some("icons/items/cinder_pearl.png"), name: "Cinder pearl", model: Model::Chunk([0.92, 0.86, 0.80]), ..PLAIN });
    126 CINDER_BRICK grouped(Group::Realm, block_item("Cinder brick", "icons/blocks/cinder_brick.png", blocks::CINDER_BRICK));
    127 SEAM_LAMP grouped(Group::Realm, block_item("Seam lamp", "icons/blocks/seam_lamp.png", blocks::SEAM_LAMP));
    128 HEARTSTONE_PICK grouped(Group::Realm, tool("Heartstone pick", "icons/items/heartstone_pick.png", Model::Pick(HEART_COLOUR), ToolClass::Pick, 6, &[(ToolClass::Pick, 14.0), (ToolClass::Shovel, 4.0), (ToolClass::Axe, 3.0)], 7.0, 1100));
    129 HEARTSTONE_SWORD grouped(Group::Realm, sword("Heartstone sword", "icons/items/heartstone_sword.png", HEART_COLOUR, 6, 15.0, 1100, 11.0));
    130 HEARTSTONE_MANTLE grouped(Group::Realm, armour("Heartstone mantle", "icons/items/heartstone_mantle.png", Body, HEART_COLOUR, looks::HEART_WORN, 12., 700));
    131 WAYGLASS grouped(Group::Realm, ItemDef { icon: Some("icons/items/wayglass.png"), name: "Wayglass", model: Model::Gem([0.62, 0.95, 0.88]), max_stack: 1, ..PLAIN });
    132 WELLSTONE grouped(Group::Realm, block_item("Wellstone", "icons/blocks/wellstone.png", blocks::WELLSTONE));
    // rung at a ring of wellstone, a bell lights the well and is used up; only
    // the Hexfolk make them, once their lens is built
    133 DELVING_BELL grouped(Group::Realm, ItemDef { icon: Some("icons/items/delving_bell.png"), name: "Delving bell", model: Model::Ingot([0.86, 0.70, 0.32]), max_stack: 4, ..PLAIN });
    134 PLACE_GRASS builder(Group::Blocks, block_item("Grass", "icons/blocks/grass.png", blocks::GRASS));
    135 PLACE_BEDROCK builder(Group::Blocks, block_item("Bedrock", "icons/blocks/bedrock.png", blocks::BEDROCK));
    136 PLACE_ORE builder(Group::Blocks, block_item("Glimmer ore", "icons/blocks/glimmer_ore.png", blocks::ORE));
    137 PLACE_IRON_ORE builder(Group::Blocks, block_item("Iron ore", "icons/blocks/iron_ore.png", blocks::IRON_ORE));
    138 PLACE_FROST_GRASS builder(Group::Blocks, block_item("Frost turf", "icons/blocks/frost_turf.png", blocks::FROST_GRASS));
    139 PLACE_DRY_GRASS builder(Group::Blocks, block_item("Scrub turf", "icons/blocks/scrub_turf.png", blocks::DRY_GRASS));
    140 PLACE_PEAT_TURF builder(Group::Blocks, block_item("Fen turf", "icons/blocks/fen_turf.png", blocks::PEAT_TURF));
    141 PLACE_FROST_ICE builder(Group::Blocks, block_item("Glacier ice", "icons/blocks/glacier_ice.png", blocks::FROST_ICE));
    142 PLACE_PRISM_TURF builder(Group::Blocks, block_item("Prism turf", "icons/blocks/prism_turf.png", blocks::PRISM_TURF));
    143 PLACE_PINE_LOG builder(Group::Blocks, block_item("Frostpine log", "icons/blocks/frostpine_log.png", blocks::PINE_LOG));
    144 PLACE_PINE_NEEDLES builder(Group::Blocks, block_item("Frostpine needles", "icons/blocks/frostpine_needles.png", blocks::PINE_NEEDLES));
    145 PLACE_SCRUB_LOG builder(Group::Blocks, block_item("Scrub log", "icons/blocks/scrub_log.png", blocks::SCRUB_LOG));
    146 PLACE_SCRUB_LEAVES builder(Group::Blocks, block_item("Scrub leaves", "icons/blocks/scrub_leaves.png", blocks::SCRUB_LEAVES));
    147 PLACE_FEN_LEAVES builder(Group::Blocks, block_item("Fen leaves", "icons/blocks/fen_leaves.png", blocks::FEN_LEAVES));
    148 PLACE_PRISM_CRYSTAL builder(Group::Blocks, block_item("Prism crystal", "icons/blocks/prism_crystal.png", blocks::PRISM_CRYSTAL));
    149 PLACE_TALL_GRASS builder(Group::Blocks, block_item("Tall grass", "icons/blocks/tall_grass.png", blocks::TALL_GRASS));
    150 PLACE_THORNBUSH builder(Group::Blocks, block_item("Thornbush", "icons/blocks/thornbush.png", blocks::THORNBUSH));
    151 PLACE_FROST_TUFT builder(Group::Blocks, block_item("Frost tuft", "icons/blocks/frost_tuft.png", blocks::FROST_TUFT));
    152 PLACE_PRISM_SPROUT builder(Group::Blocks, block_item("Prism sprout", "icons/blocks/prism_sprout.png", blocks::PRISM_SPROUT));
    153 PLACE_COAL_ORE builder(Group::Blocks, block_item("Pitchcoal ore", "icons/blocks/pitchcoal_ore.png", blocks::COAL_ORE));
    154 PLACE_COPPER_ORE builder(Group::Blocks, block_item("Copper ore", "icons/blocks/copper_ore.png", blocks::COPPER_ORE));
    155 PLACE_ASTRAL_ORE builder(Group::Blocks, block_item("Corestone ore", "icons/blocks/corestone_ore.png", blocks::ASTRAL_ORE));
    156 PLACE_TILLED builder(Group::Farm, block_item("Dry furrow", "icons/blocks/dry_furrow.png", blocks::TILLED));
    157 PLACE_WET builder(Group::Farm, block_item("Wet furrow", "icons/blocks/wet_furrow.png", blocks::WET));
    158 PLACE_GRAIN builder(Group::Farm, block_item("Amber sheaf plant", "icons/blocks/amber_sheaf_plant.png", blocks::GRAIN));
    159 PLACE_ROOT builder(Group::Farm, block_item("Rose bulb plant", "icons/blocks/rose_bulb_plant.png", blocks::ROOT));
    160 PLACE_POD builder(Group::Farm, block_item("Pool pod plant", "icons/blocks/pool_pod_plant.png", blocks::POD));
    161 PLACE_MELON builder(Group::Farm, block_item("Ember pear plant", "icons/blocks/ember_pear_plant.png", blocks::MELON));
    162 PLACE_BROAD_SAPLING builder(Group::Farm, block_item("Broad sapling plant", "icons/blocks/broad_sapling_plant.png", blocks::BROAD_SAPLING));
    163 PLACE_PINE_SAPLING builder(Group::Farm, block_item("Pine sapling plant", "icons/blocks/pine_sapling_plant.png", blocks::PINE_SAPLING));
    164 PLACE_SCRUB_SAPLING builder(Group::Farm, block_item("Scrub sapling plant", "icons/blocks/scrub_sapling_plant.png", blocks::SCRUB_SAPLING));
    165 PLACE_FEN_SAPLING builder(Group::Farm, block_item("Fen sapling plant", "icons/blocks/fen_sapling_plant.png", blocks::FEN_SAPLING));
    166 PLACE_PRISM_SAPLING builder(Group::Farm, block_item("Prism sapling plant", "icons/blocks/prism_sapling_plant.png", blocks::PRISM_SAPLING));
    167 PLACE_SHUTTER builder(Group::Folk, block_item("Fold door", "icons/blocks/fold_door.png", blocks::SHUTTER));
    168 PLACE_SUN_TILE builder(Group::Folk, block_item("Sun tile", "icons/blocks/sun_tile.png", blocks::SUN_TILE));
    169 PLACE_TIDE_TILE builder(Group::Folk, block_item("Tide tile", "icons/blocks/tide_tile.png", blocks::TIDE_TILE));
    170 PLACE_CACHE builder(Group::Folk, block_item("Food bin", "icons/blocks/food_bin.png", blocks::CACHE));
    171 PLACE_LOOM builder(Group::Folk, block_item("Cord wheel", "icons/blocks/cord_wheel.png", blocks::LOOM));
    172 PLACE_PRESS builder(Group::Folk, block_item("Oil press", "icons/blocks/oil_press.png", blocks::PRESS));
    173 PLACE_LENS builder(Group::Folk, block_item("Lens table", "icons/blocks/lens_table.png", blocks::LENS));
    174 PLACE_RACK builder(Group::Folk, block_item("Drying rack", "icons/blocks/drying_rack.png", blocks::RACK));
    175 PLACE_DYE builder(Group::Folk, block_item("Dye bath", "icons/blocks/dye_bath.png", blocks::DYE));
    176 PLACE_VENT_ROCK builder(Group::Realm, block_item("Vent rock", "icons/blocks/vent_rock.png", blocks::VENT_ROCK));
    177 PLACE_HEARTSTONE_ORE builder(Group::Realm, block_item("Heartstone ore", "icons/blocks/heartstone_ore.png", blocks::HEARTSTONE_ORE));
    178 PLACE_SEAM_ORE builder(Group::Realm, block_item("Seam ore", "icons/blocks/seam_ore.png", blocks::SEAM_ORE));
    179 PLACE_SHARD_BLOOM builder(Group::Realm, block_item("Shard bloom", "icons/blocks/shard_bloom.png", blocks::SHARD_BLOOM));
    180 PLACE_EMBER_MOSS builder(Group::Realm, block_item("Ember moss", "icons/blocks/ember_moss.png", blocks::EMBER_MOSS));
    181 PLACE_ASH_REED builder(Group::Realm, block_item("Ash reed", "icons/blocks/ash_reed.png", blocks::ASH_REED));
    182 PLACE_SCALD_VENT builder(Group::Realm, block_item("Scald vent", "icons/blocks/scald_vent.png", blocks::SCALD_VENT));
    183 PLACE_WELL_LIGHT builder(Group::Realm, block_item("Well light", "icons/blocks/well_light.png", blocks::WELL_LIGHT));
    184 PLACE_BRAZIER builder(Group::Realm, block_item("Brazier", "icons/blocks/brazier.png", blocks::BRAZIER));
    185 PLACE_BRAZIER_LIT builder(Group::Realm, block_item("Lit brazier", "icons/blocks/lit_brazier.png", blocks::BRAZIER_LIT));
    186 PLACE_BRAZIER_KINDLED builder(Group::Realm, block_item("Kindled brazier", "icons/blocks/kindled_brazier.png", blocks::BRAZIER_KINDLED));
    187 PLACE_HEARTH builder(Group::Realm, block_item("Cold hearth", "icons/blocks/cold_hearth.png", blocks::HEARTH));
    188 PLACE_HEARTH_LIT builder(Group::Realm, block_item("Kindled hearth", "icons/blocks/kindled_hearth.png", blocks::HEARTH_LIT));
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
    210 CRATE block_item("Hex crate", "icons/blocks/hex_crate.png", blocks::CRATE);
    211 COFFER block_item("Iron coffer", "icons/blocks/iron_coffer.png", blocks::COFFER);
    212 LADDER block_item("Hex ladder", "icons/blocks/hex_ladder.png", blocks::LADDER);
    213 ROPE block_item("Climb rope", "icons/blocks/climb_rope.png", blocks::ROPE);
    214 PLANK_SLAB block_item("Plank slab", "icons/blocks/plank_slab.png", blocks::PLANK_SLAB);
    215 STONE_SLAB block_item("Stone slab", "icons/blocks/stone_slab.png", blocks::STONE_SLAB);
    216 BRICK_SLAB block_item("Brick slab", "icons/blocks/brick_slab.png", blocks::BRICK_SLAB);
    217 PLANK_STEP block_item("Plank step", "icons/blocks/plank_step.png", blocks::PLANK_STEP);
    218 STONE_STEP block_item("Stone step", "icons/blocks/stone_step.png", blocks::STONE_STEP);
    219 BRICK_STEP block_item("Brick step", "icons/blocks/brick_step.png", blocks::BRICK_STEP);
    220 RAFT grouped(Group::Tools, ItemDef { name: "Hex raft", max_stack: 1, model: Model::Raft(WOOD_COLOUR), icon: Some("icons/items/hex_raft.png"), ..PLAIN });
    221 HATCH block_item("Hex hatch", "icons/blocks/hex_hatch.png", blocks::HATCH);
    222 MARKER block_item("Marker post", "icons/blocks/marker_post.png", blocks::MARKER);
    223 GOLD_DYE ItemDef { icon: Some("icons/items/gold_dye.png"), name: "Gold dye", dye: Some(1), model: Model::Seed(blocks::MARKER_COLORS[1]), ..PLAIN };
    224 SKY_DYE ItemDef { icon: Some("icons/items/sky_dye.png"), name: "Sky dye", dye: Some(2), model: Model::Seed(blocks::MARKER_COLORS[2]), ..PLAIN };
    225 ROSE_DYE ItemDef { icon: Some("icons/items/rose_dye.png"), name: "Rose dye", dye: Some(3), model: Model::Seed(blocks::MARKER_COLORS[3]), ..PLAIN };
    226 MINT_DYE ItemDef { icon: Some("icons/items/mint_dye.png"), name: "Mint dye", dye: Some(4), model: Model::Seed(blocks::MARKER_COLORS[4]), ..PLAIN };
    227 EMBER_DYE ItemDef { icon: Some("icons/items/ember_dye.png"), name: "Ember dye", dye: Some(5), model: Model::Seed(blocks::MARKER_COLORS[5]), ..PLAIN };
    228 WIRE signal("Signal wire", "icons/blocks/signal_wire.png", blocks::WIRE);
    229 LEVER signal("Lever", "icons/blocks/lever.png", blocks::LEVER);
    230 BUTTON signal("Push button", "icons/blocks/push_button.png", blocks::BUTTON);
    231 PLATE signal("Pressure plate", "icons/blocks/pressure_plate.png", blocks::PLATE);
    232 SENSOR signal("Light sensor", "icons/blocks/light_sensor.png", blocks::SENSOR);
    233 SIGNAL_TORCH signal("Signal torch", "icons/blocks/signal_torch.png", blocks::SIGNAL_TORCH);
    234 REPEATER signal("Repeater", "icons/blocks/repeater.png", blocks::REPEATER);
    235 SIGNAL_LAMP signal("Signal lamp", "icons/blocks/signal_lamp.png", blocks::SIGNAL_LAMP);
    236 PUSHER signal("Pusher", "icons/blocks/pusher.png", blocks::PUSHER);
    237 PULLER signal("Puller", "icons/blocks/puller.png", blocks::PULLER);
    238 DROPPER signal("Dropper", "icons/blocks/dropper.png", blocks::DROPPER);
    239 CHIME signal("Chime", "icons/blocks/chime.png", blocks::CHIME);
    240 SIGN block_item("Sign", "icons/blocks/sign.png", blocks::SIGN);
    241 FACET_BENCH block_item("Facet bench", "icons/blocks/facet_bench.png", blocks::FACET_BENCH);
    242 STAR_GRIT ItemDef { name: "Star grit", icon: Some("icons/items/star_grit.png"), model: Model::Gem([0.80,0.48,1.]), ..PLAIN };
    243 PLACE_NEST builder(Group::Creatures, block_item("Creature nest", "icons/blocks/creature_nest.png", blocks::NEST));
    244 CALL_DOG call("Dog callstone", Kind::Dog);
    245 CALL_CAT call("Cat callstone", Kind::Cat);
    246 NAME_TAG grouped(Group::Creatures, ItemDef { name: "Name tag", fitting: Some(Fitting::NameTag), icon: Some("icons/items/name_tag.png"), model: Model::Chunk([0.86,0.76,0.56]), max_stack: 16, ..PLAIN });
    247 LEAD grouped(Group::Creatures, ItemDef { name: "Lead", fitting: Some(Fitting::Lead), icon: Some("icons/items/lead.png"), model: Model::Sling([0.69,0.34,0.23]), max_stack: 16, ..PLAIN });
    248 CALL_HORSE call("Horse callstone", Kind::Horse);
    249 SADDLE grouped(Group::Creatures, ItemDef { name: "Saddle", fitting: Some(Fitting::Saddle), icon: Some("icons/items/saddle.png"), model: Model::Chunk([0.57,0.3,0.13]), max_stack: 1, ..PLAIN });
    250 BAGS grouped(Group::Creatures, ItemDef { name: "Saddlebags", fitting: Some(Fitting::Bags), icon: Some("icons/items/saddlebags.png"), model: Model::Chunk(LEATHER_COLOUR), max_stack: 1, ..PLAIN });
    251 SHIELD ItemDef { name: "Shield", off_hand: true, shield: true, durability: 320, max_stack: 1, icon: Some("icons/items/shield.png"), model: Model::Chunk(WOOD_COLOUR), ..PLAIN };
    252 BOW ItemDef { name: "Bow", bow: true, draw: 1.1, durability: 220, max_stack: 1, icon: Some("icons/items/bow.png"), model: Model::Sling(WOOD_COLOUR), ..PLAIN };
    253 ARROW arrow("Arrow", "icons/items/arrow.png", Shot::Arrow, IRON_COLOUR);
    254 CINDER_ARROW arrow("Cinder arrow", "icons/items/cinder_arrow.png", Shot::FireArrow, [1., 0.32, 0.06]);
    255 GLIMMER_ARROW arrow("Glimmer arrow", "icons/items/glimmer_arrow.png", Shot::GlowArrow, [0.18, 0.94, 1.]);
    256 TUNE_BOX signal("Tune box", "icons/blocks/tune_box.png", blocks::TUNE_BOX);
    257 REED_PAPER ItemDef { name: "Reed paper", model: Model::Chunk([0.88, 0.82, 0.66]), icon: Some("icons/items/reed_paper.png"), ..PLAIN };
    258 CHART ItemDef {
        name: "Waychart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(0),
        model: Model::Chunk([0.84, 0.76, 0.56]),
        icon: Some("icons/items/waychart.png"),
        ..PLAIN
    };
    259 WIDE_CHART ItemDef {
        name: "Wide chart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(1),
        model: Model::Chunk([0.78, 0.72, 0.56]),
        icon: Some("icons/items/wide_chart.png"),
        ..PLAIN
    };
    260 FAR_CHART ItemDef {
        name: "Far chart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(2),
        model: Model::Chunk([0.76, 0.68, 0.58]),
        icon: Some("icons/items/far_chart.png"),
        ..PLAIN
    };
    // Hollowheart and the heart gates
    261 CHALKSTONE grouped(Group::Realm, block_item("Chalkstone", "icons/blocks/chalkstone.png", blocks::CHALKSTONE));
    262 CHALK_BRICK grouped(Group::Realm, block_item("Chalk brick", "icons/blocks/chalk_brick.png", blocks::CHALK_BRICK));
    263 CHIMESTONE grouped(Group::Realm, block_item("Chimestone", "icons/blocks/chimestone.png", blocks::CHIMESTONE));
    264 VEILGLASS grouped(Group::Realm, block_item("Veilglass", "icons/blocks/veilglass.png", blocks::VEILGLASS));
    265 SKYQUILL grouped(Group::Realm, ItemDef { icon: Some("icons/items/skyquill.png"), name: "Skyquill", model: Model::Gem(QUILL_COLOUR), ..PLAIN });
    // a cinder held to the kindled hearth
    266 HEARTH_EMBER grouped(Group::Realm, ItemDef { icon: Some("icons/items/hearth_ember.png"), name: "Hearth ember", model: Model::Gem([1.0, 0.62, 0.20]), max_stack: 16, ..PLAIN });
    // set into a socket of a heart gate, or into the heart altar
    267 HEARTKEY grouped(Group::Realm, ItemDef { icon: Some("icons/items/heartkey.png"), name: "Heartkey", model: Model::Ingot(KEY_COLOUR), max_stack: 8, ..PLAIN });
    268 HEARTSEEKER grouped(Group::Realm, ItemDef { icon: Some("icons/items/heartseeker.png"), name: "Heartseeker", model: Model::Gem([0.98, 0.86, 0.50]), max_stack: 1, seeks: true, ..PLAIN });
    // the Heartkeeper's gift: worn in place of a cuirass, it glides
    269 SAILWING ItemDef { glides: true, ..grouped(Group::Realm, armour("Sailwing", "icons/items/sailwing.png", Body, SAIL_COLOUR, looks::SAIL_WORN, 2., 900)) };
    270 VEIL_SILK grouped(Group::Realm, ItemDef { icon: Some("icons/items/veil_silk.png"), name: "Veil silk", model: Model::Chunk([0.80, 0.72, 0.98]), ..PLAIN });
    271 KEEPER_TROPHY grouped(Group::Realm, block_item("Keeper's crown", "icons/blocks/keepers_crown.png", blocks::KEEPER_TROPHY));
    272 QUILL_LAMP grouped(Group::Realm, block_item("Quill lamp", "icons/blocks/quill_lamp.png", blocks::QUILL_LAMP));
    273 PLACE_LUMEN_MOSS builder(Group::Realm, block_item("Lumen moss", "icons/blocks/lumen_moss.png", blocks::LUMEN_MOSS));
    274 PLACE_LANTERN_BULB builder(Group::Realm, block_item("Lantern bulb", "icons/blocks/lantern_bulb.png", blocks::LANTERN_BULB));
    275 PLACE_SKYQUILL_ORE builder(Group::Realm, block_item("Skyquill ore", "icons/blocks/skyquill_ore.png", blocks::SKYQUILL_ORE));
    276 PLACE_GATE_STONE builder(Group::Realm, block_item("Gate stone", "icons/blocks/gate_stone.png", blocks::GATE_STONE));
    277 PLACE_GATE_SOCKET builder(Group::Realm, block_item("Empty socket", "icons/blocks/empty_socket.png", blocks::GATE_SOCKET));
    278 PLACE_GATE_LIGHT builder(Group::Realm, block_item("Gate light", "icons/blocks/gate_light.png", blocks::GATE_LIGHT));
    279 PLACE_HOME_LIGHT builder(Group::Realm, block_item("Homeward light", "icons/blocks/homeward_light.png", blocks::HOME_LIGHT));
    280 PLACE_TETHER_STONE builder(Group::Realm, block_item("Tether stone", "icons/blocks/tether_stone.png", blocks::TETHER_STONE));
    281 PLACE_HEART_ALTAR builder(Group::Realm, block_item("Heart altar", "icons/blocks/heart_altar.png", blocks::HEART_ALTAR));
    282 CALL_VEILBACK call("Veilback callstone", Kind::Veilback);
    283 CALL_HUSHHOUND call("Hushhound callstone", Kind::Hushhound);
    284 PLACE_GATE_SOCKET_SET builder(Group::Realm, block_item("Set socket", "icons/blocks/set_socket.png", blocks::GATE_SOCKET_SET));
    285 PLACE_HEART_ALTAR_SET builder(Group::Realm, block_item("Set heart altar", "icons/blocks/set_heart_altar.png", blocks::HEART_ALTAR_SET));
    286 PLACE_TETHER_SPENT builder(Group::Realm, block_item("Spent tether stone", "icons/blocks/spent_tether_stone.png", blocks::TETHER_SPENT));
    287 FLASK_EMPTY tonics::flask("Glass flask", "icons/items/glass_flask.png", [0.82, 0.90, 0.95], 0, None);
    288 WATER_FLASK tonics::flask("Water flask", "icons/items/water_flask.png", [0.18, 0.32, 0.86], 0, None);
    289 STEEPER block_item("Steeper", "icons/blocks/steeper.png", blocks::STEEPER);
    // 290..362 are the six forms of each brew in tonics.rs.
    362 BOOK ItemDef { name: "Book", max_stack: 1, icon: Some("icons/items/book.png"), model: Model::Ingot([0.59, 0.22, 0.12]), ..PLAIN };
    363 QUILL ItemDef { name: "Ink quill", icon: Some("icons/items/ink_quill.png"), model: Model::Stick, ..PLAIN };
    364 INK ItemDef { name: "Black dye", icon: Some("icons/items/black_dye.png"), model: Model::Chunk([0.16, 0.13, 0.22]), ..PLAIN };
    365 SHELF block_item("Bookshelf", "icons/blocks/bookshelf.png", blocks::SHELF);
    366 READING_STAND block_item("Reading stand", "icons/blocks/reading_stand.png", blocks::READING_STAND);
    367 DEW_SALT grouped(Group::Realm, ItemDef { name: "Dew salt", icon: Some("icons/items/dew_salt.png"), model: Model::Gem([0.42,0.97,0.69]), ..PLAIN });
    368 LENS_DUST grouped(Group::Realm, ItemDef { name: "Lens dust", icon: Some("icons/items/lens_dust.png"), model: Model::Gem([1.,0.47,0.61]), ..PLAIN });
    369 CALL_BELLCRAB call("Bellcrab callstone", Kind::Bellcrab);
    // Sea biomes, flora, coral and diving gear
    370 KELP block_item("Kelp", "icons/blocks/kelp.png", blocks::KELP);
    371 DRIED_KELP ItemDef { name: "Dried kelp", nutrition: 14, model: Model::Chunk([0.22, 0.36, 0.18]), icon: Some("icons/items/dried_kelp.png"), ..PLAIN };
    372 KELP_BUNDLE block_item("Kelp bundle", "icons/blocks/kelp_bundle.png", blocks::KELP_BUNDLE);
    373 CORAL_ROSE block_item("Rose coral", "icons/blocks/rose_coral.png", blocks::CORAL_ROSE);
    374 CORAL_AMBER block_item("Amber coral", "icons/blocks/amber_coral.png", blocks::CORAL_AMBER);
    375 CORAL_TEAL block_item("Teal coral", "icons/blocks/teal_coral.png", blocks::CORAL_TEAL);
    376 CORAL_DEAD block_item("Grey coral", "icons/blocks/grey_coral.png", blocks::CORAL_DEAD);
    377 CORAL_BRICK block_item("Coral brick", "icons/blocks/coral_brick.png", blocks::CORAL_BRICK);
    378 ABYSS_STONE block_item("Abyssal shale", "icons/blocks/abyssal_shale.png", blocks::ABYSS_STONE);
    379 BRINE_BULB block_item("Brine bulb", "icons/blocks/brine_bulb.png", blocks::BRINE_BULB);
    380 SEA_LAMP block_item("Sea lamp", "icons/blocks/sea_lamp.png", blocks::SEA_LAMP);
    381 SEA_SPONGE block_item("Sea sponge", "icons/blocks/sea_sponge.png", blocks::SEA_SPONGE);
    382 WET_SPONGE block_item("Wet sponge", "icons/blocks/wet_sponge.png", blocks::WET_SPONGE);
    383 DIVING_HELM ItemDef {
        name: "Diving helm",
        max_stack: 1,
        durability: 240,
        model: Model::Armour(Head, [0.78, 0.50, 0.24]),
        icon: Some("icons/items/diving_helm.png"),
        wear: Some(Wear { slot: Head, defence: 2.5, look: looks::DIVING_WORN, breath: 1.0 }),
        ..PLAIN
    };
    384 PLACE_BRINE_VENT builder(Group::Blocks, block_item("Brine vent", "icons/blocks/brine_vent.png", blocks::BRINE_VENT));
    385 PLACE_SEA_GRASS builder(Group::Blocks, block_item("Sea grass", "icons/blocks/sea_grass.png", blocks::SEA_GRASS));
    386 TURTLE_EGG block_item("Turtle eggs", "icons/blocks/turtle_eggs.png", blocks::TURTLE_EGG);
    387 INK_SAC ItemDef { name: "Ink sac", model: Model::Chunk([0.18, 0.12, 0.28]), icon: Some("icons/items/ink_sac.png"), ..PLAIN };
    388 CALL_SHOAL_FIN call("Shoal fin callstone", Kind::ShoalFin);
    389 CALL_INK_SQUID call("Ink squid callstone", Kind::InkSquid);
    390 CALL_SAND_TURTLE call("Sand turtle callstone", Kind::SandTurtle);
    391 CALL_TIDE_RUNNER call("Tide runner callstone", Kind::TideRunner);
    392 CALL_TRENCH_MAW call("Trench maw callstone", Kind::TrenchMaw);
    393 LIGHTNING_ROD grouped(Group::Signals, block_item("Lightning rod", "icons/blocks/lightning_rod.png", blocks::LIGHTNING_ROD));
    394 PLACE_SPARK_FIRE builder(Group::Blocks, block_item("Storm fire", "icons/blocks/storm_fire.png", blocks::SPARK_FIRE));
    395 TRACK_RAIL grouped(Group::Signals, block_item("Track rail", "icons/blocks/track_rail.png", blocks::TRACK_RAIL));
    396 POWERED_RAIL grouped(Group::Signals, block_item("Powered rail", "icons/blocks/powered_rail.png", blocks::POWERED_RAIL));
    397 DETECTOR_RAIL grouped(Group::Signals, block_item("Detector rail", "icons/blocks/detector_rail.png", blocks::DETECTOR_RAIL));
    398 RIDE_CART grouped(Group::Signals, ItemDef { name: "Mine cart", max_stack: 1, model: Model::Ingot(IRON_COLOUR), icon: Some("icons/items/mine_cart.png"), ..PLAIN });
    399 CRATE_CART grouped(Group::Signals, ItemDef { name: "Crate cart", max_stack: 1, model: Model::Ingot(WOOD_COLOUR), icon: Some("icons/items/crate_cart.png"), ..PLAIN });
    400 FUEL_CART grouped(Group::Signals, ItemDef { name: "Push cart", max_stack: 1, model: Model::Ingot(STONE_COLOUR), icon: Some("icons/items/push_cart.png"), ..PLAIN });
    401 SEARED_FISH ItemDef { icon: Some("icons/items/seared_fish.png"), name: "Seared fish", nutrition: 30, model: Model::Chunk([0.75, 0.47, 0.22]), ..PLAIN };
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
    412 COMPOST_BIN block_item("Compost bin", "icons/blocks/compost_bin.png", blocks::COMPOST_BIN);
    413 CALL_FLASK_STEEPER call("Flask steeper callstone", Kind::FlaskSteeper);
    414 CALL_MURKBREWER call("Murkbrewer callstone", Kind::Murkbrewer);
    415 FUNNEL signal("Funnel", "icons/blocks/funnel.png", blocks::FUNNEL);
    416 READER signal("Signal reader", "icons/blocks/signal_reader.png", blocks::READER);
    417 WATCHER signal("Block watcher", "icons/blocks/block_watcher.png", blocks::WATCHER);
    418 COURT_BELL grouped(Group::Folk, block_item("Court bell", "icons/blocks/court_bell.png", blocks::COURT_BELL));
    419 RAID_BANNER grouped(Group::Folk, ItemDef { name: "Raid banner", max_stack: 1, model: Model::Chunk([0.82, 0.16, 0.14]), icon: Some("icons/items/raid_banner.png"), ..PLAIN });
    420 CALL_HEXREAVER call("Hexreaver callstone", Kind::Hexreaver);
    421 CALL_SLINGRAIDER call("Slingraider callstone", Kind::Slingraider);
    422 CALL_RAID_CAPTAIN call("Raid captain callstone", Kind::RaidCaptain);
    423 HEARTSPIRE grouped(Group::Realm, block_item("Heartspire", "icons/blocks/heartspire.png", blocks::HEARTSPIRE));
    424 COPPER_BLOCK block_item("Copper block", "icons/blocks/copper_block.png", blocks::COPPER_BLOCK);
    425 IRON_BLOCK block_item("Iron block", "icons/blocks/iron_block.png", blocks::IRON_BLOCK);
    426 MENDING_BENCH block_item("Mending bench", "icons/blocks/mending_bench.png", blocks::MENDING_BENCH);
    427 GOLD_TINTGLASS block_item("Gold tintglass", "icons/blocks/gold_tintglass.png", blocks::GOLD_TINTGLASS);
    428 SKY_TINTGLASS block_item("Sky tintglass", "icons/blocks/sky_tintglass.png", blocks::SKY_TINTGLASS);
    429 ROSE_TINTGLASS block_item("Rose tintglass", "icons/blocks/rose_tintglass.png", blocks::ROSE_TINTGLASS);
    430 MINT_TINTGLASS block_item("Mint tintglass", "icons/blocks/mint_tintglass.png", blocks::MINT_TINTGLASS);
    431 EMBER_TINTGLASS block_item("Ember tintglass", "icons/blocks/ember_tintglass.png", blocks::EMBER_TINTGLASS);
    432 BLACK_TINTGLASS block_item("Black tintglass", "icons/blocks/black_tintglass.png", blocks::BLACK_TINTGLASS);
    433 SHEERPANE decor::SHEERPANE;
    434 GOLD_SHEERPANE block_item("Gold sheerpane", "icons/blocks/gold_sheerpane.png", blocks::GOLD_SHEERPANE);
    435 SKY_SHEERPANE block_item("Sky sheerpane", "icons/blocks/sky_sheerpane.png", blocks::SKY_SHEERPANE);
    436 ROSE_SHEERPANE block_item("Rose sheerpane", "icons/blocks/rose_sheerpane.png", blocks::ROSE_SHEERPANE);
    437 MINT_SHEERPANE block_item("Mint sheerpane", "icons/blocks/mint_sheerpane.png", blocks::MINT_SHEERPANE);
    438 EMBER_SHEERPANE block_item("Ember sheerpane", "icons/blocks/ember_sheerpane.png", blocks::EMBER_SHEERPANE);
    439 BLACK_SHEERPANE block_item("Black sheerpane", "icons/blocks/black_sheerpane.png", blocks::BLACK_SHEERPANE);
    440 GOLD_SILTMIX block_item("Gold siltmix", "icons/blocks/gold_siltmix.png", blocks::GOLD_SILTMIX);
    441 SKY_SILTMIX block_item("Sky siltmix", "icons/blocks/sky_siltmix.png", blocks::SKY_SILTMIX);
    442 ROSE_SILTMIX block_item("Rose siltmix", "icons/blocks/rose_siltmix.png", blocks::ROSE_SILTMIX);
    443 MINT_SILTMIX block_item("Mint siltmix", "icons/blocks/mint_siltmix.png", blocks::MINT_SILTMIX);
    444 EMBER_SILTMIX block_item("Ember siltmix", "icons/blocks/ember_siltmix.png", blocks::EMBER_SILTMIX);
    445 BLACK_SILTMIX block_item("Black siltmix", "icons/blocks/black_siltmix.png", blocks::BLACK_SILTMIX);
    446 GOLD_SETSTONE block_item("Gold setstone", "icons/blocks/gold_setstone.png", blocks::GOLD_SETSTONE);
    447 SKY_SETSTONE block_item("Sky setstone", "icons/blocks/sky_setstone.png", blocks::SKY_SETSTONE);
    448 ROSE_SETSTONE block_item("Rose setstone", "icons/blocks/rose_setstone.png", blocks::ROSE_SETSTONE);
    449 MINT_SETSTONE block_item("Mint setstone", "icons/blocks/mint_setstone.png", blocks::MINT_SETSTONE);
    450 EMBER_SETSTONE block_item("Ember setstone", "icons/blocks/ember_setstone.png", blocks::EMBER_SETSTONE);
    451 BLACK_SETSTONE block_item("Black setstone", "icons/blocks/black_setstone.png", blocks::BLACK_SETSTONE);
    452 GOLD_FLOORWEAVE block_item("Gold floorweave", "icons/blocks/gold_floorweave.png", blocks::GOLD_FLOORWEAVE);
    453 SKY_FLOORWEAVE block_item("Sky floorweave", "icons/blocks/sky_floorweave.png", blocks::SKY_FLOORWEAVE);
    454 ROSE_FLOORWEAVE block_item("Rose floorweave", "icons/blocks/rose_floorweave.png", blocks::ROSE_FLOORWEAVE);
    455 MINT_FLOORWEAVE block_item("Mint floorweave", "icons/blocks/mint_floorweave.png", blocks::MINT_FLOORWEAVE);
    456 EMBER_FLOORWEAVE block_item("Ember floorweave", "icons/blocks/ember_floorweave.png", blocks::EMBER_FLOORWEAVE);
    457 BLACK_FLOORWEAVE block_item("Black floorweave", "icons/blocks/black_floorweave.png", blocks::BLACK_FLOORWEAVE);
    458 GOLD_BED block_item("Gold bed", "icons/blocks/gold_bed.png", blocks::GOLD_BED);
    459 SKY_BED block_item("Sky bed", "icons/blocks/sky_bed.png", blocks::SKY_BED);
    460 ROSE_BED block_item("Rose bed", "icons/blocks/rose_bed.png", blocks::ROSE_BED);
    461 MINT_BED block_item("Mint bed", "icons/blocks/mint_bed.png", blocks::MINT_BED);
    462 EMBER_BED block_item("Ember bed", "icons/blocks/ember_bed.png", blocks::EMBER_BED);
    463 BLACK_BED block_item("Black bed", "icons/blocks/black_bed.png", blocks::BLACK_BED);
    464 COMBWICK decor::COMBWICK;
    465 HANGCHAIN decor::HANGCHAIN;
    466 RIGPOLE rig::RIGPOLE;
    467 RIGPLANK rig::RIGPLANK;
    468 HEXCANVAS rig::HEXCANVAS;
    469 FIRERING rig::FIRERING;
    470 SHEAF_BALE block_item("Sheaf bale", "icons/blocks/sheaf_bale.png", blocks::SHEAF_BALE);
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
    483 RAINMOSS block_item("Rainmoss", "icons/blocks/rainmoss.png", blocks::RAINMOSS);
    484 LANTERN_VINE builder(Group::Farm, block_item("Lantern vine", "icons/blocks/lantern_vine.png", blocks::LANTERN_VINE));
    485 LIME_SHELF block_item("Lime shelf", "icons/blocks/lime_shelf.png", blocks::LIME_SHELF);
    486 ROOF_FANG block_item("Roof fang", "icons/blocks/roof_fang.png", blocks::ROOF_FANG);
    487 FLOOR_FANG block_item("Floor fang", "icons/blocks/floor_fang.png", blocks::FLOOR_FANG);
    488 CHOIR_SEED block_item("Choir seed", "icons/blocks/choir_seed.png", blocks::CHOIR_SEED);
    489 CHOIR_CRYSTAL block_item("Choir crystal", "icons/blocks/choir_crystal.png", blocks::CHOIR_CRYSTAL);
    490 HUSH_FELT block_item("Hush felt", "icons/blocks/hush_felt.png", blocks::HUSH_FELT);
    491 HUSH_FROND block_item("Hush frond", "icons/blocks/hush_frond.png", blocks::HUSH_FROND);
    492 POOLSKIP_PAIL ItemDef { name: "Poolskip pail", max_stack: 1, model: Model::Ingot(COPPER_COLOUR), icon: Some("icons/items/poolskip_pail.png"), ..PLAIN };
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
    505 NIGHT_PLUME wildlife::part("Night plume", "icons/items/night_plume.png", [0.6,0.4,1.]);
    506 CLASP_THREAD wildlife::part("Clasp thread", "icons/items/clasp_thread.png", [0.73,0.86,0.74]);
    507 OCHRE_SCALE wildlife::part("Ochre scale", "icons/items/ochre_scale.png", [1.,0.56,0.19]);
    508 PIT_TOOTH wildlife::part("Pit tooth", "icons/items/pit_tooth.png", [0.97,0.9,0.68]);
    509 FOLD_HIDE wildlife::part("Fold hide", "icons/items/fold_hide.png", [0.4,0.29,0.42]);
    510 REED_JELLY wildlife::part("Reed jelly", "icons/items/reed_jelly.png", [0.46,0.92,0.33]);
    511 WICK_DROP wildlife::part("Wick drop", "icons/items/wick_drop.png", [1.,0.89,0.17]);
    512 PETAL_DUST wildlife::part("Petal dust", "icons/items/petal_dust.png", [0.99,0.36,0.67]);
    513 PITSTONE builder(Group::Blocks, block_item("Pitstone", "icons/blocks/pitstone.png", blocks::PITSTONE));
    514 SKY_TUBE festival::TUBE;
    515 GOLD_RING festival::charge("Gold ring charge", "icons/items/gold_ring_charge.png", 0);
    516 GOLD_BLOOM festival::charge("Gold bloom charge", "icons/items/gold_bloom_charge.png", 0);
    517 SKY_RING festival::charge("Sky ring charge", "icons/items/sky_ring_charge.png", 1);
    518 SKY_BLOOM festival::charge("Sky bloom charge", "icons/items/sky_bloom_charge.png", 1);
    519 ROSE_RING festival::charge("Rose ring charge", "icons/items/rose_ring_charge.png", 2);
    520 ROSE_BLOOM festival::charge("Rose bloom charge", "icons/items/rose_bloom_charge.png", 2);
    521 MINT_RING festival::charge("Mint ring charge", "icons/items/mint_ring_charge.png", 3);
    522 MINT_BLOOM festival::charge("Mint bloom charge", "icons/items/mint_bloom_charge.png", 3);
    523 EMBER_RING festival::charge("Ember ring charge", "icons/items/ember_ring_charge.png", 4);
    524 EMBER_BLOOM festival::charge("Ember bloom charge", "icons/items/ember_bloom_charge.png", 4);
    525 BLACK_RING festival::charge("Black ring charge", "icons/items/black_ring_charge.png", 5);
    526 BLACK_BLOOM festival::charge("Black bloom charge", "icons/items/black_bloom_charge.png", 5);
    527 WAKER_HEAD grouped(Group::Blocks, block_item("Waker mask", "icons/blocks/waker_mask.png", blocks::WAKER_HEAD));
    528 CALL_IRON_WARDEN call("Iron warden callstone", Kind::IronWarden);
    529 CALL_DRIFTLING call("Driftling callstone", Kind::Driftling);
    530 TREASURE_CHART ItemDef {
        name: "Treasure chart",
        group: Some(Group::Tools),
        max_stack: 1,
        off_hand: true,
        map_scale: Some(0),
        model: Model::Chunk([0.84, 0.76, 0.56]),
        icon: Some("icons/items/treasure_chart.png"),
        ..PLAIN
    };
    531 CINDERSLAG fireproof(grouped(Group::Realm, ItemDef { icon: Some("icons/items/cinderslag.png"), name: "Cinderslag", model: Model::Chunk(EMBER_COLOUR), ..PLAIN }));
    532 EMBERSTEEL_BAR fireproof(grouped(Group::Realm, ItemDef { icon: Some("icons/items/embersteel_bar.png"), name: "Embersteel bar", model: Model::Ingot(EMBER_COLOUR), ..PLAIN }));
    533 TEMPER_BENCH block_item("Tempering bench", "icons/blocks/tempering_bench.png", blocks::TEMPER_BENCH);
    534 PLACE_SLAG_ORE builder(Group::Realm, block_item("Cinderslag vein", "icons/blocks/cinderslag_vein.png", blocks::SLAG_ORE));
    535 EMBERSTEEL_PICK fireproof(grouped(Group::Tools, tool("Embersteel pick", "icons/items/embersteel_pick.png", Model::Pick(EMBER_COLOUR), ToolClass::Pick, 7, &[(ToolClass::Pick, 17.5), (ToolClass::Shovel, 4.5), (ToolClass::Axe, 3.5)], 8.5, 1600)));
    536 EMBERSTEEL_SHOVEL fireproof(grouped(Group::Tools, tool("Embersteel shovel", "icons/items/embersteel_shovel.png", Model::Shovel(EMBER_COLOUR), ToolClass::Shovel, 7, &[(ToolClass::Shovel, 12.0)], 5.5, 1200)));
    537 EMBERSTEEL_AXE fireproof(grouped(Group::Tools, tool("Embersteel axe", "icons/items/embersteel_axe.png", Model::Axe(EMBER_COLOUR), ToolClass::Axe, 7, &[(ToolClass::Axe, 12.0)], 10.0, 1200)));
    538 EMBERSTEEL_HOE fireproof(grouped(Group::Tools, tool("Embersteel hoe", "icons/items/embersteel_hoe.png", Model::Pick(EMBER_COLOUR), ToolClass::Hoe, 7, &[(ToolClass::Hoe, 3.5)], 3.5, 800)));
    539 EMBERSTEEL_SWORD fireproof(grouped(Group::Tools, sword("Embersteel sword", "icons/items/embersteel_sword.png", EMBER_COLOUR, 7, 18.0, 1600, 12.0)));
    540 EMBERSTEEL_HELM fireproof(grouped(Group::Armour, armour("Embersteel helm", "icons/items/embersteel_helm.png", Head, EMBER_COLOUR, looks::EMBER_WORN, 4.5, 650)));
    541 EMBERSTEEL_CUIRASS fireproof(grouped(Group::Armour, armour("Embersteel mantle", "icons/items/embersteel_mantle.png", Body, EMBER_COLOUR, looks::EMBER_WORN, 14.0, 950)));
    542 EMBERSTEEL_GREAVES fireproof(grouped(Group::Armour, armour("Embersteel greaves", "icons/items/embersteel_greaves.png", Legs, EMBER_COLOUR, looks::EMBER_WORN, 8.0, 650)));
    543 EMBERSTEEL_BOOTS fireproof(grouped(Group::Armour, armour("Embersteel boots", "icons/items/embersteel_boots.png", Feet, EMBER_COLOUR, looks::EMBER_WORN, 4.5, 650)));
    544 REEL_BOX grouped(Group::Signals, block_item("Reel box", "icons/blocks/reel_box.png", blocks::REEL_BOX));
    545 REEL_HORIZON reel("Horizon reel", "icons/reels/horizon_reel.png", [0.94, 0.78, 0.38]);
    546 REEL_PLAINS reel("Sunlit plains reel", "icons/reels/sunlit_plains_reel.png", [0.46, 0.82, 0.38]);
    547 REEL_STARLIGHT reel("Starlight drift reel", "icons/reels/starlight_drift_reel.png", [0.36, 0.52, 0.88]);
    548 REEL_HOLLOW reel("Hollow stone reel", "icons/reels/hollow_stone_reel.png", [0.48, 0.78, 0.86]);
    549 REEL_EMBER reel("Ember vault reel", "icons/reels/ember_vault_reel.png", [0.96, 0.52, 0.18]);
    550 REEL_COURT reel("Lantern court reel", "icons/reels/lantern_court_reel.png", [0.92, 0.76, 0.30]);
    551 REEL_HEARTLIGHT reel("Heartlight reel", "icons/reels/heartlight_reel.png", [0.92, 0.50, 0.80]);
    552 REEL_KEEPER reel("Keeper's round reel", "icons/reels/keepers_round_reel.png", [0.84, 0.22, 0.30]);
    553 CRANK_BOW grouped(Group::Tools, ItemDef {
        name: "Crank bow",
        bow: true,
        draw: 1.85,
        durability: 320,
        max_stack: 1,
        icon: Some("icons/items/crank_bow.png"),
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
        icon: Some("icons/items/tide_spear.png"),
        model: Model::Sword([0.32, 0.80, 0.84]),
        ..PLAIN
    });
    555 GUIDE_BOOK ItemDef { name: "Guide book", max_stack: 1, icon: Some("icons/items/guide_book.png"), model: Model::Ingot([0.18, 0.46, 0.40]), ..PLAIN };
    556 PLACE_VAULT_SHUTTER builder(Group::Signals, block_item("Vault shutter", "icons/blocks/vault_shutter.png", blocks::VAULT_SHUTTER));
}

const fn reel(name: &'static str, icon: &'static str, colour: [f32; 3]) -> ItemDef {
    ItemDef {
        name,
        group: Some(Group::Signals),
        max_stack: 1,
        model: Model::Chunk(colour),
        icon: Some(icon),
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
