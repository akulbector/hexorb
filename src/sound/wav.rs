//! Offline 16-bit PCM WAV writer and `--render-audio DIR` exporter.

use super::{AmbienceLevels, Mood, OfflineRenderer, SceneAudio, Volumes};
use super::music::{all_pieces, piece_duration};
use std::io::Write;
use std::path::Path;

pub const RENDER_RATE: u32 = 44_100;

/// Encode mono f32 samples (`-1.0..=1.0`) into a standard 16-bit PCM WAV byte buffer.
pub fn encode_wav_mono_16(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

pub fn write_wav_mono_16(path: &Path, sample_rate: u32, samples: &[f32]) -> std::io::Result<()> {
    let bytes = encode_wav_mono_16(sample_rate, samples);
    let mut f = std::fs::File::create(path)?;
    f.write_all(&bytes)
}

/// Render every music piece and every ambience layer to WAV files in `dir`
/// without opening an audio device or window.
pub fn render_audio_dir(dir: &Path) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut written = Vec::new();
    let rate = RENDER_RATE;

    // 1. Every music piece at full length.
    for (idx, info) in all_pieces().into_iter().enumerate() {
        let mut r = OfflineRenderer::new(rate as f32);
        r.set_volumes(Volumes { master: 1.0, music: 1.0, ambience: 0.0, sfx: 0.0 });
        r.set_scene(SceneAudio { mood: info.mood, ambience: AmbienceLevels::default(), box_piece: None, box_gain: 0.0 });
        r.start_piece_now(idx, false);
        let dur = piece_duration(idx) + 1.0;
        let samples = r.render_secs(dur);
        let name = format!("music_{}.wav", info.id);
        let path = dir.join(&name);
        write_wav_mono_16(&path, rate, &samples).map_err(|e| format!("write {}: {e}", path.display()))?;
        written.push(format!("{name} ({}, {:.1}s)", info.title, piece_duration(idx)));
    }

    // 2. Every ambience layer (14 seconds each with smooth 1.5 s tail fade).
    let amb_secs = 14.0f32;
    let fade_samples = (rate as f32 * 1.5) as usize;
    for (idx, name) in AmbienceLevels::NAMES.iter().enumerate() {
        let mut r = OfflineRenderer::new(rate as f32);
        r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 1.0, sfx: 0.0 });
        r.set_scene(SceneAudio {
            mood: Mood::SurfaceDay,
            ambience: AmbienceLevels::from_single(idx),
            box_piece: None,
            box_gain: 0.0,
        });
        let mut samples = r.render_secs(amb_secs);
        let n = samples.len();
        for i in 0..fade_samples.min(n) {
            let t = i as f32 / fade_samples as f32;
            let e = t * t * (3.0 - 2.0 * t);
            samples[n - 1 - i] *= e;
        }
        let fname = format!("ambience_{name}.wav");
        let path = dir.join(&fname);
        write_wav_mono_16(&path, rate, &samples).map_err(|e| format!("write {}: {e}", path.display()))?;
        written.push(fname);
    }

    Ok(written)
}
