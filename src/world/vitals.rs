use crate::net::{R, W};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vitals {
    pub food: f32,
    pub air: f32,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            food: 100.,
            air: 16.,
        }
    }
}
impl Vitals {
    pub fn write(self, w: &mut W) {
        w.f32(self.food);
        w.f32(self.air);
    }
    pub fn read(r: &mut R) -> Result<Self, String> {
        let food = r.f32()?;
        let air = r.f32()?;
        if !food.is_finite()
            || !air.is_finite()
            || !(0. ..=100.).contains(&food)
            || !(0. ..=16.).contains(&air)
        {
            return Err("Invalid food or air".into());
        }
        Ok(Self { food, air })
    }
}
