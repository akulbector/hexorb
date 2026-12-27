use super::*;

pub(super) const ROW_AIR: BlockDef = BlockDef { name: "Air", solid: false, opaque: false, spawn_on: false, dim: 0, ..SOLID };

pub(super) const ROW_STONE: BlockDef = BlockDef { name: "Stone", drop: Some(items::STONE), hardness: 3.0, tool: ToolClass::Pick, min_tier: 1, look: Look::speckle(STONE_GREY, 0.85, 0.25), colour: STONE_GREY, sound: Sound::Stone, ..SOLID };

pub(super) const ROW_DIRT: BlockDef = BlockDef { tick: Some((300, 900, Tick::Spread)), name: "Dirt", drop: Some(items::DIRT), hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle(DIRT_BROWN, 0.85, 0.25), colour: DIRT_BROWN, soil: true, ..SOLID };

pub(super) const ROW_GRASS: BlockDef = BlockDef {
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

pub(super) const ROW_SAND: BlockDef = BlockDef { name: "Sand", drop: Some(items::SAND), hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle([0.86, 0.80, 0.55], 0.92, 0.12), colour: [0.86, 0.80, 0.55], sound: Sound::Sand, ..SOLID };

pub(super) const ROW_WATER: BlockDef = BlockDef { name: "Water", fluid: Some(Fluid::Water), dim: 1, translucent: true, look: Look::flat([0.20, 0.40, 0.80]), colour: [0.20, 0.40, 0.80], ..FLUID };

pub(super) const ROW_SNOW: BlockDef = BlockDef { name: "Snow", drop: Some(items::SNOW), hardness: 0.75, tool: ToolClass::Shovel, look: Look::speckle([0.93, 0.95, 0.98], 0.95, 0.06), colour: [0.95, 0.96, 0.98], sound: Sound::Sand, ..SOLID };

pub(super) const ROW_BEDROCK: BlockDef = BlockDef { name: "Bedrock", hardness: UNBREAKABLE, look: Look::speckle([0.15, 0.15, 0.16], 0.6, 0.6), colour: [0.15, 0.15, 0.16], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_ORE: BlockDef = BlockDef {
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

pub(super) const ROW_LAVA: BlockDef = BlockDef {
    name: "Lava",
    fluid: Some(Fluid::Lava),
    light: 15,
    dim: 2,
    look: Look::flat([0.85, 0.22, 0.03]).with(Pattern::Molten, [1.0, 0.75, 0.2], [0.0; 3]).glowing(),
    colour: [1.0, 0.45, 0.10],
    ..FLUID
};

pub(super) const ROW_IRON_ORE: BlockDef = BlockDef {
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

pub(super) const ROW_FROST_GRASS: BlockDef = BlockDef {
    name: "Frost turf",
    hardness: 0.75,
    tool: ToolClass::Shovel,
    drop: Some(items::DIRT),
    look: Look::speckle([0.24, 0.46, 0.36], 0.85, 0.22).with(Pattern::Capped, [0.24, 0.44, 0.35], DIRT_BROWN),
    colour: [0.24, 0.46, 0.36],
    soil: true,
    ..SOLID
};

pub(super) const ROW_DRY_GRASS: BlockDef = BlockDef {
    name: "Scrub turf",
    hardness: 0.75,
    tool: ToolClass::Shovel,
    drop: Some(items::DIRT),
    look: Look::speckle([0.58, 0.54, 0.23], 0.85, 0.22).with(Pattern::Capped, [0.55, 0.50, 0.22], DIRT_BROWN),
    colour: [0.58, 0.54, 0.23],
    soil: true,
    ..SOLID
};

pub(super) const ROW_PEAT_TURF: BlockDef = BlockDef {
    name: "Fen turf",
    hardness: 0.75,
    tool: ToolClass::Shovel,
    drop: Some(items::DIRT),
    look: Look::speckle([0.23, 0.36, 0.18], 0.82, 0.28).with(Pattern::Capped, [0.22, 0.34, 0.17], [0.34, 0.31, 0.26]),
    colour: [0.23, 0.36, 0.18],
    soil: true,
    ..SOLID
};

pub(super) const ROW_CLAY_MUD: BlockDef = BlockDef {
    name: "Silt",
    hardness: 0.85,
    tool: ToolClass::Shovel,
    drop: Some(items::CLAY_MUD),
    look: Look::speckle([0.39, 0.36, 0.32], 0.86, 0.20),
    colour: [0.39, 0.36, 0.32],
    soil: true,
    ..SOLID
};

pub(super) const ROW_RED_SAND: BlockDef = BlockDef {
    name: "Ochre sand",
    hardness: 0.75,
    tool: ToolClass::Shovel,
    drop: Some(items::RED_SAND),
    look: Look::speckle([0.84, 0.56, 0.30], 0.90, 0.15),
    colour: [0.84, 0.56, 0.30],
    sound: Sound::Sand,
    ..SOLID
};

pub(super) const ROW_SANDSTONE: BlockDef = BlockDef {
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

pub(super) const ROW_FROST_ICE: BlockDef = BlockDef {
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

pub(super) const ROW_BASALT: BlockDef = BlockDef {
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

pub(super) const ROW_PRISM_TURF: BlockDef = BlockDef {
    name: "Prism turf",
    hardness: 0.85,
    tool: ToolClass::Shovel,
    drop: Some(items::DIRT),
    look: Look::speckle([0.24, 0.56, 0.60], 0.85, 0.24).with(Pattern::Capped, [0.38, 0.42, 0.70], [0.24, 0.24, 0.30]),
    colour: [0.24, 0.56, 0.60],
    soil: true,
    ..SOLID
};

pub(super) const ROW_COAL_ORE: BlockDef = BlockDef {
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

pub(super) const ROW_COPPER_ORE: BlockDef = BlockDef {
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

pub(super) const ROW_ASTRAL_ORE: BlockDef = BlockDef {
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
