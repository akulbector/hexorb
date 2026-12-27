//! Each effect has a single clock. A weaker dose cannot replace a stronger one.
use crate::net::{R, W};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Effect {
    Pace, Spring, Mend, Cool, Gills, Sight, Drift, Might, Guard, Poison, Drag, Frail,
}

use Effect::*;

pub const ALL: [Effect; 12] = [Pace, Spring, Mend, Cool, Gills, Sight, Drift, Might, Guard, Poison, Drag, Frail];

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Dose {
    pub left: f32,
    pub power: u8,
    pub long: bool,
}

impl Dose {
    pub fn duration(self) -> f32 {
        if self.long { 90. } else if self.power == 2 { 20. } else { 40. }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Effects([Dose; ALL.len()]);

impl Effects {
    pub fn dose(&self, kind: Effect) -> Dose {
        self.0[kind as usize]
    }

    pub fn apply(&mut self, kind: Effect, power: u8, long: bool) {
        let old = &mut self.0[kind as usize];
        let dose = Dose { power, long, left: 0. };
        if power > old.power || (power == old.power && dose.duration() > old.left) {
            *old = Dose { left: dose.duration(), ..dose };
        }
    }

    pub fn level(&self, kind: Effect) -> f32 {
        self.dose(kind).power as f32
    }

    pub fn motion(&self, motion: &mut crate::player::Move, vy: f32) {
        motion.wish_vel *= self.speed();
        if let Some(jump) = &mut motion.jump_vy {
            *jump *= 1. + 0.22 * self.level(Spring);
        }
        let drift = self.level(Drift);
        if drift > 0. && vy <= -5. / drift && motion.jump_vy.is_none() && motion.vy_override.is_none() {
            motion.vy_override = Some(-5. / drift);
        }
    }

    pub fn speed(&self) -> f32 {
        1. + 0.22 * self.level(Pace) - 0.28 * self.level(Drag)
    }

    pub fn attack(&self) -> f32 {
        1. + 0.3 * (self.level(Might) - self.level(Frail))
    }

    pub fn damage(&self) -> f32 {
        1. - 0.25 * self.level(Guard)
    }

    /// Return the net change in health, including a partial last tick.
    pub fn tick(&mut self, dt: f32) -> f32 {
        let amount = |kind| self.level(kind) * self.dose(kind).left.min(dt);
        let change = 0.5 * (amount(Mend) - amount(Poison));
        for d in &mut self.0 {
            d.left -= dt;
            if d.left <= 0. { *d = Dose::default(); }
        }
        change
    }

    pub fn write(&self, w: &mut W) {
        w.u8(self.0.iter().filter(|d| d.power != 0).count() as u8);
        for kind in ALL {
            let d = self.dose(kind);
            if d.power != 0 {
                w.u8(kind as u8);
                w.u8(if d.long { 3 } else { d.power });
                w.f32(d.left);
            }
        }
    }

    pub fn read(r: &mut R) -> Result<Self, String> {
        let mut effects = Self::default();
        let n = r.u8()? as usize;
        if n > ALL.len() || n * 6 > r.remaining() { return Err("Invalid effect count".into()); }
        for _ in 0..n {
            let kind = *ALL.get(r.u8()? as usize).ok_or("Unknown effect")?;
            let rank = r.u8()?;
            let left = r.f32()?;
            let d = Dose { power: if rank == 3 { 1 } else { rank }, long: rank == 3, left };
            if effects.level(kind) != 0. || !(1..=3).contains(&rank)
                || !left.is_finite() || left <= 0. || left > d.duration() {
                return Err("Invalid tonic dose".into());
            }
            effects.apply(kind, d.power, d.long);
            effects.0[kind as usize].left = left;
        }
        Ok(effects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doses_survive_the_wire_and_expire_at_the_last_fraction_of_a_step() {
        for kind in ALL {
            for (power, long, seconds) in [(1, false, 40.), (2, false, 20.), (1, true, 90.)] {
                let mut e = Effects::default();
                e.apply(kind, power, long);
                e.tick(seconds - 0.25);
                let mut w = W::default();
                e.write(&mut w);
                assert_eq!(Effects::read(&mut R::new(&w.0)), Ok(e));
                for end in 0..w.0.len() {
                    assert!(Effects::read(&mut R::new(&w.0[..end])).is_err());
                }
                let delta = e.tick(1.);
                let change = match kind { Mend => 0.125, Poison => -0.125, _ => 0. };
                assert_eq!(delta, change * power as f32);
                assert_eq!(e, Effects::default());
            }
        }
    }

    #[test]
    fn bad_effects_are_rejected() {
        for (tag, rank, time) in [(255, 1, 1.), (0, 0, 1.), (0, 4, 1.), (0, 1, f32::NAN), (2, 2, 21.), (3, 3, 0.)] {
            let mut w = W(vec![1, tag, rank]);
            w.f32(time);
            assert!(Effects::read(&mut R::new(&w.0)).is_err());
        }
        assert!(Effects::read(&mut R::new(&[255])).is_err());
        let mut w = W(vec![2]);
        for _ in 0..2 { w.u8(1); w.u8(1); w.f32(2.); }
        assert!(Effects::read(&mut R::new(&w.0)).is_err());
    }

    #[test]
    fn movement_and_melee_use_the_current_strength() {
        let mut e = Effects::default();
        for kind in [Pace, Spring, Drift, Might, Guard] { e.apply(kind, 2, false); }
        e.apply(Pace, 1, true);
        let mut m = crate::player::Move { wish_vel: glam::Vec3::X, jump_vy: Some(10.), accel: 1., gravity: 28., vy_override: None };
        e.motion(&mut m, -12.);
        assert_eq!(m.wish_vel.x, 1.44);
        assert!((m.jump_vy.unwrap() - 14.4).abs() < 0.001);
        assert_eq!(m.vy_override, None);
        m.jump_vy = None;
        e.motion(&mut m, -0.1);
        assert_eq!(m.vy_override, None, "gravity still acts near the top of a jump");
        e.motion(&mut m, -12.);
        assert_eq!(m.vy_override, Some(-2.5));
        assert_eq!(e.attack(), 1.6);
        assert_eq!(e.damage(), 0.5);
        e.tick(20.);
        for kind in [Drag, Frail] { e.apply(kind, 1, false); }
        assert_eq!(e.attack(), 0.7);
        assert_eq!(e.speed(), 0.72);
    }
}
