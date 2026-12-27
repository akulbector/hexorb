//! Combat rules shared by single player, the LAN host and every creature:
//! how much a swing does, knockback, the short invulnerable time after a
//! hit, and health coming back out of combat. The numbers come from
//! `defs::combat::RULES`, the item table and the creature table.

use crate::craft::boon::Boon;
use crate::craft::{Inventory, Item, ARMOUR_SLOTS, INV_SLOTS};
pub use crate::defs::combat::RULES;
pub const REGEN_FOOD: f32 = 70.;
use crate::player::Body;
use glam::Vec3;

/// One hit as its target receives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub damage: f32,
    pub knockback: f32,
    /// the attacker's direction from the planet centre
    pub from: Vec3,
}

/// A swing with `item`. A swing made while falling onto the target hits
/// harder.
pub fn swing(item: Item, falling: bool, from: Vec3) -> Blow {
    let d = item.def();
    let bonus = if falling { RULES.falling_bonus } else { 1.0 };
    Blow { damage: d.damage * bonus, knockback: d.knockback, from }
}

pub fn armed(inv: &Inventory, slot: usize, falling: bool, from: Vec3) -> Blow {
    let mut hit = swing(inv.hotbar_item(slot),falling,from);
    hit.damage += inv.rank(slot,Boon::Edge)*1.5;
    hit.knockback += inv.rank(slot,Boon::Push)*2.;
    hit
}

/// The damage left of a hit after the armour worn in `inv`, and the
/// pieces that broke. Every worn piece wears a little from each hit.
/// Falls and lava are not hits and do not go through armour.
pub fn absorb(inv: &mut Inventory, damage: f32) -> (f32, Vec<Item>) {
    let defence: f32 = inv.worn().iter().filter_map(|i| i.def().wear).map(|w| w.defence).sum();
    if defence <= 0.0 || damage <= 0.0 {
        return (damage, Vec::new());
    }
    let cut = (defence * RULES.armour_per_point).min(RULES.armour_most);
    let shell = 1. / (1. + inv.worn_rank(Boon::Shell)*0.08);
    let broken = (0..ARMOUR_SLOTS).filter_map(|i| inv.damage_slot(INV_SLOTS + i, RULES.armour_wear)).collect();
    (damage * (1.0 - cut) * shell, broken)
}

/// A hit on a player at `dir` facing `heading` who may be guarding with a
/// sword: from in front, the guard takes a share of damage and knockback.
pub fn guard(blow: Blow, guarding: bool, dir: Vec3, heading: Vec3) -> Blow {
    let facing = (heading - dir * heading.dot(dir)).normalize_or_zero();
    if !guarding || crate::mobs::toward(dir, blow.from).dot(facing) <= RULES.guard_front {
        return blow;
    }
    let keep = 1.0 - RULES.guard_share;
    Blow { damage: blow.damage * keep, knockback: blow.knockback * keep, ..blow }
}

/// Apply the same guard angle to shields and swords. Only a successful
/// block wears the shield. The return flag tells the host to sync wear.
pub fn defend(inv: &mut Inventory, blow: Blow, raised: bool, dir: Vec3, heading: Vec3, arrow: bool) -> (Blow, bool) {
    let guarded = guard(blow, raised, dir, heading);
    if !inv.off_hand().def().shield || guarded.damage == blow.damage {
        return (guarded, false);
    }
    let slot = crate::craft::OFF_HAND;
    inv.damage_slot(slot, 4 - inv.rank(slot, Boon::Brace) as u16);
    let keep = if arrow { 0. } else { 0.15 };
    (Blow { damage: blow.damage * keep, knockback: blow.knockback * keep, ..blow }, true)
}

/// True when a body moving at `vy` counts as falling for `swing`.
pub fn falling(on_ground: bool, vy: f32) -> bool {
    !on_ground && vy < RULES.falling_speed
}

/// Push `body` away from `from`, a direction from the planet centre.
pub fn knock(body: &mut Body, from: Vec3, knockback: f32) {
    if knockback > 0.0 {
        body.vel -= crate::mobs::toward(body.dir, from) * knockback;
        body.vy = RULES.knock_lift;
    }
}

/// Seconds of invulnerability a target has left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Guard(pub f32);

impl Guard {
    pub fn tick(&mut self, dt: f32) {
        self.0 = (self.0 - dt).max(0.0);
    }

    /// Let a hit through unless the target is still invulnerable; a hit
    /// that gets through starts `seconds` of invulnerability.
    pub fn admit(&mut self, seconds: f32) -> bool {
        if self.0 > 0.0 {
            return false;
        }
        self.0 = seconds;
        true
    }
}

/// Health coming back while a player stays out of combat.
#[derive(Clone, Copy, Debug, Default)]
pub struct Recovery {
    calm: f32,
    saved: f32,
}

impl Recovery {
    /// The player gave or took a hit.
    pub fn fought(&mut self) {
        *self = Recovery::default();
    }

    /// Calm players recover while well fed.
    pub fn step(&mut self, dt: f32, health: f32, max: f32, food:f32) -> f32 {
        self.calm += dt;
        if food < REGEN_FOOD || self.calm < RULES.calm_after || health >= max {
            self.saved = 0.0;
            return 0.0;
        }
        self.saved += dt;
        if self.saved < RULES.regen_every {
            return 0.0;
        }
        self.saved -= RULES.regen_every;
        1.0f32.min(max - health)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft;

    #[test]
    fn falling_swings_hit_harder_and_guard_blocks_repeat_hits() {
        let up = Vec3::Y;
        let level = swing(craft::IRON_SWORD, false, up);
        assert_eq!(level.damage, craft::IRON_SWORD.def().damage);
        assert_eq!(swing(craft::IRON_SWORD, true, up).damage, level.damage * RULES.falling_bonus);
        assert!(falling(false, -3.0) && !falling(true, -3.0) && !falling(false, -1.0));
        let mut g = Guard::default();
        assert!(g.admit(0.5));
        assert!(!g.admit(0.5));
        g.tick(0.49);
        assert!(!g.admit(0.5));
        g.tick(0.02);
        assert!(g.admit(0.5));
    }

    #[test]
    fn health_returns_slowly_only_out_of_combat() {
        let mut r = Recovery::default();
        let dt = 1.0 / 60.0;
        let mut health = 10.0;
        let mut gained_at = None;
        for step in 0..60 * 20 {
            if step == 60 * 3 {
                r.fought();
            }
            let add = r.step(dt, health, 20.0,100.);
            if add > 0.0 && gained_at.is_none() {
                gained_at = Some(step as f32 * dt);
            }
            health += add;
        }
        let first = gained_at.unwrap();
        assert!((first - (3.0 + RULES.calm_after + RULES.regen_every)).abs() < 0.05, "first point after {first} s");
        let expected = 10.0 + ((20.0 - 3.0 - RULES.calm_after) / RULES.regen_every).floor();
        assert_eq!(health, expected);
        assert_eq!(r.step(dt, 20.0, 20.0,100.), 0.0);
    }

    #[test]
    fn armour_takes_a_share_of_each_hit_and_wears_out() {
        use crate::craft::{self, armour_slot, ArmourSlot};
        let mut inv = Inventory::new();
        assert_eq!(absorb(&mut inv, 10.0), (10.0, vec![]), "nothing worn");
        let tier = |items: [Item; 4]| {
            let mut inv = Inventory::new();
            for item in items {
                inv.add(item, 1);
                inv.equip(0);
            }
            inv
        };
        let mut leather = tier([craft::LEATHER_HOOD, craft::LEATHER_JERKIN, craft::LEATHER_LEGGINGS, craft::LEATHER_BOOTS]);
        let mut iron = tier([craft::IRON_HELM, craft::IRON_CUIRASS, craft::IRON_GREAVES, craft::IRON_BOOTS]);
        let mut glimmer = tier([craft::GLIMMER_HELM, craft::GLIMMER_CUIRASS, craft::GLIMMER_GREAVES, craft::GLIMMER_BOOTS]);
        let (l, i, g) = (absorb(&mut leather, 10.0).0, absorb(&mut iron, 10.0).0, absorb(&mut glimmer, 10.0).0);
        assert!(10.0 > l && l > i && i > g, "better tiers take more: {l} {i} {g}");
        assert!((g - 10.0 * (1.0 - RULES.armour_most)).abs() < 1e-4, "never more than the cap");
        assert!((l - 10.0 * (1.0 - 7.0 * RULES.armour_per_point)).abs() < 1e-4);
        let head = armour_slot(ArmourSlot::Head);
        let full = craft::LEATHER_HOOD.def().durability;
        assert_eq!(leather.slot(head).unwrap().durability, full - RULES.armour_wear);
        // a worn-out piece breaks and stops protecting
        let mut inv = Inventory::new();
        inv.add_stack(craft::Stack::with_durability(craft::IRON_HELM, 1, 1).unwrap());
        inv.equip(0);
        assert_eq!(absorb(&mut inv, 10.0).1, vec![craft::IRON_HELM]);
        assert_eq!(absorb(&mut inv, 10.0).0, 10.0);
    }

    #[test]
    fn a_guard_takes_a_share_of_hits_from_in_front_only() {
        let dir = Vec3::Y;
        let heading = Vec3::X;
        let at = |side: Vec3| Blow { damage: 10.0, knockback: 8.0, from: (dir + side * 0.01).normalize() };
        let front = guard(at(Vec3::X), true, dir, heading);
        assert!((front.damage - 10.0 * (1.0 - RULES.guard_share)).abs() < 1e-4);
        assert!(front.knockback < 8.0);
        assert_eq!(guard(at(-Vec3::X), true, dir, heading).damage, 10.0, "from behind");
        assert_eq!(guard(at(Vec3::Z), true, dir, heading).damage, 10.0, "from the side");
        assert_eq!(guard(at(Vec3::X), false, dir, heading).damage, 10.0, "not guarding");
    }
}
