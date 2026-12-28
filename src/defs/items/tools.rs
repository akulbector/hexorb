use super::*;

pub(super) const fn arrow(name: &'static str, shot: Shot, tint: [f32; 3]) -> ItemDef {
    ItemDef { name, ammo: Some(shot), off_hand: true, model: Model::Chunk(tint),
        sprite: Some(sp::sprite(&sp::ARROW, sp::TACK_PAL, tint)), ..PLAIN }
}

pub(super) const fn block_item(name: &'static str, b: Block) -> ItemDef {
    ItemDef { name, places: Some(b), ..PLAIN }
}

pub(super) const fn tool(name: &'static str, model: Model, class: ToolClass, tier: u8, speeds: &'static [(ToolClass, f32)], damage: f32, durability: u16) -> ItemDef {
    ItemDef { name, tool: Some(Tool { class, tier, speeds }), damage, max_stack: 1, durability, model, sprite: tool_sprite(model, class), ..PLAIN }
}

/// The picture of a digging tool: its class decides the shape and the
/// colour of its model's head the tint.
const fn tool_sprite(model: Model, class: ToolClass) -> Option<Sprite> {
    let colour = match model {
        Model::Pick(c) | Model::Shovel(c) | Model::Axe(c) => c,
        _ => return None,
    };
    let grid = match class {
        ToolClass::Pick => &sp::PICK,
        ToolClass::Shovel => &sp::SHOVEL,
        ToolClass::Axe => &sp::AXE,
        ToolClass::Hoe => &sp::HOE,
        _ => return None,
    };
    Some(sp::tinted(grid, colour))
}

pub(super) const fn sword(name: &'static str, colour: [f32; 3], tier: u8, damage: f32, durability: u16, knockback: f32) -> ItemDef {
    ItemDef {
        name,
        tool: Some(Tool { class: ToolClass::Sword, tier, speeds: &[] }),
        damage,
        attack_cooldown: 0.45,
        knockback,
        max_stack: 1,
        durability,
        model: Model::Sword(colour),
        sprite: Some(sp::sprite(&sp::SWORD, sp::SWORD_PAL, colour)),
        ..PLAIN
    }
}

pub(super) const fn armour(name: &'static str, slot: ArmourSlot, colour: [f32; 3], look: Material, defence: f32, durability: u16) -> ItemDef {
    let grid = match slot {
        Head => &sp::HELMET,
        Body => &sp::CHESTPLATE,
        Legs => &sp::LEGGINGS,
        Feet => &sp::BOOTS,
    };
    ItemDef { name, max_stack: 1, durability, model: Model::Armour(slot, colour), sprite: Some(sp::tinted(grid, colour)), wear: Some(Wear { slot, defence, look, breath: 0.0 }), ..PLAIN }
}

