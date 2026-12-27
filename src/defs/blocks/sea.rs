use super::*;

pub(super) const ROW_SEA_GRASS: BlockDef = BlockDef {
    name: "Sea grass",
    drop: Some(items::KELP),
    drop_chance: 0.30,
    submerged: true,
    dim: 1,
    look: Look::speckle([0.16, 0.56, 0.36], 0.85, 0.24).with(Pattern::Plant, [0.28, 0.72, 0.44], [11.0, 0.08, 0.0]),
    colour: [0.22, 0.64, 0.40],
    ..PLANT
};

pub(super) const ROW_KELP: BlockDef = BlockDef {
    name: "Kelp",
    drop: Some(items::KELP),
    submerged: true,
    dim: 1,
    look: Look::speckle([0.14, 0.46, 0.24], 0.84, 0.24).with(Pattern::Plant, [0.24, 0.62, 0.30], [12.0, 0.12, 0.0]),
    colour: [0.18, 0.52, 0.26],
    ..PLANT
};

pub(super) const ROW_KELP_BUNDLE: BlockDef = BlockDef {
    name: "Kelp bundle",
    drop: Some(items::KELP_BUNDLE),
    hardness: 0.9,
    tool: ToolClass::Axe,
    look: Look::speckle([0.22, 0.36, 0.18], 0.86, 0.22).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.22, 0.36, 0.18],
    sound: Sound::Soft,
    ..SOLID
};

pub(super) const ROW_CORAL_ROSE: BlockDef = BlockDef {
    name: "Rose coral",
    tick: Some((90, 40, Tick::CoralDry(CORAL_DEAD))),
    drop: Some(items::CORAL_ROSE),
    hardness: 1.4,
    tool: ToolClass::Pick,
    look: Look::speckle([0.86, 0.32, 0.44], 0.82, 0.28).with(Pattern::Flecks, [0.98, 0.56, 0.64], [0.0; 3]),
    colour: [0.86, 0.32, 0.44],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_CORAL_AMBER: BlockDef = BlockDef {
    name: "Amber coral",
    tick: Some((90, 40, Tick::CoralDry(CORAL_DEAD))),
    drop: Some(items::CORAL_AMBER),
    hardness: 1.4,
    tool: ToolClass::Pick,
    look: Look::speckle([0.90, 0.58, 0.18], 0.82, 0.28).with(Pattern::Flecks, [1.00, 0.80, 0.34], [0.0; 3]),
    colour: [0.90, 0.58, 0.18],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_CORAL_TEAL: BlockDef = BlockDef {
    name: "Teal coral",
    tick: Some((90, 40, Tick::CoralDry(CORAL_DEAD))),
    drop: Some(items::CORAL_TEAL),
    hardness: 1.4,
    tool: ToolClass::Pick,
    look: Look::speckle([0.16, 0.68, 0.72], 0.82, 0.28).with(Pattern::Flecks, [0.42, 0.90, 0.88], [0.0; 3]),
    colour: [0.16, 0.68, 0.72],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_CORAL_DEAD: BlockDef = BlockDef {
    name: "Grey coral",
    drop: Some(items::CORAL_DEAD),
    hardness: 1.6,
    tool: ToolClass::Pick,
    look: Look::speckle([0.52, 0.53, 0.54], 0.80, 0.30).with(Pattern::Flecks, [0.66, 0.67, 0.68], [0.0; 3]),
    colour: [0.54, 0.55, 0.56],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_CORAL_BRICK: BlockDef = BlockDef {
    name: "Coral brick",
    drop: Some(items::CORAL_BRICK),
    hardness: 2.8,
    tool: ToolClass::Pick,
    min_tier: 1,
    look: Look::speckle([0.76, 0.64, 0.58], 0.88, 0.18).with(Pattern::Bricks, [0.88, 0.82, 0.74], [0.0; 3]),
    colour: [0.76, 0.64, 0.58],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_ABYSS_STONE: BlockDef = BlockDef {
    name: "Abyssal shale",
    drop: Some(items::ABYSS_STONE),
    hardness: 3.6,
    tool: ToolClass::Pick,
    min_tier: 1,
    look: Look::speckle([0.17, 0.20, 0.28], 0.78, 0.30),
    colour: [0.17, 0.20, 0.28],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_BRINE_BULB: BlockDef = BlockDef {
    name: "Brine bulb",
    drop: Some(items::BRINE_BULB),
    submerged: true,
    light: 11,
    dim: 1,
    look: Look::speckle([0.14, 0.42, 0.46], 0.88, 0.16).with(Pattern::Plant, [0.38, 0.98, 0.88], [13.0, 0.04, 0.0]).glowing(),
    colour: [0.38, 0.98, 0.88],
    ..PLANT
};

pub(super) const ROW_BRINE_VENT: BlockDef = BlockDef {
    name: "Brine vent",
    drop: Some(items::ABYSS_STONE),
    hardness: 3.4,
    tool: ToolClass::Pick,
    min_tier: 1,
    light: 5,
    look: Look::speckle([0.15, 0.18, 0.25], 0.76, 0.30).with(Pattern::Flecks, [0.46, 0.90, 0.96], [0.0; 3]),
    colour: [0.24, 0.44, 0.52],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_SEA_LAMP: BlockDef = BlockDef {
    name: "Sea lamp",
    drop: Some(items::SEA_LAMP),
    hardness: 1.0,
    tool: ToolClass::Pick,
    light: 15,
    look: Look::speckle([0.46, 0.95, 0.92], 0.90, 0.14).with(Pattern::Bricks, [0.20, 0.52, 0.56], [0.0; 3]).glowing(),
    colour: [0.46, 0.95, 0.92],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_SEA_SPONGE: BlockDef = BlockDef {
    name: "Sea sponge",
    drop: Some(items::SEA_SPONGE),
    hardness: 0.7,
    look: Look::speckle([0.88, 0.76, 0.26], 0.84, 0.24).with(Pattern::Flecks, [0.56, 0.46, 0.14], [0.0; 3]),
    colour: [0.88, 0.76, 0.26],
    sound: Sound::Soft,
    ..SOLID
};

pub(super) const ROW_WET_SPONGE: BlockDef = BlockDef {
    name: "Wet sponge",
    drop: Some(items::WET_SPONGE),
    hardness: 0.8,
    look: Look::speckle([0.52, 0.56, 0.22], 0.82, 0.26).with(Pattern::Flecks, [0.24, 0.32, 0.16], [0.0; 3]),
    colour: [0.52, 0.56, 0.22],
    sound: Sound::Soft,
    ..SOLID
};

pub(super) const ROW_TURTLE_EGG: BlockDef = BlockDef {
    name: "Turtle eggs",
    solid: false,
    opaque: false,
    spawn_on: false,
    dim: 0,
    hardness: 0.3,
    drop: Some(items::TURTLE_EGG),
    look: Look::speckle([0.92, 0.90, 0.80], 0.88, 0.16).with(Pattern::Flecks, [0.42, 0.66, 0.44], [0.0; 3]),
    colour: [0.92, 0.90, 0.80],
    sound: Sound::Soft,
    ..SOLID
};
