//! Deterministic planet weather (clear, rain, snow by biome) synced by the host.

use crate::defs::biomes::{self, Biome};
use crate::noise::hash01;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Precip {
    None,
    Rain,
    Snow,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Weather {
    /// Current overcast and precipitation intensity in `0.0..=1.0`.
    pub wet: f32,
    /// None uses the local biome.
    pub forced: Option<Precip>,
    /// Target intensity (`0.0` clear, `1.0` storm).
    pub target: f32,
    /// Seconds until the host rolls the next weather state.
    pub timer: f32,
    /// Transition index mixed with the world seed.
    pub step_no: u64,
    seed: u64,
}

/// Rate at which `wet` moves toward `target` (per second; ~8 s full transition).
const RAMP_RATE: f32 = 0.125;

impl Weather {
    pub fn precipitation(&self, biome: Biome, layer: i32, sea_level: i32) -> Precip {
        self.forced.unwrap_or_else(|| precip_at(biome, layer, sea_level))
    }

    pub fn new(seed: u64) -> Self {
        let r = hash01(1, 0, 0, seed ^ 0x5745_4154);
        Self {
            wet: 0.0,
            forced: None,
            target: 0.0,
            // Start clear so new worlds and smoke routes open in bright sun.
            timer: 180.0 + r * 140.0,
            step_no: 1,
            seed,
        }
    }

    /// Advance weather on the authority (single player or LAN host).
    /// Returns true when `target` changed so the host can notify guests immediately.
    pub fn update_authority(&mut self, dt: f32) -> bool {
        let mut changed = false;
        self.timer -= dt;
        if self.timer <= 0.0 {
            let prev = self.target;
            self.forced = None;
            let roll = hash01(self.step_no as i64, 7, 13, self.seed ^ 0x5745_4154);
            let dur_roll = hash01(self.step_no as i64, 29, 41, self.seed ^ 0x5745_4154);
            self.step_no = self.step_no.wrapping_add(1);
            if self.target > 0.5 {
                self.target = 0.0;
                self.timer = 160.0 + dur_roll * 180.0;
            } else if roll < 0.58 {
                self.target = 1.0;
                self.timer = 75.0 + dur_roll * 95.0;
            } else {
                self.target = 0.0;
                self.timer = 110.0 + dur_roll * 120.0;
            }
            changed = (self.target - prev).abs() > 0.01;
        }
        self.ramp(dt);
        changed
    }

    /// Smoothly advance `wet` toward `target` (used on both host and guest).
    pub fn ramp(&mut self, dt: f32) {
        let diff = self.target - self.wet;
        let step = RAMP_RATE * dt;
        if diff.abs() <= step {
            self.wet = self.target;
        } else {
            self.wet = (self.wet + diff.signum() * step).clamp(0.0, 1.0);
        }
    }

    /// Apply an authoritative update from the LAN host.
    pub fn apply_net(&mut self, wet: f32, target: f32) {
        if !wet.is_finite() || !target.is_finite() {
            return;
        }
        let wet = wet.clamp(0.0, 1.0);
        let target = target.clamp(0.0, 1.0);
        self.target = target;
        if (self.wet - wet).abs() > 0.15 {
            self.wet = wet;
        } else {
            self.wet += (wet - self.wet) * 0.35;
        }
    }

    /// Force a specific weather intensity (used by galleries and tests).
    pub fn set_forced(&mut self, wet: f32) {
        self.forced = None;
        let w = wet.clamp(0.0, 1.0);
        self.wet = w;
        self.target = w;
        self.timer = 600.0;
    }
}

/// Precipitation kind for a biome and elevation layer.
pub fn precip_at(biome: Biome, layer: i32, sea_level: i32) -> Precip {
    match biome {
        biomes::POLAR_CAP | biomes::BOREAL => Precip::Snow,
        biomes::SUN_DUNES => Precip::None,
        biomes::HIGHLANDS if layer >= sea_level + 18 => Precip::Snow,
        _ => Precip::Rain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_progression_is_deterministic_per_seed() {
        let run = |seed| {
            let mut w = Weather::new(seed);
            let mut trace = Vec::new();
            for step in 0..4000 {
                w.update_authority(0.5);
                if step % 100 == 0 {
                    trace.push((w.wet, w.target));
                }
            }
            trace
        };
        let a = run(20261225);
        let b = run(20261225);
        let c = run(99999);
        assert_eq!(a, b, "same seed must yield identical weather");
        assert_ne!(a, c, "different seeds should diverge");
        assert!(a.iter().any(|&(wet, _)| wet > 0.5), "weather should eventually rain");
        assert!(a.iter().any(|&(wet, _)| wet < 0.1), "weather should clear again");
    }

    #[test]
    fn biome_precipitation_distinguishes_snow_rain_and_desert() {
        assert_eq!(precip_at(biomes::POLAR_CAP, 64, 60), Precip::Snow);
        assert_eq!(precip_at(biomes::BOREAL, 64, 60), Precip::Snow);
        assert_eq!(precip_at(biomes::SUN_DUNES, 64, 60), Precip::None);
        assert_eq!(precip_at(biomes::MEADOW, 64, 60), Precip::Rain);
        assert_eq!(precip_at(biomes::MIRE_FEN, 64, 60), Precip::Rain);
        assert_eq!(precip_at(biomes::HIGHLANDS, 64, 60), Precip::Rain);
        assert_eq!(precip_at(biomes::HIGHLANDS, 82, 60), Precip::Snow);
    }
}
