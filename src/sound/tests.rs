use super::music::{all_pieces, piece_duration};
use super::*;

fn peak_rms_jump(samples: &[f32]) -> (f32, f32, f32) {
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut max_jump = 0.0f32;
    let mut prev = 0.0f32;
    for &s in samples {
        assert!(s.is_finite(), "non-finite audio sample");
        peak = peak.max(s.abs());
        sum_sq += (s as f64) * (s as f64);
        max_jump = max_jump.max((s - prev).abs());
        prev = s;
    }
    let rms = (sum_sq / samples.len().max(1) as f64).sqrt() as f32;
    (peak, rms, max_jump)
}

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
        Sfx::Moo(1.0),
        Sfx::Bleat(1.0),
        Sfx::Grunt(1.0),
        Sfx::Cluck(1.0),
        Sfx::MossbackCall(1.0),
        Sfx::StalkerGrowl(1.0),
        Sfx::ReedCall(1.0),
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
        Sfx::VeilbackCall(1.0),
        Sfx::HushhoundCall(1.0),
        Sfx::HushhoundWarn(1.0),
        Sfx::KeeperTell(0),
        Sfx::KeeperTell(1),
        Sfx::KeeperTell(2),
        Sfx::KeeperBoom,
        Sfx::KeeperClank,
        Sfx::KeeperCry,
        Sfx::GateOpen,
        Sfx::Chime(1.0, 0),
        Sfx::Chime(1.0, 7),
    ];
    for s in all {
        let mut r = OfflineRenderer::new(48_000.0);
        r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 0.0, sfx: 1.0 });
        r.trigger_sfx(s);
        let buf = r.render_samples(48_000);
        let (peak, _, _) = peak_rms_jump(&buf);
        assert!(peak <= 1.0, "{s:?} clipped (peak {peak})");
        assert!(peak > 0.02, "{s:?} is silent (peak {peak})");
        assert!(r.sfx_empty(), "{s:?} voices did not finish");
    }
    let mut r = OfflineRenderer::new(48_000.0);
    r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 1.0, sfx: 0.0 });
    r.set_scene(SceneAudio {
        mood: Mood::SurfaceDay,
        ambience: AmbienceLevels { water: 1.0, lava: 1.0, ..Default::default() },
        box_piece: None,
        box_gain: 0.0,
    });
    let (peak, _, _) = peak_rms_jump(&r.render_samples(48_000));
    assert!(peak > 0.02, "ambience silent");
    r.set_muted(true);
    let (peak, _, _) = peak_rms_jump(&r.render_samples(4_800));
    assert_eq!(peak, 0.0, "mute must silence output");
}

#[test]
fn every_music_piece_renders_cleanly_without_clipping_or_clicks() {
    let rate = 22_050.0;
    for (idx, info) in all_pieces().into_iter().enumerate() {
        let dur = piece_duration(idx);
        if info.mood == Mood::Menu {
            assert!((25.0..=60.0).contains(&dur), "menu piece duration {dur}");
        } else {
            assert!((60.0..=150.0).contains(&dur), "piece {} duration {dur} not in 60..=150 s", info.id);
        }
        let mut r = OfflineRenderer::new(rate);
        r.set_volumes(Volumes { master: 1.0, music: 1.0, ambience: 0.0, sfx: 0.0 });
        r.set_scene(SceneAudio { mood: info.mood, ambience: AmbienceLevels::default(), box_piece: None, box_gain: 0.0 });
        r.start_piece_now(idx, false);
        let buf = r.render_secs(dur + 1.5);
        let (peak, rms, max_jump) = peak_rms_jump(&buf);
        assert!(peak > 0.05 && rms > 0.015, "piece {} too quiet (peak {peak}, rms {rms})", info.id);
        assert!(peak <= 0.98, "piece {} clipped (peak {peak})", info.id);
        assert!(rms <= 0.35, "piece {} too loud (rms {rms})", info.id);
        assert!(max_jump < 0.18, "piece {} has click (max jump {max_jump})", info.id);
        // Must fade smoothly to exact zero at the end.
        let tail_peak = buf[buf.len() - 500..].iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(tail_peak < 0.005, "piece {} did not fade out cleanly (tail {tail_peak})", info.id);
        assert!(r.music_is_idle(), "piece {} should enter silence after finishing", info.id);
        assert_eq!(r.max_concurrent_pieces(), 1, "piece {} overlapped itself", info.id);
    }
}

#[test]
fn mood_change_fades_out_before_starting_new_piece_with_no_overlap_or_click() {
    let rate = 22_050.0;
    let mut r = OfflineRenderer::new(rate);
    r.set_volumes(Volumes { master: 1.0, music: 1.0, ambience: 0.0, sfx: 0.0 });
    r.set_scene(SceneAudio { mood: Mood::SurfaceDay, ..Default::default() });
    r.set_music_wait(0.05);

    // Let SurfaceDay start and settle into full volume.
    let seg1 = r.render_secs(4.0);
    assert_eq!(r.active_piece(), Some(Mood::SurfaceDay.piece_index()));

    // Switch place to Underground mid-piece: must fade out SurfaceDay first, never jump or overlap.
    r.set_scene(SceneAudio { mood: Mood::Underground, ..Default::default() });
    let mut saw_zero_handover = false;
    let mut transition = Vec::new();
    for _ in 0..(rate as usize * 6) {
        let s = r.next_sample();
        transition.push(s);
        if r.active_piece() == Some(Mood::Underground.piece_index()) && s.abs() < 1e-4 {
            saw_zero_handover = true;
        }
    }
    assert_eq!(r.active_piece(), Some(Mood::Underground.piece_index()), "mood did not follow place");
    assert!(saw_zero_handover, "new piece did not start from silence");
    assert_eq!(r.max_concurrent_pieces(), 1, "music overlapped itself");

    // Check continuity across the boundary between seg1 and transition.
    let boundary_jump = (transition[0] - *seg1.last().unwrap()).abs();
    let (_, _, max_jump) = peak_rms_jump(&transition);
    assert!(boundary_jump < 0.12 && max_jump < 0.18, "click during fade transition ({boundary_jump}, {max_jump})");

    // Check all moods map to their distinct piece.
    for mood in Mood::ALL {
        let mut r2 = OfflineRenderer::new(rate);
        r2.set_scene(SceneAudio { mood, ..Default::default() });
        r2.set_music_wait(0.02);
        let _ = r2.render_secs(0.5);
        assert_eq!(r2.active_piece(), Some(mood.piece_index()));
    }
}

#[test]
fn volume_sliders_at_zero_silence_their_channels_and_master_silences_all() {
    let rate = 22_050.0;
    let scene = SceneAudio {
        mood: Mood::SurfaceDay,
        ambience: AmbienceLevels { wind: 1.0, waves: 1.0, rain: 1.0, ..Default::default() },
        box_piece: None,
        box_gain: 0.0,
    };

    // Master = 0 silences music + ambience + sfx.
    let mut r = OfflineRenderer::new(rate);
    r.set_scene(scene);
    r.start_piece_now(1, false);
    r.trigger_sfx(Sfx::ShardBurst(1.0));
    r.set_volumes(Volumes { master: 0.0, music: 1.0, ambience: 1.0, sfx: 1.0 });
    assert_eq!(peak_rms_jump(&r.render_secs(2.0)).0, 0.0);

    // Music = 0 silences music when ambience and sfx are zero.
    let mut r = OfflineRenderer::new(rate);
    r.set_scene(scene);
    r.start_piece_now(1, false);
    r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 0.0, sfx: 0.0 });
    assert_eq!(peak_rms_jump(&r.render_secs(2.0)).0, 0.0);

    // Ambience = 0 silences ambience when music and sfx are zero.
    let mut r = OfflineRenderer::new(rate);
    r.set_scene(scene);
    r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 0.0, sfx: 0.0 });
    assert_eq!(peak_rms_jump(&r.render_secs(2.0)).0, 0.0);

    // Sfx = 0 silences sfx.
    let mut r = OfflineRenderer::new(rate);
    r.trigger_sfx(Sfx::RamStamp(1.0));
    r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 0.0, sfx: 0.0 });
    assert_eq!(peak_rms_jump(&r.render_secs(1.0)).0, 0.0);
}

#[test]
fn limiter_prevents_clipping_with_many_loud_effects_at_once() {
    let mut r = OfflineRenderer::new(48_000.0);
    r.set_volumes(Volumes { master: 1.0, music: 1.0, ambience: 1.0, sfx: 1.0 });
    r.set_scene(SceneAudio {
        mood: Mood::Cinderdeep,
        ambience: AmbienceLevels {
            water: 1.0, lava: 1.0, deep: 1.0, wind: 1.0, waves: 1.0,
            birds: 1.0, insects: 1.0, cave: 1.0, cinder: 1.0, rain: 1.0, snow: 1.0,
        },
        box_piece: None,
        box_gain: 0.0,
    });
    r.start_piece_now(4, false);
    for _ in 0..24 {
        r.trigger_sfx(Sfx::ShardBurst(1.0));
        r.trigger_sfx(Sfx::RamStamp(1.0));
    }
    let buf = r.render_secs(1.5);
    let (peak, rms, _) = peak_rms_jump(&buf);
    assert!(peak > 0.5 && peak <= 0.99, "limiter failed: peak={peak}");
    assert!(rms < 0.70, "limited RMS unexpectedly hot: {rms}");
}

#[test]
fn every_ambience_renders_and_combined_ambience_stays_even() {
    let rate = 22_050.0;
    let mut single_rms = Vec::new();
    for idx in 0..AmbienceLevels::NAMES.len() {
        let mut r = OfflineRenderer::new(rate);
        r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 1.0, sfx: 0.0 });
        r.set_scene(SceneAudio {
            mood: Mood::SurfaceDay,
            ambience: AmbienceLevels::from_single(idx),
            box_piece: None,
            box_gain: 0.0,
        });
        let buf = r.render_secs(5.0);
        let (peak, rms, _) = peak_rms_jump(&buf);
        assert!(peak > 0.015, "ambience {} is silent (peak {peak})", AmbienceLevels::NAMES[idx]);
        assert!(peak <= 0.95, "ambience {} clipped (peak {peak})", AmbienceLevels::NAMES[idx]);
        single_rms.push(rms);
    }
    // Combining 5 ambiences at once must stay under a sensible ceiling.
    let mut r = OfflineRenderer::new(rate);
    r.set_volumes(Volumes { master: 1.0, music: 0.0, ambience: 1.0, sfx: 0.0 });
    r.set_scene(SceneAudio {
        mood: Mood::SurfaceDay,
        ambience: AmbienceLevels { wind: 1.0, waves: 1.0, rain: 1.0, water: 1.0, birds: 1.0, ..Default::default() },
        box_piece: None,
        box_gain: 0.0,
    });
    let (peak, rms, _) = peak_rms_jump(&r.render_secs(4.0));
    assert!(peak <= 0.95 && rms <= 0.35, "combined ambience too loud: peak={peak}, rms={rms}");
}

#[test]
fn wav_encoding_and_audio_pack_round_trip() {
    let bytes = wav::encode_wav_mono_16(44_100, &[0.0, 0.5, -0.5, 1.0, -1.0]);
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(bytes.len(), 44 + 10);
    let v = Volumes::from_pct(80, 60, 40, 100);
    assert_eq!(Volumes::unpack_u32(v.pack_u32()), v);
}

#[test]
fn reel_box_plays_any_piece_and_muted_stays_silent() {
    for piece in [0u8, 4, 7] {
        let mut r = OfflineRenderer::new(22_050.0);
        r.set_volumes(Volumes { master: 1.0, music: 1.0, ambience: 0.0, sfx: 0.0 });
        r.set_scene(SceneAudio {
            mood: Mood::SurfaceDay,
            ambience: AmbienceLevels::default(),
            box_piece: Some(piece),
            box_gain: 1.0,
        });
        let buf = r.render_secs(2.0);
        assert_eq!(r.active_piece(), Some(piece as usize));
        let (peak, _, _) = peak_rms_jump(&buf);
        assert!(peak > 0.02, "reel piece {piece} produced no audio (peak {peak})");

        let mut muted = OfflineRenderer::new(22_050.0);
        muted.set_muted(true);
        muted.set_scene(SceneAudio {
            mood: Mood::SurfaceDay,
            ambience: AmbienceLevels::default(),
            box_piece: Some(piece),
            box_gain: 1.0,
        });
        let mbuf = muted.render_secs(1.0);
        assert!(mbuf.iter().all(|&s| s == 0.0), "muted reel box must stay completely silent");
    }
}
