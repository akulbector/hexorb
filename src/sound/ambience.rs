//! Place-aware procedural ambience layers with even-loudness mixing.
//!
//! Covers water, lava, core vault drone, high-ground/polar wind, shore waves,
//! wooded day birds, night insects, cave drips/rumble, Cinderdeep hiss/crackle,
//! rain patter, and winter snow hush. Zero per-sample allocations.

use super::voices::{smooth, Rng};
use std::f32::consts::TAU;

/// Target intensity (0..=1) for each environmental ambience layer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmbienceLevels {
    pub water: f32,
    pub lava: f32,
    pub deep: f32,
    pub wind: f32,
    pub waves: f32,
    pub birds: f32,
    pub insects: f32,
    pub cave: f32,
    pub cinder: f32,
    pub rain: f32,
    pub snow: f32,
}

impl AmbienceLevels {
    pub const NAMES: [&'static str; 11] = [
        "water", "lava", "deep", "wind", "waves", "birds", "insects", "cave", "cinder", "rain", "snow",
    ];

    pub fn from_single(idx: usize) -> Self {
        let mut a = Self::default();
        match idx {
            0 => a.water = 1.0,
            1 => a.lava = 1.0,
            2 => a.deep = 1.0,
            3 => a.wind = 1.0,
            4 => a.waves = 1.0,
            5 => a.birds = 1.0,
            6 => a.insects = 1.0,
            7 => a.cave = 1.0,
            8 => a.cinder = 1.0,
            9 => a.rain = 1.0,
            _ => a.snow = 1.0,
        }
        a
    }

    pub fn as_array(self) -> [f32; 11] {
        [
            self.water, self.lava, self.deep, self.wind, self.waves, self.birds,
            self.insects, self.cave, self.cinder, self.rain, self.snow,
        ]
    }

    pub fn from_array(v: [f32; 11]) -> Self {
        Self {
            water: v[0],
            lava: v[1],
            deep: v[2],
            wind: v[3],
            waves: v[4],
            birds: v[5],
            insects: v[6],
            cave: v[7],
            cinder: v[8],
            rain: v[9],
            snow: v[10],
        }
    }
}

pub(super) struct AmbienceEngine {
    cur: [f32; 11],
    // Water
    water_lp: f32,
    water_lfo: f32,
    // Lava
    lava_lp: f32,
    lava_pop: f32,
    lava_pop_f: f32,
    lava_pop_phase: f32,
    // Deep vault drone
    deep_phase: [f32; 2],
    deep_lfo: f32,
    deep_lp: f32,
    // Wind (high ground / polar cap)
    wind_lp1: f32,
    wind_lp2: f32,
    wind_lfo1: f32,
    wind_lfo2: f32,
    // Shore waves
    wave_lp: f32,
    wave_hp: f32,
    wave_lfo: f32,
    // Day birds
    bird_wait: f32,
    bird_t: f32,
    bird_dur: f32,
    bird_f0: f32,
    bird_f1: f32,
    bird_phase: f32,
    bird_second: bool,
    // Night insects
    insect_lfo: f32,
    insect_pulse: f32,
    insect_p0: f32,
    insect_p1: f32,
    // Cave rumble + drips
    cave_lp: f32,
    drip_wait: f32,
    drip_t: f32,
    drip_f0: f32,
    drip_phase: f32,
    // Cinderdeep hiss + crackle
    cinder_lp: f32,
    cinder_hp: f32,
    cinder_lfo: f32,
    crackle_t: f32,
    crackle_f: f32,
    crackle_phase: f32,
    // Rain & snow
    rain_lp: f32,
    rain_hp: f32,
    snow_lp: f32,
    snow_lfo: f32,
}

impl AmbienceEngine {
    pub fn new() -> Self {
        Self {
            cur: [0.0; 11],
            water_lp: 0.0,
            water_lfo: 0.0,
            lava_lp: 0.0,
            lava_pop: 0.0,
            lava_pop_f: 100.0,
            lava_pop_phase: 0.0,
            deep_phase: [0.0; 2],
            deep_lfo: 0.0,
            deep_lp: 0.0,
            wind_lp1: 0.0,
            wind_lp2: 0.0,
            wind_lfo1: 0.0,
            wind_lfo2: 0.37,
            wave_lp: 0.0,
            wave_hp: 0.0,
            wave_lfo: 0.0,
            bird_wait: 0.6,
            bird_t: 10.0,
            bird_dur: 0.2,
            bird_f0: 2400.0,
            bird_f1: 2900.0,
            bird_phase: 0.0,
            bird_second: false,
            insect_lfo: 0.0,
            insect_pulse: 0.0,
            insect_p0: 0.0,
            insect_p1: 0.0,
            cave_lp: 0.0,
            drip_wait: 0.5,
            drip_t: 10.0,
            drip_f0: 780.0,
            drip_phase: 0.0,
            cinder_lp: 0.0,
            cinder_hp: 0.0,
            cinder_lfo: 0.0,
            crackle_t: 0.0,
            crackle_f: 1400.0,
            crackle_phase: 0.0,
            rain_lp: 0.0,
            rain_hp: 0.0,
            snow_lp: 0.0,
            snow_lfo: 0.0,
        }
    }

    pub fn next(&mut self, dt: f32, target: AmbienceLevels, rng: &mut Rng) -> f32 {
        let tgt = target.as_array();
        let slew = (dt * 2.5).min(1.0);
        let mut active_sum = 0.0f32;
        for (c, t) in self.cur.iter_mut().zip(tgt.iter()) {
            *c += (t.clamp(0.0, 1.0) - *c) * slew;
            active_sum += *c;
        }
        if active_sum < 1e-4 {
            return 0.0;
        }
        let mut out = 0.0f32;
        if self.cur[0] > 0.001 {
            out += self.step_water(dt, rng) * self.cur[0];
        }
        if self.cur[1] > 0.001 {
            out += self.step_lava(dt, rng) * self.cur[1];
        }
        if self.cur[2] > 0.001 {
            out += self.step_deep(dt, rng) * self.cur[2];
        }
        if self.cur[3] > 0.001 {
            out += self.step_wind(dt, rng) * self.cur[3];
        }
        if self.cur[4] > 0.001 {
            out += self.step_waves(dt, rng) * self.cur[4];
        }
        if self.cur[5] > 0.001 {
            out += self.step_birds(dt, rng) * self.cur[5];
        }
        if self.cur[6] > 0.001 {
            out += self.step_insects(dt) * self.cur[6];
        }
        if self.cur[7] > 0.001 {
            out += self.step_cave(dt, rng) * self.cur[7];
        }
        if self.cur[8] > 0.001 {
            out += self.step_cinder(dt, rng) * self.cur[8];
        }
        if self.cur[9] > 0.001 {
            out += self.step_rain(rng) * self.cur[9];
        }
        if self.cur[10] > 0.001 {
            out += self.step_snow(dt, rng) * self.cur[10];
        }
        // Keep combined loudness even when multiple layers overlap (e.g. wind + rain + shore).
        let norm = 1.0 / (1.0 + (active_sum - 1.0).max(0.0) * 0.55).sqrt();
        out * norm
    }

    fn step_water(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        let n = rng.noise();
        self.water_lp += (n - self.water_lp) * 0.05;
        self.water_lfo = (self.water_lfo + dt * 0.35).fract();
        let swell = 0.55 + 0.45 * (self.water_lfo * TAU).sin() * (self.water_lfo * 2.7 * TAU).sin();
        self.water_lp * swell * 0.32
    }

    fn step_lava(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        let n = rng.noise();
        self.lava_lp += (n - self.lava_lp) * 0.012;
        let mut out = self.lava_lp * 0.52;
        if self.lava_pop <= 0.0 && rng.unit() > 0.99985 {
            self.lava_pop = 0.08;
            self.lava_pop_f = 70.0 + 80.0 * rng.unit();
        }
        if self.lava_pop > 0.0 {
            self.lava_pop -= dt;
            self.lava_pop_phase = (self.lava_pop_phase + self.lava_pop_f * dt).fract();
            let env = smooth((self.lava_pop / 0.08).clamp(0.0, 1.0));
            out += (self.lava_pop_phase * TAU).sin() * env * 0.28;
        }
        out
    }

    fn step_deep(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        self.deep_lfo = (self.deep_lfo + dt * 0.07).fract();
        let swell = 0.6 + 0.4 * (self.deep_lfo * TAU).sin();
        let mut out = 0.0;
        for (ph, f) in self.deep_phase.iter_mut().zip([41.0, 61.5]) {
            *ph = (*ph + f * dt).fract();
            out += (*ph * TAU).sin() * 0.09 * swell;
        }
        let n = rng.noise();
        self.deep_lp += (n - self.deep_lp) * 0.004;
        out + self.deep_lp * 0.75
    }

    fn step_wind(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        self.wind_lfo1 = (self.wind_lfo1 + dt * 0.11).fract();
        self.wind_lfo2 = (self.wind_lfo2 + dt * 0.23).fract();
        let gust = 0.45 + 0.35 * (self.wind_lfo1 * TAU).sin() + 0.20 * (self.wind_lfo2 * TAU).sin();
        let n = rng.noise();
        let cutoff = 0.015 + 0.045 * gust.clamp(0.0, 1.0);
        self.wind_lp1 += (n - self.wind_lp1) * cutoff;
        self.wind_lp2 += (self.wind_lp1 - self.wind_lp2) * (cutoff * 0.5);
        let band = self.wind_lp1 - self.wind_lp2 * 0.65;
        band * (0.65 + 0.6 * gust) * 0.48
    }

    fn step_waves(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        self.wave_lfo = (self.wave_lfo + dt * 0.14).fract();
        let s = (self.wave_lfo * TAU).sin() * 0.5 + 0.5;
        let crest = s * s;
        let n = rng.noise();
        let c = 0.018 + 0.075 * crest;
        self.wave_lp += (n - self.wave_lp) * c;
        self.wave_hp += (self.wave_lp - self.wave_hp) * 0.006;
        (self.wave_lp - self.wave_hp * 0.4) * (0.28 + 0.72 * crest) * 0.50
    }

    fn step_birds(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        let mut out = 0.0;
        if self.bird_t < self.bird_dur {
            let p = self.bird_t / self.bird_dur;
            let f = self.bird_f0 + (self.bird_f1 - self.bird_f0) * smooth(p)
                + 95.0 * (p * 3.0 * TAU).sin();
            self.bird_phase = (self.bird_phase + f * dt).fract();
            let env = smooth((p / 0.18).min(1.0)) * smooth(((1.0 - p) / 0.25).min(1.0));
            out = (self.bird_phase * TAU).sin() * env * 0.095;
            self.bird_t += dt;
            if self.bird_t >= self.bird_dur && self.bird_second {
                self.bird_second = false;
                self.bird_wait = 0.12 + 0.10 * rng.unit();
            }
        } else {
            self.bird_wait -= dt;
            if self.bird_wait <= 0.0 {
                let base = 2100.0 + 1100.0 * rng.unit();
                let rise = (rng.unit() - 0.35) * 650.0;
                self.bird_f0 = base;
                self.bird_f1 = (base + rise).clamp(1600.0, 3600.0);
                self.bird_dur = 0.14 + 0.12 * rng.unit();
                self.bird_t = 0.0;
                self.bird_phase = 0.0;
                self.bird_second = rng.unit() > 0.4;
                self.bird_wait = if self.bird_second { 0.14 } else { 1.4 + 2.8 * rng.unit() };
            }
        }
        out
    }

    fn step_insects(&mut self, dt: f32) -> f32 {
        self.insect_lfo = (self.insect_lfo + dt * 0.75).fract();
        self.insect_pulse = (self.insect_pulse + dt * 16.0).fract();
        let phrase = smooth(((self.insect_lfo * TAU).sin() * 0.5 + 0.5).powf(2.0));
        let trill = 0.5 + 0.5 * (self.insect_pulse * TAU).sin();
        self.insect_p0 = (self.insect_p0 + 4180.0 * dt).fract();
        self.insect_p1 = (self.insect_p1 + 4520.0 * dt).fract();
        let tone = (self.insect_p0 * TAU).sin() * 0.6 + (self.insect_p1 * TAU).sin() * 0.4;
        tone * phrase * trill * 0.045
    }

    fn step_cave(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        let n = rng.noise();
        self.cave_lp += (n - self.cave_lp) * 0.0035;
        let mut out = self.cave_lp * 0.85;
        if self.drip_t < 0.085 {
            let p = self.drip_t / 0.085;
            let f = self.drip_f0 * (1.0 + 0.65 * p * p);
            self.drip_phase = (self.drip_phase + f * dt).fract();
            let env = smooth((p / 0.08).min(1.0)) * (-p * 5.5).exp();
            out += (self.drip_phase * TAU).sin() * env * 0.14;
            self.drip_t += dt;
        } else {
            self.drip_wait -= dt;
            if self.drip_wait <= 0.0 {
                self.drip_f0 = 620.0 + 420.0 * rng.unit();
                self.drip_t = 0.0;
                self.drip_phase = 0.0;
                self.drip_wait = 0.9 + 2.4 * rng.unit();
            }
        }
        out
    }

    fn step_cinder(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        let n = rng.noise();
        self.cinder_lfo = (self.cinder_lfo + dt * 0.19).fract();
        let hiss_mod = 0.6 + 0.4 * (self.cinder_lfo * TAU).sin();
        self.cinder_lp += (n - self.cinder_lp) * 0.14;
        self.cinder_hp += (self.cinder_lp - self.cinder_hp) * 0.04;
        let mut out = (self.cinder_lp - self.cinder_hp) * hiss_mod * 0.34;
        if self.crackle_t <= 0.0 && rng.unit() > 0.9994 {
            self.crackle_t = 0.022;
            self.crackle_f = 900.0 + 1800.0 * rng.unit();
            self.crackle_phase = 0.0;
        }
        if self.crackle_t > 0.0 {
            self.crackle_t -= dt;
            self.crackle_phase = (self.crackle_phase + self.crackle_f * dt).fract();
            let env = smooth((self.crackle_t / 0.022).clamp(0.0, 1.0));
            out += ((self.crackle_phase * TAU).sin() * 0.5 + rng.noise() * 0.5) * env * 0.16;
        }
        out
    }

    fn step_rain(&mut self, rng: &mut Rng) -> f32 {
        let n = rng.noise();
        self.rain_lp += (n - self.rain_lp) * 0.24;
        self.rain_hp += (self.rain_lp - self.rain_hp) * 0.02;
        (self.rain_lp - self.rain_hp) * 0.28
    }

    fn step_snow(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        self.snow_lfo = (self.snow_lfo + dt * 0.08).fract();
        let swell = 0.7 + 0.3 * (self.snow_lfo * TAU).sin();
        let n = rng.noise();
        self.snow_lp += (n - self.snow_lp) * 0.012;
        self.snow_lp * swell * 0.55
    }
}
