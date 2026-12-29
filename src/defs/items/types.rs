//! Data types for rows of the item table (`defs/items.rs`).

use super::tonics;
use crate::defs::blocks::{Block, ToolClass};
use crate::defs::creatures::Kind;
use crate::defs::looks::Material;
use crate::defs::shots::Shot;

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

#[derive(Clone, Copy, Debug)]
pub struct ItemDef {
    pub tonic: Option<tonics::Tonic>,
    pub(super) group: Option<Group>,
    pub creative_only: bool,
    pub summons: Option<Kind>,
    pub name: &'static str,
    /// Air denotes an empty bucket.
    pub cast: Option<Shot>,
    pub compost: bool,
    pub bucket: Option<Block>,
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
    /// path under `assets/` for this item's 16x16 PNG picture; None for empty hand and callstones
    pub icon: Option<&'static str>,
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

pub(super) const PLAIN: ItemDef = ItemDef {
    tonic: None,
    name: "",
    group: None,
    creative_only: false,
    summons: None,
    cast: None,
    compost: false,
    bucket: None,
    nutrition: 0,
    returns: None,
    sows: None,
    places: None,
    tool: None,
    damage: 2.0,
    attack_cooldown: 0.30,
    knockback: 6.0,
    max_stack: 64,
    durability: 0,
    model: Model::Block,
    icon: None,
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
