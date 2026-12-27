//! Synthesised sound effects and musical voice oscillators.
//!
//! Every voice uses fixed-size state with zero heap allocation per sample.

mod heart;

#[derive(Clone, Copy, Debug)]
pub enum Sfx {
    /// footstep; brightness 0 (soft ground) .. 1 (stone)
    Step(f32),
    Break(f32),
    Place,
    Bite,
    Hurt,
    MobHurt,
    MossbackCall(f32),
    StalkerGrowl(f32),
    /// Mirehulk: a low wet drone with bubbles
    MireDrone(f32),
    ReedCall(f32),
    /// Mirehulk wind-up: a rising groan
    MireHeave(f32),
    /// Shardbloom wind-up: clicks that speed up and rise in pitch
    ShardRattle(f32),
    /// Shardbloom burst: a crack and falling chimes
    ShardBurst(f32),
    /// Cinderstilt: dry wooden clacks of its beak
    StiltClack(f32),
    /// Cinderstilt wind-up: a rising, crackling breath
    StiltDraw(f32),
    /// Cinderstilt throw: a wet pop
    StiltSpit(f32),
    /// a sling released: a short airy whoosh
    Sling,
    Moo(f32),
    Bleat(f32),
    Grunt(f32),
    Cluck(f32),
    Craft,
    Splash,
    ToolBreak,
    /// a scald vent letting off steam nearby
    VentHiss(f32),
    /// a delving bell lighting a well, or a well reached
    WellBell,
    /// sinking into a lit well
    WellDescend,
    /// the hum of a lit well nearby, louder when closer
    WellHum(f32),
    /// Ashwader: a soft hollow hoot, twice
    WaderHoot(f32),
    /// Slag ram: a short rough snort
    RamSnort(f32),
    /// Slag ram wind-up: two heavy stamps
    RamStamp(f32),
    /// Shardshell: three glassy chimes
    ShellChime(f32),
    /// Cindermite: a dry crackling hiss
    MiteHiss(f32),
    /// a signal chime struck: loudness, and its note 0..8 up a scale
    Chime(f32, u8),
    /// Veilback: an airy two-note whistle
    VeilbackCall(f32),
    /// Hushhound: a low breathy hum
    HushhoundCall(f32),
    /// Hushhound wind-up: its plates ringing faster and higher
    HushhoundWarn(f32),
    /// the Heartkeeper's tell before an attack (`boss::Attack` as u8)
    KeeperTell(u8),
    /// the Heartkeeper striking the ground or loosing a wave
    KeeperBoom,
    /// a blow glancing off the Heartkeeper's closed plates
    KeeperClank,
    /// the Heartkeeper's cry when it changes stage or falls
    KeeperCry,
    /// a heart gate opening
    GateOpen,
    /// thunder clap and rolling rumble after a lightning strike, loudness 0..1
    Thunder(f32),
}

#[derive(Clone, Copy)]
pub(super) struct Rng(pub u32);

impl Rng {
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    #[inline]
    pub fn noise(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    #[inline]
    pub fn unit(&mut self) -> f32 {
        self.next_u32() as f32 / u32::MAX as f32
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Instrument {
    /// Warm detuned pad: dual sine + soft triangle + gentle chorus.
    Pad,
    /// Plucked string: bright initial harmonics damping quickly into warm fundamental.
    Pluck,
    /// Crystalline bell: fundamental + fast-decaying metallic partials.
    Bell,
}

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Square,
    Saw,
    Noise,
}

struct Voice {
    wave: Wave,
    f0: f32,
    f1: f32,
    dur: f32,
    t: f32,
    phase: f32,
    gain: f32,
    attack: f32,
    /// one-pole lowpass coefficient for noise, 0..1 (1 = no filtering)
    lp: f32,
    lp_state: f32,
    vibrato: f32,
    delay: f32,
}

pub(super) struct SfxPool {
    voices: Vec<Voice>,
}

impl SfxPool {
    pub fn new() -> Self {
        // Never grows past 24+ voices, so the audio thread never allocates.
        Self { voices: Vec::with_capacity(48) }
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.voices.is_empty()
    }

    fn voice(wave: Wave, f0: f32, f1: f32, dur: f32, gain: f32) -> Voice {
        Voice { wave, f0, f1, dur, t: 0.0, phase: 0.0, gain, attack: 0.005, lp: 1.0, lp_state: 0.0, vibrato: 0.0, delay: 0.0 }
    }

    pub fn trigger(&mut self, s: Sfx) {
        if self.voices.len() > 32 {
            return;
        }
        let v = &mut self.voices;
        match s {
            Sfx::Step(b) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.07, 0.22);
                n.lp = 0.08 + 0.3 * b;
                v.push(n);
            }
            Sfx::Break(b) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.2, 0.35);
                n.lp = 0.15 + 0.4 * b;
                v.push(n);
                v.push(Self::voice(Wave::Sine, 140.0, 60.0, 0.15, 0.3));
            }
            Sfx::Bite => {
                for delay in [0.0, 0.09, 0.18] {
                    let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.055, 0.18);
                    n.delay = delay;
                    n.lp = 0.37;
                    v.push(n);
                }
            }
            Sfx::Place => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.05, 0.2);
                n.lp = 0.3;
                v.push(n);
                v.push(Self::voice(Wave::Sine, 220.0, 110.0, 0.09, 0.3));
            }
            Sfx::Hurt => v.push(Self::voice(Wave::Square, 420.0, 180.0, 0.25, 0.16)),
            Sfx::MobHurt => v.push(Self::voice(Wave::Square, 700.0, 320.0, 0.14, 0.12)),
            Sfx::Craft => {
                v.push(Self::voice(Wave::Sine, 660.0, 660.0, 0.1, 0.2));
                let mut b = Self::voice(Wave::Sine, 990.0, 990.0, 0.14, 0.2);
                b.delay = 0.09;
                v.push(b);
            }
            Sfx::Splash => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.35, 0.3);
                n.lp = 0.25;
                v.push(n);
            }
            Sfx::Sling => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.22, 0.3);
                n.lp = 0.4;
                v.push(n);
                v.push(Self::voice(Wave::Sine, 300.0, 520.0, 0.16, 0.08));
            }
            Sfx::WellBell => {
                for (f, dur, gain) in [(392.0, 0.95, 0.22), (988.0, 0.7, 0.1), (1572.0, 0.45, 0.06)] {
                    let mut b = Self::voice(Wave::Sine, f, f, dur, gain);
                    b.attack = 0.002;
                    v.push(b);
                }
            }
            Sfx::WellDescend => {
                v.push(Self::voice(Wave::Sine, 740.0, 120.0, 0.95, 0.18));
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.95, 0.12);
                n.lp = 0.18;
                n.attack = 0.4;
                v.push(n);
            }
            Sfx::WellHum(g) => {
                for f in [110.0, 165.0] {
                    let mut h = Self::voice(Wave::Sine, f, f, 0.7, 0.05 * g);
                    h.attack = 0.25;
                    v.push(h);
                }
            }
            Sfx::VentHiss(g) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.9, 0.16 * g);
                n.lp = 0.7;
                n.attack = 0.12;
                v.push(n);
            }
            Sfx::ToolBreak => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.16, 0.35);
                n.lp = 0.65;
                v.push(n);
                v.push(Self::voice(Wave::Square, 520.0, 110.0, 0.18, 0.18));
            }
            Sfx::MossbackCall(_) | Sfx::StalkerGrowl(_) | Sfx::Moo(_) | Sfx::Bleat(_) | Sfx::Grunt(_) | Sfx::Cluck(_) => {
                Self::creature_voice(v, s)
            }
            Sfx::ReedCall(g) => {
                for (delay, pitch) in [(0.0, 540.0), (0.13, 780.0)] {
                    let mut reed = Self::voice(Wave::Sine, pitch, pitch * 0.68, 0.18, g * 0.14);
                    reed.delay = delay;
                    reed.vibrato = 8.0;
                    v.push(reed);
                }
            }
            Sfx::MireDrone(_)
            | Sfx::MireHeave(_)
            | Sfx::ShardRattle(_)
            | Sfx::ShardBurst(_)
            | Sfx::StiltClack(_)
            | Sfx::StiltDraw(_)
            | Sfx::StiltSpit(_)
            | Sfx::Thunder(_) => Self::night_voice(v, s),
            Sfx::WaderHoot(_) | Sfx::RamSnort(_) | Sfx::RamStamp(_) | Sfx::ShellChime(_) | Sfx::MiteHiss(_) => {
                Self::deep_voice(v, s)
            }
            Sfx::VeilbackCall(_)
            | Sfx::HushhoundCall(_)
            | Sfx::HushhoundWarn(_)
            | Sfx::KeeperTell(_)
            | Sfx::KeeperBoom
            | Sfx::KeeperClank
            | Sfx::KeeperCry
            | Sfx::GateOpen => heart::push(v, s),
            Sfx::Chime(g, note) => {
                const SCALE: [f32; 8] = [523.3, 587.3, 659.3, 784.0, 880.0, 1046.5, 1174.7, 1318.5];
                let f = SCALE[note as usize % SCALE.len()];
                for (mul, dur, gain) in [(1.0, 0.9, 0.16), (4.2, 0.35, 0.05)] {
                    let mut c = Self::voice(Wave::Sine, f * mul, f * mul, dur, gain * g);
                    c.attack = 0.002;
                    v.push(c);
                }
            }
        }
    }

    fn deep_voice(v: &mut Vec<Voice>, s: Sfx) {
        match s {
            Sfx::WaderHoot(g) => {
                for delay in [0.0, 0.32] {
                    let mut h = Self::voice(Wave::Sine, 240.0, 205.0, 0.26, 0.22 * g);
                    h.attack = 0.06;
                    h.delay = delay;
                    v.push(h);
                }
            }
            Sfx::RamSnort(g) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.22, 0.24 * g);
                n.lp = 0.08;
                v.push(n);
                v.push(Self::voice(Wave::Saw, 96.0, 70.0, 0.2, 0.08 * g));
            }
            Sfx::RamStamp(g) => {
                for delay in [0.0, 0.24] {
                    let mut thud = Self::voice(Wave::Sine, 70.0, 40.0, 0.16, 0.4 * g);
                    thud.delay = delay;
                    v.push(thud);
                    let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.1, 0.18 * g);
                    n.lp = 0.04;
                    n.delay = delay;
                    v.push(n);
                }
            }
            Sfx::ShellChime(g) => {
                for (delay, pitch) in [(0.0, 1320.0), (0.14, 1760.0), (0.3, 1480.0)] {
                    let mut c = Self::voice(Wave::Sine, pitch, pitch, 0.45, 0.09 * g);
                    c.delay = delay;
                    v.push(c);
                }
            }
            Sfx::MiteHiss(g) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.42, 0.16 * g);
                n.lp = 0.6;
                n.attack = 0.05;
                v.push(n);
                for delay in [0.08, 0.19, 0.31] {
                    let mut c = Self::voice(Wave::Square, 900.0, 600.0, 0.02, 0.05 * g);
                    c.delay = delay;
                    v.push(c);
                }
            }
            _ => {}
        }
    }

    fn creature_voice(v: &mut Vec<Voice>, s: Sfx) {
        match s {
            Sfx::MossbackCall(g) => {
                let mut a = Self::voice(Wave::Sine, 190.0, 150.0, 0.6, 0.3 * g);
                a.vibrato = 7.0;
                a.attack = 0.08;
                v.push(a);
                let mut b = Self::voice(Wave::Sine, 380.0, 300.0, 0.6, 0.08 * g);
                b.attack = 0.08;
                v.push(b);
            }
            Sfx::StalkerGrowl(g) => {
                let mut a = Self::voice(Wave::Saw, 75.0, 55.0, 0.8, 0.16 * g);
                a.vibrato = 13.0;
                a.attack = 0.1;
                v.push(a);
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.7, 0.12 * g);
                n.lp = 0.05;
                n.attack = 0.1;
                v.push(n);
            }
            Sfx::Moo(g) => {
                let mut low = Self::voice(Wave::Sine, 132.0, 87.0, 0.91, 0.35 * g);
                low.attack = 0.17;
                v.push(low);
                v.push(Self::voice(Wave::Saw, 264.0, 174.0, 0.86, 0.055 * g));
            }
            Sfx::Bleat(g) => {
                let mut call = Self::voice(Wave::Saw, 345.0, 235.0, 0.61, 0.13 * g);
                call.vibrato = 32.0;
                call.attack = 0.06;
                v.push(call);
            }
            Sfx::Grunt(g) => {
                for delay in [0.0, 0.18] {
                    let mut grunt = Self::voice(Wave::Square, 153.0, 79.0, 0.13, 0.09 * g);
                    grunt.delay = delay;
                    grunt.lp = 0.08;
                    v.push(grunt);
                }
            }
            Sfx::Cluck(g) => {
                for (delay, pitch) in [(0.0, 640.0), (0.125, 810.0), (0.32, 555.0)] {
                    let mut cluck = Self::voice(Wave::Sine, pitch, 295.0, 0.09, 0.22 * g);
                    cluck.delay = delay;
                    v.push(cluck);
                }
            }
            _ => {}
        }
    }

    fn night_voice(v: &mut Vec<Voice>, s: Sfx) {
        match s {
            Sfx::MireDrone(g) => {
                let mut a = Self::voice(Wave::Sine, 62.0, 48.0, 0.9, 0.34 * g);
                a.vibrato = 4.5;
                a.attack = 0.25;
                v.push(a);
                for (delay, pitch) in [(0.15, 118.0), (0.42, 96.0), (0.7, 131.0)] {
                    let mut bubble = Self::voice(Wave::Sine, pitch, pitch * 1.6, 0.07, 0.12 * g);
                    bubble.delay = delay;
                    v.push(bubble);
                }
            }
            Sfx::MireHeave(g) => {
                let mut a = Self::voice(Wave::Saw, 52.0, 96.0, 0.6, 0.12 * g);
                a.attack = 0.2;
                v.push(a);
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.55, 0.14 * g);
                n.lp = 0.03;
                n.attack = 0.2;
                v.push(n);
            }
            Sfx::ShardRattle(g) => {
                let mut t = 0.0;
                for i in 0..12 {
                    let pitch = 900.0 + 90.0 * i as f32;
                    let mut click = Self::voice(Wave::Square, pitch, pitch * 0.8, 0.035, 0.07 * g);
                    click.delay = t;
                    v.push(click);
                    t += 0.19 * 0.8f32.powi(i);
                }
            }
            Sfx::ShardBurst(g) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.3, 0.45 * g);
                n.lp = 0.7;
                v.push(n);
                for (delay, pitch) in [(0.02, 1760.0), (0.09, 1320.0), (0.17, 990.0)] {
                    let mut chime = Self::voice(Wave::Sine, pitch, pitch * 0.92, 0.35, 0.12 * g);
                    chime.delay = delay;
                    v.push(chime);
                }
            }
            Sfx::StiltClack(g) => {
                for (i, delay) in [0.0, 0.11, 0.2, 0.27].into_iter().enumerate() {
                    let pitch = 1500.0 - 120.0 * i as f32;
                    let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.025, 0.2 * g);
                    n.lp = 0.5;
                    n.delay = delay;
                    v.push(n);
                    let mut knock = Self::voice(Wave::Square, pitch, pitch * 0.5, 0.03, 0.05 * g);
                    knock.delay = delay;
                    v.push(knock);
                }
            }
            Sfx::StiltDraw(g) => {
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.8, 0.16 * g);
                n.lp = 0.15;
                n.attack = 0.6;
                v.push(n);
                let mut a = Self::voice(Wave::Saw, 140.0, 260.0, 0.8, 0.05 * g);
                a.attack = 0.5;
                v.push(a);
            }
            Sfx::StiltSpit(g) => {
                v.push(Self::voice(Wave::Sine, 420.0, 120.0, 0.12, 0.3 * g));
                let mut n = Self::voice(Wave::Noise, 0.0, 0.0, 0.1, 0.2 * g);
                n.lp = 0.3;
                v.push(n);
            }
            Sfx::Thunder(g) => {
                let g = g.clamp(0.05, 1.0);
                // Sharp initial crack followed by a long low-passed rolling rumble.
                let mut crack = Self::voice(Wave::Noise, 0.0, 0.0, 0.32, 0.55 * g);
                crack.lp = 0.28;
                crack.attack = 0.008;
                v.push(crack);
                let mut rumble = Self::voice(Wave::Noise, 0.0, 0.0, 2.2, 0.52 * g);
                rumble.lp = 0.045;
                rumble.attack = 0.09;
                rumble.delay = 0.05;
                v.push(rumble);
                let mut boom = Self::voice(Wave::Sine, 72.0, 32.0, 1.4, 0.38 * g);
                boom.attack = 0.04;
                boom.delay = 0.03;
                v.push(boom);
            }
            _ => {}
        }
    }

    pub fn next(&mut self, dt: f32, rng: &mut Rng) -> f32 {
        let mut out = 0.0;
        let mut i = 0;
        while i < self.voices.len() {
            let nz = rng.noise();
            let v = &mut self.voices[i];
            if v.delay > 0.0 {
                v.delay -= dt;
                i += 1;
                continue;
            }
            let p = (v.t / v.dur).min(1.0);
            let mut f = v.f0 + (v.f1 - v.f0) * p;
            if v.vibrato > 0.0 {
                f *= 1.0 + 0.04 * (v.t * v.vibrato * std::f32::consts::TAU).sin();
            }
            v.phase = (v.phase + f * dt).fract();
            let raw = match v.wave {
                Wave::Sine => (v.phase * std::f32::consts::TAU).sin(),
                Wave::Square => if v.phase < 0.5 { 0.6 } else { -0.6 },
                Wave::Saw => v.phase * 2.0 - 1.0,
                Wave::Noise => {
                    v.lp_state += (nz - v.lp_state) * v.lp;
                    v.lp_state * (1.0 / v.lp.sqrt().max(0.2))
                }
            };
            let env = (v.t / v.attack).min(1.0) * (1.0 - p).powi(2);
            out += raw * env * v.gain;
            v.t += dt;
            if v.t >= v.dur {
                self.voices.swap_remove(i);
            } else {
                i += 1;
            }
        }
        out
    }
}

/// One active musical voice inside the fixed-size pool.
#[derive(Clone, Copy, Default)]
pub(super) struct MusicVoice {
    pub active: bool,
    pub inst: u8,
    pub freq: f32,
    pub dur: f32,
    pub t: f32,
    pub gain: f32,
    pub phase: [f32; 4],
    pub lp: f32,
}

impl MusicVoice {
    pub fn start(&mut self, inst: Instrument, midi: u8, dur: f32, gain: f32) {
        let freq = 440.0 * 2.0f32.powf((midi as f32 - 69.0) / 12.0);
        *self = MusicVoice {
            active: true,
            inst: inst as u8,
            freq,
            dur: dur.max(0.05),
            t: 0.0,
            gain,
            phase: [0.0; 4],
            lp: 0.0,
        };
    }

    #[inline]
    pub fn sample(&mut self, dt: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        let t = self.t;
        let dur = self.dur;
        self.t += dt;
        if self.t >= dur {
            self.active = false;
            return 0.0;
        }
        use std::f32::consts::TAU;
        match self.inst {
            0 => {
                // Soft Pad: warm detuned pair + gentle octave undertone + smooth cosine fade in/out.
                let f = self.freq;
                self.phase[0] = (self.phase[0] + f * 0.9985 * dt).fract();
                self.phase[1] = (self.phase[1] + f * 1.0015 * dt).fract();
                self.phase[2] = (self.phase[2] + f * 2.0 * dt).fract();
                self.phase[3] = (self.phase[3] + 0.28 * dt).fract();
                let s0 = (self.phase[0] * TAU).sin();
                let s1 = (self.phase[1] * TAU).sin();
                let s2 = (self.phase[2] * TAU).sin();
                let tri = 4.0 * (self.phase[0] - 0.5).abs() - 1.0;
                let breath = 0.88 + 0.12 * (self.phase[3] * TAU).sin();
                let raw = (s0 * 0.42 + s1 * 0.42 + tri * 0.12 + s2 * 0.07) * breath;
                let atk = (t / (dur * 0.30).min(1.4)).clamp(0.0, 1.0);
                let rel = ((dur - t) / (dur * 0.35).min(1.8)).clamp(0.0, 1.0);
                let env = smooth(atk) * smooth(rel);
                self.lp += (raw - self.lp) * (dt * 1200.0).min(0.45);
                self.lp * env * self.gain
            }
            1 => {
                // Plucked string: damped harmonic series with crisp soft-edged attack.
                let f = self.freq;
                self.phase[0] = (self.phase[0] + f * dt).fract();
                self.phase[1] = (self.phase[1] + f * 2.0 * dt).fract();
                self.phase[2] = (self.phase[2] + f * 3.0 * dt).fract();
                self.phase[3] = (self.phase[3] + f * 4.0 * dt).fract();
                let d1 = (-t * 1.8).exp();
                let d2 = (-t * 4.2).exp();
                let d3 = (-t * 8.5).exp();
                let d4 = (-t * 14.0).exp();
                let raw = (self.phase[0] * TAU).sin() * 0.56 * d1
                    + (self.phase[1] * TAU).sin() * 0.26 * d2
                    + (self.phase[2] * TAU).sin() * 0.12 * d3
                    + (self.phase[3] * TAU).sin() * 0.06 * d4;
                let atk = smooth((t / 0.014).clamp(0.0, 1.0));
                let rel = smooth(((dur - t) / 0.18).clamp(0.0, 1.0));
                raw * atk * rel * self.gain
            }
            _ => {
                // Bell-like: pure fundamental + airy shimmering partials that decay sooner.
                let f = self.freq;
                self.phase[0] = (self.phase[0] + f * dt).fract();
                self.phase[1] = (self.phase[1] + f * 2.0 * dt).fract();
                self.phase[2] = (self.phase[2] + f * 2.756 * dt).fract();
                self.phase[3] = (self.phase[3] + f * 4.07 * dt).fract();
                let d0 = (-t * 1.15).exp();
                let d1 = (-t * 2.4).exp();
                let d2 = (-t * 4.8).exp();
                let d3 = (-t * 7.5).exp();
                let raw = (self.phase[0] * TAU).sin() * 0.58 * d0
                    + (self.phase[1] * TAU).sin() * 0.22 * d1
                    + (self.phase[2] * TAU).sin() * 0.13 * d2
                    + (self.phase[3] * TAU).sin() * 0.07 * d3;
                let atk = smooth((t / 0.010).clamp(0.0, 1.0));
                let rel = smooth(((dur - t) / 0.25).clamp(0.0, 1.0));
                raw * atk * rel * self.gain
            }
        }
    }
}

#[inline]
pub(super) fn smooth(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}
