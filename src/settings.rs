//! Graphics and camera settings, presets, CLI parsing, and disk round-trip.

use crate::coarse::ViewDistance;
use std::path::Path;

pub const FOV_MIN: u8 = 60;
pub const FOV_MAX: u8 = 100;
pub const FOV_STEP: u8 = 5;
pub const FOV_DEFAULT: u8 = 70;
pub const VOL_STEP: u8 = 10;
pub const MASTER_VOL_DEFAULT: u8 = 80;
pub const MUSIC_VOL_DEFAULT: u8 = 70;
pub const AMBIENCE_VOL_DEFAULT: u8 = 70;
pub const SFX_VOL_DEFAULT: u8 = 80;

const SETTINGS_FILE: &str = "hexorb_settings.txt";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ShadowQuality {
    Off,
    Low,
    #[default]
    High,
}

impl ShadowQuality {
    pub const ALL: [ShadowQuality; 3] = [ShadowQuality::Off, ShadowQuality::Low, ShadowQuality::High];

    pub fn name(self) -> &'static str {
        match self {
            ShadowQuality::Off => "Off",
            ShadowQuality::Low => "Low",
            ShadowQuality::High => "High",
        }
    }

    pub fn by_name(s: &str) -> Option<ShadowQuality> {
        Self::ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s))
    }

    pub fn next(self) -> Self {
        match self {
            ShadowQuality::Off => ShadowQuality::Low,
            ShadowQuality::Low => ShadowQuality::High,
            ShadowQuality::High => ShadowQuality::Off,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            ShadowQuality::Off => ShadowQuality::High,
            ShadowQuality::Low => ShadowQuality::Off,
            ShadowQuality::High => ShadowQuality::Low,
        }
    }

    pub fn resolution(self) -> u32 {
        match self {
            ShadowQuality::Off => 0,
            ShadowQuality::Low => 1024,
            ShadowQuality::High => 2048,
        }
    }

    pub fn index(self) -> usize {
        match self {
            ShadowQuality::Off => 0,
            ShadowQuality::Low => 1,
            ShadowQuality::High => 2,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WaterQuality {
    Simple,
    #[default]
    Full,
}

impl WaterQuality {
    pub const ALL: [WaterQuality; 2] = [WaterQuality::Simple, WaterQuality::Full];

    pub fn name(self) -> &'static str {
        match self {
            WaterQuality::Simple => "Simple",
            WaterQuality::Full => "Full",
        }
    }

    pub fn by_name(s: &str) -> Option<WaterQuality> {
        Self::ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s))
    }

    pub fn toggle(self) -> Self {
        match self {
            WaterQuality::Simple => WaterQuality::Full,
            WaterQuality::Full => WaterQuality::Simple,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AtmosphereQuality {
    Simple,
    #[default]
    Full,
}

impl AtmosphereQuality {
    pub const ALL: [AtmosphereQuality; 2] = [AtmosphereQuality::Simple, AtmosphereQuality::Full];

    pub fn name(self) -> &'static str {
        match self {
            AtmosphereQuality::Simple => "Simple",
            AtmosphereQuality::Full => "Full",
        }
    }

    pub fn by_name(s: &str) -> Option<AtmosphereQuality> {
        Self::ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s))
    }

    pub fn toggle(self) -> Self {
        match self {
            AtmosphereQuality::Simple => AtmosphereQuality::Full,
            AtmosphereQuality::Full => AtmosphereQuality::Simple,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ParticleAmount {
    Off,
    Low,
    #[default]
    Full,
}

impl ParticleAmount {
    pub const ALL: [ParticleAmount; 3] = [ParticleAmount::Off, ParticleAmount::Low, ParticleAmount::Full];

    pub fn name(self) -> &'static str {
        match self {
            ParticleAmount::Off => "Off",
            ParticleAmount::Low => "Low",
            ParticleAmount::Full => "Full",
        }
    }

    pub fn by_name(s: &str) -> Option<ParticleAmount> {
        Self::ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s))
    }

    pub fn next(self) -> Self {
        match self {
            ParticleAmount::Off => ParticleAmount::Low,
            ParticleAmount::Low => ParticleAmount::Full,
            ParticleAmount::Full => ParticleAmount::Off,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            ParticleAmount::Off => ParticleAmount::Full,
            ParticleAmount::Low => ParticleAmount::Off,
            ParticleAmount::Full => ParticleAmount::Low,
        }
    }

    pub fn budget(self) -> usize {
        match self {
            ParticleAmount::Off => 0,
            ParticleAmount::Low => 512,
            ParticleAmount::Full => 2048,
        }
    }

    pub fn scale(self) -> f32 {
        match self {
            ParticleAmount::Off => 0.0,
            ParticleAmount::Low => 0.45,
            ParticleAmount::Full => 1.0,
        }
    }

    pub fn index(self) -> usize {
        match self {
            ParticleAmount::Off => 0,
            ParticleAmount::Low => 1,
            ParticleAmount::Full => 2,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    Default,
    Fast,
    Custom,
}

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Preset::Default => "Default",
            Preset::Fast => "Fast",
            Preset::Custom => "Custom",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GraphicsSettings {
    pub view_distance: ViewDistance,
    pub shadows: ShadowQuality,
    pub water: WaterQuality,
    pub atmosphere: AtmosphereQuality,
    pub clouds: bool,
    pub particles: ParticleAmount,
    pub view_bob: bool,
    pub fov_deg: u8,
    pub master_vol: u8,
    pub music_vol: u8,
    pub ambience_vol: u8,
    pub sfx_vol: u8,
    /// the first-day tutorial panel
    pub tutorial: bool,
    /// one-time hints for new things
    pub hints: bool,
    /// every guide book page open, found or not
    pub all_pages: bool,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            view_distance: ViewDistance::default(),
            shadows: ShadowQuality::Low,
            water: WaterQuality::Full,
            atmosphere: AtmosphereQuality::Full,
            clouds: true,
            particles: ParticleAmount::Full,
            view_bob: true,
            fov_deg: FOV_DEFAULT,
            master_vol: MASTER_VOL_DEFAULT,
            music_vol: MUSIC_VOL_DEFAULT,
            ambience_vol: AMBIENCE_VOL_DEFAULT,
            sfx_vol: SFX_VOL_DEFAULT,
            tutorial: true,
            hints: true,
            all_pages: false,
        }
    }
}

impl GraphicsSettings {
    /// Restores pre-shader frame times by turning off shadow maps, full water,
    /// volumetric clouds and particles.
    pub fn fast() -> Self {
        Self {
            view_distance: ViewDistance::default(),
            shadows: ShadowQuality::Off,
            water: WaterQuality::Simple,
            atmosphere: AtmosphereQuality::Simple,
            clouds: false,
            particles: ParticleAmount::Off,
            ..Self::default()
        }
    }

    pub fn preset(&self) -> Preset {
        let def = Self::default();
        if self.shadows == def.shadows
            && self.water == def.water
            && self.atmosphere == def.atmosphere
            && self.clouds == def.clouds
            && self.particles == def.particles
        {
            return Preset::Default;
        }
        let fast = Self::fast();
        if self.shadows == fast.shadows
            && self.water == fast.water
            && self.atmosphere == fast.atmosphere
            && self.clouds == fast.clouds
            && self.particles == fast.particles
        {
            return Preset::Fast;
        }
        Preset::Custom
    }

    pub fn toggle_preset(&mut self) {
        let keep_view = self.view_distance;
        let keep_bob = self.view_bob;
        let keep_fov = self.fov_deg;
        let vols = (self.master_vol, self.music_vol, self.ambience_vol, self.sfx_vol);
        let guide = (self.tutorial, self.hints, self.all_pages);
        *self = match self.preset() {
            Preset::Fast => Self::default(),
            Preset::Default | Preset::Custom => Self::fast(),
        };
        self.view_distance = keep_view;
        self.view_bob = keep_bob;
        self.fov_deg = keep_fov;
        (self.master_vol, self.music_vol, self.ambience_vol, self.sfx_vol) = vols;
        (self.tutorial, self.hints, self.all_pages) = guide;
    }

    pub fn volumes(&self) -> crate::sound::Volumes {
        crate::sound::Volumes::from_pct(self.master_vol, self.music_vol, self.ambience_vol, self.sfx_vol)
    }

    pub fn step_vol(v: &mut u8, dir: i32) {
        let next = (*v as i32 + dir * VOL_STEP as i32).clamp(0, 100);
        *v = next as u8;
    }

    pub fn clamp_fov(deg: u8) -> u8 {
        deg.clamp(FOV_MIN, FOV_MAX)
    }

    pub fn step_fov(&mut self, dir: i32) {
        let next = (self.fov_deg as i32 + dir * FOV_STEP as i32).clamp(FOV_MIN as i32, FOV_MAX as i32);
        self.fov_deg = next as u8;
    }

    pub fn fov_fraction(&self) -> f32 {
        (self.fov_deg.saturating_sub(FOV_MIN)) as f32 / (FOV_MAX - FOV_MIN) as f32
    }

    pub fn to_text(self) -> String {
        format!(
            "view_distance={}\nshadows={}\nwater={}\natmosphere={}\nclouds={}\nparticles={}\nview_bob={}\nfov={}\nmaster_volume={}\nmusic_volume={}\nambience_volume={}\neffects_volume={}\ntutorial={}\nhints={}\nall_pages={}\n",
            self.view_distance.name(),
            self.shadows.name(),
            self.water.name(),
            self.atmosphere.name(),
            on_off(self.clouds),
            self.particles.name(),
            on_off(self.view_bob),
            self.fov_deg,
            self.master_vol,
            self.music_vol,
            self.ambience_vol,
            self.sfx_vol,
            on_off(self.tutorial),
            on_off(self.hints),
            on_off(self.all_pages),
        )
    }

    pub fn from_text(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "view_distance" => {
                    if let Some(d) = ViewDistance::by_name(v) {
                        s.view_distance = d;
                    }
                }
                "shadows" => {
                    if let Some(q) = ShadowQuality::by_name(v) {
                        s.shadows = q;
                    }
                }
                "water" => {
                    if let Some(w) = WaterQuality::by_name(v) {
                        s.water = w;
                    }
                }
                "atmosphere" => {
                    if let Some(a) = AtmosphereQuality::by_name(v) {
                        s.atmosphere = a;
                    }
                }
                "clouds" => {
                    if let Some(b) = parse_bool(v) {
                        s.clouds = b;
                    }
                }
                "particles" => {
                    if let Some(p) = ParticleAmount::by_name(v) {
                        s.particles = p;
                    }
                }
                "view_bob" => {
                    if let Some(b) = parse_bool(v) {
                        s.view_bob = b;
                    }
                }
                "fov" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.fov_deg = Self::clamp_fov(n);
                    }
                }
                "master_volume" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.master_vol = n.min(100);
                    }
                }
                "music_volume" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.music_vol = n.min(100);
                    }
                }
                "ambience_volume" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.ambience_vol = n.min(100);
                    }
                }
                "effects_volume" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.sfx_vol = n.min(100);
                    }
                }
                "tutorial" => s.tutorial = parse_bool(v).unwrap_or(s.tutorial),
                "hints" => s.hints = parse_bool(v).unwrap_or(s.hints),
                "all_pages" => s.all_pages = parse_bool(v).unwrap_or(s.all_pages),
                _ => {}
            }
        }
        s
    }

    pub fn load_default() -> Self {
        std::fs::read_to_string(Path::new(SETTINGS_FILE))
            .map(|t| Self::from_text(&t))
            .unwrap_or_default()
    }

    pub fn save_default(&self) {
        let _ = std::fs::write(Path::new(SETTINGS_FILE), self.to_text());
    }
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

pub fn parse_bool(s: &str) -> Option<bool> {
    if s.eq_ignore_ascii_case("on") || s.eq_ignore_ascii_case("true") || s == "1" {
        Some(true)
    } else if s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("false") || s == "0" {
        Some(false)
    } else {
        None
    }
}

/// Ordered rows shown on the settings panel (shared by main menu and in-game V overlay).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingRow {
    Preset,
    ViewDistance,
    Shadows,
    Water,
    Atmosphere,
    Clouds,
    Particles,
    ViewBob,
    Fov,
    MasterVol,
    MusicVol,
    AmbienceVol,
    SfxVol,
    Tutorial,
    Hints,
    AllPages,
}

impl SettingRow {
    pub const ALL: [SettingRow; 16] = [
        SettingRow::Preset,
        SettingRow::ViewDistance,
        SettingRow::Shadows,
        SettingRow::Water,
        SettingRow::Atmosphere,
        SettingRow::Clouds,
        SettingRow::Particles,
        SettingRow::ViewBob,
        SettingRow::Fov,
        SettingRow::MasterVol,
        SettingRow::MusicVol,
        SettingRow::AmbienceVol,
        SettingRow::SfxVol,
        SettingRow::Tutorial,
        SettingRow::Hints,
        SettingRow::AllPages,
    ];

    pub fn is_slider(self) -> bool {
        matches!(self, SettingRow::Fov | SettingRow::MasterVol | SettingRow::MusicVol | SettingRow::AmbienceVol | SettingRow::SfxVol)
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingRow::Preset => "Preset",
            SettingRow::ViewDistance => "View",
            SettingRow::Shadows => "Shadows",
            SettingRow::Water => "Water",
            SettingRow::Atmosphere => "Atmosphere",
            SettingRow::Clouds => "Clouds",
            SettingRow::Particles => "Particles",
            SettingRow::ViewBob => "Bob",
            SettingRow::Fov => "FOV",
            SettingRow::MasterVol => "Master",
            SettingRow::MusicVol => "Music",
            SettingRow::AmbienceVol => "Ambience",
            SettingRow::SfxVol => "Effects",
            SettingRow::Tutorial => "Tutorial",
            SettingRow::Hints => "Hints",
            SettingRow::AllPages => "Guide",
        }
    }

    pub fn value_text(self, s: &GraphicsSettings) -> String {
        match self {
            SettingRow::Preset => s.preset().name().into(),
            SettingRow::ViewDistance => s.view_distance.name().into(),
            SettingRow::Shadows => s.shadows.name().into(),
            SettingRow::Water => s.water.name().into(),
            SettingRow::Atmosphere => s.atmosphere.name().into(),
            SettingRow::Clouds => if s.clouds { "On" } else { "Off" }.into(),
            SettingRow::Particles => s.particles.name().into(),
            SettingRow::ViewBob => if s.view_bob { "On" } else { "Off" }.into(),
            SettingRow::Fov => format!("{}", s.fov_deg),
            SettingRow::MasterVol => format!("{}%", s.master_vol),
            SettingRow::MusicVol => format!("{}%", s.music_vol),
            SettingRow::AmbienceVol => format!("{}%", s.ambience_vol),
            SettingRow::SfxVol => format!("{}%", s.sfx_vol),
            SettingRow::Tutorial => if s.tutorial { "On" } else { "Off" }.into(),
            SettingRow::Hints => if s.hints { "On" } else { "Off" }.into(),
            SettingRow::AllPages => if s.all_pages { "All" } else { "Found" }.into(),
        }
    }

    /// Bar fill in 0..=1 so each setting can be read at a glance without long text.
    pub fn bar_fraction(self, s: &GraphicsSettings) -> f32 {
        match self {
            SettingRow::Preset => match s.preset() {
                Preset::Fast => 0.33,
                Preset::Custom => 0.66,
                Preset::Default => 1.0,
            },
            SettingRow::ViewDistance => match s.view_distance {
                ViewDistance::Near => 0.25,
                ViewDistance::Medium => 0.50,
                ViewDistance::Far => 0.75,
                ViewDistance::Horizon => 1.0,
            },
            SettingRow::Shadows => s.shadows.index() as f32 / 2.0,
            SettingRow::Water => if s.water == WaterQuality::Full { 1.0 } else { 0.35 },
            SettingRow::Atmosphere => if s.atmosphere == AtmosphereQuality::Full { 1.0 } else { 0.35 },
            SettingRow::Clouds => if s.clouds { 1.0 } else { 0.0 },
            SettingRow::Particles => s.particles.index() as f32 / 2.0,
            SettingRow::ViewBob => if s.view_bob { 1.0 } else { 0.0 },
            SettingRow::Fov => s.fov_fraction(),
            SettingRow::MasterVol => s.master_vol as f32 * 0.01,
            SettingRow::MusicVol => s.music_vol as f32 * 0.01,
            SettingRow::AmbienceVol => s.ambience_vol as f32 * 0.01,
            SettingRow::SfxVol => s.sfx_vol as f32 * 0.01,
            SettingRow::Tutorial => if s.tutorial { 1.0 } else { 0.0 },
            SettingRow::Hints => if s.hints { 1.0 } else { 0.0 },
            SettingRow::AllPages => if s.all_pages { 1.0 } else { 0.35 },
        }
    }

    pub fn step(self, s: &mut GraphicsSettings, dir: i32) {
        let forward = dir >= 0;
        let d = if forward { 1 } else { -1 };
        match self {
            SettingRow::Preset => s.toggle_preset(),
            SettingRow::ViewDistance => s.view_distance = if forward { s.view_distance.next() } else { s.view_distance.prev() },
            SettingRow::Shadows => s.shadows = if forward { s.shadows.next() } else { s.shadows.prev() },
            SettingRow::Water => s.water = s.water.toggle(),
            SettingRow::Atmosphere => s.atmosphere = s.atmosphere.toggle(),
            SettingRow::Clouds => s.clouds = !s.clouds,
            SettingRow::Particles => s.particles = if forward { s.particles.next() } else { s.particles.prev() },
            SettingRow::ViewBob => s.view_bob = !s.view_bob,
            SettingRow::Fov => s.step_fov(d),
            SettingRow::MasterVol => GraphicsSettings::step_vol(&mut s.master_vol, d),
            SettingRow::MusicVol => GraphicsSettings::step_vol(&mut s.music_vol, d),
            SettingRow::AmbienceVol => GraphicsSettings::step_vol(&mut s.ambience_vol, d),
            SettingRow::SfxVol => GraphicsSettings::step_vol(&mut s.sfx_vol, d),
            SettingRow::Tutorial => s.tutorial = !s.tutorial,
            SettingRow::Hints => s.hints = !s.hints,
            SettingRow::AllPages => s.all_pages = !s.all_pages,
        }
    }

    /// Set a row directly from a click fraction `0..=1` along its slider bar.
    pub fn set_fraction(self, s: &mut GraphicsSettings, frac: f32) {
        let f = frac.clamp(0.0, 1.0);
        let snap_vol = || ((f * 100.0 / VOL_STEP as f32).round() as u8 * VOL_STEP).min(100);
        match self {
            SettingRow::Fov => {
                let raw = FOV_MIN as f32 + f * (FOV_MAX - FOV_MIN) as f32;
                let snapped = ((raw / FOV_STEP as f32).round() as u8) * FOV_STEP;
                s.fov_deg = GraphicsSettings::clamp_fov(snapped);
            }
            SettingRow::MasterVol => s.master_vol = snap_vol(),
            SettingRow::MusicVol => s.music_vol = snap_vol(),
            SettingRow::AmbienceVol => s.ambience_vol = snap_vol(),
            SettingRow::SfxVol => s.sfx_vol = snap_vol(),
            _ => self.step(s, 1),
        }
    }
}

/// Apply a mouse click at `x` inside `rect` to setting `row`.
pub fn click_row(rect: [f32; 4], row: SettingRow, settings: &mut GraphicsSettings, x: f32) {
    let [l, _, r, _] = rect;
    if row.is_slider() {
        let frac = (x - l) / (r - l).max(1.0);
        let bar_frac = ((frac - 0.34) / 0.38).clamp(0.0, 1.0);
        row.set_fraction(settings, bar_frac);
    } else {
        row.step(settings, 1);
    }
}

/// Draw one compact settings row with label on left, bar in middle, short value on right.
pub fn draw_row(hud: &mut crate::text::Hud, rect: [f32; 4], row: SettingRow, settings: &GraphicsSettings, selected: bool) {
    let [l, t, r, b] = rect;
    let s = hud.scale;
    let fill = if selected { [0.22, 0.31, 0.47, 0.96] } else { [0.14, 0.19, 0.29, 0.92] };
    hud.rect(l, t, r, b, fill);
    if selected {
        let bd = 2.0 * s;
        let c = [1.0, 0.9, 0.5, 0.9];
        hud.rect(l - bd, t - bd, r + bd, t, c);
        hud.rect(l - bd, b, r + bd, b + bd, c);
        hud.rect(l - bd, t, l, b, c);
        hud.rect(r, t, r + bd, b, c);
    }
    let w = r - l;
    let h = b - t;
    let label = row.label();
    let val = row.value_text(settings);
    let lw = (w * 0.34).max(70.0 * s);
    let vw = (w * 0.28).max(56.0 * s);
    let lpx = crate::text::Hud::fit_px(label, 1.75 * s, lw - 10.0 * s);
    hud.text(l + 8.0 * s, t + (h - 7.0 * lpx) * 0.5, label, lpx, [0.92, 0.95, 1.0, 1.0]);

    // Visual indicator bar in the middle band.
    let bl = l + lw;
    let br = (r - vw - 6.0 * s).max(bl + 16.0 * s);
    let bh = (h * 0.34).clamp(5.0 * s, 10.0 * s);
    let bt = t + (h - bh) * 0.5;
    hud.rect(bl, bt, br, bt + bh, [0.06, 0.09, 0.14, 0.95]);
    let frac = row.bar_fraction(settings).clamp(0.0, 1.0);
    if frac > 0.01 {
        let col = if row == SettingRow::Preset && settings.preset() == Preset::Fast {
            [0.95, 0.72, 0.28, 1.0]
        } else {
            [0.38, 0.78, 0.96, 1.0]
        };
        hud.rect(bl, bt, bl + (br - bl) * frac, bt + bh, col);
    }

    let vpx = crate::text::Hud::fit_px(&val, 1.75 * s, vw - 8.0 * s);
    let vtw = crate::text::Hud::text_width(&val, vpx);
    hud.text(r - vtw - 8.0 * s, t + (h - 7.0 * vpx) * 0.5, &val, vpx, [1.0, 0.92, 0.65, 1.0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_presets() {
        let mut s = GraphicsSettings {
            view_distance: ViewDistance::Far,
            shadows: ShadowQuality::High,
            water: WaterQuality::Simple,
            atmosphere: AtmosphereQuality::Simple,
            clouds: false,
            particles: ParticleAmount::Low,
            view_bob: false,
            fov_deg: 85,
            master_vol: 60,
            music_vol: 40,
            ambience_vol: 90,
            sfx_vol: 50,
            tutorial: false,
            hints: true,
            all_pages: true,
        };
        assert_eq!(s.preset(), Preset::Custom);
        let text = s.to_text();
        assert_eq!(GraphicsSettings::from_text(&text), s);

        let fast = GraphicsSettings::fast();
        assert_eq!(fast.preset(), Preset::Fast);
        assert_eq!(GraphicsSettings::from_text(&fast.to_text()), fast);

        let def = GraphicsSettings::default();
        assert_eq!(def.preset(), Preset::Default);
        assert_eq!(GraphicsSettings::from_text(&def.to_text()), def);

        // Toggle preset switches between Default and Fast while preserving view/bob/fov.
        s.toggle_preset();
        assert_eq!(s.preset(), Preset::Fast);
        assert_eq!((s.view_distance, s.view_bob, s.fov_deg), (ViewDistance::Far, false, 85));
        assert_eq!((s.tutorial, s.hints, s.all_pages), (false, true, true), "a preset keeps the guide settings");
        s.toggle_preset();
        assert_eq!(s.preset(), Preset::Default);
        assert_eq!((s.view_distance, s.view_bob, s.fov_deg), (ViewDistance::Far, false, 85));
    }

    #[test]
    fn settings_from_text_handles_bad_and_unknown_values() {
        let raw = "unknown=123\nshadows=ultra\nfov=250\nclouds=bogus\nwater=simple\nparticles=off\nview_bob=off\nmaster_volume=250\nmusic_volume=30\nambience_volume=bad\neffects_volume=0\n";
        let s = GraphicsSettings::from_text(raw);
        assert_eq!(s.shadows, GraphicsSettings::default().shadows);
        assert_eq!(s.fov_deg, FOV_MAX);
        assert_eq!(s.clouds, GraphicsSettings::default().clouds);
        assert_eq!(s.water, WaterQuality::Simple);
        assert_eq!(s.particles, ParticleAmount::Off);
        assert!(!s.view_bob);
        assert!(s.tutorial && s.hints && !s.all_pages, "an old settings file gets the tutorial and hints");
        assert_eq!((s.master_vol, s.music_vol, s.ambience_vol, s.sfx_vol), (100, 30, AMBIENCE_VOL_DEFAULT, 0));
    }

    #[test]
    fn settings_rows_cycle_and_clamp() {
        let mut s = GraphicsSettings::default();
        for row in SettingRow::ALL {
            let before = row.value_text(&s);
            row.step(&mut s, 1);
            let after = row.value_text(&s);
            assert_ne!(before, after, "row {row:?} did not change on step");
        }
        s.fov_deg = FOV_MIN;
        s.step_fov(-1);
        assert_eq!(s.fov_deg, FOV_MIN);
        s.fov_deg = FOV_MAX;
        s.step_fov(1);
        assert_eq!(s.fov_deg, FOV_MAX);
    }
}
