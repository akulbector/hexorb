//! Builder's blocks, part 2: rigpoles and the rigplanks they hold up,
//! the firering that cooks food and smokes, and the sheaf bale.
use super::*;

/// The farthest a rigplank may be from a rigpole, in tiles.
pub const WALK_REACH: u8 = 4;
/// Simulation steps between one rigpole or rigplank falling and the next
/// one it held up falling.
pub const RIG_FALL_STEPS: u32 = 6;
/// Food slots of a firering.
pub const FIRE_SLOTS: u8 = 4;

const POLE_WOOD: [f32; 3] = [0.66, 0.48, 0.28];

pub(super) const ROW_RIGPOLE: BlockDef = BlockDef {
    name: "Rigpole",
    drop: Some(items::RIGPOLE),
    hardness: 0.3,
    tool: ToolClass::Axe,
    climb: Some(Climb::Pole),
    tick: Some((RIG_FALL_STEPS, 0, Tick::Rig)),
    look: Look::speckle(POLE_WOOD, 0.88, 0.16).with(Pattern::Rings, [0.52, 0.36, 0.20], [0.74, 0.58, 0.36]),
    colour: POLE_WOOD,
    sound: Sound::Wood,
    ..FIXTURE
};

/// A thin floor across the top of its cell, drawn and walked on like a
/// closed hatch. Its state is its distance in tiles from a rigpole.
pub(super) const ROW_RIGPLANK: BlockDef = BlockDef {
    name: "Rigplank",
    drop: Some(items::RIGPLANK),
    hardness: 0.3,
    tool: ToolClass::Axe,
    walkway: true,
    opaque: false,
    dim: 1,
    spawn_on: false,
    shape: Shape::Hatch,
    tick: Some((RIG_FALL_STEPS, 0, Tick::Rig)),
    look: Look::speckle([0.78, 0.60, 0.36], 0.9, 0.14).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.78, 0.60, 0.36],
    sound: Sound::Wood,
    ..SOLID
};

const FIRE: [f32; 3] = [1.0, 0.58, 0.18];

/// A ring of stones round burning logs. It holds up to four foods.
pub(super) const ROW_FIRERING: BlockDef = BlockDef {
    name: "Firering",
    drop: Some(items::FIRERING),
    hardness: 0.8,
    tool: ToolClass::Pick,
    light: 14,
    smokes: true,
    cooks: true,
    storage: FIRE_SLOTS,
    opaque: false,
    dim: 0,
    spawn_on: false,
    look: Look::flat(FIRE).with(Pattern::Molten, [1.0, 0.88, 0.44], [0.0; 3]).glowing(),
    colour: FIRE,
    sound: Sound::Stone,
    ..SOLID
};

/// A firering that was put out. A cinder lights it again.
pub(super) const ROW_FIRERING_COLD: BlockDef = BlockDef {
    name: "Cold firering",
    light: 0,
    smokes: false,
    kindle: Some((items::CINDER, FIRERING)),
    look: Look::speckle([0.34, 0.31, 0.29], 0.8, 0.3),
    colour: [0.34, 0.31, 0.29],
    ..ROW_FIRERING
};

const STRAW: [f32; 3] = [0.92, 0.76, 0.34];

pub(super) const ROW_SHEAF_BALE: BlockDef = BlockDef {
    name: "Sheaf bale",
    drop: Some(items::SHEAF_BALE),
    hardness: 0.5,
    look: Look::speckle(STRAW, 0.85, 0.2).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: STRAW,
    sound: Sound::Soft,
    ..SOLID
};

/// Checks the rows of this file; the error names the bad row.
pub(super) fn check(d: &BlockDef) -> Result<(), String> {
    let n = d.name;
    let rig_tick = matches!(d.tick, Some((_, 0, Tick::Rig)));
    let pole = d.climb == Some(Climb::Pole);
    ensure!(rig_tick == (pole || d.walkway), "{n}: rigpoles and rigplanks, and only they, check their support on a tick");
    ensure!(!d.walkway || (d.solid && d.shape == Shape::Hatch && !d.gate), "{n}: a rigplank is a solid floor that does not open");
    ensure!(!d.cooks || d.storage == FIRE_SLOTS, "{n}: a firering holds four foods");
    Ok(())
}
