use super::*;

// Signal parts (game/signal). Lit forms drop the item of the unlit one.
pub(super) const ROW_WIRE: BlockDef = BlockDef { flip: Some(WIRE_LIT), ..part("Signal wire", items::WIRE, Signal::Wire, Look::speckle(COPPER, 0.85, 0.2)) };

pub(super) const ROW_WIRE_LIT: BlockDef = BlockDef { flip: Some(WIRE), ..part("Lit signal wire", items::WIRE, Signal::Wire, Look::flat(SIGNAL_GLOW).glowing()) };

pub(super) const ROW_LEVER: BlockDef = part("Lever", items::LEVER, Signal::Lever, Look::speckle(DARK_STONE, 0.85, 0.2));

pub(super) const ROW_BUTTON: BlockDef = part("Push button", items::BUTTON, Signal::Button, Look::speckle([0.62, 0.60, 0.58], 0.85, 0.2));

pub(super) const ROW_PLATE: BlockDef = part("Pressure plate", items::PLATE, Signal::Plate, Look::speckle([0.64, 0.50, 0.32], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]));

pub(super) const ROW_SENSOR: BlockDef = BlockDef { flip: Some(NIGHT_SENSOR), ..machine("Light sensor", items::SENSOR, Signal::Sensor { night: false }, Look::speckle([0.92, 0.80, 0.42], 0.9, 0.1).with(Pattern::Capped, [0.98, 0.86, 0.40], DARK_STONE)) };

pub(super) const ROW_NIGHT_SENSOR: BlockDef = BlockDef { flip: Some(SENSOR), ..machine("Night sensor", items::SENSOR, Signal::Sensor { night: true }, Look::speckle([0.24, 0.30, 0.56], 0.9, 0.1).with(Pattern::Capped, [0.26, 0.32, 0.62], DARK_STONE)) };

pub(super) const ROW_SIGNAL_TORCH: BlockDef = BlockDef { flip: Some(SIGNAL_TORCH_OFF), light: 7, ..part("Signal torch", items::SIGNAL_TORCH, Signal::Torch { lit: true }, Look::flat(SIGNAL_GLOW).glowing()) };

pub(super) const ROW_SIGNAL_TORCH_OFF: BlockDef = BlockDef { flip: Some(SIGNAL_TORCH), ..part("Unlit signal torch", items::SIGNAL_TORCH, Signal::Torch { lit: false }, Look::speckle([0.36, 0.16, 0.12], 0.85, 0.2)) };

pub(super) const ROW_REPEATER: BlockDef = part("Repeater", items::REPEATER, Signal::Repeater, Look::speckle([0.70, 0.70, 0.72], 0.88, 0.16));

pub(super) const ROW_SIGNAL_LAMP: BlockDef = BlockDef { flip: Some(SIGNAL_LAMP_LIT), ..machine("Signal lamp", items::SIGNAL_LAMP, Signal::Lamp { lit: false }, Look::speckle([0.46, 0.34, 0.22], 0.85, 0.2).with(Pattern::Pane, [0.30, 0.20, 0.12], [0.16, 0.0, 0.0])) };

pub(super) const ROW_SIGNAL_LAMP_LIT: BlockDef = BlockDef { flip: Some(SIGNAL_LAMP), light: 15, ..machine("Lit signal lamp", items::SIGNAL_LAMP, Signal::Lamp { lit: true }, Look::speckle([1.0, 0.78, 0.40], 0.92, 0.1).with(Pattern::Bricks, [0.60, 0.36, 0.16], [0.0; 3]).glowing()) };

pub(super) const ROW_PUSHER: BlockDef = machine("Pusher", items::PUSHER, Signal::Pusher { pull: false }, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Capped, [0.74, 0.58, 0.36], DARK_STONE));

pub(super) const ROW_PULLER: BlockDef = machine("Puller", items::PULLER, Signal::Pusher { pull: true }, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Capped, [0.40, 0.70, 0.36], DARK_STONE));

pub(super) const ROW_PUSH_ARM: BlockDef = BlockDef { name: "Pusher arm", hardness: UNBREAKABLE, opaque: false, dim: 0, spawn_on: false, signal: Some(Signal::Arm), look: Look::speckle([0.74, 0.58, 0.36], 0.9, 0.15).with(Pattern::Boards, [0.0; 3], [0.0; 3]), colour: [0.74, 0.58, 0.36], sound: Sound::Wood, ..SOLID };

pub(super) const ROW_DROPPER: BlockDef = BlockDef { storage: 9, ..machine("Dropper", items::DROPPER, Signal::Dropper, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Bricks, [0.20, 0.20, 0.22], [0.0; 3])) };

pub(super) const ROW_CHIME: BlockDef = machine("Chime", items::CHIME, Signal::Chime, Look::speckle([0.78, 0.80, 0.84], 0.9, 0.12).with(Pattern::Rings, [0.86, 0.66, 0.30], [0.60, 0.62, 0.66]));

pub(super) const ROW_LIGHTNING_ROD: BlockDef = BlockDef {
    flip: Some(LIGHTNING_ROD_LIT),
    hardness: 0.6,
    tool: ToolClass::Pick,
    ..part("Lightning rod", items::LIGHTNING_ROD, Signal::Rod { lit: false }, Look::speckle([0.78, 0.44, 0.24], 0.88, 0.18))
};

pub(super) const ROW_LIGHTNING_ROD_LIT: BlockDef = BlockDef {
    flip: Some(LIGHTNING_ROD),
    hardness: 0.6,
    tool: ToolClass::Pick,
    light: 12,
    ..part("Charged lightning rod", items::LIGHTNING_ROD, Signal::Rod { lit: true }, Look::flat([0.72, 0.94, 1.0]).glowing())
};

pub(super) const ROW_SPARK_FIRE: BlockDef = BlockDef {
    name: "Storm fire",
    light: 13,
    smokes: true,
    scalds: 3.0,
    tick: Some((90, 60, Tick::Burnout(AIR))),
    look: Look::flat([1.0, 0.56, 0.12]).with(Pattern::Plant, [1.0, 0.92, 0.42], [14.0, 0.0, 0.0]).glowing(),
    colour: [1.0, 0.56, 0.12],
    ..PLANT
};

pub(super) const ROW_TRACK_RAIL: BlockDef = BlockDef {
    hardness: 0.45,
    tool: ToolClass::Pick,
    ..part("Track rail", items::TRACK_RAIL, Signal::Rail(RailKind::Track), Look::speckle([0.66, 0.68, 0.72], 0.88, 0.16))
};

pub(super) const ROW_POWERED_RAIL: BlockDef = BlockDef {
    flip: Some(POWERED_RAIL_LIT),
    hardness: 0.45,
    tool: ToolClass::Pick,
    ..part("Powered rail", items::POWERED_RAIL, Signal::Rail(RailKind::Powered { lit: false }), Look::speckle([0.82, 0.56, 0.24], 0.88, 0.16))
};

pub(super) const ROW_POWERED_RAIL_LIT: BlockDef = BlockDef {
    flip: Some(POWERED_RAIL),
    hardness: 0.45,
    tool: ToolClass::Pick,
    light: 6,
    ..part("Lit powered rail", items::POWERED_RAIL, Signal::Rail(RailKind::Powered { lit: true }), Look::flat([1.0, 0.58, 0.18]).glowing())
};

pub(super) const ROW_DETECTOR_RAIL: BlockDef = BlockDef {
    flip: Some(DETECTOR_RAIL_LIT),
    hardness: 0.45,
    tool: ToolClass::Pick,
    ..part("Detector rail", items::DETECTOR_RAIL, Signal::Rail(RailKind::Detector { lit: false }), Look::speckle([0.54, 0.58, 0.66], 0.88, 0.16))
};

pub(super) const ROW_DETECTOR_RAIL_LIT: BlockDef = BlockDef {
    flip: Some(DETECTOR_RAIL),
    hardness: 0.45,
    tool: ToolClass::Pick,
    light: 5,
    ..part("Active detector rail", items::DETECTOR_RAIL, Signal::Rail(RailKind::Detector { lit: true }), Look::flat(SIGNAL_GLOW).glowing())
};

pub(super) const ROW_FUNNEL: BlockDef = BlockDef {
    storage: 9,
    opaque: false,
    dim: 1,
    ..machine("Funnel", items::FUNNEL, Signal::Funnel, Look::speckle([0.38, 0.40, 0.44], 0.88, 0.14))
};

pub(super) const ROW_READER: BlockDef = BlockDef {
    flip: Some(READER_HIGH),
    ..part("Signal reader", items::READER, Signal::Reader { high: false }, Look::speckle([0.66, 0.68, 0.72], 0.88, 0.16))
};

pub(super) const ROW_READER_HIGH: BlockDef = BlockDef {
    flip: Some(READER),
    light: 5,
    ..part("Active signal reader", items::READER, Signal::Reader { high: true }, Look::speckle([0.74, 0.70, 0.72], 0.88, 0.16))
};

pub(super) const ROW_WATCHER: BlockDef = BlockDef {
    flip: Some(WATCHER_LIT),
    ..machine("Block watcher", items::WATCHER, Signal::Watcher { lit: false }, Look::speckle(DARK_STONE, 0.85, 0.2).with(Pattern::Bricks, [0.22, 0.22, 0.26], [0.0; 3]))
};

pub(super) const ROW_WATCHER_LIT: BlockDef = BlockDef {
    flip: Some(WATCHER),
    light: 6,
    ..machine("Triggered watcher", items::WATCHER, Signal::Watcher { lit: true }, Look::speckle([0.42, 0.34, 0.36], 0.85, 0.2).with(Pattern::Bricks, SIGNAL_GLOW, [0.0; 3]))
};

pub(super) const ROW_COURT_BELL: BlockDef = BlockDef {
    opaque: false,
    dim: 1,
    ..machine("Court bell", items::COURT_BELL, Signal::Bell, Look::speckle([0.92, 0.74, 0.28], 0.90, 0.14))
};
