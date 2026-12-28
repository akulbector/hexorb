use super::*;

pub(super) const QUILL_COLOUR: [f32; 3] = [0.62, 0.92, 1.0];
pub(super) const KEY_COLOUR: [f32; 3] = [0.96, 0.80, 0.40];
pub(super) const SAIL_COLOUR: [f32; 3] = [0.90, 0.88, 0.98];

pub const GOODS: [(Item, Item); 6] = [
    (WOOL, LOOP_LINE),
    (SEEDS, SUN_CAKE),
    (GLASS, STAR_PICK),
    (RAW_MEAT, FOG_ROLL),
    (SUNPETAL, PETAL_CAP),
    (RAW_COPPER, FORK_AXE),
];

/// What a flask steeper takes as its work material and the tonic it sells
/// for it. Each steeper keeps to one row, picked by its id
/// (`game::barter`).
pub const STEEPED: [(Item, Item); 3] = [
    (SKYBELL, tonics::plain(crate::effects::Effect::Pace)),
    (ROOT, tonics::plain(crate::effects::Effect::Mend)),
    (CINDER, tonics::plain(crate::effects::Effect::Might)),
];
