//! Sound effects synthesised in code and played through cpal.
//!
//! The game thread sends `Sfx` events over a channel. The audio callback
//! turns each event into a voice (a noise burst or a pitch sweep with an
//! envelope) and mixes the voices with two ambience loops whose loudness
//! the game sets: water lapping and lava rumbling.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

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
}

struct Shared {
    muted: AtomicBool,
    water: AtomicU32,
    lava: AtomicU32,
    /// the low drone of the core realm, 0..1
    deep: AtomicU32,
}

pub struct Audio {
    tx: Option<Sender<Sfx>>,
    shared: Arc<Shared>,
    _stream: Option<cpal::Stream>,
    pub status: String,
}

impl Audio {
    /// No output at all (used by the smoke test).
    pub fn silent() -> Audio {
        Audio {
            tx: None,
            shared: Arc::new(Shared { muted: AtomicBool::new(true), water: AtomicU32::new(0), lava: AtomicU32::new(0), deep: AtomicU32::new(0) }),
            _stream: None,
            status: "sound off (smoke test)".into(),
        }
    }

    pub fn new() -> Audio {
        let mut a = Audio::silent();
        a.shared.muted.store(false, Ordering::Relaxed);
        match start(a.shared.clone()) {
            Ok((stream, tx, desc)) => {
                a._stream = Some(stream);
                a.tx = Some(tx);
                a.status = desc;
            }
            Err(e) => a.status = format!("no sound: {e}"),
        }
        a
    }

    pub fn play(&self, s: Sfx) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(s);
        }
    }

    pub fn set_ambience(&self, water: f32, lava: f32, deep: f32) {
        self.shared.water.store(water.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.shared.lava.store(lava.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.shared.deep.store(deep.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn toggle_mute(&self) -> bool {
        let m = !self.shared.muted.load(Ordering::Relaxed);
        self.shared.muted.store(m, Ordering::Relaxed);
        m
    }

    pub fn muted(&self) -> bool {
        self.shared.muted.load(Ordering::Relaxed) || self.tx.is_none()
    }
}

fn start(shared: Arc<Shared>) -> Result<(cpal::Stream, Sender<Sfx>, String), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no output device")?;
    let default = device.default_output_config().map_err(|e| e.to_string())?;
    // Prefer f32 at the default rate. Linux ALSA devices often default to
    // i16, so take any of the common integer formats too.
    let rate = default.sample_rate();
    let supported = device
        .supported_output_configs()
        .ok()
        .and_then(|mut it| {
            it.find(|c| c.sample_format() == SampleFormat::F32 && c.min_sample_rate() <= rate && rate <= c.max_sample_rate() && c.channels() >= 1)
        })
        .map(|c| c.with_sample_rate(rate))
        .unwrap_or(default);
    let format = supported.sample_format();
    let mut config: cpal::StreamConfig = supported.into();
    // A fixed buffer of about 20 ms when the device allows it, so the
    // callback is not asked for tiny buffers it can miss under load.
    if let cpal::SupportedBufferSize::Range { min, max } = device.default_output_config().map(|c| *c.buffer_size()).unwrap_or(cpal::SupportedBufferSize::Unknown) {
        let want = (config.sample_rate / 50).clamp(min, max);
        config.buffer_size = cpal::BufferSize::Fixed(want);
    }
    let rate_f = config.sample_rate as f32;
    let channels = config.channels as usize;
    let attempt = |config: &cpal::StreamConfig| -> Result<(cpal::Stream, Sender<Sfx>), String> {
        let (tx, rx) = channel();
        let synth = Synth::new(rate_f, rx, shared.clone());
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, synth, channels),
            SampleFormat::I16 => build::<i16>(&device, config, synth, channels),
            SampleFormat::U16 => build::<u16>(&device, config, synth, channels),
            SampleFormat::I32 => build::<i32>(&device, config, synth, channels),
            f => Err(format!("unsupported sample format {f:?}")),
        }?;
        Ok((stream, tx))
    };
    let (stream, tx) = match attempt(&config) {
        Ok(r) => r,
        // some devices refuse a fixed buffer size; retry with the default
        Err(_) if config.buffer_size != cpal::BufferSize::Default => {
            config.buffer_size = cpal::BufferSize::Default;
            attempt(&config)?
        }
        Err(e) => return Err(e),
    };
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, tx, format!("sound on ({} Hz, {} channels, {:?})", config.sample_rate, channels, format)))
}

fn build<T: cpal::SizedSample + cpal::FromSample<f32>>(device: &cpal::Device, config: &cpal::StreamConfig, mut synth: Synth, channels: usize) -> Result<cpal::Stream, String> {
    use cpal::traits::DeviceTrait;
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                for frame in data.chunks_mut(channels) {
                    let v = T::from_sample(synth.next());
                    for s in frame.iter_mut() {
                        *s = v;
                    }
                }
            },
            |e| eprintln!("audio stream error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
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

struct Synth {
    rate: f32,
    rx: Receiver<Sfx>,
    shared: Arc<Shared>,
    voices: Vec<Voice>,
    rng: u32,
    water_lp: f32,
    water_lfo: f32,
    lava_lp: f32,
    lava_pop: f32,
    lava_pop_f: f32,
    lava_pop_phase: f32,
    deep_phase: [f32; 2],
    deep_lfo: f32,
    deep_lp: f32,
    check: u32,
}

impl Synth {
    fn new(rate: f32, rx: Receiver<Sfx>, shared: Arc<Shared>) -> Synth {
        Synth {
            rate,
            rx,
            shared,
            // never grows past 25 voices, so the audio thread never allocates
            voices: Vec::with_capacity(32),
            rng: 0x1234_5678,
            water_lp: 0.0,
            water_lfo: 0.0,
            lava_lp: 0.0,
            lava_pop: 0.0,
            lava_pop_f: 100.0,
            lava_pop_phase: 0.0,
            deep_phase: [0.0; 2],
            deep_lfo: 0.0,
            deep_lp: 0.0,
            check: 0,
        }
    }

    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn voice(wave: Wave, f0: f32, f1: f32, dur: f32, gain: f32) -> Voice {
        Voice { wave, f0, f1, dur, t: 0.0, phase: 0.0, gain, attack: 0.005, lp: 1.0, lp_state: 0.0, vibrato: 0.0, delay: 0.0 }
    }

    fn trigger(&mut self, s: Sfx) {
        if self.voices.len() > 24 {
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
                for delay in [0.,0.09,0.18] {
                    let mut n=Self::voice(Wave::Noise,0.,0.,0.055,0.18);
                    n.delay=delay;
                    n.lp=0.37;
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
                // a struck bell: a low note with two bright partials that die away sooner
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
                for (delay,pitch) in [(0.,540.),(0.13,780.)] {
                    let mut reed=Self::voice(Wave::Sine,pitch,pitch*0.68,0.18,g*0.14);
                    reed.delay=delay;
                    reed.vibrato=8.;
                    v.push(reed);
                }
            }
            Sfx::MireDrone(_) | Sfx::MireHeave(_) | Sfx::ShardRattle(_) | Sfx::ShardBurst(_) | Sfx::StiltClack(_) | Sfx::StiltDraw(_) | Sfx::StiltSpit(_) => {
                Self::night_voice(v, s)
            }
            Sfx::WaderHoot(_) | Sfx::RamSnort(_) | Sfx::RamStamp(_) | Sfx::ShellChime(_) | Sfx::MiteHiss(_) => Self::deep_voice(v, s),
            Sfx::Chime(g, note) => {
                // a struck metal tube: the note and a quiet partial a bit
                // over two octaves up that dies away sooner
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

    /// The voices of the Cinderdeep creatures.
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
                let mut low = Self::voice(Wave::Sine, 132., 87., 0.91, 0.35 * g);
                low.attack = 0.17;
                v.push(low);
                v.push(Self::voice(Wave::Saw, 264., 174., 0.86, 0.055 * g));
            }
            Sfx::Bleat(g) => {
                let mut call = Self::voice(Wave::Saw, 345., 235., 0.61, 0.13 * g);
                call.vibrato = 32.;
                call.attack = 0.06;
                v.push(call);
            }
            Sfx::Grunt(g) => {
                for delay in [0., 0.18] {
                    let mut grunt = Self::voice(Wave::Square, 153., 79., 0.13, 0.09 * g);
                    grunt.delay = delay;
                    grunt.lp = 0.08;
                    v.push(grunt);
                }
            }
            Sfx::Cluck(g) => {
                for (delay, pitch) in [(0., 640.), (0.125, 810.), (0.32, 555.)] {
                    let mut cluck = Self::voice(Wave::Sine, pitch, 295., 0.09, 0.22 * g);
                    cluck.delay = delay;
                    v.push(cluck);
                }
            }
            _ => {}
        }
    }

    /// The voices of the Mirehulk, Shardbloom and Cinderstilt.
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
            _ => {}
        }
    }

    fn next(&mut self) -> f32 {
        self.check += 1;
        if self.check >= 256 {
            self.check = 0;
            while let Ok(s) = self.rx.try_recv() {
                self.trigger(s);
            }
        }
        let muted = self.shared.muted.load(Ordering::Relaxed);
        let dt = 1.0 / self.rate;
        let mut out = 0.0;
        let mut i = 0;
        while i < self.voices.len() {
            let nz = self.noise();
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
                Wave::Square => {
                    if v.phase < 0.5 { 0.6 } else { -0.6 }
                }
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
        // ambience
        let water = f32::from_bits(self.shared.water.load(Ordering::Relaxed));
        let lava = f32::from_bits(self.shared.lava.load(Ordering::Relaxed));
        if water > 0.001 {
            let n = self.noise();
            self.water_lp += (n - self.water_lp) * 0.05;
            self.water_lfo += dt * 0.35;
            let swell = 0.55 + 0.45 * (self.water_lfo * std::f32::consts::TAU).sin() * (self.water_lfo * 2.7).sin();
            out += self.water_lp * swell * water * 0.35;
        }
        if lava > 0.001 {
            let n = self.noise();
            self.lava_lp += (n - self.lava_lp) * 0.012;
            out += self.lava_lp * lava * 0.6;
            if self.lava_pop <= 0.0 && self.noise() > 0.99985 {
                self.lava_pop = 0.08;
                self.lava_pop_f = 70.0 + 80.0 * self.noise().abs();
            }
            if self.lava_pop > 0.0 {
                self.lava_pop -= dt;
                self.lava_pop_phase = (self.lava_pop_phase + self.lava_pop_f * dt).fract();
                out += (self.lava_pop_phase * std::f32::consts::TAU).sin() * (self.lava_pop / 0.08) * lava * 0.35;
            }
        }
        let deep = f32::from_bits(self.shared.deep.load(Ordering::Relaxed));
        if deep > 0.001 {
            // two low tones a fifth apart that swell slowly, over a rumble
            self.deep_lfo += dt * 0.07;
            let swell = 0.6 + 0.4 * (self.deep_lfo * std::f32::consts::TAU).sin();
            for (ph, f) in self.deep_phase.iter_mut().zip([41.0, 61.5]) {
                *ph = (*ph + f * dt).fract();
                out += (*ph * std::f32::consts::TAU).sin() * 0.11 * swell * deep;
            }
            let n = self.noise();
            self.deep_lp += (n - self.deep_lp) * 0.004;
            out += self.deep_lp * 0.9 * deep;
        }
        if muted {
            return 0.0;
        }
        (out * 0.8).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Render every effect offline (no audio device) and check the output.
    #[test]
    fn synth_makes_every_sound_and_mute_silences() {
        let all = [
            Sfx::Bite,
            Sfx::Step(0.1),
            Sfx::Step(1.0),
            Sfx::Break(0.5),
            Sfx::Place,
            Sfx::Hurt,
            Sfx::MobHurt,
            Sfx::Moo(1.),
            Sfx::Bleat(1.),
            Sfx::Grunt(1.),
            Sfx::Cluck(1.),
            Sfx::MossbackCall(1.0),
            Sfx::StalkerGrowl(1.0),
            Sfx::ReedCall(1.),
            Sfx::MireDrone(1.0),
            Sfx::MireHeave(1.0),
            Sfx::ShardRattle(1.0),
            Sfx::ShardBurst(1.0),
            Sfx::StiltClack(1.0),
            Sfx::StiltDraw(1.0),
            Sfx::StiltSpit(1.0),
            Sfx::Sling,
            Sfx::Craft,
            Sfx::Splash,
            Sfx::ToolBreak,
            Sfx::VentHiss(1.0),
            Sfx::WellBell,
            Sfx::WellDescend,
            Sfx::WellHum(1.0),
            Sfx::WaderHoot(1.0),
            Sfx::RamSnort(1.0),
            Sfx::RamStamp(1.0),
            Sfx::ShellChime(1.0),
            Sfx::MiteHiss(1.0),
            Sfx::Chime(1.0, 0),
            Sfx::Chime(1.0, 7),
        ];
        for s in all {
            let (tx, rx) = channel();
            let shared = Arc::new(Shared { muted: AtomicBool::new(false), water: AtomicU32::new(0), lava: AtomicU32::new(0), deep: AtomicU32::new(0) });
            let mut synth = Synth::new(48000.0, rx, shared);
            tx.send(s).unwrap();
            let mut peak = 0f32;
            for _ in 0..48000 {
                let v = synth.next();
                assert!(v.is_finite() && v.abs() <= 1.0);
                peak = peak.max(v.abs());
            }
            assert!(peak > 0.02, "{s:?} is silent (peak {peak})");
            assert!(synth.voices.is_empty(), "{s:?} voices did not finish");
        }
        // ambience loops, then mute
        let (_tx, rx) = channel();
        let shared = Arc::new(Shared { muted: AtomicBool::new(false), water: AtomicU32::new(0), lava: AtomicU32::new(0), deep: AtomicU32::new(0) });
        shared.water.store(1.0f32.to_bits(), Ordering::Relaxed);
        shared.lava.store(1.0f32.to_bits(), Ordering::Relaxed);
        let mut synth = Synth::new(48000.0, rx, shared.clone());
        let peak = (0..48000).map(|_| synth.next().abs()).fold(0.0, f32::max);
        assert!(peak > 0.02, "ambience silent");
        shared.muted.store(true, Ordering::Relaxed);
        let peak = (0..4800).map(|_| synth.next().abs()).fold(0.0, f32::max);
        assert_eq!(peak, 0.0, "mute must silence output");
    }
}
