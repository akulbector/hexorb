//! Blocks that show things (`game::display`): a frame on a wall shows
//! one item, a gear stand wears armour and holds a tool, and a bloom pot
//! holds a plant. What frames and stands hold is in the realm's container
//! storage. How a frame is turned, and the plant in a pot, are in the
//! block's state.
use super::*;

/// What a block shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Display {
    /// one item on a wall, in a frame of `storage` 1
    Frame,
    /// a wooden figure with `STAND_SLOTS` slots: the four armour slots in
    /// `ArmourSlot` order, then the hand
    Stand,
    /// a pot whose state is 0 when empty, or 1 plus the plant's place in
    /// `POT_PLANTS`
    Pot,
}

/// The items a bloom pot can be planted with. Each places or sows a plant
/// block, which is drawn in the pot.
pub const POT_PLANTS: [Item; 12] = [
    items::SUNPETAL,
    items::SKYBELL,
    items::REEDS,
    items::BROAD_SAPLING,
    items::PINE_SAPLING,
    items::SCRUB_SAPLING,
    items::FEN_SAPLING,
    items::PRISM_SAPLING,
    items::PLACE_TALL_GRASS,
    items::PLACE_THORNBUSH,
    items::PLACE_FROST_TUFT,
    items::PLACE_PRISM_SPROUT,
];

/// The pot state for a plant of `item`, if a pot takes it.
pub fn pot_state(item: Item) -> Option<u8> {
    POT_PLANTS.iter().position(|&p| p == item).map(|i| i as u8 + 1)
}

/// The item planted in a pot of `state`.
pub fn pot_plant(state: u8) -> Option<Item> {
    POT_PLANTS.get((state as usize).checked_sub(1)?).copied()
}

/// The plant block drawn in a pot of `state`.
pub fn pot_block(state: u8) -> Option<Block> {
    pot_plant(state).and_then(|item| item.def().places.or(item.def().sows))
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
            Display::Pot => state as usize <= POT_PLANTS.len(),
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

pub(super) const ROW_BLOOM_POT: BlockDef = BlockDef {
    name: "Bloom pot",
    drop: Some(items::BLOOM_POT),
    display: Some(Display::Pot),
    look: Look::speckle([0.72, 0.38, 0.24], 0.9, 0.12),
    colour: [0.72, 0.38, 0.24],
    sound: Sound::Stone,
    ..FIXTURE
};
