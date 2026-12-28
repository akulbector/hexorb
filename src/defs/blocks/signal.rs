//! The kinds of signal part and the defaults of their rows in the table.
use super::*;

/// Highest strength a signal wire carries (`game::signal::RANGE`).
pub const SIGNAL_RANGE: u8 = 12;

/// The side (`0..6`) a signal reader outputs toward.
#[inline]
pub const fn reader_side(state: u8) -> u8 {
    state % 6
}

/// The signal strength (`0..=SIGNAL_RANGE`) stored in a reader voxel.
#[inline]
pub const fn reader_strength(high: bool, state: u8) -> u8 {
    let base = state / 6;
    if high {
        let s = base + 7;
        if s > SIGNAL_RANGE { SIGNAL_RANGE } else { s }
    } else if base > 6 {
        6
    } else {
        base
    }
}

/// Validate block state values for funnel, reader and watcher signal blocks.
#[inline]
pub const fn valid_pipe_state(sig: Signal, state: u8) -> bool {
    match sig {
        Signal::Funnel => state <= 5 || state == 7,
        Signal::Reader { high: false } => state < 42,
        Signal::Reader { high: true } => state < 36,
        Signal::Watcher { .. } => state <= 7,
        _ => true,
    }
}

/// Which kind of rail block occupies a cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RailKind {
    /// Standard iron-and-timber track; switches junction branch when powered.
    Track,
    /// Powered booster rail: accelerates carts when lit, brakes them when unlit.
    Powered { lit: bool },
    /// Detector rail: emits a signal pulse when a cart rolls over it.
    Detector { lit: bool },
}

/// What a block does in a signal circuit. Parts that are not solid stand
/// on the block below and go when it goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    /// carries a strength, its state, that drops by one each column
    Wire,
    /// on while its state is 1; a click flips it
    Lever,
    /// on for a moment after a click
    Button,
    /// on while a player, creature or dropped item is on it
    Plate,
    /// on in daylight, or in the dark when `night`; a click swaps them
    Sensor { night: bool },
    /// on while the side its state names is off
    Torch { lit: bool },
    /// passes a signal one way at full strength after a delay
    Repeater,
    /// lit while powered
    Lamp { lit: bool },
    /// pushes the blocks in front of it one cell while powered; a puller
    /// brings the first one back when the power stops
    Pusher { pull: bool },
    /// the head of a pusher that is out
    Arm,
    /// throws out one stored item each time it is powered
    Dropper,
    /// rings each time it is powered; a click changes the note
    Chime,
    /// plays one of the pieces when clicked or given a signal
    MusicBox,
    /// plays an inserted collectible music reel and outputs a signal while playing
    ReelBox,
    /// attracts nearby lightning strikes and emits a signal pulse when struck
    Rod { lit: bool },
    /// hex-column rail track (plain, powered booster, or cart detector)
    Rail(RailKind),
    /// pulls dropped items or store contents above and pushes them where it points
    Funnel,
    /// outputs signal strength 0..=12 proportional to how full the store behind it is
    Reader { high: bool },
    /// pulses behind it when the block in front of it changes
    Watcher { lit: bool },
    /// court warning bell that rings on click or signal and sends residents indoors
    Bell,
}

// Signal parts that stand on a block, taken by hand at once.
const PART: BlockDef = BlockDef { solid: false, opaque: false, hardness: 0.05, spawn_on: false, dim: 0, sound: Sound::Stone, ..SOLID };
pub(super) const COPPER: [f32; 3] = [0.42, 0.22, 0.14];
pub(super) const SIGNAL_GLOW: [f32; 3] = [1.0, 0.28, 0.10];
pub(super) const DARK_STONE: [f32; 3] = [0.34, 0.34, 0.37];

pub(super) const fn part(name: &'static str, drop: Item, signal: Signal, look: Look) -> BlockDef {
    BlockDef { name, drop: Some(drop), signal: Some(signal), colour: look.a, look, ..PART }
}

pub(super) const fn machine(name: &'static str, drop: Item, signal: Signal, look: Look) -> BlockDef {
    BlockDef { name, drop: Some(drop), signal: Some(signal), colour: look.a, look, hardness: 1.5, tool: ToolClass::Pick, sound: Sound::Stone, ..SOLID }
}
