//! Blocks that show things: a frame on a wall shows one item and a gear
//! stand wears armour and holds a tool (`game::display`). What they hold lives in the realm's container
//! storage; how it is turned lives in the block's state.
use super::*;

/// What a block shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Display {
    /// one item on a wall, in a frame of `storage` 1
    Frame,
    /// a wooden figure with `STAND_SLOTS` slots: the four armour slots in
    /// `ArmourSlot` order, then the hand
    Stand,
}

/// Slots of a gear stand.
pub const STAND_SLOTS: usize = 5;
/// The stand slot of the tool in its hand.
pub const STAND_HAND: usize = 4;
/// The state bit of a gear stand that holds something. The chunk draws a
/// bare stand; the game draws one that is dressed. The low three bits are
/// the tile edge it faces.
pub const DRESSED: u8 = 8;

/// A frame turns its item in sixths of a circle, one per right-click.
pub const FRAME_TURNS: u8 = 6;

/// The state of a frame on the wall shared with neighbour `side - 1`
/// (1 to 6, as for a wall torch), with its item turned `turn` sixths.
pub const fn frame_state(side: u8, turn: u8) -> u8 {
    side | turn << 3
}

/// The wall side of a frame's state (1 to 6).
pub const fn frame_side(state: u8) -> u8 {
    state & 7
}

/// How many sixths a frame's item is turned.
pub const fn frame_turn(state: u8) -> u8 {
    state >> 3
}

impl Display {
    /// True if a cell of this kind may hold `state`.
    pub const fn accepts(self, state: u8) -> bool {
        match self {
            Display::Frame => frame_side(state) >= 1 && frame_side(state) <= 6 && frame_turn(state) < FRAME_TURNS,
            Display::Stand => state & !(DRESSED | 7) == 0 && state & 7 < 6,
        }
    }
}

pub(super) const ROW_HEX_FRAME: BlockDef = BlockDef {
    name: "Hex frame",
    drop: Some(items::HEX_FRAME),
    storage: 1,
    display: Some(Display::Frame),
    look: Look::speckle([0.58, 0.40, 0.22], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.58, 0.40, 0.22],
    ..FIXTURE
};

pub(super) const ROW_GEAR_STAND: BlockDef = BlockDef {
    name: "Gear stand",
    drop: Some(items::GEAR_STAND),
    hardness: 1.0,
    tool: ToolClass::Axe,
    storage: STAND_SLOTS as u8,
    display: Some(Display::Stand),
    opaque: false,
    dim: 0,
    spawn_on: false,
    look: Look::speckle([0.74, 0.58, 0.36], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.74, 0.58, 0.36],
    sound: Sound::Wood,
    ..SOLID
};
