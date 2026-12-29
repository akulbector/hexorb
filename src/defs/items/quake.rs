//! Rows of the item table for the quake cairn and the Quakeback's prize
//! (`game::quake`).
use super::*;

const TUSK_COLOUR: [f32; 3] = [0.92, 0.87, 0.77];

pub(super) const QUAKESTONE: ItemDef = grouped(Group::Realm, block_item("Quakestone", "icons/blocks/quakestone.png", blocks::QUAKESTONE));
pub(super) const PLACE_QUAKESTONE_LIT: ItemDef = builder(Group::Realm, block_item("Lit quakestone", "icons/blocks/lit_quakestone.png", blocks::QUAKESTONE_LIT));
/// Dropped by the Quakeback each time it falls.
pub(super) const QUAKE_TUSK: ItemDef = grouped(Group::Realm, ItemDef { name: "Quake tusk", model: Model::Gem(TUSK_COLOUR), icon: Some("icons/items/quake_tusk.png"), ..PLAIN });
/// Each block it digs takes the blocks just above and below it too (`game::dig`).
pub(super) const QUAKEPICK: ItemDef = ItemDef {
    cleaves: true,
    ..grouped(Group::Realm, tool("Quakepick", "icons/items/quakepick.png", Model::Pick(TUSK_COLOUR), ToolClass::Pick, 6, &[(ToolClass::Pick, 15.0), (ToolClass::Shovel, 6.0)], 8.0, 1600))
};
