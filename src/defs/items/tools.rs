use super::*;

pub(super) const fn arrow(name: &'static str, icon: &'static str, shot: Shot, tint: [f32; 3]) -> ItemDef {
    ItemDef { name, ammo: Some(shot), off_hand: true, model: Model::Chunk(tint), icon: Some(icon), ..PLAIN }
}

pub(super) const fn block_item(name: &'static str, icon: &'static str, b: Block) -> ItemDef {
    ItemDef { name, places: Some(b), icon: Some(icon), ..PLAIN }
}

#[allow(clippy::too_many_arguments)]
pub(super) const fn tool(name: &'static str, icon: &'static str, model: Model, class: ToolClass, tier: u8, speeds: &'static [(ToolClass, f32)], damage: f32, durability: u16) -> ItemDef {
    ItemDef { name, tool: Some(Tool { class, tier, speeds }), damage, max_stack: 1, durability, model, icon: Some(icon), ..PLAIN }
}

pub(super) const fn sword(name: &'static str, icon: &'static str, colour: [f32; 3], tier: u8, damage: f32, durability: u16, knockback: f32) -> ItemDef {
    ItemDef {
        name,
        tool: Some(Tool { class: ToolClass::Sword, tier, speeds: &[] }),
        damage,
        attack_cooldown: 0.45,
        knockback,
        max_stack: 1,
        durability,
        model: Model::Sword(colour),
        icon: Some(icon),
        ..PLAIN
    }
}

pub(super) const fn armour(name: &'static str, icon: &'static str, slot: ArmourSlot, colour: [f32; 3], look: Material, defence: f32, durability: u16) -> ItemDef {
    ItemDef { name, max_stack: 1, durability, model: Model::Armour(slot, colour), icon: Some(icon), wear: Some(Wear { slot, defence, look, breath: 0.0 }), ..PLAIN }
}
