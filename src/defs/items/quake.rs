//! Rows of the item table for the quake cairn and the Quakeback's prize
//! (`game::quake`).
use super::*;

const TUSK_COLOUR: [f32; 3] = [0.92, 0.87, 0.77];

pub(super) const QUAKESTONE: ItemDef = grouped(Group::Realm, block_item("Quakestone", blocks::QUAKESTONE));
pub(super) const PLACE_QUAKESTONE_LIT: ItemDef = pictured(builder(Group::Realm, block_item("Lit quakestone", blocks::QUAKESTONE_LIT)), sp::drawn(&sp::LIT_STONE, sp::QUAKE_PAL));
/// Dropped by the Quakeback each time it falls.
pub(super) const QUAKE_TUSK: ItemDef = grouped(Group::Realm, ItemDef { name: "Quake tusk", model: Model::Gem(TUSK_COLOUR), sprite: Some(sp::drawn(&sp::TUSK, sp::QUAKE_PAL)), ..PLAIN });
/// Each block it digs takes the blocks just above and below it too (`game::dig`).
pub(super) const QUAKEPICK: ItemDef = ItemDef {
    sprite: Some(sp::drawn(&sp::QUAKEPICK, sp::QUAKE_PAL)),
    cleaves: true,
    ..grouped(Group::Realm, tool("Quakepick", Model::Pick(TUSK_COLOUR), ToolClass::Pick, 6, &[(ToolClass::Pick, 15.0), (ToolClass::Shovel, 6.0)], 8.0, 1600))
};
