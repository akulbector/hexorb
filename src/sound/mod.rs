//! Procedural sound effects, calm background music, place-aware ambience,
//! soft peak limiter, lock-free live cpal mixer, and offline WAV renderer.

mod ambience;
pub mod music;
mod voices;
pub mod wav;
#[cfg(test)]
mod tests;

pub use ambience::AmbienceLevels;
pub use music::Mood;
pub use voices::Sfx;

use ambience::AmbienceEngine;
use music::MusicPlayer;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use voices::{Rng, SfxPool};

/// Mixer channel volumes in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub ambience: f32,
    pub sfx: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self { master: 0.8, music: 0.7, ambience: 0.7, sfx: 0.8 }
    }
}

impl Volumes {
    pub fn from_pct(master: u8, music: u8, ambience: u8, sfx: u8) -> Self {
        Self {
            master: (master.min(100) as f32) * 0.01,
            music: (music.min(100) as f32) * 0.01,
            ambience: (ambience.min(100) as f32) * 0.01,
            sfx: (sfx.min(100) as f32) * 0.01,
        }
    }

    fn pack_u32(self) -> u32 {
        let p = |v: f32| (v.clamp(0.0, 1.0) * 100.0).round() as u32;
        p(self.master) | (p(self.music) << 8) | (p(self.ambience) << 16) | (p(self.sfx) << 24)
    }

    fn unpack_u32(bits: u32) -> Self {
        Self::from_pct((bits & 0xff) as u8, ((bits >> 8) & 0xff) as u8, ((bits >> 16) & 0xff) as u8, ((bits >> 24) & 0xff) as u8)
    }
}

/// Complete scene audio state supplied by the game (or menu / offline test).
#[derive(Clone, Copy, Debug, Default)]
pub struct SceneAudio {
    pub mood: Mood,
    pub ambience: AmbienceLevels,
    /// Piece index (`0..BOX_PIECE_COUNT`) played by the nearest active Tune box, if any.
    pub box_piece: Option<u8>,
    /// Distance attenuation (`0..=1`) for the nearest active Tune box.
    pub box_gain: f32,
}

/// Smooth-release peak limiter with soft ceiling so mixing never clips.
struct Limiter {
    env: f32,
}

impl Limiter {
    fn new() -> Self {
        Self { env: 0.0 }
    }

    #[inline]
    fn process(&mut self, x: f32, dt: f32) -> f32 {
        let a = x.abs();
        let rel = (-dt / 0.065).exp();
        if a > self.env {
            self.env = a;
        } else {
            self.env = self.env * rel + a * (1.0 - rel);
        }
        const THRESH: f32 = 0.78;
        let g = if self.env > THRESH { THRESH / self.env } else { 1.0 };
        let y = x * g;
        // Soft safety knee guaranteeing strict |out| < 0.98.
        if y.abs() > 0.85 {
            let excess = (y.abs() - 0.85) / 0.13;
            y.signum() * (0.85 + 0.13 * excess.tanh())
        } else {
            y
        }
    }
}

/// Core sample-by-sample mixer shared between the live audio callback and offline tests.
struct Mixer {
    rate: f32,
    sfx: SfxPool,
    amb: AmbienceEngine,
    music: MusicPlayer,
    limiter: Limiter,
    rng: Rng,
}

impl Mixer {
    fn new(rate: f32) -> Self {
        Self {
            rate: rate.max(8000.0),
            sfx: SfxPool::new(),
            amb: AmbienceEngine::new(),
            music: MusicPlayer::new(),
            limiter: Limiter::new(),
            rng: Rng(0x1234_5678),
        }
    }

    fn next_sample(&mut self, scene: SceneAudio, volumes: Volumes, muted: bool) -> f32 {
        let dt = 1.0 / self.rate;
        let s_sfx = self.sfx.next(dt, &mut self.rng) * volumes.sfx;
        let s_amb = self.amb.next(dt, scene.ambience, &mut self.rng) * volumes.ambience;
        let s_mus = self.music.next(dt, scene.mood, scene.box_piece, scene.box_gain, &mut self.rng) * volumes.music;
        let mixed = (s_sfx + s_amb + s_mus) * volumes.master;
        let limited = self.limiter.process(mixed, dt);
        if muted || volumes.master <= 0.0 {
            0.0
        } else {
            limited.clamp(-1.0, 1.0)
        }
    }
}

/// Offline audio renderer for deterministic unit tests and WAV export.
pub struct OfflineRenderer {
    mixer: Mixer,
    scene: SceneAudio,
    volumes: Volumes,
    muted: bool,
}

impl OfflineRenderer {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            mixer: Mixer::new(sample_rate),
            scene: SceneAudio::default(),
            volumes: Volumes::default(),
            muted: false,
        }
    }

    pub fn set_scene(&mut self, scene: SceneAudio) {
        self.scene = scene;
    }

    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.volumes = volumes;
    }

    #[cfg(test)]
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    #[cfg(test)]
    pub fn trigger_sfx(&mut self, s: Sfx) {
        self.mixer.sfx.trigger(s);
    }

    pub fn start_piece_now(&mut self, piece: usize, from_box: bool) {
        self.mixer.music.start_piece_now(piece, from_box);
    }

    #[cfg(test)]
    pub fn set_music_wait(&mut self, secs: f32) {
        self.mixer.music.set_wait(secs);
    }

    #[cfg(test)]
    pub fn active_piece(&self) -> Option<usize> {
        self.mixer.music.active_piece()
    }

    #[cfg(test)]
    pub fn music_is_idle(&self) -> bool {
        self.mixer.music.is_idle()
    }

    #[cfg(test)]
    pub fn max_concurrent_pieces(&self) -> u8 {
        self.mixer.music.max_concurrent_pieces
    }

    #[cfg(test)]
    pub fn sfx_empty(&self) -> bool {
        self.mixer.sfx.is_empty()
    }

    pub fn next_sample(&mut self) -> f32 {
        self.mixer.next_sample(self.scene, self.volumes, self.muted)
    }

    pub fn render_samples(&mut self, count: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(self.next_sample());
        }
        out
    }

    pub fn render_secs(&mut self, seconds: f32) -> Vec<f32> {
        let count = (seconds.max(0.0) * self.mixer.rate).round() as usize;
        self.render_samples(count)
    }
}

/// Lock-free atomic state shared between the game thread and the cpal audio callback.
struct Shared {
    muted: AtomicBool,
    volumes: AtomicU32,
    /// bits 0..7: mood, bits 8..15: box_piece (255 = none), bits 16..23: box_gain (0..=255)
    music_ctrl: AtomicU32,
    /// 11 ambience intensities packed as u8 (0..=255) across three u32 words.
    amb_pack: [AtomicU32; 3],
}

impl Shared {
    fn new(muted: bool) -> Self {
        Self {
            muted: AtomicBool::new(muted),
            volumes: AtomicU32::new(Volumes::default().pack_u32()),
            music_ctrl: AtomicU32::new(255u32 << 8),
            amb_pack: [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)],
        }
    }

    fn store_scene(&self, s: SceneAudio) {
        let mood = s.mood as u32 & 0xff;
        let bp = s.box_piece.map_or(255u32, u32::from);
        let bg = (s.box_gain.clamp(0.0, 1.0) * 255.0).round() as u32;
        self.music_ctrl.store(mood | (bp << 8) | (bg << 16), Ordering::Relaxed);
        let arr = s.ambience.as_array();
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        let w0 = q(arr[0]) | (q(arr[1]) << 8) | (q(arr[2]) << 16) | (q(arr[3]) << 24);
        let w1 = q(arr[4]) | (q(arr[5]) << 8) | (q(arr[6]) << 16) | (q(arr[7]) << 24);
        let w2 = q(arr[8]) | (q(arr[9]) << 8) | (q(arr[10]) << 16);
        self.amb_pack[0].store(w0, Ordering::Relaxed);
        self.amb_pack[1].store(w1, Ordering::Relaxed);
        self.amb_pack[2].store(w2, Ordering::Relaxed);
    }

    fn load_scene(&self) -> SceneAudio {
        let mc = self.music_ctrl.load(Ordering::Relaxed);
        let mood = Mood::from_u8((mc & 0xff) as u8);
        let bp_raw = ((mc >> 8) & 0xff) as u8;
        let box_piece = (bp_raw != 255).then_some(bp_raw);
        let box_gain = (((mc >> 16) & 0xff) as f32) / 255.0;
        let w0 = self.amb_pack[0].load(Ordering::Relaxed);
        let w1 = self.amb_pack[1].load(Ordering::Relaxed);
        let w2 = self.amb_pack[2].load(Ordering::Relaxed);
        let u = |w: u32, sh: u32| (((w >> sh) & 0xff) as f32) / 255.0;
        let amb = AmbienceLevels::from_array([
            u(w0, 0), u(w0, 8), u(w0, 16), u(w0, 24),
            u(w1, 0), u(w1, 8), u(w1, 16), u(w1, 24),
            u(w2, 0), u(w2, 8), u(w2, 16),
        ]);
        SceneAudio { mood, ambience: amb, box_piece, box_gain }
    }
}

pub struct Audio {
    tx: Option<Sender<Sfx>>,
    shared: Arc<Shared>,
    _stream: Option<cpal::Stream>,
    pub status: String,
}

impl Audio {
    /// No output at all (used by smoke tests and `HEXORB_MUTE=1`).
    pub fn silent() -> Audio {
        Audio {
            tx: None,
            shared: Arc::new(Shared::new(true)),
            _stream: None,
            status: "sound off".into(),
        }
    }

    pub fn new() -> Audio {
        if std::env::var_os("HEXORB_MUTE").is_some() {
            let mut a = Audio::silent();
            a.status = "sound muted (HEXORB_MUTE)".into();
            return a;
        }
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

    pub fn set_scene(&self, scene: SceneAudio) {
        self.shared.store_scene(scene);
    }

    pub fn set_volumes(&self, volumes: Volumes) {
        self.shared.volumes.store(volumes.pack_u32(), Ordering::Relaxed);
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

struct LiveSynth {
    mixer: Mixer,
    rx: Receiver<Sfx>,
    shared: Arc<Shared>,
    check: u32,
    scene: SceneAudio,
    volumes: Volumes,
    muted: bool,
}

impl LiveSynth {
    fn new(rate: f32, rx: Receiver<Sfx>, shared: Arc<Shared>) -> Self {
        let scene = shared.load_scene();
        let volumes = Volumes::unpack_u32(shared.volumes.load(Ordering::Relaxed));
        let muted = shared.muted.load(Ordering::Relaxed);
        Self { mixer: Mixer::new(rate), rx, shared, check: 0, scene, volumes, muted }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        self.check += 1;
        if self.check >= 256 {
            self.check = 0;
            while let Ok(s) = self.rx.try_recv() {
                self.mixer.sfx.trigger(s);
            }
            self.scene = self.shared.load_scene();
            self.volumes = Volumes::unpack_u32(self.shared.volumes.load(Ordering::Relaxed));
            self.muted = self.shared.muted.load(Ordering::Relaxed);
        }
        self.mixer.next_sample(self.scene, self.volumes, self.muted)
    }
}

fn start(shared: Arc<Shared>) -> Result<(cpal::Stream, Sender<Sfx>, String), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no output device")?;
    let default = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = default.sample_rate();
    let supported = device
        .supported_output_configs()
        .ok()
        .and_then(|mut it| {
            it.find(|c| {
                c.sample_format() == SampleFormat::F32
                    && c.min_sample_rate() <= rate
                    && rate <= c.max_sample_rate()
                    && c.channels() >= 1
            })
        })
        .map(|c| c.with_sample_rate(rate))
        .unwrap_or(default);
    let format = supported.sample_format();
    let mut config: cpal::StreamConfig = supported.into();
    if let cpal::SupportedBufferSize::Range { min, max } =
        device.default_output_config().map(|c| *c.buffer_size()).unwrap_or(cpal::SupportedBufferSize::Unknown)
    {
        let want = (config.sample_rate / 50).clamp(min, max);
        config.buffer_size = cpal::BufferSize::Fixed(want);
    }
    let rate_f = config.sample_rate as f32;
    let channels = config.channels as usize;
    let attempt = |config: &cpal::StreamConfig| -> Result<(cpal::Stream, Sender<Sfx>), String> {
        let (tx, rx) = channel();
        let synth = LiveSynth::new(rate_f, rx, shared.clone());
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
        Err(_) if config.buffer_size != cpal::BufferSize::Default => {
            config.buffer_size = cpal::BufferSize::Default;
            attempt(&config)?
        }
        Err(e) => return Err(e),
    };
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, tx, format!("sound on ({} Hz, {} channels, {:?})", config.sample_rate, channels, format)))
}

fn build<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut synth: LiveSynth,
    channels: usize,
) -> Result<cpal::Stream, String> {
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
