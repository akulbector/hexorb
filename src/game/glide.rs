//! The sailwing, the Heartkeeper's gift. Worn on the body, it lets the
//! player glide: holding Space while falling slows the fall to a gentle
//! sink and carries the player forward, faster and steeper when looking
//! down (player.rs). Each second of gliding wears it a point; a worn-out
//! sailwing stops gliding but is not lost, and is mended at a crafting
//! spot with veil silk and a skyquill.

use super::*;
use crate::craft::{ArmourSlot, armour_slot};

/// Seconds of gliding that wear one point.
const WEAR_SECS: f32 = 1.0;

fn body_slot() -> usize {
    armour_slot(ArmourSlot::Body)
}

/// Whether the body slot of `inv` holds a sailwing with wear left.
pub(super) fn can_glide(inv: &Inventory) -> bool {
    inv.slot(body_slot()).is_some_and(|s| s.item.def().glides && s.durability > 1)
}

/// Wear the worn sailwing for `dt` more seconds of gliding, `secs`
/// holding the part of a second not yet worn; true when a point wore.
pub(super) fn wear(inv: &mut Inventory, secs: &mut f32, dt: f32) -> bool {
    *secs += dt;
    if *secs < WEAR_SECS {
        return false;
    }
    *secs -= WEAR_SECS;
    inv.damage_slot(body_slot(), 1);
    true
}

impl Game {
    /// Each step, before moving: whether the player may glide; after it,
    /// wear for the gliding done. A guest's wear is the host's to keep.
    pub(super) fn step_glide(&mut self, dt: f32) {
        self.player.can_glide = can_glide(&self.inv);
        if self.player.gliding && !self.creative && !self.role.is_guest() {
            wear(&mut self.inv, &mut self.glide_secs, dt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::items::SAILWING;

    fn worn() -> Inventory {
        let mut inv = Inventory::new();
        inv.add(SAILWING, 1);
        let i = (0..crate::craft::SLOTS).find(|&i| inv.slot(i).is_some_and(|s| s.item == SAILWING)).unwrap();
        inv.equip(i);
        inv
    }

    #[test]
    fn gliding_wears_the_sailwing_down_to_a_frayed_last_point() {
        let mut inv = worn();
        assert!(can_glide(&inv));
        let full = inv.slot(body_slot()).unwrap().durability;
        let mut secs = 0.0;
        assert!(!wear(&mut inv, &mut secs, 0.5));
        assert!(wear(&mut inv, &mut secs, 0.6));
        assert_eq!(inv.slot(body_slot()).unwrap().durability, full - 1);
        for _ in 0..full + 5 {
            wear(&mut inv, &mut secs, 1.0);
        }
        let s = inv.slot(body_slot()).expect("a worn-out sailwing is kept");
        assert_eq!(s.durability, 1);
        assert!(!can_glide(&inv), "but it no longer glides");
        assert!(inv.damage_slot(body_slot(), 50).is_none(), "hits never break it either");
    }

    #[test]
    fn mending_needs_the_frayed_sailwing_veil_silk_and_a_skyquill() {
        use crate::defs::items::{SKYQUILL, VEIL_SILK};
        let r = RECIPES.iter().find(|r| r.output.0 == SAILWING).expect("a mending recipe");
        let mut got: Vec<(u16, u32)> = r.inputs().map(|(i, n)| (i.0, n)).collect();
        got.sort();
        let mut want = vec![(SAILWING.0, 1), (VEIL_SILK.0, 2), (SKYQUILL.0, 1)];
        want.sort();
        assert_eq!(got, want);
    }
}
