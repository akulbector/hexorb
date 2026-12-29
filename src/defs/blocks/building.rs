use super::*;

pub(super) const ROW_PLANKS: BlockDef = BlockDef {
    name: "Planks",
    drop: Some(items::PLANKS),
    hardness: 1.5,
    tool: ToolClass::Axe,
    look: Look::speckle([0.74, 0.58, 0.36], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.74, 0.58, 0.36],
    sound: Sound::Wood,
    ..SOLID
};

pub(super) const ROW_BRICK: BlockDef = BlockDef {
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

pub(super) const ROW_LAMP: BlockDef = BlockDef {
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

pub(super) const ROW_FURNACE: BlockDef = BlockDef {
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

pub(super) const ROW_BED: BlockDef = BlockDef {
    name: "Bed",
    hardness: 0.8,
    tool: ToolClass::Axe,
    drop: Some(items::BED),
    bed: true,
    look: Look::speckle([0.62, 0.16, 0.14], 0.85, 0.2).with(Pattern::Capped, [0.92, 0.9, 0.84], [0.6, 0.45, 0.28]),
    colour: [0.62, 0.16, 0.14],
    sound: Sound::Soft,
    ..SOLID
};

pub(super) const ROW_FENCE: BlockDef = BlockDef {name:"Rail fence",rail:true,opaque:false,dim:0,spawn_on:false,tool:ToolClass::Axe,drop:Some(items::FENCE),look:Look::flat([0.54,0.32,0.17]),colour:[0.54,0.32,0.17],sound:Sound::Wood,..SOLID};

pub(super) const ROW_GATE: BlockDef = BlockDef {name:"Swing gate",gate:true,rail:true,opaque:false,dim:0,spawn_on:false,tool:ToolClass::Axe,drop:Some(items::GATE),look:Look::flat([0.82,0.49,0.21]),colour:[0.82,0.49,0.21],sound:Sound::Wood,..SOLID};

pub(super) const ROW_PITCH_TORCH: BlockDef = BlockDef {
    name: "Pitch torch",
    drop: Some(items::PITCH_TORCH),
    light: 13,
    smokes: true,
    fixture: Some(Fixture { stem: (0.05, 0.42), head: (0.08, 0.13), stem_look: LOG, hangs: false }),
    look: Look::flat([1.0, 0.66, 0.22]).with(Pattern::Molten, [1.0, 0.86, 0.45], [0.0; 3]).glowing(),
    colour: [1.0, 0.66, 0.22],
    ..FIXTURE
};

pub(super) const ROW_LANTERN: BlockDef = BlockDef {
    name: "Lantern",
    drop: Some(items::LANTERN),
    light: 15,
    fixture: Some(Fixture { stem: (0.12, 0.05), head: (0.2, 0.36), stem_look: BASALT, hangs: true }),
    look: Look::speckle([1.0, 0.84, 0.5], 0.92, 0.1).with(Pattern::Bricks, [0.16, 0.15, 0.17], [0.0; 3]).glowing(),
    colour: [1.0, 0.84, 0.5],
    sound: Sound::Stone,
    ..FIXTURE
};

pub(super) const ROW_GLASS: BlockDef = BlockDef {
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

pub(super) const ROW_WINDOW: BlockDef = BlockDef {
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

pub(super) const ROW_SHUTTER: BlockDef = BlockDef {name:"Fold door",gate:true,rail:true,opaque:false,dim:1,spawn_on:false,tool:ToolClass::Axe,drop:Some(items::PLANKS),look:Look::flat([0.88,0.45,0.18]),colour:[0.88,0.45,0.18],sound:Sound::Wood,..SOLID};

/// The Moss Vault's door: only its lever lock opens it.
pub(super) const ROW_VAULT_SHUTTER: BlockDef = BlockDef {name:"Vault shutter",gate:true,signal_only:true,rail:true,opaque:false,dim:1,spawn_on:false,hardness:6.0,tool:ToolClass::Pick,look:Look::speckle([0.46,0.40,0.30],0.9,0.12).with(Pattern::Bricks,[0.26,0.22,0.17],[0.;3]),colour:[0.46,0.40,0.30],sound:Sound::Stone,..SOLID};

pub(super) const ROW_SUN_TILE: BlockDef = BlockDef {name:"Sun tile",drop:Some(items::BRICK),look:Look::speckle([0.85,0.28,0.12],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.85,0.28,0.12],..SOLID};

pub(super) const ROW_TIDE_TILE: BlockDef = BlockDef {name:"Tide tile",drop:Some(items::BRICK),look:Look::speckle([0.08,0.48,0.55],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.08,0.48,0.55],..SOLID};

pub(super) const ROW_CACHE: BlockDef = BlockDef {name:"Food bin",drop:Some(items::WRAP),look:Look::speckle([0.70,0.53,0.18],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.70,0.53,0.18],..SOLID};

pub(super) const ROW_LOOM: BlockDef = BlockDef {tray:Some(BED),opaque:false,spawn_on:false,dim:2,name:"Cord wheel",drop:Some(items::WOOL),look:Look::speckle([0.8,0.4,0.6],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.8,0.4,0.6],..SOLID};

pub(super) const ROW_PRESS: BlockDef = BlockDef {tray:Some(PLANKS),opaque:false,spawn_on:false,dim:2,name:"Oil press",drop:Some(items::PLANKS),look:Look::speckle([0.54,0.67,0.18],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.54,0.67,0.18],..SOLID};

pub(super) const ROW_LENS: BlockDef = BlockDef {tray:Some(PRISM_CRYSTAL),opaque:false,spawn_on:false,dim:2,name:"Lens table",drop:Some(items::GLASS),look:Look::speckle([0.20,0.56,0.94],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.20,0.56,0.94],..SOLID};

pub(super) const ROW_RACK: BlockDef = BlockDef {tray:Some(LOG),opaque:false,spawn_on:false,dim:2,name:"Drying rack",drop:Some(items::PLANKS),look:Look::speckle([0.68,0.33,0.16],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.68,0.33,0.16],..SOLID};

pub(super) const ROW_DYE: BlockDef = BlockDef {tray:Some(TIDE_TILE),opaque:false,spawn_on:false,dim:2,name:"Dye bath",drop:Some(items::BRICK),look:Look::speckle([0.52,0.2,0.77],0.9,0.1).with(Pattern::Bricks,[0.19,0.16,0.20],[0.;3]),colour:[0.52,0.2,0.77],..SOLID};

pub(super) const ROW_CRATE: BlockDef = BlockDef {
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

pub(super) const ROW_COFFER: BlockDef = BlockDef {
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

pub(super) const ROW_LADDER: BlockDef = BlockDef {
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

pub(super) const ROW_ROPE: BlockDef = BlockDef {
    name: "Climb rope",
    drop: Some(items::ROPE),
    hardness: 0.25,
    climb: Some(Climb::Hang),
    look: Look::speckle([0.64, 0.56, 0.36], 0.86, 0.18).with(Pattern::Rings, [0.50, 0.43, 0.26], [0.74, 0.66, 0.46]),
    colour: [0.64, 0.56, 0.36],
    sound: Sound::Soft,
    ..FIXTURE
};

pub(super) const ROW_PLANK_SLAB: BlockDef = BlockDef {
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

pub(super) const ROW_STONE_SLAB: BlockDef = BlockDef {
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

pub(super) const ROW_BRICK_SLAB: BlockDef = BlockDef {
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

pub(super) const ROW_PLANK_STEP: BlockDef = BlockDef {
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

pub(super) const ROW_STONE_STEP: BlockDef = BlockDef {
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

pub(super) const ROW_BRICK_STEP: BlockDef = BlockDef {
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

pub(super) const ROW_HATCH: BlockDef = BlockDef {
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

pub(super) const ROW_MARKER: BlockDef = BlockDef {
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

pub(super) const ROW_SIGN: BlockDef = BlockDef {
    name: "Sign", drop: Some(items::SIGN),
    fixture: Some(Fixture { stem: (0.05, 0.24), head: (0.48, 0.26), stem_look: LOG, hangs: false }),
    look: Look::flat([0.94, 0.74, 0.44]), colour: [0.94, 0.74, 0.44], ..FIXTURE
};

pub(super) const ROW_FACET_BENCH: BlockDef = BlockDef {
    name: "Facet bench", drop: Some(items::FACET_BENCH), hardness: 2.4, tool: ToolClass::Pick,
    look: Look::speckle([0.22,0.14,0.32],0.85,0.15).with(Pattern::Capped,[0.46,0.90,0.89],[0.62,0.32,0.65]),
    colour: [0.32,0.22,0.42], ..SOLID
};

pub(super) const ROW_MENDING_BENCH: BlockDef = BlockDef {
    name: "Mending bench", drop: Some(items::MENDING_BENCH), hardness: 2.4, tool: ToolClass::Axe,
    look: Look::speckle([0.46,0.31,0.18],0.85,0.15).with(Pattern::Capped,[0.66,0.69,0.73],[0.32,0.33,0.36]),
    colour: [0.46,0.31,0.18], sound: Sound::Wood, ..SOLID
};

pub(super) const ROW_NEST: BlockDef = BlockDef {
    name: "Creature nest", drop: Some(items::STAR_GRIT), hardness: 4.5, tool: ToolClass::Pick, min_tier: 1,
    look: Look::speckle([0.16, 0.13, 0.20], 0.80, 0.25).with(Pattern::Bricks, [0.76, 0.22, 0.28], [0.0; 3]),
    colour: [0.22, 0.14, 0.24], sound: Sound::Stone, spawn_on: false, ..SOLID
};

pub(super) const ROW_TUNE_BOX: BlockDef = BlockDef {
    sound: Sound::Wood,
    tool: ToolClass::Axe,
    ..machine(
        "Tune box",
        items::TUNE_BOX,
        Signal::MusicBox,
        Look::speckle([0.52, 0.34, 0.20], 0.85, 0.16).with(Pattern::Rings, [0.90, 0.72, 0.32], [0.36, 0.22, 0.12]),
    )
};

pub(super) const ROW_STEEPER: BlockDef = BlockDef {
    name: "Steeper", drop: Some(items::STEEPER), hardness: 2.4, tool: ToolClass::Pick,
    light: 6, sound: Sound::Stone, colour: [0.26, 0.52, 0.47],
    look: Look::speckle([0.18, 0.38, 0.34], 0.78, 0.28)
        .with(Pattern::Capped, [0.88, 0.48, 0.22], [0.42, 0.23, 0.12]),
    icon_fire: Some([0.2, 1., 0.85]), ..SOLID
};

pub(super) const ROW_SHELF: BlockDef = BlockDef {
    name: "Bookshelf", drop: Some(items::SHELF), hardness: 1.3, tool: ToolClass::Axe,
    storage: 9, books_only: true, opaque: false, dim: 1, sound: Sound::Wood,
    colour: [0.64, 0.35, 0.15], look: Look::speckle([0.64, 0.35, 0.15], 0.8, 0.24)
        .with(Pattern::Boards, [0.; 3], [0.; 3]), ..SOLID
};

pub(super) const ROW_STAND: BlockDef = BlockDef {
    name: "Reading stand", drop: Some(items::READING_STAND), storage: 1,
    colour: [0.42, 0.23, 0.13], look: Look::speckle([0.42, 0.23, 0.13], 0.8, 0.22)
        .with(Pattern::Rings, [0.87, 0.71, 0.31], [0.24, 0.11, 0.06]), ..ROW_SHELF
};

pub(super) const ROW_COPPER_BLOCK: BlockDef = BlockDef {
    name: "Copper block",
    drop: Some(items::COPPER_BLOCK),
    hardness: 4.0,
    tool: ToolClass::Pick,
    min_tier: 1,
    look: Look::speckle([0.84, 0.48, 0.26], 0.92, 0.10).with(Pattern::Bricks, [0.52, 0.26, 0.14], [0.0; 3]),
    colour: [0.84, 0.48, 0.26],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_IRON_BLOCK: BlockDef = BlockDef {
    name: "Iron block",
    drop: Some(items::IRON_BLOCK),
    hardness: 5.0,
    tool: ToolClass::Pick,
    min_tier: 2,
    look: Look::speckle([0.78, 0.82, 0.87], 0.92, 0.08).with(Pattern::Bricks, [0.46, 0.50, 0.56], [0.0; 3]),
    colour: [0.78, 0.82, 0.87],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_TEMPER_BENCH: BlockDef = BlockDef {
    name: "Tempering bench",
    drop: Some(items::TEMPER_BENCH),
    hardness: 3.2,
    tool: ToolClass::Pick,
    min_tier: 2,
    light: 4,
    look: Look::speckle([0.24, 0.22, 0.28], 0.85, 0.20).with(Pattern::Capped, [0.36, 0.24, 0.34], [0.96, 0.52, 0.16]),
    colour: [0.36, 0.24, 0.34],
    sound: Sound::Stone,
    ..SOLID
};

pub(super) const ROW_REEL_BOX: BlockDef = BlockDef {
    sound: Sound::Wood,
    tool: ToolClass::Axe,
    ..machine(
        "Reel box",
        items::REEL_BOX,
        Signal::ReelBox,
        Look::speckle([0.42, 0.25, 0.14], 0.84, 0.18).with(Pattern::Capped, [0.84, 0.64, 0.28], [0.22, 0.14, 0.08]),
    )
};
