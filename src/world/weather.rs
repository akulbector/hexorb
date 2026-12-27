//! Deterministic regional planet weather (clear, rain, snow, and thunderstorms)
//! that drifts across the sphere over time, is synced by the LAN host, and saves.

use crate::defs::biomes::{self, Biome};
use crate::net::{R, W};
use crate::noise::hash01;
use crate::planet::tangent_frame;
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Precip {
    None,
    Rain,
    Snow,
}

/// Weather sampled at one point on the planet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LocalWeather {
    /// Local overcast and precipitation intensity (`0.0..=1.0`).
    pub wet: f32,
    /// Local thunderstorm intensity (`0.0..=1.0`, always `<= wet`).
    pub storm: f32,
    /// Active precipitation kind for the local biome and altitude.
    pub precip: Precip,
    /// Unit tangent wind direction on the planet surface.
    pub wind_dir: Vec3,
    /// Wind strength (`0.0..=1.0`, stronger in storms and gusts).
    pub wind_strength: f32,
}

/// Authoritative weather snapshot synced from the LAN host.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NetWeather {
    pub wet: f32,
    pub target: f32,
    pub storm: f32,
    pub storm_target: f32,
    pub drift: f32,
    pub forced: Option<Precip>,
    pub forced_storm: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Weather {
    /// Global overcast / precipitation intensity in `0.0..=1.0`.
    pub wet: f32,
    /// None uses the local biome.
    pub forced: Option<Precip>,
    /// Target global wet intensity (`0.0` clear, `1.0` wet).
    pub target: f32,
    /// Global thunderstorm intensity in `0.0..=1.0`.
    pub storm: f32,
    /// Target thunderstorm intensity (`0.0` none, `1.0` thunderstorm).
    pub storm_target: f32,
    /// When true, thunderstorms apply uniformly everywhere (commands / galleries).
    pub forced_storm: bool,
    /// Eastward drift angle (radians) moving weather cells across planet regions.
    pub drift: f32,
    /// Seconds until the host rolls the next weather state.
    pub timer: f32,
    /// Transition index mixed with the world seed.
    pub step_no: u64,
    seed: u64,
}

/// Rate at which `wet` and `storm` move toward target (per second; ~8 s full transition).
const RAMP_RATE: f32 = 0.125;
/// Angular drift speed of weather fronts around the planet (radians per second).
const DRIFT_RATE: f32 = 0.008;

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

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
            storm: 0.0,
            storm_target: 0.0,
            forced_storm: false,
            drift: r * std::f32::consts::TAU,
            // Start clear so new worlds and smoke routes open in bright sun.
            timer: 180.0 + r * 140.0,
            step_no: 1,
            seed,
        }
    }

    /// Sample regional weather at planet direction `dir`, biome, and elevation layer.
    pub fn sample(&self, dir: Vec3, biome: Biome, layer: i32, sea_level: i32) -> LocalWeather {
        let up = dir.normalize_or(Vec3::Y);
        let precip = self.precipitation(biome, layer, sea_level);
        let (cell, gust) = self.front_field(up);
        let (wet, storm) = if self.forced.is_some() || self.forced_storm {
            let s = if self.forced_storm { self.storm } else { 0.0 };
            (self.wet, s.min(self.wet))
        } else {
            // Regional moving fronts: when global weather rises, some regions sit in
            // full rain or thunderstorm cells while distant regions stay dry or clear.
            let active = smoothstep(0.0, 0.22, self.wet);
            let local_wet = (active * (self.wet * 0.45 + cell * 0.95 - 0.12)).clamp(0.0, 1.0);
            let storm_active = smoothstep(0.0, 0.25, self.storm);
            let local_storm = (storm_active * smoothstep(0.32, 0.78, cell) * local_wet).clamp(0.0, local_wet);
            (local_wet, local_storm)
        };
        // Prevailing eastward wind deflected gently by the storm front phase.
        let east = Vec3::Y.cross(up);
        let east = if east.length_squared() > 1e-4 { east.normalize() } else { tangent_frame(up).0 };
        let north = up.cross(east).normalize_or(tangent_frame(up).1);
        let angle = (cell - 0.5) * 0.85 + (self.drift * 3.0).sin() * 0.25;
        let wind_dir = (east * angle.cos() + north * angle.sin()).normalize_or(east);
        let base_wind = if biome == biomes::SUN_DUNES { 0.22 } else { 0.08 };
        let wind_strength = (base_wind + wet * 0.34 + storm * 0.48 + gust * (0.14 + 0.16 * storm)).clamp(0.0, 1.0);
        LocalWeather { wet, storm, precip, wind_dir, wind_strength }
    }

    /// Smooth regional front intensity (0..1) and gust wave (0..1) at unit direction `up`.
    fn front_field(&self, up: Vec3) -> (f32, f32) {
        let (sa, ca) = (-self.drift).sin_cos();
        let rx = up.x * ca - up.z * sa;
        let rz = up.x * sa + up.z * ca;
        let ry = up.y;
        let p0 = hash01(11, 3, 5, self.seed ^ 0x5745_4154) * std::f32::consts::TAU;
        let p1 = hash01(19, 7, 13, self.seed ^ 0x5745_4154) * std::f32::consts::TAU;
        let w1 = (rx * 2.4 + ry * 1.3 + p0).sin() * (rz * 2.2 - ry * 1.1 + p1).cos();
        let w2 = ((rx - rz) * 3.8 + p1).sin() * (ry * 3.1 + p0).cos();
        let cell = (0.52 + 0.42 * w1 + 0.22 * w2).clamp(0.0, 1.0);
        let gust = (0.5 + 0.5 * (self.drift * 23.0 + rx * 4.0 + rz * 3.0).sin()).powi(2);
        (cell, gust)
    }

    /// Advance weather on the authority (single player or LAN host).
    /// Returns true when targets changed so the host can notify guests immediately.
    pub fn update_authority(&mut self, dt: f32) -> bool {
        let mut changed = false;
        self.drift = (self.drift + DRIFT_RATE * dt).rem_euclid(std::f32::consts::TAU);
        self.timer -= dt;
        if self.timer <= 0.0 {
            let prev = (self.target, self.storm_target);
            self.forced = None;
            self.forced_storm = false;
            let roll = hash01(self.step_no as i64, 7, 13, self.seed ^ 0x5745_4154);
            let storm_roll = hash01(self.step_no as i64, 53, 71, self.seed ^ 0x5745_4154);
            let dur_roll = hash01(self.step_no as i64, 29, 41, self.seed ^ 0x5745_4154);
            self.step_no = self.step_no.wrapping_add(1);
            if self.target > 0.5 {
                self.target = 0.0;
                self.storm_target = 0.0;
                self.timer = 160.0 + dur_roll * 180.0;
            } else if roll < 0.62 {
                self.target = 1.0;
                self.storm_target = if storm_roll < 0.42 { 1.0 } else { 0.0 };
                self.timer = 75.0 + dur_roll * 95.0;
            } else {
                self.target = 0.0;
                self.storm_target = 0.0;
                self.timer = 110.0 + dur_roll * 120.0;
            }
            changed = (self.target - prev.0).abs() > 0.01 || (self.storm_target - prev.1).abs() > 0.01;
        }
        self.ramp(dt);
        changed
    }

    /// Smoothly advance `wet`, `storm` and `drift` (used on both host and guest).
    pub fn ramp(&mut self, dt: f32) {
        let step = RAMP_RATE * dt;
        let move_toward = |cur: &mut f32, tgt: f32| {
            let diff = tgt - *cur;
            if diff.abs() <= step {
                *cur = tgt;
            } else {
                *cur = (*cur + diff.signum() * step).clamp(0.0, 1.0);
            }
        };
        move_toward(&mut self.wet, self.target);
        move_toward(&mut self.storm, self.storm_target);
        self.drift = (self.drift + DRIFT_RATE * dt).rem_euclid(std::f32::consts::TAU);
    }

    /// Apply an authoritative update from the LAN host.
    pub fn apply_net(&mut self, n: NetWeather) {
        if ![n.wet, n.target, n.storm, n.storm_target, n.drift].iter().all(|v| v.is_finite()) {
            return;
        }
        let wet = n.wet.clamp(0.0, 1.0);
        let target = n.target.clamp(0.0, 1.0);
        let storm = n.storm.clamp(0.0, 1.0);
        let storm_target = n.storm_target.clamp(0.0, 1.0);
        self.target = target;
        self.storm_target = storm_target;
        self.forced = n.forced;
        self.forced_storm = n.forced_storm;
        self.drift = n.drift.rem_euclid(std::f32::consts::TAU);
        if (self.wet - wet).abs() > 0.15 {
            self.wet = wet;
        } else {
            self.wet += (wet - self.wet) * 0.35;
        }
        if (self.storm - storm).abs() > 0.15 {
            self.storm = storm;
        } else {
            self.storm += (storm - self.storm) * 0.35;
        }
    }

    /// Force a specific rain/snow weather intensity (used by galleries, commands, and tests).
    pub fn set_forced(&mut self, wet: f32) {
        self.forced = None;
        self.forced_storm = false;
        let w = wet.clamp(0.0, 1.0);
        self.wet = w;
        self.target = w;
        self.storm = 0.0;
        self.storm_target = 0.0;
        self.timer = 600.0;
    }

    /// Force an active thunderstorm everywhere (used by `/weather storm`, galleries, and tests).
    pub fn set_forced_storm(&mut self) {
        self.forced = Some(Precip::Rain);
        self.forced_storm = true;
        self.wet = 1.0;
        self.target = 1.0;
        self.storm = 1.0;
        self.storm_target = 1.0;
        self.timer = 600.0;
    }

    /// Clear active rain and thunderstorms (called when players sleep through the night).
    pub fn clear_storm(&mut self) {
        self.forced = None;
        self.forced_storm = false;
        self.wet = 0.0;
        self.target = 0.0;
        self.storm = 0.0;
        self.storm_target = 0.0;
        self.timer = 180.0;
    }

    /// Encode weather state for saving to disk.
    pub fn write(&self, w: &mut W) {
        w.f32(self.wet);
        w.f32(self.target);
        w.f32(self.storm);
        w.f32(self.storm_target);
        w.f32(self.drift);
        w.f32(self.timer);
        w.u64(self.step_no);
        w.u8(match self.forced {
            None => 0,
            Some(Precip::Rain) => 1,
            Some(Precip::Snow) => 2,
            Some(Precip::None) => 3,
        });
        w.u8(self.forced_storm as u8);
    }

    /// Decode weather state saved to disk, rejecting damaged or non-finite values.
    pub fn read(r: &mut R, seed: u64) -> Result<Self, String> {
        let wet = r.f32()?;
        let target = r.f32()?;
        let storm = r.f32()?;
        let storm_target = r.f32()?;
        let drift = r.f32()?;
        let timer = r.f32()?;
        let step_no = r.u64()?;
        let forced_raw = r.u8()?;
        let forced_storm_raw = r.u8()?;
        if ![wet, target, storm, storm_target, drift, timer].iter().all(|v| v.is_finite())
            || !(0.0..=1.0).contains(&wet)
            || !(0.0..=1.0).contains(&target)
            || !(0.0..=1.0).contains(&storm)
            || !(0.0..=1.0).contains(&storm_target)
            || !(0.0..=10_000.0).contains(&timer)
        {
            return Err("invalid weather numbers".into());
        }
        let forced = match forced_raw {
            0 => None,
            1 => Some(Precip::Rain),
            2 => Some(Precip::Snow),
            3 => Some(Precip::None),
            _ => return Err("invalid weather precipitation".into()),
        };
        if forced_storm_raw > 1 {
            return Err("invalid weather storm flag".into());
        }
        Ok(Self {
            wet,
            forced,
            target,
            storm,
            storm_target,
            forced_storm: forced_storm_raw == 1,
            drift: drift.rem_euclid(std::f32::consts::TAU),
            timer,
            step_no,
            seed,
        })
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
                    trace.push((w.wet, w.target, w.storm, w.storm_target));
                }
            }
            trace
        };
        let a = run(20261225);
        let b = run(20261225);
        let c = run(99999);
        assert_eq!(a, b, "same seed must yield identical weather");
        assert_ne!(a, c, "different seeds should diverge");
        assert!(a.iter().any(|&(wet, _, _, _)| wet > 0.5), "weather should eventually rain");
        assert!(a.iter().any(|&(_, _, storm, _)| storm > 0.5), "weather should eventually produce a thunderstorm");
        assert!(a.iter().any(|&(wet, _, _, _)| wet < 0.1), "weather should clear again");
    }

    #[test]
    fn weather_varies_by_region_and_drifts_over_time() {
        let mut w = Weather::new(20261225);
        w.wet = 1.0;
        w.target = 1.0;
        w.storm = 1.0;
        w.storm_target = 1.0;
        let dirs = [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::new(0.7, 0.5, 0.5).normalize(),
            Vec3::new(-0.6, -0.5, 0.6).normalize(),
        ];
        let samples: Vec<LocalWeather> = dirs.iter().map(|&d| w.sample(d, biomes::MEADOW, 62, 60)).collect();
        let min_storm = samples.iter().map(|s| s.storm).fold(f32::MAX, f32::min);
        let max_storm = samples.iter().map(|s| s.storm).fold(0.0f32, f32::max);
        assert!(max_storm - min_storm > 0.25, "storm intensity must vary across planet regions ({min_storm:.2}..{max_storm:.2})");
        // Advancing drift moves the weather pattern across the same spot on the planet.
        let before = w.sample(Vec3::X, biomes::MEADOW, 62, 60);
        w.drift = (w.drift + 1.5).rem_euclid(std::f32::consts::TAU);
        let after = w.sample(Vec3::X, biomes::MEADOW, 62, 60);
        assert!((before.wet - after.wet).abs() > 0.05 || (before.storm - after.storm).abs() > 0.05, "weather fronts must move over time");
    }

    #[test]
    fn clear_storm_and_codec_round_trip_and_reject_bad_inputs() {
        let mut w = Weather::new(42);
        w.set_forced_storm();
        assert!(w.storm > 0.9 && w.wet > 0.9);
        let mut buf = W::default();
        w.write(&mut buf);
        let back = Weather::read(&mut R::new(&buf.0), 42).unwrap();
        assert_eq!(back, w);
        // Truncated or NaN inputs are rejected cleanly.
        assert!(Weather::read(&mut R::new(&buf.0[..10]), 42).is_err());
        let mut bad = buf.0.clone();
        bad[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Weather::read(&mut R::new(&bad), 42).is_err());
        w.clear_storm();
        assert_eq!(w.wet, 0.0);
        assert_eq!(w.storm, 0.0);
        assert!(!w.forced_storm);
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
