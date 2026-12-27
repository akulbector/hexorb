use super::*;

pub(super) const ROW_LOG: BlockDef = BlockDef {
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

pub(super) const ROW_LEAVES: BlockDef = BlockDef { sapling:Some(items::BROAD_SAPLING), dim: 1, name: "Leaves", drop: Some(items::LEAVES), hardness: 0.3, look: Look::speckle([0.20, 0.48, 0.18], 0.6, 0.5), colour: [0.20, 0.48, 0.18], spawn_on: false, ..SOLID };

pub(super) const ROW_PINE_LOG: BlockDef = BlockDef {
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

pub(super) const ROW_PINE_NEEDLES: BlockDef = BlockDef { sapling:Some(items::PINE_SAPLING), dim: 1,
    name: "Frostpine needles",
    drop: Some(items::LEAVES),
    hardness: 0.3,
    look: Look::speckle([0.14, 0.36, 0.26], 0.65, 0.45),
    colour: [0.14, 0.36, 0.26],
    spawn_on: false,
    ..SOLID
};

pub(super) const ROW_SCRUB_LOG: BlockDef = BlockDef {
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

pub(super) const ROW_SCRUB_LEAVES: BlockDef = BlockDef { sapling:Some(items::SCRUB_SAPLING), dim: 1,
    name: "Scrub leaves",
    drop: Some(items::LEAVES),
    hardness: 0.3,
    look: Look::speckle([0.42, 0.48, 0.18], 0.65, 0.45),
    colour: [0.42, 0.48, 0.18],
    spawn_on: false,
    ..SOLID
};

pub(super) const ROW_FEN_LEAVES: BlockDef = BlockDef { sapling:Some(items::FEN_SAPLING), dim: 1,
    name: "Fen leaves",
    drop: Some(items::LEAVES),
    hardness: 0.3,
    look: Look::speckle([0.18, 0.34, 0.16], 0.62, 0.48),
    colour: [0.18, 0.34, 0.16],
    spawn_on: false,
    ..SOLID
};

pub(super) const ROW_PRISM_CRYSTAL: BlockDef = BlockDef { sapling:Some(items::PRISM_SAPLING), dim: 1,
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

pub(super) const ROW_TALL_GRASS: BlockDef = BlockDef {
    name: "Tall grass",
    drop: Some(items::SEEDS),
    drop_chance: 0.25,
    look: Look::speckle([0.28, 0.58, 0.22], 0.85, 0.25).with(Pattern::Plant, [0.44, 0.72, 0.28], [0.0, 0.0, 0.0]),
    colour: [0.30, 0.60, 0.22],
    ..PLANT
};

pub(super) const ROW_SUNPETAL: BlockDef = BlockDef {
    name: "Sunpetal",
    drop: Some(items::SUNPETAL),
    look: Look::speckle([0.24, 0.52, 0.20], 0.9, 0.15).with(Pattern::Plant, [0.98, 0.78, 0.18], [1.0, 0.0, 0.0]),
    colour: [0.98, 0.78, 0.18],
    ..PLANT
};

pub(super) const ROW_SKYBELL: BlockDef = BlockDef {
    name: "Skybell",
    drop: Some(items::SKYBELL),
    look: Look::speckle([0.22, 0.48, 0.24], 0.9, 0.15).with(Pattern::Plant, [0.46, 0.70, 0.98], [1.0, 0.0, 0.0]),
    colour: [0.46, 0.70, 0.98],
    ..PLANT
};

pub(super) const ROW_REEDS: BlockDef = BlockDef {
    name: "Reeds",
    drop: Some(items::REEDS),
    look: Look::speckle([0.36, 0.54, 0.24], 0.88, 0.20).with(Pattern::Plant, [0.56, 0.42, 0.22], [2.0, 0.0, 0.0]),
    colour: [0.40, 0.56, 0.24],
    ..PLANT
};

pub(super) const ROW_THORNBUSH: BlockDef = BlockDef {
    name: "Thornbush",
    drop: Some(items::STICK),
    drop_chance: 0.5,
    look: Look::speckle([0.52, 0.38, 0.22], 0.85, 0.22).with(Pattern::Plant, [0.76, 0.62, 0.38], [3.0, 0.0, 0.0]),
    colour: [0.56, 0.42, 0.24],
    ..PLANT
};

pub(super) const ROW_FROST_TUFT: BlockDef = BlockDef {
    name: "Frost tuft",
    drop: Some(items::SEEDS),
    drop_chance: 0.2,
    look: Look::speckle([0.38, 0.56, 0.58], 0.88, 0.18).with(Pattern::Plant, [0.88, 0.95, 1.00], [4.0, 0.0, 0.0]),
    colour: [0.60, 0.78, 0.84],
    ..PLANT
};

pub(super) const ROW_PRISM_SPROUT: BlockDef = BlockDef {
    name: "Prism sprout",
    drop: Some(items::SHARD),
    drop_chance: 0.25,
    look: Look::speckle([0.34, 0.72, 0.84], 0.9, 0.15).with(Pattern::Plant, [0.82, 0.58, 1.00], [5.0, 0.0, 0.0]).glowing(),
    colour: [0.60, 0.68, 0.96],
    ..PLANT
};

pub(super) const ROW_TILLED: BlockDef = furrow("Dry furrow",[0.62,0.39,0.19]);

pub(super) const ROW_WET: BlockDef = furrow("Wet furrow",[0.31,0.17,0.12]);

pub(super) const ROW_GRAIN: BlockDef = plant("Amber sheaf",items::SEEDS,[0.98,0.72,0.13],6.,(300,300,Tick::Grow {home:biomes::MEADOW,produce:items::GRAIN,aquatic:false}));

pub(super) const ROW_ROOT: BlockDef = plant("Rose bulb",items::ROOT_SEED,[0.96,0.26,0.52],7.,(380,380,Tick::Grow {home:biomes::BOREAL,produce:items::ROOT,aquatic:false}));

pub(super) const ROW_POD: BlockDef = plant("Pool pod",items::POD_SEED,[0.26,0.93,0.94],8.,(220,220,Tick::Grow {home:biomes::MIRE_FEN,produce:items::POD,aquatic:true}));

pub(super) const ROW_MELON: BlockDef = plant("Ember pear",items::PEAR_SEED,[1.,0.42,0.12],9.,(410,410,Tick::Grow {home:biomes::SUN_DUNES,produce:items::MELON,aquatic:false}));

pub(super) const ROW_BROAD_SAPLING: BlockDef = plant("Broad sapling",items::BROAD_SAPLING,[0.23,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::MEADOW)));

pub(super) const ROW_PINE_SAPLING: BlockDef = plant("Pine sapling",items::PINE_SAPLING,[0.34,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::BOREAL)));

pub(super) const ROW_SCRUB_SAPLING: BlockDef = plant("Scrub sapling",items::SCRUB_SAPLING,[0.45,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::OCHRE_SCRUB)));

pub(super) const ROW_FEN_SAPLING: BlockDef = plant("Fen sapling",items::FEN_SAPLING,[0.56,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::MIRE_FEN)));

pub(super) const ROW_PRISM_SAPLING: BlockDef = plant("Prism sapling",items::PRISM_SAPLING,[0.67,0.72,0.34],10.,(1800,2100,Tick::Tree(biomes::PRISM_REACH)));
