//! The block table: one row per block with everything the game asks about
//! a block. See the module comment in `defs/mod.rs` for how to add one.

use super::looks::{Look, Material, Pattern};
use crate::craft::{self, Item};

/// A block id. Ids are saved in world files, so a block keeps its id
/// forever; new blocks take the next free id.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(transparent)]
pub struct Block(pub u8);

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
}

/// What breaking a block gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drop {
    Nothing,
    /// the item that places this block
    Itself,
    Item(Item),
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
pub struct BlockDef {
    pub name: &'static str,
    /// blocks movement and can be targeted and dug
    pub solid: bool,
    /// hides the faces of neighbouring blocks
    pub opaque: bool,
    pub fluid: Option<Fluid>,
    /// seconds to dig by hand; `UNBREAKABLE` for blocks that cannot be dug
    pub hardness: f32,
    pub tool: ToolClass,
    pub drop: Drop,
    /// light given off, 0 to 15; for now only blocks that give light are
    /// drawn at full brightness
    pub light: u8,
    pub look: Look,
    /// colour of the inventory icon
    pub icon: [f32; 3],
    pub sound: Sound,
    /// players and creatures may spawn standing on it
    pub spawn_on: bool,
}

pub const UNBREAKABLE: f32 = f32::INFINITY;

impl BlockDef {
    pub fn breakable(&self) -> bool {
        self.hardness.is_finite()
    }
}

/// Defaults for a row; rows override what differs.
const SOLID: BlockDef = BlockDef {
    name: "",
    solid: true,
    opaque: true,
    fluid: None,
    hardness: 1.0,
    tool: ToolClass::None,
    drop: Drop::Itself,
    light: 0,
    look: Look::flat([1.0, 0.0, 1.0]),
    icon: [1.0, 0.0, 1.0],
    sound: Sound::Soft,
    spawn_on: true,
};
const FLUID: BlockDef = BlockDef { solid: false, opaque: false, drop: Drop::Nothing, spawn_on: false, ..SOLID };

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
const DIRT_BROWN: [f32; 3] = [0.47, 0.33, 0.22];

blocks! {
    0 AIR BlockDef { name: "Air", solid: false, opaque: false, drop: Drop::Nothing, spawn_on: false, ..SOLID };
    1 STONE BlockDef { name: "Stone", hardness: 3.0, tool: ToolClass::Pick, look: Look::speckle(STONE_GREY, 0.85, 0.25), icon: STONE_GREY, sound: Sound::Stone, ..SOLID };
    2 DIRT BlockDef { name: "Dirt", hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle(DIRT_BROWN, 0.85, 0.25), icon: DIRT_BROWN, ..SOLID };
    3 GRASS BlockDef {
        name: "Grass",
        hardness: 0.75,
        tool: ToolClass::Shovel,
        drop: Drop::Item(DIRT.0),
        look: Look::speckle([0.33, 0.62, 0.25], 0.85, 0.25).with(Pattern::Capped, [0.33, 0.60, 0.25], DIRT_BROWN),
        icon: [0.33, 0.62, 0.25],
        ..SOLID
    };
    4 SAND BlockDef { name: "Sand", hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle([0.86, 0.80, 0.55], 0.92, 0.12), icon: [0.86, 0.80, 0.55], sound: Sound::Sand, ..SOLID };
    5 WATER BlockDef { name: "Water", fluid: Some(Fluid::Water), look: Look::flat([0.20, 0.40, 0.80]), icon: [0.20, 0.40, 0.80], ..FLUID };
    6 LOG BlockDef {
        name: "Log",
        hardness: 1.5,
        look: Look::speckle([0.42, 0.30, 0.17], 1.0, 0.0).with(Pattern::Rings, [0.72, 0.56, 0.34], [0.55, 0.40, 0.22]),
        icon: [0.45, 0.32, 0.18],
        sound: Sound::Wood,
        spawn_on: false,
        ..SOLID
    };
    7 LEAVES BlockDef { name: "Leaves", hardness: 0.3, look: Look::speckle([0.20, 0.48, 0.18], 0.6, 0.5), icon: [0.20, 0.48, 0.18], spawn_on: false, ..SOLID };
    8 SNOW BlockDef { name: "Snow", hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle([0.93, 0.95, 0.98], 0.95, 0.06), icon: [0.95, 0.96, 0.98], sound: Sound::Sand, ..SOLID };
    9 BEDROCK BlockDef { name: "Bedrock", hardness: UNBREAKABLE, drop: Drop::Nothing, look: Look::speckle([0.15, 0.15, 0.16], 0.6, 0.6), icon: [0.15, 0.15, 0.16], sound: Sound::Stone, ..SOLID };
    10 PLANKS BlockDef {
        name: "Planks",
        hardness: 1.5,
        look: Look::speckle([0.74, 0.58, 0.36], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
        icon: [0.74, 0.58, 0.36],
        sound: Sound::Wood,
        ..SOLID
    };
    11 BRICK BlockDef {
        name: "Brick",
        hardness: 3.5,
        tool: ToolClass::Pick,
        look: Look::speckle([0.66, 0.28, 0.22], 0.9, 0.15).with(Pattern::Bricks, [0.75, 0.73, 0.68], [0.0; 3]),
        icon: [0.66, 0.28, 0.22],
        sound: Sound::Stone,
        ..SOLID
    };
    12 ORE BlockDef {
        name: "Glimmer ore",
        hardness: 4.5,
        tool: ToolClass::Pick,
        drop: Drop::Item(craft::GLIMMER),
        look: Look::speckle(STONE_GREY, 0.85, 0.25).with(Pattern::Flecks, [0.45, 0.88, 0.98], [0.0; 3]),
        icon: [0.40, 0.55, 0.60],
        sound: Sound::Stone,
        ..SOLID
    };
    13 LAMP BlockDef {
        name: "Lamp",
        hardness: 0.8,
        tool: ToolClass::Pick,
        light: 15,
        look: Look::speckle([1.0, 0.86, 0.45], 0.9, 0.1),
        icon: [1.0, 0.86, 0.45],
        sound: Sound::Stone,
        ..SOLID
    };
    14 LAVA BlockDef {
        name: "Lava",
        fluid: Some(Fluid::Lava),
        light: 15,
        look: Look::flat([0.85, 0.22, 0.03]).with(Pattern::Molten, [1.0, 0.75, 0.2], [0.0; 3]),
        icon: [1.0, 0.45, 0.10],
        ..FLUID
    };
}

impl Block {
    #[inline]
    pub fn def(self) -> &'static BlockDef {
        &BLOCKS[crate::world::canonical(self).0 as usize]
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
    /// Palette entry the shader draws this block with.
    pub fn material(self) -> Material {
        self.0
    }
}

impl std::fmt::Display for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::looks::FIGURE_MATERIAL_BASE;
    use super::*;

    #[test]
    fn every_block_row_is_consistent() {
        assert_eq!(BLOCKS[AIR.0 as usize].name, "Air");
        for (i, d) in BLOCKS.iter().enumerate() {
            assert!(!d.name.is_empty(), "block {i} has no name");
            assert!(i < FIGURE_MATERIAL_BASE, "block {i} does not fit the shader palette");
            assert!(d.light <= 15, "{}: light above 15", d.name);
            assert!(d.hardness > 0.0, "{}: hardness must be positive", d.name);
            if d.opaque {
                assert!(d.solid, "{}: opaque blocks must be solid", d.name);
            }
            if d.fluid.is_some() {
                assert!(!d.solid && !d.opaque && d.drop == Drop::Nothing, "{}: fluids are not solid and drop nothing", d.name);
            }
            if d.spawn_on {
                assert!(d.solid, "{}: can only spawn on solid blocks", d.name);
            }
            if !d.breakable() {
                assert_eq!(d.drop, Drop::Nothing, "{}: unbreakable blocks drop nothing", d.name);
            }
            let names = BLOCKS.iter().filter(|o| o.name == d.name).count();
            assert_eq!(names, 1, "{}: block names must be unique", d.name);
        }
    }
}
