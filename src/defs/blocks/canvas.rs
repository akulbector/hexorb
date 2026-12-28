//! Hexcanvases: pictures that hang flat on a wall, one cell tall or two.
//! The state holds the wall side (1 to 6, as for a frame), which of the
//! four pictures of its size it shows, and for a tall one whether the
//! cell is the upper half. The pictures are in `defs::sprites::canvas`.
use super::*;

/// Pictures of each size.
pub const CANVAS_PICTURES: u8 = 4;
const UPPER: u8 = 32;

/// The state of a canvas on wall `side` (1 to 6) showing picture
/// `picture`, in the upper cell of a tall canvas if `upper`.
pub const fn canvas_state(side: u8, picture: u8, upper: bool) -> u8 {
    side | (picture % CANVAS_PICTURES) << 3 | if upper { UPPER } else { 0 }
}

/// The wall side of a canvas state (1 to 6).
pub const fn canvas_side(state: u8) -> u8 {
    state & 7
}

/// Which picture of its size a canvas state shows.
pub const fn canvas_picture(state: u8) -> u8 {
    (state >> 3) & 3
}

/// True if the state is the upper cell of a tall canvas.
pub const fn canvas_upper(state: u8) -> bool {
    state & UPPER != 0
}

/// True if a canvas of `height` cells may hold `state`.
pub const fn canvas_accepts(height: u8, state: u8) -> bool {
    canvas_side(state) >= 1 && canvas_side(state) <= 6 && (height == 2 || !canvas_upper(state))
}

pub(super) const ROW_HEXCANVAS: BlockDef = BlockDef {
    name: "Hexcanvas",
    drop: Some(items::HEXCANVAS),
    canvas: 1,
    look: Look::speckle([0.58, 0.40, 0.22], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
    colour: [0.58, 0.40, 0.22],
    ..FIXTURE
};

pub(super) const ROW_TALL_HEXCANVAS: BlockDef = BlockDef { name: "Tall hexcanvas", canvas: 2, ..ROW_HEXCANVAS };

/// True if placing an item that places `places` may put block `b`: a
/// hexcanvas item hangs a tall canvas where one fits.
pub fn places_as(places: Block, b: Block) -> bool {
    places == b || (places == HEXCANVAS && b == TALL_HEXCANVAS)
}
