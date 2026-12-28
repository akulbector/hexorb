use super::*;

// The core realm, Cinderdeep (see world/core.rs).
pub(super) const ROW_CINDER_ROCK: BlockDef = BlockDef {name:"Cinder rock",drop:Some(items::CINDER_ROCK),hardness:2.6,tool:ToolClass::Pick,min_tier:1,look:Look::speckle(CINDER_RED,0.86,0.16),colour:CINDER_RED,sound:Sound::Stone,..SOLID};

pub(super) const ROW_ASH: BlockDef = BlockDef {name:"Ash",drop:Some(items::ASH),hardness:0.6,tool:ToolClass::Shovel,look:Look::speckle([0.55,0.52,0.50],0.9,0.16),colour:[0.55,0.52,0.50],sound:Sound::Sand,..SOLID};

pub(super) const ROW_VENT_ROCK: BlockDef = BlockDef {name:"Vent rock",drop:Some(items::CINDER_ROCK),hardness:3.4,tool:ToolClass::Pick,min_tier:1,look:Look::speckle([0.22,0.19,0.21],0.8,0.3).with(Pattern::Flecks,[0.62,0.26,0.12],[0.;3]),colour:[0.22,0.19,0.21],sound:Sound::Stone,..SOLID};

pub(super) const ROW_HEARTSTONE_ORE: BlockDef = BlockDef {name:"Heartstone ore",hardness:6.0,tool:ToolClass::Pick,min_tier:4,drop:Some(items::HEARTSTONE),light:5,look:Look::speckle([0.22,0.19,0.21],0.85,0.2).with(Pattern::Flecks,HEART_RED,[0.;3]).glowing(),colour:HEART_RED,sound:Sound::Stone,..SOLID};

pub(super) const ROW_SLAG_ORE: BlockDef = BlockDef {name:"Cinderslag vein",hardness:7.0,tool:ToolClass::Pick,min_tier:5,drop:Some(items::CINDERSLAG),light:4,look:Look::speckle([0.16,0.14,0.19],0.82,0.22).with(Pattern::Flecks,[1.0,0.52,0.16],[0.;3]).glowing(),colour:[1.0,0.52,0.16],sound:Sound::Stone,..SOLID};

pub(super) const ROW_SEAM_ORE: BlockDef = BlockDef {name:"Seam ore",hardness:4.0,tool:ToolClass::Pick,min_tier:2,drop:Some(items::SEAM_CRYSTAL),light:8,look:Look::speckle(CINDER_RED,0.8,0.25).with(Pattern::Flecks,SEAM_GOLD,[0.;3]).glowing(),colour:SEAM_GOLD,sound:Sound::Stone,..SOLID};

pub(super) const ROW_SHARD_STALK: BlockDef = BlockDef {name:"Shard stalk",drop:Some(items::SHARD_STALK),hardness:1.8,tool:ToolClass::Axe,light:4,spawn_on:false,look:Look::speckle([0.38,0.22,0.52],0.85,0.2).with(Pattern::Rings,[0.70,0.48,0.92],[0.5,0.3,0.7]).glowing(),colour:[0.45,0.28,0.62],sound:Sound::Stone,..SOLID};

pub(super) const ROW_SHARD_BLOOM: BlockDef = BlockDef {name:"Shard bloom",drop:Some(items::SHARD_STALK),drop_chance:0.2,hardness:0.4,light:9,dim:1,opaque:false,spawn_on:false,look:Look::speckle([0.86,0.52,0.98],0.7,0.4).glowing(),colour:[0.86,0.52,0.98],sound:Sound::Stone,..SOLID};

pub(super) const ROW_EMBER_MOSS: BlockDef = BlockDef {name:"Ember moss",light:5,look:Look::speckle([0.3,0.1,0.06],0.84,0.22).with(Pattern::Plant,[1.0,0.42,0.12],[6.,0.,0.]).glowing(),colour:[1.0,0.42,0.12],..PLANT};

pub(super) const ROW_ASH_REED: BlockDef = BlockDef {name:"Ash reed",drop:Some(items::CINDER_PEARL),drop_chance:0.25,look:Look::speckle([0.46,0.44,0.42],0.84,0.22).with(Pattern::Plant,[0.78,0.74,0.70],[7.,0.,0.]),colour:[0.78,0.74,0.70],..PLANT};

pub(super) const ROW_SCALD_VENT: BlockDef = BlockDef {name:"Scald vent",hardness:3.0,tool:ToolClass::Pick,light:6,spawn_on:false,scalds:2.0,look:Look::flat([0.95,0.45,0.12]).with(Pattern::Molten,[1.0,0.78,0.40],[0.;3]).glowing(),colour:[0.95,0.45,0.12],sound:Sound::Stone,..SOLID};

pub(super) const ROW_CINDER_BRICK: BlockDef = BlockDef {name:"Cinder brick",drop:Some(items::CINDER_BRICK),hardness:4.0,tool:ToolClass::Pick,min_tier:1,look:Look::speckle(CINDER_RED,0.9,0.1).with(Pattern::Bricks,[0.16,0.10,0.09],[0.;3]),colour:CINDER_RED,sound:Sound::Stone,..SOLID};

pub(super) const ROW_SEAM_LAMP: BlockDef = BlockDef {name:"Seam lamp",drop:Some(items::SEAM_LAMP),hardness:1.2,light:15,look:Look::speckle(SEAM_GOLD,0.92,0.1).with(Pattern::Bricks,[0.30,0.14,0.08],[0.;3]).glowing(),colour:SEAM_GOLD,sound:Sound::Stone,..SOLID};

// A ring of wellstone round one open cell is a well; a bell lights it (game/wells.rs).
pub(super) const ROW_WELLSTONE: BlockDef = BlockDef {name:"Wellstone",drop:Some(items::WELLSTONE),hardness:5.0,tool:ToolClass::Pick,min_tier:2,opaque:false,dim:1,shape:Shape::Half,look:Look::speckle([0.34,0.40,0.42],0.86,0.14).with(Pattern::Bricks,[0.14,0.20,0.22],[0.;3]),colour:[0.34,0.40,0.42],sound:Sound::Stone,..SOLID};

pub(super) const ROW_WELL_LIGHT: BlockDef = BlockDef {name:"Well light",..WELL_LIGHT_ROW};

pub(super) const ROW_BRAZIER: BlockDef = BlockDef {name:"Brazier",hardness:UNBREAKABLE,light:5,kindle:Some((items::CINDER,BRAZIER_LIT)),look:Look::flat([0.20,0.07,0.04]).with(Pattern::Molten,[0.85,0.36,0.10],[0.;3]).glowing(),colour:[0.22,0.17,0.15],sound:Sound::Stone,..SOLID};

// a lit brazier burns for 1200 steps, twenty seconds
pub(super) const ROW_BRAZIER_LIT: BlockDef = BlockDef {smokes:true,name:"Lit brazier",hardness:UNBREAKABLE,light:14,tick:Some((1200,0,Tick::Burnout(BRAZIER))),look:Look::flat([0.95,0.40,0.10]).with(Pattern::Molten,[1.0,0.80,0.36],[0.;3]).glowing(),colour:[0.95,0.40,0.10],sound:Sound::Stone,..SOLID};

pub(super) const ROW_BRAZIER_KINDLED: BlockDef = BlockDef {smokes:true,name:"Kindled brazier",hardness:UNBREAKABLE,light:15,look:Look::flat([1.0,0.70,0.25]).with(Pattern::Molten,[1.0,0.93,0.62],[0.;3]).glowing(),colour:[1.0,0.70,0.25],sound:Sound::Stone,..SOLID};

pub(super) const ROW_HEARTH: BlockDef = BlockDef {name:"Cold hearth",hardness:UNBREAKABLE,look:Look::speckle([0.30,0.12,0.12],0.75,0.35).with(Pattern::Flecks,[0.62,0.24,0.16],[0.;3]),colour:[0.30,0.12,0.12],sound:Sound::Stone,..SOLID};

pub(super) const ROW_HEARTH_LIT: BlockDef = BlockDef {smokes:true,name:"Kindled hearth",forge:Some((items::CINDER,items::HEARTH_EMBER)),hardness:UNBREAKABLE,light:15,look:Look::flat([1.0,0.52,0.20]).with(Pattern::Molten,[1.0,0.95,0.70],[0.;3]).glowing(),colour:[1.0,0.52,0.20],sound:Sound::Stone,..SOLID};

// Hollowheart (world/hollow.rs) and the heart gates of Cinderdeep.
pub(super) const ROW_CHALKSTONE: BlockDef = BlockDef { name: "Chalkstone", drop: Some(items::CHALKSTONE), hardness: 2.2, tool: ToolClass::Pick, min_tier: 1,
    look: Look::speckle(CHALK, 0.88, 0.14), colour: CHALK, sound: Sound::Stone, ..SOLID };

pub(super) const ROW_LUMEN_MOSS: BlockDef = BlockDef { name: "Lumen moss", drop: Some(items::CHALKSTONE), hardness: 0.8, tool: ToolClass::Shovel, light: 3,
    look: Look::speckle(LUMEN, 0.82, 0.3).with(Pattern::Capped, LUMEN, CHALK), colour: LUMEN, ..SOLID };

pub(super) const ROW_CHALK_BRICK: BlockDef = BlockDef { name: "Chalk brick", drop: Some(items::CHALK_BRICK), hardness: 3.0, tool: ToolClass::Pick, min_tier: 1,
    look: Look::speckle([0.90, 0.86, 0.80], 0.92, 0.1).with(Pattern::Bricks, [0.62, 0.56, 0.66], [0.0; 3]), colour: [0.90, 0.86, 0.80], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_CHIMESTONE: BlockDef = BlockDef { name: "Chimestone", drop: Some(items::CHIMESTONE), hardness: 2.4, tool: ToolClass::Pick, min_tier: 1, light: 4,
    look: Look::speckle([0.66, 0.58, 0.86], 0.88, 0.12).with(Pattern::Rings, [0.86, 0.80, 0.98], [0.56, 0.46, 0.80]), colour: [0.66, 0.58, 0.86], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_LANTERN_BULB: BlockDef = BlockDef { name: "Lantern bulb", light: 10,
    look: Look::speckle([0.34, 0.62, 0.58], 0.84, 0.22).with(Pattern::Plant, [1.0, 0.90, 0.56], [4., 0., 0.]).glowing(), colour: [1.0, 0.90, 0.56], ..PLANT };

pub(super) const ROW_VEILGLASS: BlockDef = BlockDef { name: "Veilglass", drop: Some(items::VEILGLASS), hardness: 1.6, tool: ToolClass::Pick, light: 2,
    look: Look::speckle([0.70, 0.84, 0.94], 0.9, 0.12).with(Pattern::Flecks, [0.96, 0.98, 1.0], [0.0; 3]), colour: [0.70, 0.84, 0.94], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_SKYQUILL_ORE: BlockDef = BlockDef { name: "Skyquill ore", drop: Some(items::SKYQUILL), hardness: 4.2, tool: ToolClass::Pick, min_tier: 3, light: 7,
    look: Look::speckle(CHALK, 0.85, 0.2).with(Pattern::Flecks, QUILL_BLUE, [0.0; 3]).glowing(), colour: QUILL_BLUE, sound: Sound::Stone, ..SOLID };

pub(super) const ROW_GATE_STONE: BlockDef = BlockDef { name: "Gate stone", hardness: UNBREAKABLE,
    look: Look::speckle([0.16, 0.13, 0.30], 0.86, 0.14).with(Pattern::Bricks, GATE_GOLD, [0.0; 3]), colour: [0.16, 0.13, 0.30], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_GATE_SOCKET: BlockDef = BlockDef { name: "Empty socket", hardness: UNBREAKABLE, light: 4, kindle: Some((items::HEARTKEY, GATE_SOCKET_SET)),
    look: Look::speckle([0.10, 0.08, 0.20], 0.8, 0.2).with(Pattern::Rings, GATE_GOLD, [0.05, 0.04, 0.10]).glowing(), colour: [0.16, 0.13, 0.30], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_GATE_SOCKET_SET: BlockDef = BlockDef { name: "Set socket", hardness: UNBREAKABLE, light: 13,
    look: Look::flat([1.0, 0.90, 0.62]).with(Pattern::Rings, [1.0, 0.98, 0.86], [0.86, 0.62, 0.96]).glowing(), colour: [1.0, 0.90, 0.62], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_GATE_LIGHT: BlockDef = BlockDef { name: "Gate light", leads: Some(RealmId::HOLLOW), ..WELL_LIGHT_ROW.lit(GATE_GLOW) };

pub(super) const ROW_HOME_LIGHT: BlockDef = BlockDef { name: "Homeward light", leads: Some(RealmId::SURFACE), ..WELL_LIGHT_ROW.lit(HOME_GLOW) };

pub(super) const ROW_TETHER_STONE: BlockDef = BlockDef { name: "Tether stone", hardness: UNBREAKABLE, light: 12,
    look: Look::flat([0.98, 0.86, 0.52]).with(Pattern::Molten, [1.0, 0.98, 0.90], [0.0; 3]).glowing(), colour: [0.98, 0.86, 0.52], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_TETHER_SPENT: BlockDef = BlockDef { name: "Spent tether stone", hardness: UNBREAKABLE, tick: Some((1800, 0, Tick::Burnout(TETHER_STONE))),
    look: Look::speckle([0.36, 0.32, 0.40], 0.85, 0.2).with(Pattern::Flecks, [0.70, 0.62, 0.42], [0.0; 3]), colour: [0.36, 0.32, 0.40], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_HEART_ALTAR: BlockDef = BlockDef { name: "Heart altar", hardness: UNBREAKABLE, light: 6, kindle: Some((items::HEARTKEY, HEART_ALTAR_SET)),
    look: Look::speckle([0.86, 0.82, 0.92], 0.9, 0.1).with(Pattern::Capped, [0.98, 0.84, 0.50], [0.36, 0.30, 0.50]).glowing(), colour: [0.86, 0.82, 0.92], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_HEART_ALTAR_SET: BlockDef = BlockDef { name: "Lit heart altar", hardness: UNBREAKABLE, light: 15,
    look: Look::flat([1.0, 0.92, 0.66]).with(Pattern::Molten, [1.0, 1.0, 0.92], [0.0; 3]).glowing(), colour: [1.0, 0.92, 0.66], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_KEEPER_TROPHY: BlockDef = BlockDef { name: "Keeper's crown", drop: Some(items::KEEPER_TROPHY), hardness: 1.5, tool: ToolClass::Pick, light: 11,
    look: Look::flat([0.96, 0.84, 0.46]).with(Pattern::Rings, [1.0, 0.96, 0.80], [0.70, 0.52, 0.90]).glowing(), colour: [0.96, 0.84, 0.46], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_QUILL_LAMP: BlockDef = BlockDef { name: "Quill lamp", drop: Some(items::QUILL_LAMP), hardness: 0.8, tool: ToolClass::Pick, light: 15,
    look: Look::speckle(QUILL_BLUE, 0.9, 0.1).with(Pattern::Bricks, [0.90, 0.86, 0.80], [0.0; 3]).glowing(), colour: QUILL_BLUE, sound: Sound::Stone, ..SOLID };

pub(super) const ROW_HEARTSPIRE: BlockDef = BlockDef {
    name: "Heartspire",
    drop: Some(items::HEARTSPIRE),
    hardness: 3.5,
    tool: ToolClass::Pick,
    min_tier: 2,
    light: 15,
    opaque: false,
    dim: 0,
    look: Look::flat([0.96, 0.88, 0.56]).with(Pattern::Pane, [0.64, 0.94, 1.0], [0.18, 1.0, 0.0]).glowing(),
    colour: [0.96, 0.88, 0.56],
    sound: Sound::Stone,
    ..SOLID
};

// The heart of a quake cairn: six cinder bricks round it and a raid banner
// set on it call up the Quakeback (game/quake/cairn.rs). Lit, it cannot be
// dug, and it goes dark again by itself if nothing comes of it.
pub(super) const ROW_QUAKESTONE: BlockDef = BlockDef { name: "Quakestone", drop: Some(items::QUAKESTONE), hardness: 5.0, tool: ToolClass::Pick, min_tier: 3, light: 4, kindle: Some((items::RAID_BANNER, QUAKESTONE_LIT)),
    look: Look::speckle([0.98, 0.50, 0.16], 0.85, 0.25).with(Pattern::Capped, CINDER_RED, [0.20, 0.18, 0.19]), colour: [0.98, 0.50, 0.16], sound: Sound::Stone, ..SOLID };

pub(super) const ROW_QUAKESTONE_LIT: BlockDef = BlockDef { name: "Lit quakestone", hardness: UNBREAKABLE, light: 15, tick: Some((900, 0, Tick::Burnout(QUAKESTONE))),
    look: Look::flat([1.0, 0.52, 0.14]).with(Pattern::Molten, [1.0, 0.90, 0.52], [0.0; 3]).glowing(), colour: [1.0, 0.52, 0.14], sound: Sound::Stone, ..SOLID };
