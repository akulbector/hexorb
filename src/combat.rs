//! Combat rules shared by single player, the LAN host and every creature:
//! how much a swing does, knockback, the short invulnerable time after a
//! hit, and health coming back out of combat. The numbers come from
//! `defs::combat::RULES`, the item table and the creature table.

use crate::craft::Item;
pub use crate::defs::combat::RULES;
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

    /// Health to add after `dt` more seconds. When food exists, a player
    /// should also need to have eaten recently; that check belongs here.
    pub fn step(&mut self, dt: f32, health: f32, max: f32) -> f32 {
        self.calm += dt;
        if self.calm < RULES.calm_after || health >= max {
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
            let add = r.step(dt, health, 20.0);
            if add > 0.0 && gained_at.is_none() {
                gained_at = Some(step as f32 * dt);
            }
            health += add;
        }
        let first = gained_at.unwrap();
        assert!((first - (3.0 + RULES.calm_after + RULES.regen_every)).abs() < 0.05, "first point after {first} s");
        let expected = 10.0 + ((20.0 - 3.0 - RULES.calm_after) / RULES.regen_every).floor();
        assert_eq!(health, expected);
        assert_eq!(r.step(dt, 20.0, 20.0), 0.0);
    }
}
