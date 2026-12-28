//! The world screens: the list of saved worlds, a new world, renaming and
//! deleting one.

use super::*;
use crate::game::{delete_place, list_worlds, rename_place, Place};
use crate::planet::SIZES;

/// Rows of the world list shown at once.
const ROWS: usize = 5;
/// Longest seed text.
const SEED_MAX: usize = 20;

/// What the world screens are showing and editing.
#[derive(Default)]
pub struct WorldsMenu {
    pub rules: crate::game::rules::Rules,
    pub page: crate::game::rules::Page,
    pub pending: Option<crate::game::rules::Rules>,
    pub list: Vec<Place>,
    pub picked: usize,
    /// first row shown
    top: usize,
    pub new_name: String,
    pub seed: String,
    /// index into `SIZES`
    pub size: usize,
    pub default_creative: bool,
    creative: bool,
}

/// How long ago `then` was, at `now` (both seconds since 1970), in a few letters.
pub fn ago(now: u64, then: u64) -> String {
    let s = now.saturating_sub(then);
    match s {
        _ if then == 0 => "long ago".into(),
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86_400 => format!("{} h ago", s / 3600),
        86_400..1_209_600 => format!("{} d ago", s / 86_400),
        _ => format!("{} wk ago", s / 604_800),
    }
}

/// The seed a new world gets from the seed field: the number typed, the
/// text turned into a number, or a random one when blank.
pub fn seed_from(text: &str) -> u64 {
    use std::hash::{BuildHasher, Hash, Hasher};
    let text = text.trim();
    if let Ok(n) = text.parse() {
        return n;
    }
    let mut h = if text.is_empty() { std::collections::hash_map::RandomState::new().build_hasher() } else { std::hash::DefaultHasher::new() };
    text.hash(&mut h);
    h.finish()
}

/// A small planet picture whose size grows with the planet's.
fn planet_icon(hud: &mut Hud, cx: f32, cy: f32, size: usize, unit: f32) {
    let r = unit * (4.0 + 3.0 * size as f32);
    hud.hex(cx, cy, r + unit, [0.05, 0.08, 0.12, 1.0]);
    hud.hex(cx, cy, r, [0.25, 0.55, 0.85, 1.0]);
    hud.hex(cx - r * 0.25, cy - r * 0.2, r * 0.45, [0.35, 0.65, 0.3, 1.0]);
}

fn size_index(p: &Place) -> usize {
    SIZES.iter().position(|s| s.freq == p.about.freq).unwrap_or(1)
}

impl Menu {
    pub(super) fn open_worlds(&mut self) {
        self.info("");
        self.worlds.list = list_worlds();
        self.worlds.picked = self.worlds.picked.min(self.worlds.list.len().saturating_sub(1));
        self.worlds.top = self.worlds.top.min(self.worlds.picked).max((self.worlds.picked + 1).saturating_sub(ROWS));
        self.screen = Screen::Worlds;
        self.sel = 0;
        self.focus = Field::None;
    }

    pub(super) fn scroll_worlds(&mut self, delta: f32) {
        let max_top = self.worlds.list.len().saturating_sub(ROWS);
        if max_top == 0 {
            return;
        }
        if delta < 0.0 {
            self.worlds.top = (self.worlds.top + 1).min(max_top);
        } else if delta > 0.0 {
            self.worlds.top = self.worlds.top.saturating_sub(1);
        }
        self.worlds.picked = self.worlds.picked.clamp(self.worlds.top, (self.worlds.top + ROWS - 1).min(self.worlds.list.len() - 1));
    }

    fn open_create(&mut self) {
        self.worlds.rules=Default::default();
        self.worlds.page=Default::default();
        self.info("");
        self.worlds.new_name = format!("Planet {}", self.worlds.list.len() + 1);
        self.worlds.seed.clear();
        self.worlds.size = 1;
        self.worlds.creative = self.worlds.default_creative;
        self.screen = Screen::Create;
        self.sel = 0;
        self.focus = Field::WorldName;
    }

    fn picked(&self) -> Option<&Place> {
        self.worlds.list.get(self.worlds.picked)
    }

    fn name_taken(&self, name: &str, except: Option<&Place>) -> bool {
        self.worlds.list.iter().any(|p| p.about.name.eq_ignore_ascii_case(name) && except.is_none_or(|e| e.dir != p.dir))
    }

    /// A press of one of the world screens' buttons.
    pub(super) fn activate_world(&mut self, b: Btn) -> MenuAction {
        match b {
            Btn::World(i) => {
                self.worlds.picked = i;
            }
            Btn::WorldsPrev => {
                self.worlds.top = self.worlds.top.saturating_sub(ROWS);
                if !self.worlds.list.is_empty() {
                    self.worlds.picked = self.worlds.picked.clamp(self.worlds.top, (self.worlds.top + ROWS - 1).min(self.worlds.list.len() - 1));
                }
            }
            Btn::WorldsNext => {
                let max_top = self.worlds.list.len().saturating_sub(ROWS);
                self.worlds.top = (self.worlds.top + ROWS).min(max_top);
                if !self.worlds.list.is_empty() {
                    self.worlds.picked = self.worlds.picked.clamp(self.worlds.top, (self.worlds.top + ROWS - 1).min(self.worlds.list.len() - 1));
                }
            }
            Btn::Play => return self.picked().cloned().map_or(MenuAction::None, MenuAction::Play),
            Btn::NewWorld => self.open_create(),
            Btn::Rename => match self.picked() {
                Some(p) if p.old_file.is_some() => self.error("Play it first"),
                Some(p) => {
                    self.worlds.new_name = p.about.name.clone();
                    self.screen = Screen::Rename;
                    self.focus = Field::WorldName;
                    self.sel = 0;
                }
                None => {}
            },
            Btn::Delete if self.picked().is_some() => {
                self.screen = Screen::Delete;
                self.sel = 1;
            }
            Btn::ConfirmDelete => {
                if let Some(p) = self.picked().cloned()
                    && let Err(e) = delete_place(&p)
                {
                    eprintln!("Delete failed: {e}");
                    self.error("Delete failed");
                }
                self.open_worlds();
            }
            Btn::Mode => self.worlds.creative = !self.worlds.creative,
            Btn::Rules => { self.focus=Field::None; self.worlds.page.open=true; }
            Btn::Size => self.worlds.size = (self.worlds.size + 1) % SIZES.len(),
            Btn::CreateGo => return self.create_world(),
            Btn::RenameGo => self.rename_world(),
            Btn::WorldNameField => self.focus = Field::WorldName,
            Btn::SeedField => self.focus = Field::Seed,
            _ => {}
        }
        MenuAction::None
    }

    fn create_world(&mut self) -> MenuAction {
        let name = crate::world::clean_world_name(&self.worlds.new_name);
        if name.is_empty() {
            self.error("Name required");
            return MenuAction::None;
        }
        if self.name_taken(&name, None) {
            self.error("Name taken");
            return MenuAction::None;
        }
        let size = SIZES.get(self.worlds.size).copied().unwrap_or(crate::planet::PlanetSize::STANDARD);
        self.worlds.pending=Some(self.worlds.rules);
        MenuAction::Play(Place::create(&name, size, seed_from(&self.worlds.seed)).with_mode(self.worlds.creative))
    }

    fn rename_world(&mut self) {
        let name = crate::world::clean_world_name(&self.worlds.new_name);
        let Some(p) = self.picked().cloned() else { return };
        if name.is_empty() {
            return self.error("Name required");
        }
        if self.name_taken(&name, Some(&p)) {
            return self.error("Name taken");
        }
        if let Err(e) = rename_place(&p, &name) {
            eprintln!("Rename failed: {e}");
            self.error("Rename failed");
        }
        self.open_worlds();
    }

    pub(super) fn draw_worlds_screen(&mut self, hud: &mut Hud, x0: f32, mut y: f32, bw: f32, bh: f32) {
        let s = hud.scale;
        let px = 2.0 * s;
        let n = self.worlds.list.len();
        if n == 0 {
            y += hud.text_wrapped_centered([hud.w * 0.5, y], "No worlds yet", px * 0.8, bw, 9.0 * px * 0.8, [0.7, 0.7, 0.75, 1.0]);
            y += 6.0 * s;
        }
        let picked = self.worlds.picked;
        let max_top = n.saturating_sub(ROWS);
        self.worlds.top = self.worlds.top.min(max_top);
        let now = crate::world::now_secs();
        let row_h = bh * 1.2;
        for i in (self.worlds.top..n).take(ROWS) {
            let r = [x0, y, x0 + bw, y + row_h];
            let hovered = self.buttons.len() == self.sel;
            self.buttons.push((r, Btn::World(i)));
            let p = &self.worlds.list[i];
            let fill = if i == picked {
                [0.24, 0.36, 0.54, 0.96]
            } else if hovered {
                [0.16, 0.21, 0.32, 0.94]
            } else {
                [0.1, 0.12, 0.18, 0.9]
            };
            hud.rect(r[0], r[1], r[2], r[3], fill);
            planet_icon(hud, x0 + row_h * 0.5, y + row_h * 0.5, size_index(p), s);
            let x = x0 + row_h + 6.0 * s;
            let mid = y + row_h * 0.5;
            let (offsets, color) = if p.about.mode == crate::world::CREATIVE {
                ([(0., -4.), (-4., 3.), (4., 3.)], [0.35, 0.95, 0.94, 1.])
            } else {
                ([(-3., -2.), (3., -2.), (0., 3.)], [0.98, 0.36, 0.32, 1.])
            };
            for (dx, dy) in offsets {
                hud.hex(x + dx * s, mid + dy * s, 4.2 * s, color);
            }
            let text_x = x + 14.0 * s;
            let detail = format!("{}  {}", p.about.size().name, ago(now, p.about.last_played));
            let dpx = Hud::fit_px(&detail, px * 0.7, bw * 0.42);
            let dw = Hud::text_width(&detail, dpx);
            hud.text(r[2] - dw - 6.0 * s, y + (row_h - 7.0 * dpx) * 0.5, &detail, dpx, [0.75, 0.8, 0.85, 1.0]);
            let npx = Hud::fit_px(&p.about.name, px * 0.85, r[2] - dw - 24.0 * s - text_x);
            hud.text(text_x, y + (row_h - 7.0 * npx) * 0.5, &p.about.name, npx, [1.0; 4]);
            y += row_h + 4.0 * s;
        }
        let half = (bw - 8.0 * s) * 0.5;
        if n > ROWS {
            y += 2.0 * s;
            let nav_h = bh * 0.82;
            self.buttons.push(([x0, y, x0 + half, y + nav_h], Btn::WorldsPrev));
            self.buttons.push(([x0 + half + 8.0 * s, y, x0 + bw, y + nav_h], Btn::WorldsNext));
            y += nav_h + 6.0 * s;
        } else {
            y += 8.0 * s;
        }
        let pairs = [[Btn::Play, Btn::NewWorld], [Btn::Rename, Btn::Delete]];
        for pair in pairs {
            for (j, b) in pair.into_iter().enumerate() {
                let bx = x0 + j as f32 * (half + 8.0 * s);
                self.buttons.push(([bx, y, bx + half, y + bh], b));
            }
            y += bh + 8.0 * s;
        }
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::Back));
    }

    pub(super) fn draw_create_screen(&mut self, hud: &mut Hud, x0: f32, y: f32, bw: f32, bh: f32) {
        let s = hud.scale;
        let r = Self::draw_field(hud, [x0, y, bw, bh], "Name", &self.worlds.new_name, self.focus == Field::WorldName);
        self.buttons.push((r, Btn::WorldNameField));
        let r = Self::draw_field(hud, [x0, r[3] + 10.0 * s, bw, bh], "Seed (blank for random)", &self.worlds.seed, self.focus == Field::Seed);
        self.buttons.push((r, Btn::SeedField));
        let mut y = r[3] + 14.0 * s;
        // drawn here rather than with the other buttons so the picture sits on top
        let row_h = bh * 1.3;
        let r = [x0, y, x0 + bw, y + row_h];
        let hovered = self.buttons.len() == self.sel;
        self.buttons.push((r, Btn::Size));
        let fill = if hovered { [0.25, 0.33, 0.49, 0.96] } else { [0.18, 0.22, 0.34, 0.95] };
        hud.rect(r[0], r[1], r[2], r[3], fill);
        planet_icon(hud, x0 + row_h * 0.5, y + row_h * 0.5, self.worlds.size, s * 0.85);
        let label = format!("Size: {}", SIZES.get(self.worlds.size).map_or("", |z| z.name));
        let lpx = Hud::fit_px(&label, 2.0 * s, bw - 2.0 * row_h);
        hud.text(x0 + (bw - Hud::text_width(&label, lpx)) * 0.5, y + (row_h - 7.0 * lpx) * 0.5, &label, lpx, [1.0; 4]);
        y += row_h + 8.0 * s;
        self.buttons.push(([x0, y, x0 + bw*0.64, y + bh], Btn::Mode));
        self.buttons.push(([x0+bw*0.66, y, x0 + bw, y + bh], Btn::Rules));
        y += bh + 14.0 * s;
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::CreateGo));
        y += bh + 8.0 * s;
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::Back));
    }

    pub(super) fn draw_rename_screen(&mut self, hud: &mut Hud, x0: f32, y: f32, bw: f32, bh: f32) {
        let s = hud.scale;
        let r = Self::draw_field(hud, [x0, y, bw, bh], "Name", &self.worlds.new_name, self.focus == Field::WorldName);
        self.buttons.push((r, Btn::WorldNameField));
        let y = r[3] + 14.0 * s;
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::RenameGo));
        self.buttons.push(([x0, y + bh + 8.0 * s, x0 + bw, y + 2.0 * bh + 8.0 * s], Btn::Back));
    }

    pub(super) fn draw_delete_screen(&mut self, hud: &mut Hud, x0: f32, mut y: f32, bw: f32, bh: f32) {
        let s = hud.scale;
        let name = self.picked().map_or(String::new(), |p| p.about.name.clone());
        let px = Hud::fit_px(&name, 2.4 * s, bw);
        hud.text(x0 + (bw - Hud::text_width(&name, px)) * 0.5, y, &name, px, [1.0, 0.75, 0.65, 1.0]);
        y += 7.0 * px + 18.0 * s;
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::ConfirmDelete));
        self.buttons.push(([x0, y + bh + 8.0 * s, x0 + bw, y + 2.0 * bh + 8.0 * s], Btn::Back));
    }

    /// Label of a world screen button, if `b` is one.
    pub(super) fn world_label(&self, b: Btn) -> Option<String> {
        Some(match b {
            Btn::WorldsPrev => "Prev".into(),
            Btn::WorldsNext => "Next".into(),
            Btn::Play => "Play".into(),
            Btn::NewWorld => "New world".into(),
            Btn::Rename => "Rename".into(),
            Btn::Delete | Btn::ConfirmDelete => "Delete".into(),
            Btn::Mode if self.worlds.creative => "Mode: Creative".into(),
            Btn::Mode => "Mode: Survival".into(),
            Btn::Rules => "Rules".into(),
            Btn::CreateGo => "Create".into(),
            Btn::RenameGo => "Save".into(),
            _ => return None,
        })
    }

    /// Where Escape goes from a world screen.
    pub(super) fn world_back(&mut self) {
        match self.screen {
            Screen::Worlds => self.close_join(),
            _ => self.open_worlds(),
        }
    }

    /// Typed text for a world screen field.
    pub(super) fn world_text(&mut self, t: &str) {
        let (field, max) = match self.focus {
            Field::WorldName => (&mut self.worlds.new_name, crate::world::NAME_MAX),
            Field::Seed => (&mut self.worlds.seed, SEED_MAX),
            _ => return,
        };
        for c in t.chars() {
            let ok = if self.focus == Field::Seed { c.is_ascii_graphic() } else { c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_') };
            if ok && field.len() < max {
                field.push(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::About;

    fn place(dir: std::path::PathBuf, name: &str) -> Place {
        Place { dir, about: About::new(name, 160, 5), old_file: None }
    }

    #[test]
    fn relative_times_are_short() {
        assert_eq!(ago(1000, 990), "just now");
        assert_eq!(ago(10_000, 10_000 - 7200), "2 h ago");
        assert_eq!(ago(10_000_000, 10_000_000 - 3 * 86_400), "3 d ago");
        assert_eq!(ago(10, 0), "long ago");
        assert_eq!(seed_from("42"), 42);
        assert_eq!(seed_from("apple"), seed_from("apple"));
        assert_ne!(seed_from(""), seed_from(""));
    }

    #[test]
    fn creating_a_world_checks_the_name_and_picks_the_size() {
        let mut m = Menu::new("Player".into());
        m.worlds.list = vec![place("worlds/Home".into(), "Home")];
        m.screen = Screen::Worlds;
        m.activate(Btn::NewWorld);
        assert_eq!(m.screen, Screen::Create);
        m.worlds.new_name.clear();
        m.text("home");
        assert!(matches!(m.activate(Btn::CreateGo), MenuAction::None));
        assert_eq!(m.status, "Name taken");
        m.worlds.new_name = "Far".into();
        m.activate(Btn::Size);
        m.activate(Btn::Size);
        m.worlds.seed = "77".into();
        m.activate(Btn::Mode);
        m.activate(Btn::Rules);
        assert!(m.worlds.page.open);
        m.draw(&mut Hud::from_buf(Vec::new(),800.,600.));
        m.click(290.,146.);
        assert!(!m.worlds.rules.on(0));
        m.key(KeyCode::Escape);
        assert!(!m.worlds.page.open);
        match m.activate(Btn::CreateGo) {
            MenuAction::Play(p) => {
                assert_eq!(p.about.mode, crate::world::CREATIVE);
                assert!(!m.worlds.pending.unwrap().on(0));
                assert_eq!((p.about.name.as_str(), p.about.seed, p.about.freq), ("Far", 77, 2560));
            }
            _ => panic!("create did not play"),
        }
    }

    #[test]
    fn renaming_and_deleting_change_the_folder_after_confirming() {
        let base = std::env::temp_dir().join(format!("hexorb-menu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut w = crate::world::World::flat(crate::planet::Grid::new(crate::planet::PlanetSize::by_name("Small").unwrap().spec()), 30);
        let p = place(base.join("Old"), "Old");
        let st = crate::world::SaveState { vitals: Default::default(), player: [0.0; 8], slots: [None; crate::craft::SLOTS], spawn: None, pitch: 0.0, hotbar: 0, look: 0 };
        w.save_folder(&p.dir, &p.about, &st, &[], &[]).unwrap();
        let mut m = Menu::new("Player".into());
        m.worlds.list = vec![p];
        m.screen = Screen::Worlds;
        m.activate(Btn::Rename);
        assert_eq!(m.screen, Screen::Rename);
        m.worlds.new_name = "New".into();
        m.activate(Btn::RenameGo);
        let renamed = Place::at(base.join("New")).unwrap();
        assert_eq!(renamed.about.name, "New");
        assert!(!base.join("Old").exists());
        m.worlds.list = vec![renamed];
        m.activate(Btn::Delete);
        assert_eq!(m.screen, Screen::Delete);
        assert!(base.join("New").exists(), "nothing is deleted before confirming");
        m.activate(Btn::ConfirmDelete);
        assert!(!base.join("New").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn long_world_list_pages_with_mouse_buttons() {
        let mut m = Menu::new("Player".into());
        m.worlds.list = (0..7).map(|i| place(format!("worlds/W{i}").into(), &format!("W{i}"))).collect();
        m.screen = Screen::Worlds;
        let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
        m.draw(&mut hud);
        let next = m.buttons.iter().find(|(_, b)| *b == Btn::WorldsNext).unwrap().0;
        m.click((next[0] + next[2]) * 0.5, (next[1] + next[3]) * 0.5);
        assert_eq!(m.worlds.top, 2);
        let prev = m.buttons.iter().find(|(_, b)| *b == Btn::WorldsPrev).unwrap().0;
        m.click((prev[0] + prev[2]) * 0.5, (prev[1] + prev[3]) * 0.5);
        assert_eq!(m.worlds.top, 0);
    }
}
