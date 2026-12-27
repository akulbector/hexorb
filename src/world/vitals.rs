use crate::net::{R, W};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vitals {
    pub effects: crate::effects::Effects,
    pub xp: u32,
    pub food: f32,
    pub air: f32,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            effects: Default::default(),
            xp: 0,
            food: 100.,
            air: 16.,
        }
    }
}
impl Vitals {
    pub fn write(self, w: &mut W) {
        w.f32(self.food);
        w.f32(self.air);
        w.u32(self.xp);
        self.effects.write(w);
    }
    pub fn read(r: &mut R) -> Result<Self, String> {
        let mut v = Self::with_xp(r)?;
        v.effects = crate::effects::Effects::read(r)?;
        Ok(v)
    }
    pub fn with_xp(r: &mut R) -> Result<Self, String> {
        let mut v = Self::legacy(r)?;
        v.xp = r.u32()?;
        Ok(v)
    }
    pub fn legacy(r: &mut R) -> Result<Self, String> {
        let food = r.f32()?;
        let air = r.f32()?;
        if !food.is_finite()
            || !air.is_finite()
            || !(0. ..=100.).contains(&food)
            || !(0. ..=16.).contains(&air)
        {
            return Err("Invalid food or air".into());
        }
        Ok(Self { food, air, xp: 0, effects: Default::default() })
    }
}
