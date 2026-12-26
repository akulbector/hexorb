//! The item table: everything that can be held in the inventory. Item ids
//! are separate from block ids; an item that can be placed names its block
//! in `places`. See `defs/mod.rs` for how to add an item.

use super::blocks::{self, Block, ToolClass};

/// An item id. Ids are saved in world files, so an item keeps its id
/// forever; new items take the next free id.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Item(pub u16);

/// Digging properties of a tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool {
    pub class: ToolClass,
    /// 1 wood, 2 stone, 3 glimmer
    pub tier: u8,
    /// dig speed multiplier for blocks of each tool class; 1 for others
    pub speeds: &'static [(ToolClass, f32)],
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
    /// a cross-shaped gem of this colour
    Gem([f32; 3]),
}

#[derive(Clone, Copy, Debug)]
pub struct ItemDef {
    pub name: &'static str,
    pub places: Option<Block>,
    pub tool: Option<Tool>,
    /// damage dealt when hitting with it
    pub damage: f32,
    /// largest stack in one slot (not enforced yet)
    pub max_stack: u16,
    /// uses before it breaks, 0 if it never wears out (not enforced yet)
    pub durability: u16,
    pub icon: Icon,
}

const PLAIN: ItemDef = ItemDef { name: "", places: None, tool: None, damage: 2.0, max_stack: 64, durability: 0, icon: Icon::Block };

const fn block_item(name: &'static str, b: Block) -> ItemDef {
    ItemDef { name, places: Some(b), ..PLAIN }
}

const fn tool(name: &'static str, icon: Icon, class: ToolClass, tier: u8, speeds: &'static [(ToolClass, f32)], damage: f32, durability: u16) -> ItemDef {
    ItemDef { name, tool: Some(Tool { class, tier, speeds }), damage, max_stack: 1, durability, icon, ..PLAIN }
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
const GLIMMER_COLOUR: [f32; 3] = [0.45, 0.85, 0.95];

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
    13 WOOD_PICK tool("Wood pick", Icon::Pick(WOOD_COLOUR), ToolClass::Pick, 1, &[(ToolClass::Pick, 2.0)], 4.0, 60);
    14 STONE_PICK tool("Stone pick", Icon::Pick([0.55, 0.55, 0.58]), ToolClass::Pick, 2, &[(ToolClass::Pick, 3.5)], 4.0, 130);
    15 GLIMMER_PICK tool("Glimmer pick", Icon::Pick(GLIMMER_COLOUR), ToolClass::Pick, 3, &[(ToolClass::Pick, 6.0), (ToolClass::Shovel, 1.5)], 5.0, 250);
    16 WOOD_SHOVEL tool("Wood shovel", Icon::Shovel(WOOD_COLOUR), ToolClass::Shovel, 1, &[(ToolClass::Shovel, 3.0)], 4.0, 60);
    17 GLIMMER ItemDef { name: "Glimmer", icon: Icon::Gem(GLIMMER_COLOUR), ..PLAIN };
}

impl Item {
    #[inline]
    pub fn def(self) -> &'static ItemDef {
        &ITEMS[self.0 as usize]
    }
    pub fn name(self) -> &'static str {
        self.def().name
    }
    pub fn is_tool(self) -> bool {
        self.def().tool.is_some()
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
    ensure!(NOTHING.def().places.is_none() && NOTHING.def().tool.is_none(), "item 0 must be the empty hand");
    for (i, d) in ITEMS.iter().enumerate() {
        let n = d.name;
        ensure!(!n.is_empty(), "item {i} has no name");
        ensure!(ITEMS.iter().filter(|o| o.name == n).count() == 1, "{n}: item names must be unique");
        ensure!(d.max_stack >= 1, "{n}: max stack must be at least 1");
        ensure!(d.damage > 0.0, "{n}: damage must be positive");
        if let Some(b) = d.places {
            ensure!((b.0 as usize) < blocks::BLOCKS.len() && b != blocks::AIR, "{n}: places no block");
            ensure!(Item::placing(b) == Some(Item(i as u16)), "{n}: another item places the same block");
            ensure!(d.icon == Icon::Block && d.tool.is_none(), "{n}: a placeable item shows its block and is not a tool");
        }
        match d.tool {
            Some(t) => {
                ensure!(d.max_stack == 1 && d.durability > 0, "{n}: tools do not stack and wear out");
                ensure!(t.tier >= 1, "{n}: tool tiers start at 1");
                ensure!(t.speeds.iter().any(|(c, s)| *c == t.class && *s > 1.0), "{n}: a tool digs its own class faster");
            }
            None => ensure!(d.durability == 0, "{n}: only tools wear out"),
        }
    }
    Ok(())
}
