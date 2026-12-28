//! Builder's blocks in the dye colours: tintglass, sheerpanes, siltmix
//! that sets into setstone in water, floorweaves and beds, and the thin
//! decorations drawn by `mesh::chunk::decor` (floorweaves, combwicks and
//! hangchains).
use super::*;

/// A thin decoration that is not a full block. Each is walk-through and
/// lets light pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decor {
    /// a thin cloth on the floor; it lies on the block below
    Rug,
    /// one to four candles on the block below; the state is the count less one
    Candle,
    /// a chain that hangs from the block or chain above
    Chain,
}

impl Decor {
    /// True if it stands on the block below and goes when that block goes.
    pub fn stands(self) -> bool {
        matches!(self, Decor::Rug | Decor::Candle)
    }
}

/// The colours of the dyes, in the order gold, sky, rose, mint, ember and
/// black. The first five are the marker post colours.
pub const DYES: [[f32; 3]; 6] = [
    MARKER_COLORS[1],
    MARKER_COLORS[2],
    MARKER_COLORS[3],
    MARKER_COLORS[4],
    MARKER_COLORS[5],
    [0.15, 0.12, 0.19],
];

/// Most candles on one tile.
pub const MAX_CANDLES: u8 = 4;

/// The number of candles in a candle tile of `state`.
pub fn candles(state: u8) -> u8 {
    (state & 3) + 1
}

/// The block light a cell holding block `b` in `state` gives off. Lit
/// candles give a quarter of their row's light for each candle.
pub fn glow(b: Block, state: u8) -> u8 {
    let d = b.def();
    if d.decor == Some(Decor::Candle) { d.light * candles(state) / MAX_CANDLES } else { d.light }
}

/// How many of a block's drop breaking it in `state` gives: two for a
/// double slab and one for each candle.
pub fn drop_count(b: Block, state: u8) -> u32 {
    let d = b.def();
    match (d.shape, d.decor) {
        (Shape::Half, _) if state == 2 => 2,
        (_, Some(Decor::Candle)) => candles(state) as u32,
        _ => 1,
    }
}

const fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

const WHITE: [f32; 3] = [1.0; 3];

pub(super) const fn tintglass(name: &'static str, drop: Item, dye: usize) -> BlockDef {
    let c = DYES[dye];
    BlockDef {
        name,
        drop: Some(drop),
        look: Look::flat(mix(c, WHITE, 0.25)).with(Pattern::Pane, mix(c, [0.0; 3], 0.25), [0.04, 0.0, 0.0]),
        colour: c,
        ..building::ROW_GLASS
    }
}

pub(super) const ROW_SHEERPANE: BlockDef = BlockDef {
    name: "Sheerpane",
    drop: Some(items::SHEERPANE),
    hardness: 0.3,
    shape: Shape::Pane,
    look: Look::flat([0.80, 0.92, 0.96]).with(Pattern::Pane, [0.70, 0.80, 0.86], [0.06, 0.0, 0.0]),
    ..building::ROW_GLASS
};

pub(super) const fn sheerpane(name: &'static str, drop: Item, dye: usize) -> BlockDef {
    let c = DYES[dye];
    BlockDef {
        name,
        drop: Some(drop),
        colour: c,
        look: Look::flat(mix(c, WHITE, 0.4)).with(Pattern::Pane, mix(c, [0.0; 3], 0.25), [0.06, 0.0, 0.0]),
        ..ROW_SHEERPANE
    }
}

pub(super) const fn siltmix(name: &'static str, drop: Item, dye: usize, sets: Block) -> BlockDef {
    let c = DYES[dye];
    BlockDef {
        name,
        drop: Some(drop),
        hardness: 0.5,
        tool: ToolClass::Shovel,
        hardens: Some(sets),
        look: Look::speckle(mix(c, [0.82, 0.76, 0.62], 0.15), 0.75, 0.4).with(Pattern::Flecks, mix(c, WHITE, 0.4), [0.0; 3]),
        colour: c,
        sound: Sound::Sand,
        ..SOLID
    }
}

pub(super) const fn setstone(name: &'static str, drop: Item, dye: usize) -> BlockDef {
    let c = DYES[dye];
    BlockDef {
        name,
        drop: Some(drop),
        hardness: 1.6,
        tool: ToolClass::Pick,
        min_tier: 1,
        look: Look::speckle(c, 0.92, 0.1),
        colour: c,
        sound: Sound::Stone,
        ..SOLID
    }
}

/// Walk-through decorations are taken quickly by hand and let light past.
const THIN: BlockDef = BlockDef { solid: false, opaque: false, spawn_on: false, dim: 0, ..SOLID };

pub(super) const fn floorweave(name: &'static str, drop: Item, dye: usize) -> BlockDef {
    let c = DYES[dye];
    BlockDef {
        name,
        drop: Some(drop),
        hardness: 0.2,
        decor: Some(Decor::Rug),
        look: Look::speckle(c, 0.86, 0.18).with(Pattern::Boards, [0.0; 3], [0.0; 3]),
        colour: c,
        ..THIN
    }
}

pub(super) const fn bed(name: &'static str, drop: Item, dye: usize) -> BlockDef {
    let c = DYES[dye];
    BlockDef {
        name,
        drop: Some(drop),
        look: Look::speckle(c, 0.85, 0.2).with(Pattern::Capped, [0.92, 0.9, 0.84], [0.6, 0.45, 0.28]),
        colour: c,
        ..building::ROW_BED
    }
}

const WAX: [f32; 3] = [0.96, 0.84, 0.52];

pub(super) const ROW_COMBWICK: BlockDef = BlockDef {
    name: "Combwick",
    drop: Some(items::COMBWICK),
    hardness: 0.1,
    decor: Some(Decor::Candle),
    look: Look::speckle(WAX, 0.9, 0.12),
    colour: WAX,
    ..THIN
};

/// Four lit candles give light 12, one gives 3.
pub(super) const ROW_COMBWICK_LIT: BlockDef = BlockDef { name: "Lit combwick", light: 12, ..ROW_COMBWICK };

const IRON_DARK: [f32; 3] = [0.40, 0.41, 0.45];

pub(super) const ROW_HANGCHAIN: BlockDef = BlockDef {
    name: "Hangchain",
    drop: Some(items::HANGCHAIN),
    hardness: 0.5,
    tool: ToolClass::Pick,
    decor: Some(Decor::Chain),
    look: Look::speckle(IRON_DARK, 0.85, 0.2),
    colour: IRON_DARK,
    sound: Sound::Stone,
    ..THIN
};

const WAKER_BRONZE: [f32; 3] = [0.82, 0.56, 0.28];

pub(super) const ROW_WAKER_HEAD: BlockDef = BlockDef {
    name: "Waker mask",
    drop: Some(items::WAKER_HEAD),
    hardness: 1.5,
    tool: ToolClass::Pick,
    light: 4,
    look: Look::speckle(WAKER_BRONZE, 0.85, 0.22).with(Pattern::Pane, [0.98, 0.82, 0.36], [0.0; 3]),
    colour: WAKER_BRONZE,
    sound: Sound::Stone,
    ..SOLID
};

const RIME_WHITE: [f32; 3] = [0.92, 0.96, 1.0];

pub(super) const ROW_RIME_TRACE: BlockDef = BlockDef {
    name: "Rime trace",
    drop: Some(items::SNOW),
    hardness: 0.15,
    decor: Some(Decor::Rug),
    look: Look::speckle(RIME_WHITE, 0.92, 0.10),
    colour: RIME_WHITE,
    ..THIN
};

const SILT_TAN: [f32; 3] = [0.62, 0.55, 0.46];

pub(super) const ROW_SILT_TRACE: BlockDef = BlockDef {
    name: "Silt trace",
    drop: Some(items::CLAY_MUD),
    hardness: 0.2,
    decor: Some(Decor::Rug),
    look: Look::speckle(SILT_TAN, 0.86, 0.20),
    colour: SILT_TAN,
    ..THIN
};

/// Checks the rows of this file; the error names the bad row.
pub(super) fn check(d: &BlockDef) -> Result<(), String> {
    let n = d.name;
    ensure!(d.decor.is_none() || (!d.solid && !d.opaque && d.dim == 0 && d.fixture.is_none() && d.climb.is_none() && d.shape == Shape::Full), "{n}: decorations are walk-through and let light pass");
    ensure!(d.shape != Shape::Pane || (d.solid && d.translucent && d.dim == 0), "{n}: a sheerpane is a solid see-through block");
    ensure!(!d.bed || d.solid, "{n}: a bed is solid");
    if let Some(to) = d.hardens {
        let o = BLOCKS.get(to.0 as usize).ok_or(format!("{n}: sets into an unknown block"))?;
        ensure!(o.hardens.is_none() && o.solid && d.solid, "{n}: siltmix sets once into a solid block");
    }
    Ok(())
}
