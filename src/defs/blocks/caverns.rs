//! Floors, hanging plants and mineral growths below the surface.
use super::*;

const fn stone(name: &'static str, drop: Item, colour: [f32; 3], light: u8) -> BlockDef {
    BlockDef { name, colour, light, look: Look::speckle(colour, 0.7, 0.5), drop: Some(drop), ..terrain::ROW_STONE }
}

const fn sprig(name: &'static str, drop: Item, colour: [f32; 3], light: u8) -> BlockDef {
    BlockDef { name, drop: Some(drop), colour, light,
        look: Look::speckle(colour, 0.75, 0.4).with(Pattern::Plant, colour, [1., 0., 0.]), ..PLANT }
}

const SLOW: Option<(u32, u32, Tick)> = Some((3600, 5400, Tick::Cave));
pub(super) const RAINMOSS: BlockDef = BlockDef { tool: ToolClass::Shovel, min_tier: 0,
    ..stone("Rainmoss", items::RAINMOSS, [0.13, 0.44, 0.29], 0) };
pub(super) const LANTERN_VINE: BlockDef = sprig("Lantern vine", items::POD, [0.69, 1., 0.22], 11);
pub(super) const LIME_SHELF: BlockDef = stone("Lime shelf", items::LIME_SHELF, [0.69, 0.58, 0.45], 0);
pub(super) const ROOF_FANG: BlockDef = BlockDef { tick: SLOW,
    ..sprig("Roof fang", items::ROOF_FANG, [0.83, 0.74, 0.57], 2) };
pub(super) const FLOOR_FANG: BlockDef = sprig("Floor fang", items::FLOOR_FANG, [0.66, 0.49, 0.36], 0);
pub(super) const CHOIR_SEED: BlockDef = BlockDef { tick: SLOW,
    ..stone("Choir seed", items::CHOIR_SEED, [0.38, 0.22, 0.6], 3) };
pub(super) const CHOIR_CRYSTAL: BlockDef = stone("Choir crystal", items::CHOIR_CRYSTAL, [0.52, 0.81, 1.], 10);
pub(super) const HUSH_FELT: BlockDef = BlockDef { tick: SLOW, sound: Sound::Soft,
    ..stone("Hush felt", items::HUSH_FELT, [0.05, 0.1, 0.16], 0) };
pub(super) const HUSH_FROND: BlockDef = sprig("Hush frond", items::HUSH_FROND, [0.14, 0.35, 0.38], 1);

pub(super) const PITSTONE: BlockDef = stone("Pitstone",items::STONE,[0.39,0.36,0.31],0);
