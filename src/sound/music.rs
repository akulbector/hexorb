//! Original procedural background music compositions and scheduler.
//!
//! Six calm original pieces generated directly from note/chord tables in code
//! using soft pad, plucked and bell-like synth voices. All synthesis runs in
//! fixed-size voice slots on the audio thread with zero per-sample allocation,
//! smooth fade-in/fade-out, long silences between pieces, and non-overlapping
//! smooth transitions whenever the player's place changes.

use super::voices::{smooth, Instrument, MusicVoice, Rng};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Mood {
    #[default]
    Menu = 0,
    SurfaceDay = 1,
    SurfaceNight = 2,
    Underground = 3,
    Cinderdeep = 4,
    Court = 5,
    Hollowheart = 6,
    KeeperFight = 7,
}

impl Mood {
    pub const ALL: [Mood; 8] = [
        Mood::Menu,
        Mood::SurfaceDay,
        Mood::SurfaceNight,
        Mood::Underground,
        Mood::Cinderdeep,
        Mood::Court,
        Mood::Hollowheart,
        Mood::KeeperFight,
    ];

    pub fn from_u8(v: u8) -> Mood {
        Self::ALL.get(v as usize).copied().unwrap_or(Mood::SurfaceDay)
    }

    pub fn piece_index(self) -> usize {
        self as usize
    }
}

/// Public metadata for one built-in piece.
#[derive(Clone, Copy, Debug)]
pub struct PieceInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub mood: Mood,
}

/// Compact step inside an 8-beat phrase: `(beat_offset_in_half_beats, midi_note, dur_beats, inst, velocity_x100)`.
/// `midi_note == 0` is a rest.
#[derive(Clone, Copy)]
struct NoteStep {
    half_beat: u8,
    midi: u8,
    dur_beats: f32,
    inst: Instrument,
    vel: f32,
}

/// One bar/phrase of a composition: sustained pad chord + melodic steps.
#[derive(Clone, Copy)]
struct Phrase {
    pad: [u8; 3],
    pad_vel: f32,
    steps: &'static [NoteStep],
}

struct PieceDef {
    info: PieceInfo,
    bpm: f32,
    beats_per_phrase: f32,
    /// Ordered indices into `phrases`; a negative/sentinel value `255` is a breathing pause.
    order: &'static [u8],
    phrases: &'static [Phrase],
}

const fn ns(half_beat: u8, midi: u8, dur_beats: f32, inst: Instrument, vel: f32) -> NoteStep {
    NoteStep { half_beat, midi, dur_beats, inst, vel }
}

use Instrument::{Bell, Pluck};

// --- Piece 0: Horizon (Main Menu, ~42 s, D major calm opening) ---
static MENU_P0: &[NoteStep] = &[
    ns(0, 62, 2.5, Pluck, 0.22),
    ns(3, 66, 2.0, Pluck, 0.19),
    ns(6, 69, 3.0, Pluck, 0.21),
    ns(10, 74, 3.5, Bell, 0.16),
    ns(14, 73, 2.2, Pluck, 0.17),
];
static MENU_P1: &[NoteStep] = &[
    ns(0, 59, 2.5, Pluck, 0.20),
    ns(4, 66, 2.2, Pluck, 0.18),
    ns(8, 71, 3.2, Bell, 0.16),
    ns(12, 69, 2.8, Pluck, 0.18),
];
static MENU_P2: &[NoteStep] = &[
    ns(0, 55, 2.8, Pluck, 0.21),
    ns(3, 62, 2.2, Pluck, 0.18),
    ns(7, 67, 2.8, Pluck, 0.19),
    ns(11, 71, 3.5, Bell, 0.15),
];
static MENU_P3: &[NoteStep] = &[
    ns(0, 57, 2.5, Pluck, 0.20),
    ns(4, 64, 2.5, Pluck, 0.18),
    ns(8, 69, 3.0, Bell, 0.17),
    ns(12, 74, 4.0, Bell, 0.14),
];
static MENU_PHRASES: &[Phrase] = &[
    Phrase { pad: [50, 57, 62], pad_vel: 0.14, steps: MENU_P0 },
    Phrase { pad: [47, 54, 59], pad_vel: 0.13, steps: MENU_P1 },
    Phrase { pad: [43, 50, 55], pad_vel: 0.14, steps: MENU_P2 },
    Phrase { pad: [45, 52, 57], pad_vel: 0.13, steps: MENU_P3 },
];

// --- Piece 1: Sunlit Plains (Surface Day, ~96 s, F Lydian bright pastoral) ---
static DAY_P0: &[NoteStep] = &[
    ns(0, 65, 2.5, Pluck, 0.21),
    ns(4, 69, 2.2, Pluck, 0.18),
    ns(7, 72, 2.6, Pluck, 0.19),
    ns(10, 76, 3.2, Bell, 0.15),
    ns(14, 72, 2.4, Pluck, 0.16),
];
static DAY_P1: &[NoteStep] = &[
    ns(0, 67, 2.6, Pluck, 0.20),
    ns(3, 71, 2.2, Pluck, 0.18),
    ns(8, 74, 3.4, Bell, 0.16),
    ns(12, 71, 2.5, Pluck, 0.17),
];
static DAY_P2: &[NoteStep] = &[
    ns(0, 64, 2.4, Pluck, 0.19),
    ns(4, 69, 2.8, Pluck, 0.18),
    ns(8, 72, 2.4, Pluck, 0.19),
    ns(11, 79, 3.6, Bell, 0.14),
];
static DAY_P3: &[NoteStep] = &[
    ns(2, 62, 2.8, Pluck, 0.18),
    ns(6, 65, 2.4, Pluck, 0.19),
    ns(10, 69, 3.5, Bell, 0.15),
];
static DAY_P4: &[NoteStep] = &[
    ns(0, 72, 3.0, Bell, 0.15),
    ns(6, 76, 3.2, Bell, 0.14),
    ns(12, 74, 3.0, Pluck, 0.16),
];
static DAY_PHRASES: &[Phrase] = &[
    Phrase { pad: [53, 60, 65], pad_vel: 0.13, steps: DAY_P0 },
    Phrase { pad: [55, 62, 67], pad_vel: 0.12, steps: DAY_P1 },
    Phrase { pad: [52, 57, 64], pad_vel: 0.12, steps: DAY_P2 },
    Phrase { pad: [50, 57, 62], pad_vel: 0.13, steps: DAY_P3 },
    Phrase { pad: [53, 60, 69], pad_vel: 0.11, steps: DAY_P4 },
];

// --- Piece 2: Starlight Drift (Surface Night, ~108 s, A Dorian serene nocturnal) ---
static NIGHT_P0: &[NoteStep] = &[
    ns(0, 57, 3.2, Pluck, 0.18),
    ns(6, 64, 3.4, Bell, 0.15),
    ns(12, 67, 3.6, Bell, 0.14),
];
static NIGHT_P1: &[NoteStep] = &[
    ns(0, 55, 3.0, Pluck, 0.18),
    ns(5, 62, 2.8, Pluck, 0.16),
    ns(10, 66, 3.8, Bell, 0.15),
];
static NIGHT_P2: &[NoteStep] = &[
    ns(2, 60, 3.0, Pluck, 0.17),
    ns(8, 69, 4.0, Bell, 0.15),
    ns(14, 67, 2.6, Pluck, 0.15),
];
static NIGHT_P3: &[NoteStep] = &[
    ns(0, 50, 3.4, Pluck, 0.18),
    ns(6, 57, 3.0, Pluck, 0.16),
    ns(11, 64, 4.2, Bell, 0.14),
];
static NIGHT_P4: &[NoteStep] = &[
    ns(4, 72, 4.2, Bell, 0.13),
    ns(11, 71, 3.8, Bell, 0.12),
];
static NIGHT_PHRASES: &[Phrase] = &[
    Phrase { pad: [45, 52, 57], pad_vel: 0.14, steps: NIGHT_P0 },
    Phrase { pad: [43, 50, 55], pad_vel: 0.13, steps: NIGHT_P1 },
    Phrase { pad: [48, 55, 60], pad_vel: 0.12, steps: NIGHT_P2 },
    Phrase { pad: [50, 57, 62], pad_vel: 0.13, steps: NIGHT_P3 },
    Phrase { pad: [45, 52, 60], pad_vel: 0.11, steps: NIGHT_P4 },
];

// --- Piece 3: Hollow Stone (Underground, ~84 s, D quartal subterranean) ---
static CAVE_P0: &[NoteStep] = &[
    ns(2, 50, 4.0, Pluck, 0.17),
    ns(9, 62, 4.5, Bell, 0.14),
];
static CAVE_P1: &[NoteStep] = &[
    ns(0, 55, 3.6, Pluck, 0.16),
    ns(7, 65, 4.5, Bell, 0.13),
    ns(13, 60, 3.4, Bell, 0.12),
];
static CAVE_P2: &[NoteStep] = &[
    ns(4, 48, 4.2, Pluck, 0.17),
    ns(10, 67, 4.6, Bell, 0.13),
];
static CAVE_P3: &[NoteStep] = &[
    ns(1, 57, 3.8, Bell, 0.14),
    ns(8, 53, 3.6, Pluck, 0.16),
    ns(14, 62, 4.0, Bell, 0.12),
];
static CAVE_PHRASES: &[Phrase] = &[
    Phrase { pad: [38, 45, 50], pad_vel: 0.15, steps: CAVE_P0 },
    Phrase { pad: [41, 48, 53], pad_vel: 0.13, steps: CAVE_P1 },
    Phrase { pad: [36, 43, 48], pad_vel: 0.14, steps: CAVE_P2 },
    Phrase { pad: [43, 50, 55], pad_vel: 0.13, steps: CAVE_P3 },
];

// --- Piece 4: Ember Vault (Cinderdeep, ~96 s, E Phrygian warm glowing bass) ---
static DEEP_P0: &[NoteStep] = &[
    ns(0, 40, 3.6, Pluck, 0.21),
    ns(6, 47, 3.0, Pluck, 0.18),
    ns(11, 59, 4.2, Bell, 0.14),
];
static DEEP_P1: &[NoteStep] = &[
    ns(0, 41, 3.4, Pluck, 0.20),
    ns(5, 48, 3.0, Pluck, 0.18),
    ns(10, 60, 4.0, Bell, 0.14),
    ns(14, 57, 2.8, Pluck, 0.16),
];
static DEEP_P2: &[NoteStep] = &[
    ns(0, 43, 3.4, Pluck, 0.19),
    ns(7, 50, 3.2, Pluck, 0.17),
    ns(12, 62, 4.2, Bell, 0.13),
];
static DEEP_P3: &[NoteStep] = &[
    ns(2, 45, 3.6, Pluck, 0.19),
    ns(8, 52, 3.4, Pluck, 0.17),
    ns(13, 64, 4.0, Bell, 0.14),
];
static DEEP_PHRASES: &[Phrase] = &[
    Phrase { pad: [40, 47, 52], pad_vel: 0.15, steps: DEEP_P0 },
    Phrase { pad: [41, 48, 53], pad_vel: 0.14, steps: DEEP_P1 },
    Phrase { pad: [43, 50, 55], pad_vel: 0.14, steps: DEEP_P2 },
    Phrase { pad: [38, 45, 52], pad_vel: 0.15, steps: DEEP_P3 },
];

// --- Piece 5: Lantern Court (Hexfolk Court, ~76 s, G major hearthside lilt) ---
static COURT_P0: &[NoteStep] = &[
    ns(0, 67, 2.0, Pluck, 0.22),
    ns(3, 71, 1.8, Pluck, 0.19),
    ns(6, 74, 2.2, Pluck, 0.21),
    ns(8, 76, 2.4, Bell, 0.16),
    ns(12, 74, 2.2, Pluck, 0.19),
    ns(14, 71, 2.0, Pluck, 0.18),
];
static COURT_P1: &[NoteStep] = &[
    ns(0, 64, 2.2, Pluck, 0.21),
    ns(4, 67, 2.0, Pluck, 0.19),
    ns(8, 71, 2.6, Pluck, 0.20),
    ns(11, 76, 3.0, Bell, 0.16),
    ns(14, 74, 2.0, Pluck, 0.17),
];
static COURT_P2: &[NoteStep] = &[
    ns(0, 60, 2.4, Pluck, 0.21),
    ns(3, 64, 2.0, Pluck, 0.19),
    ns(6, 67, 2.4, Pluck, 0.20),
    ns(10, 72, 3.0, Bell, 0.16),
    ns(14, 71, 2.0, Pluck, 0.18),
];
static COURT_P3: &[NoteStep] = &[
    ns(0, 62, 2.2, Pluck, 0.21),
    ns(4, 66, 2.2, Pluck, 0.19),
    ns(8, 69, 2.8, Pluck, 0.20),
    ns(12, 74, 3.4, Bell, 0.16),
];
static COURT_PHRASES: &[Phrase] = &[
    Phrase { pad: [43, 50, 55], pad_vel: 0.13, steps: COURT_P0 },
    Phrase { pad: [40, 47, 52], pad_vel: 0.12, steps: COURT_P1 },
    Phrase { pad: [48, 55, 60], pad_vel: 0.13, steps: COURT_P2 },
    Phrase { pad: [50, 57, 62], pad_vel: 0.13, steps: COURT_P3 },
];

// --- Piece 6: Heartlight (Hollowheart, ~80 s, D lydian, slow bells over open fifths) ---
static HEART_P0: &[NoteStep] = &[
    ns(0, 74, 3.0, Bell, 0.15),
    ns(4, 73, 2.0, Bell, 0.12),
    ns(6, 68, 2.5, Pluck, 0.14),
    ns(10, 69, 3.0, Bell, 0.14),
    ns(14, 66, 2.0, Pluck, 0.12),
];
static HEART_P1: &[NoteStep] = &[
    ns(0, 71, 2.5, Bell, 0.14),
    ns(3, 68, 2.0, Pluck, 0.13),
    ns(8, 76, 3.5, Bell, 0.13),
    ns(13, 73, 2.5, Pluck, 0.12),
];
static HEART_P2: &[NoteStep] = &[
    ns(0, 66, 3.0, Pluck, 0.14),
    ns(5, 69, 2.5, Bell, 0.13),
    ns(9, 74, 3.0, Bell, 0.12),
    ns(14, 78, 2.0, Bell, 0.10),
];
static HEART_P3: &[NoteStep] = &[
    ns(2, 68, 3.5, Bell, 0.13),
    ns(8, 73, 3.0, Pluck, 0.12),
    ns(12, 74, 4.0, Bell, 0.13),
];
static HEART_PHRASES: &[Phrase] = &[
    Phrase { pad: [50, 57, 62], pad_vel: 0.13, steps: HEART_P0 },
    Phrase { pad: [52, 59, 64], pad_vel: 0.12, steps: HEART_P1 },
    Phrase { pad: [47, 54, 59], pad_vel: 0.12, steps: HEART_P2 },
    Phrase { pad: [50, 56, 62], pad_vel: 0.13, steps: HEART_P3 },
];

// --- Piece 7: Keeper's Round (the fight, ~40 s, E minor, driving plucks) ---
static FIGHT_P0: &[NoteStep] = &[
    ns(0, 64, 0.5, Pluck, 0.22),
    ns(2, 64, 0.5, Pluck, 0.18),
    ns(4, 67, 0.5, Pluck, 0.20),
    ns(6, 66, 0.5, Pluck, 0.18),
    ns(8, 64, 0.5, Pluck, 0.22),
    ns(10, 71, 1.0, Bell, 0.16),
    ns(12, 67, 0.5, Pluck, 0.19),
    ns(14, 62, 0.5, Pluck, 0.18),
];
static FIGHT_P1: &[NoteStep] = &[
    ns(0, 60, 0.5, Pluck, 0.22),
    ns(2, 64, 0.5, Pluck, 0.18),
    ns(4, 67, 0.5, Pluck, 0.20),
    ns(6, 72, 1.0, Bell, 0.16),
    ns(8, 71, 0.5, Pluck, 0.20),
    ns(10, 67, 0.5, Pluck, 0.18),
    ns(12, 64, 0.5, Pluck, 0.19),
    ns(14, 67, 0.5, Pluck, 0.18),
];
static FIGHT_P2: &[NoteStep] = &[
    ns(0, 62, 0.5, Pluck, 0.22),
    ns(2, 66, 0.5, Pluck, 0.18),
    ns(4, 69, 0.5, Pluck, 0.20),
    ns(6, 74, 1.0, Bell, 0.16),
    ns(8, 72, 0.5, Pluck, 0.20),
    ns(10, 69, 0.5, Pluck, 0.18),
    ns(12, 66, 0.5, Pluck, 0.19),
    ns(14, 69, 0.5, Pluck, 0.18),
];
static FIGHT_P3: &[NoteStep] = &[
    ns(0, 59, 0.5, Pluck, 0.22),
    ns(2, 63, 0.5, Pluck, 0.18),
    ns(4, 66, 0.5, Pluck, 0.20),
    ns(6, 71, 1.0, Bell, 0.16),
    ns(8, 75, 1.5, Bell, 0.15),
    ns(12, 71, 0.5, Pluck, 0.19),
    ns(14, 66, 0.5, Pluck, 0.18),
];
static FIGHT_PHRASES: &[Phrase] = &[
    Phrase { pad: [40, 47, 52], pad_vel: 0.15, steps: FIGHT_P0 },
    Phrase { pad: [36, 43, 48], pad_vel: 0.15, steps: FIGHT_P1 },
    Phrase { pad: [38, 45, 50], pad_vel: 0.15, steps: FIGHT_P2 },
    Phrase { pad: [35, 42, 47], pad_vel: 0.15, steps: FIGHT_P3 },
];

// Phrase orders (255 = calm breathing bar with sustained tail only).
static MENU_ORDER: &[u8] = &[0, 1, 2, 3, 0, 2, 3];
static DAY_ORDER: &[u8] = &[0, 1, 2, 3, 0, 4, 1, 2, 255, 0, 3, 1, 4, 0];
static NIGHT_ORDER: &[u8] = &[0, 1, 2, 3, 4, 255, 0, 2, 1, 3, 0, 4, 3, 0];
static CAVE_ORDER: &[u8] = &[0, 1, 255, 2, 3, 0, 255, 1, 3, 2, 0];
static DEEP_ORDER: &[u8] = &[0, 1, 2, 0, 3, 255, 1, 2, 3, 0, 1, 0];
static COURT_ORDER: &[u8] = &[0, 1, 2, 3, 0, 2, 1, 3, 255, 0, 1, 2, 3];
static HEART_ORDER: &[u8] = &[0, 1, 2, 3, 255, 0, 2, 1, 3, 0];
static FIGHT_ORDER: &[u8] = &[0, 1, 0, 2, 0, 1, 3, 3, 2, 1, 0, 2, 1, 0, 3, 3];

static DEFS: &[PieceDef] = &[
    PieceDef {
        info: PieceInfo { id: "horizon", title: "Horizon", mood: Mood::Menu },
        bpm: 80.0,
        beats_per_phrase: 8.0,
        order: MENU_ORDER,
        phrases: MENU_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "sunlit_plains", title: "Sunlit Plains", mood: Mood::SurfaceDay },
        bpm: 70.0,
        beats_per_phrase: 8.0,
        order: DAY_ORDER,
        phrases: DAY_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "starlight_drift", title: "Starlight Drift", mood: Mood::SurfaceNight },
        bpm: 62.0,
        beats_per_phrase: 8.0,
        order: NIGHT_ORDER,
        phrases: NIGHT_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "hollow_stone", title: "Hollow Stone", mood: Mood::Underground },
        bpm: 63.0,
        beats_per_phrase: 8.0,
        order: CAVE_ORDER,
        phrases: CAVE_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "ember_vault", title: "Ember Vault", mood: Mood::Cinderdeep },
        bpm: 60.0,
        beats_per_phrase: 8.0,
        order: DEEP_ORDER,
        phrases: DEEP_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "lantern_court", title: "Lantern Court", mood: Mood::Court },
        bpm: 82.0,
        beats_per_phrase: 8.0,
        order: COURT_ORDER,
        phrases: COURT_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "heartlight", title: "Heartlight", mood: Mood::Hollowheart },
        bpm: 56.0,
        beats_per_phrase: 8.0,
        order: HEART_ORDER,
        phrases: HEART_PHRASES,
    },
    PieceDef {
        info: PieceInfo { id: "keepers_round", title: "Keeper's Round", mood: Mood::KeeperFight },
        bpm: 100.0,
        beats_per_phrase: 8.0,
        order: FIGHT_ORDER,
        phrases: FIGHT_PHRASES,
    },
];

pub const PIECE_COUNT: usize = 8;
/// The 5 world pieces playable from a Tune box (indices 1..=5).
pub const BOX_PIECE_COUNT: u8 = 5;

pub fn all_pieces() -> [PieceInfo; PIECE_COUNT] {
    std::array::from_fn(|i| DEFS[i].info)
}

/// Exact nominal duration of piece `index` in seconds.
pub fn piece_duration(index: usize) -> f32 {
    let d = &DEFS[index % DEFS.len()];
    d.order.len() as f32 * d.beats_per_phrase * (60.0 / d.bpm)
}

const FADE_IN_SECS: f32 = 2.5;
const FADE_OUT_SECS: f32 = 3.0;
const PLAY_SILENCE_MIN: f32 = 120.0;
const PLAY_SILENCE_MAX: f32 = 240.0;
const MENU_SILENCE_INITIAL: f32 = 2.0;
const MENU_SILENCE_REPEAT: f32 = 28.0;
const VOICE_SLOTS: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SchedState {
    Idle,
    Playing,
    FadingOut,
}

/// Real-time, zero-allocation music player and scheduler.
///
/// Guarantees:
/// - At most one piece ever plays at a time (no overlap).
/// - Mood changes fade the current piece smoothly to zero before starting the new piece.
/// - Long silences separate ambient pieces in gameplay.
pub(super) struct MusicPlayer {
    state: SchedState,
    active_piece: usize,
    pending_piece: Option<usize>,
    from_box: bool,
    wait_secs: f32,
    elapsed: f32,
    fade: f32,
    box_gain: f32,
    phrase_idx: usize,
    step_idx: usize,
    phrase_pad_fired: bool,
    voices: [MusicVoice; VOICE_SLOTS],
    /// Telemetry: peak count of simultaneously active distinct pieces (always 0 or 1).
    pub max_concurrent_pieces: u8,
}

impl MusicPlayer {
    pub fn new() -> Self {
        Self {
            state: SchedState::Idle,
            active_piece: 0,
            pending_piece: None,
            from_box: false,
            wait_secs: 8.0,
            elapsed: 0.0,
            fade: 0.0,
            box_gain: 1.0,
            phrase_idx: 0,
            step_idx: 0,
            phrase_pad_fired: false,
            voices: [MusicVoice::default(); VOICE_SLOTS],
            max_concurrent_pieces: 0,
        }
    }

    #[cfg(test)]
    pub fn active_piece(&self) -> Option<usize> {
        (self.state != SchedState::Idle).then_some(self.active_piece)
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.state == SchedState::Idle
    }

    /// Immediately start a specific piece from `t = 0` (used by offline tests and `--render-audio`).
    pub fn start_piece_now(&mut self, piece: usize, from_box: bool) {
        self.clear_voices();
        self.state = SchedState::Playing;
        self.active_piece = piece % DEFS.len();
        self.pending_piece = None;
        self.from_box = from_box;
        self.wait_secs = 0.0;
        self.elapsed = 0.0;
        self.fade = 0.0;
        self.phrase_idx = 0;
        self.step_idx = 0;
        self.phrase_pad_fired = false;
        self.max_concurrent_pieces = self.max_concurrent_pieces.max(1);
    }

    /// Set the silence countdown (useful for deterministic tests).
    #[cfg(test)]
    pub fn set_wait(&mut self, secs: f32) {
        self.wait_secs = secs.max(0.0);
    }

    fn clear_voices(&mut self) {
        for v in &mut self.voices {
            v.active = false;
        }
    }

    fn spawn_voice(&mut self, inst: Instrument, midi: u8, dur: f32, gain: f32) {
        if midi == 0 {
            return;
        }
        // Pick an inactive slot, or steal the oldest voice (highest `t / dur`).
        let mut best = 0usize;
        let mut best_age = -1.0f32;
        for (i, v) in self.voices.iter().enumerate() {
            if !v.active {
                best = i;
                break;
            }
            let age = v.t / v.dur.max(0.01);
            if age > best_age {
                best_age = age;
                best = i;
            }
        }
        self.voices[best].start(inst, midi, dur, gain);
    }

    fn next_silence(&self, mood: Mood, rng: &mut Rng) -> f32 {
        if mood == Mood::Menu {
            MENU_SILENCE_REPEAT
        } else {
            PLAY_SILENCE_MIN + (PLAY_SILENCE_MAX - PLAY_SILENCE_MIN) * rng.unit()
        }
    }

    /// Update scheduler intent and synthesize one sample.
    pub fn next(&mut self, dt: f32, mood: Mood, box_piece: Option<u8>, target_box_gain: f32, rng: &mut Rng) -> f32 {
        let want_box = box_piece.filter(|_| target_box_gain > 0.01).map(|p| 1 + (p as usize % BOX_PIECE_COUNT as usize));
        let want_piece = want_box.unwrap_or_else(|| mood.piece_index());
        let want_from_box = want_box.is_some();

        // Smooth distance gain for a Tune box so walking near/away never clicks.
        let target_bg = if want_from_box { target_box_gain.clamp(0.0, 1.0) } else { 1.0 };
        self.box_gain += (target_bg - self.box_gain) * (dt * 4.0).min(1.0);

        match self.state {
            SchedState::Idle => {
                if want_from_box {
                    self.start_piece_now(want_piece, true);
                } else {
                    if mood == Mood::Menu && self.wait_secs > MENU_SILENCE_REPEAT {
                        self.wait_secs = MENU_SILENCE_INITIAL;
                    }
                    self.wait_secs -= dt;
                    if self.wait_secs <= 0.0 {
                        self.start_piece_now(want_piece, false);
                    }
                }
                return 0.0;
            }
            SchedState::Playing => {
                // Place or Tune box changed: smoothly fade out current piece before switching.
                if want_piece != self.active_piece || (self.from_box && !want_from_box) {
                    self.state = SchedState::FadingOut;
                    self.pending_piece = if want_from_box || want_piece != self.active_piece {
                        Some(want_piece)
                    } else {
                        None
                    };
                }
                self.fade = (self.fade + dt / FADE_IN_SECS).min(1.0);
                let total = piece_duration(self.active_piece);
                if self.elapsed >= (total - FADE_OUT_SECS).max(0.5) {
                    self.state = SchedState::FadingOut;
                    self.pending_piece = want_from_box.then_some(want_piece);
                }
            }
            SchedState::FadingOut => {
                // Keep target up to date if the player switches places again mid-fade.
                if want_from_box {
                    self.pending_piece = Some(want_piece);
                } else if self.pending_piece.is_some() {
                    self.pending_piece = Some(mood.piece_index());
                }
                self.fade = (self.fade - dt / FADE_OUT_SECS).max(0.0);
                if self.fade <= 0.0 {
                    self.clear_voices();
                    if let Some(next_p) = self.pending_piece.take() {
                        if want_from_box || next_p != self.active_piece {
                            self.start_piece_now(next_p, want_from_box);
                        } else {
                            self.state = SchedState::Idle;
                            self.from_box = false;
                            self.wait_secs = self.next_silence(mood, rng);
                        }
                    } else {
                        self.state = SchedState::Idle;
                        self.from_box = false;
                        self.wait_secs = self.next_silence(mood, rng);
                    }
                    return 0.0;
                }
            }
        }

        self.trigger_due_notes();
        self.elapsed += dt;

        let mut sum = 0.0f32;
        for v in &mut self.voices {
            if v.active {
                sum += v.sample(dt);
            }
        }
        let env = smooth(self.fade);
        let gain = if self.from_box { self.box_gain } else { 1.0 };
        sum * env * gain
    }

    fn trigger_due_notes(&mut self) {
        let def = &DEFS[self.active_piece];
        let sec_per_beat = 60.0 / def.bpm;
        let phrase_secs = def.beats_per_phrase * sec_per_beat;

        while self.phrase_idx < def.order.len() {
            let p_start = self.phrase_idx as f32 * phrase_secs;
            if self.elapsed < p_start {
                break;
            }
            let pid = def.order[self.phrase_idx];
            if pid == 255 {
                if self.elapsed >= p_start + phrase_secs {
                    self.phrase_idx += 1;
                    self.step_idx = 0;
                    self.phrase_pad_fired = false;
                    continue;
                }
                break;
            }
            let phrase = &def.phrases[pid as usize];
            if !self.phrase_pad_fired {
                self.phrase_pad_fired = true;
                let pad_dur = phrase_secs * 1.15;
                for &m in &phrase.pad {
                    self.spawn_voice(Instrument::Pad, m, pad_dur, phrase.pad_vel);
                }
            }
            while self.step_idx < phrase.steps.len() {
                let st = phrase.steps[self.step_idx];
                let note_t = p_start + (st.half_beat as f32 * 0.5) * sec_per_beat;
                if self.elapsed >= note_t {
                    self.spawn_voice(st.inst, st.midi, st.dur_beats * sec_per_beat, st.vel);
                    self.step_idx += 1;
                } else {
                    break;
                }
            }
            if self.elapsed >= p_start + phrase_secs && self.step_idx >= phrase.steps.len() {
                self.phrase_idx += 1;
                self.step_idx = 0;
                self.phrase_pad_fired = false;
            } else {
                break;
            }
        }
    }
}
