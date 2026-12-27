//! Guest poses arrive in batches. Bank distance on host ticks, never on
//! packet arrival or a clock supplied by the guest.
use super::*;
use crate::game::{STEP, survival::{RUN, EAT}};
use crate::player::{WALK_SPEED, SPRINT_SPEED};

#[derive(Default)]
pub(super) struct Movement {
    remaining: f32,
    impulse: f32,
}

impl Movement {
    pub fn knock(&mut self, strength: f32) {
        self.impulse = strength.max(0.) * 0.25;
    }

    pub fn advance(&mut self, last: Option<&NetPlayer>, body: Option<&Body>, food: f32, creative: bool) {
        let (Some(p), Some(body)) = (last, body) else { return };
        let run = p.activity & RUN != 0 && (creative || food > combat::REGEN_FOOD);
        let speed = if body.swimming() {
            if run { 3.6 } else { 2.7 }
        } else if run { SPRINT_SPEED } else { WALK_SPEED };
        self.credit(speed * p.vitals.effects.speed());
    }

    fn credit(&mut self, speed: f32) {
        // Allow a short network stall, but never save up a long dash.
        self.remaining = (self.remaining + speed * STEP).min(3.15);
        self.impulse *= 0.94;
    }

    fn spend(&mut self, distance: f32) -> bool {
        if distance > self.remaining + self.impulse { return false; }
        let knock = distance.min(self.impulse);
        self.impulse -= knock;
        self.remaining -= distance - knock;
        true
    }
}

impl Client {
    pub(super) fn accept_movement(&mut self, world: &World, p: &mut NetPlayer, dir: Vec3, creative: bool, riding: bool) -> bool {
        let held = self.inv.hotbar_item(p.slot as usize).def();
        let slow = p.activity & EAT != 0 && (held.nutrition > 0 || held.draw > 0.);
        if slow || (!creative && self.needs.vitals.food <= combat::REGEN_FOOD) || self.needs.bite > 0. {
            p.activity &= !RUN;
        }
        let Some(prev) = &self.body else {
            self.movement.remaining = 0.8;
            return true;
        };
        let delta = (dir - prev.dir) * world.spec().r_sea;
        if delta.dot(Vec3::from(p.heading)) <= 0. {
            p.activity &= !RUN;
        }
        // Flight is an existing exploration control in either mode. A
        // grounded guest cannot gain flight speed by setting the flag.
        if riding { return true; }
        if flag_set(p.flags, FLY_BIT) {
            let y = world.spec().layer_of_radius(Vec3::from(p.pos).length());
            let t = world.grid.locate(dir);
            let grounded = world.is_loaded(t) && (y - y.round()).abs() < 0.03 && world.get(t, y.round() as i32 - 1).is_solid();
            if creative || !grounded { return true; }
        }
        self.movement.spend(delta.length())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sustained_speed_requires_paid_sprint_ticks() {
        for (speed, allowed) in [(WALK_SPEED, false), (SPRINT_SPEED, true)] {
            let mut m = Movement { remaining: 0.8, ..Default::default() };
            let mut rejected = false;
            for _ in 0..100 {
                for _ in 0..3 { m.credit(speed); }
                rejected |= !m.spend(SPRINT_SPEED * 3. * STEP);
            }
            assert_eq!(rejected, !allowed);
        }
    }
}
