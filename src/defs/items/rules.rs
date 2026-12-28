//! How items are looked up and the checks that keep the item table
//! consistent.
use super::*;

impl ItemDef {
    pub fn group(&self) -> Group {
        if let Some(g) = self.group { return g; }
        if self.wear.is_some() { return Group::Armour; }
        if self.nutrition > 0 { return Group::Food; }
        if self.compost || self.sows.is_some() || self.bucket.is_some()
            || self.tool.is_some_and(|t| t.class == ToolClass::Hoe) {
            return Group::Farm;
        }
        if self.durability > 0 || self.ammo.is_some() { return Group::Tools; }
        Group::Blocks
    }
}

impl Item {
    #[inline]
    pub fn def(self) -> &'static ItemDef {
        &ITEMS[self.0 as usize]
    }
    pub fn name(self) -> &'static str {
        self.def().name
    }
    pub fn is_sword(self) -> bool {
        self.def().tool.is_some_and(|t| t.class == ToolClass::Sword)
    }
    /// The item with this id, if this version has it.
    pub fn known(id: u16) -> Option<Item> {
        ((id as usize) < ITEMS.len()).then_some(Item(id))
    }
    /// The item that places block `b`, if there is one.
    pub fn placing(b: Block) -> Option<Item> {
        ITEMS.iter().position(|d| d.places == Some(b)).map(|i| Item(i as u16))
    }
    /// Dig speed multiplier of this item on blocks of `class`.
    pub fn dig_speed(self, class: ToolClass) -> f32 {
        let speeds = self.def().tool.map_or(&[][..], |t| t.speeds);
        speeds.iter().find(|(c, _)| *c == class).map_or(1.0, |(_, s)| *s)
    }
}

/// Checks that each row is consistent; the error names the first bad row.
pub fn check() -> Result<(), String> {
    for (item,fluid) in [(BUCKET,blocks::AIR),(WATER_PAIL,blocks::WATER),(LAVA_PAIL,blocks::LAVA)] {
        ensure!(item.def().bucket==Some(fluid) && item.def().max_stack==1,"invalid bucket contents");
    }
    ensure!(NOTHING.def().places.is_none() && NOTHING.def().tool.is_none(), "item 0 must be the empty hand");
    for (i, d) in ITEMS.iter().enumerate() {
        let n = d.name;
        ensure!(!n.is_empty(), "item {i} has no name");
        ensure!(ITEMS.iter().filter(|o| o.name == n).count() == 1, "{n}: item names must be unique");
        ensure!(d.max_stack >= 1, "{n}: max stack must be at least 1");
        ensure!(d.damage > 0.0, "{n}: damage must be positive");
        ensure!(d.attack_cooldown > 0.0, "{n}: attack cooldown must be positive");
        ensure!(d.knockback > 0.0, "{n}: knockback must be positive");
        if let Some(b) = d.places {
            ensure!((b.0 as usize) < blocks::BLOCKS.len() && b != blocks::AIR, "{n}: places no block");
            ensure!(Item::placing(b) == Some(Item(i as u16)), "{n}: another item places the same block");
            ensure!(d.model == Model::Block && d.tool.is_none(), "{n}: a placeable item shows its block and is not a tool");
        }
        match d.tool {
            Some(t) => {
                ensure!(d.max_stack == 1 && d.durability > 0, "{n}: tools do not stack and wear out");
                ensure!(t.tier >= 1, "{n}: tool tiers start at 1");
                if t.class == ToolClass::Sword {
                    ensure!(d.damage > PLAIN.damage, "{n}: a sword deals more damage than a bare hand");
                } else {
                    ensure!(t.speeds.iter().any(|(c, s)| *c == t.class && *s > 1.0), "{n}: a tool digs its own class faster");
                }
            }
            None => ensure!(d.durability == 0 || d.draw > 0.0 || d.wear.is_some() || d.shield || d.calms, "{n}: unexpected durability"),
        }
        if d.draw > 0.0 {
            ensure!(d.max_stack == 1 && (d.durability > 0 || d.tonic.is_some_and(|t| t.thrown)) && d.tool.is_none(), "{n}: a launcher does not stack and wears out");
        }
        ensure!(d.ammo.is_none() || (d.max_stack > 1 && d.places.is_none()), "{n}: ammunition stacks and places nothing");
        ensure!(!d.glides || d.wear.is_some_and(|w| w.slot == ArmourSlot::Body), "{n}: a glider is worn on the body");
        if let Some(w) = d.wear {
            ensure!(d.max_stack == 1 && (d.durability > 0 || d.tonic.is_some_and(|t| t.thrown)) && d.tool.is_none() && w.defence > 0.0, "{n}: armour does not stack, wears out and defends");
            ensure!(looks::FIGURE_LOOKS.iter().any(|(m, _)| *m == w.look), "{n}: armour has no look");
        }
    }
    Ok(())
}
