//! The start screen: single player, host a LAN game, or join one.

mod worlds;

use crate::game::Place;
use crate::net::{self, Finder};
use crate::settings::{GraphicsSettings, SettingRow};
use crate::text::Hud;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Main,
    Join,
    Settings,
    Looks,
    Worlds,
    Create,
    Rename,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    None,
    Name,
    Addr,
    WorldName,
    Seed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Btn {
    Single,
    Host,
    JoinScreen,
    Looks,
    Settings,
    Setting(SettingRow),
    Quit,
    Back,
    JoinAddr,
    Found(usize),
    NameField,
    AddrField,
    World(usize),
    WorldsPrev,
    WorldsNext,
    Play,
    NewWorld,
    Rename,
    Delete,
    ConfirmDelete,
    Size,
    Mode,
    Rules,
    CreateGo,
    RenameGo,
    WorldNameField,
    SeedField,
}

pub enum MenuAction {
    None,
    /// play this world in single player
    Play(Place),
    Host,
    Join(String),
    Quit,
}

pub struct Menu {
    pub screen: Screen,
    pub name: String,
    pub addr: String,
    /// a message under the buttons; errors are shown in red
    status: String,
    error_since: Option<std::time::Instant>,
    /// set while a join is in progress; buttons are inactive
    pub busy: bool,
    focus: Field,
    finder: Option<Finder>,
    finder_err: Option<String>,
    /// Optional fixed list of games (used by layout tests without opening a UDP socket).
    preset_games: Vec<net::Found>,
    buttons: Vec<([f32; 4], Btn)>,
    sel: usize,
    pub settings: GraphicsSettings,
    pub worlds: worlds::WorldsMenu,
    pub look: crate::player::PlayerLook,
    pointer: (f32, f32),
    screen_size: (f32, f32),
}

/// True when `(x, y)` lies inside rectangle `[l, t, r, b]`.
pub fn hit_rect(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
}

/// Gold selection outline around a button or list row.
pub fn draw_selection_frame(hud: &mut Hud, r: [f32; 4]) {
    // a frame, not a filled box: a fill would cover the text of list rows and fields
    let (t, c) = (3.0 * hud.scale, [1.0, 0.9, 0.5, 0.9]);
    hud.rect(r[0] - t, r[1] - t, r[2] + t, r[1], c);
    hud.rect(r[0] - t, r[3], r[2] + t, r[3] + t, c);
    hud.rect(r[0] - t, r[1], r[0], r[3], c);
    hud.rect(r[2], r[1], r[2] + t, r[3], c);
}

/// Standard clickable menu button: lights up when selected/hovered, dims when inactive.
pub fn draw_button(hud: &mut Hud, r: [f32; 4], label: &str, selected: bool, dim: bool) {
    let s = hud.scale;
    let fill = if dim {
        [0.15, 0.15, 0.17, 0.9]
    } else if selected {
        [0.25, 0.33, 0.49, 0.96]
    } else {
        [0.18, 0.22, 0.34, 0.95]
    };
    hud.rect(r[0], r[1], r[2], r[3], fill);
    if selected {
        draw_selection_frame(hud, r);
    }
    let lpx = Hud::fit_px(label, 2.0 * s, r[2] - r[0] - 12.0 * s);
    let tw = Hud::text_width(label, lpx);
    let color = if dim { [0.6, 0.6, 0.6, 1.0] } else { [1.0; 4] };
    hud.text((r[0] + r[2] - tw) * 0.5, r[1] + (r[3] - r[1] - 7.0 * lpx) * 0.5, label, lpx, color);
}

impl Menu {
    pub fn new(name: String) -> Menu {
        Menu {
            screen: Screen::Main,
            name,
            addr: String::new(),
            status: String::new(),
            error_since: None,
            busy: false,
            focus: Field::None,
            finder: None,
            finder_err: None,
            preset_games: Vec::new(),
            buttons: Vec::new(),
            sel: 0,
            settings: GraphicsSettings::default(),
            worlds: Default::default(),
            look: crate::player::look::load_local(),
            pointer: (0.0, 0.0),
            screen_size: (1280.0, 720.0),
        }
    }

    pub fn error(&mut self, e: impl Into<String>) {
        self.status = e.into();
        self.error_since = Some(std::time::Instant::now());
        self.busy = false;
    }

    pub fn info(&mut self, e: impl Into<String>) {
        self.status = e.into();
        self.error_since = None;
    }

    fn open_join(&mut self) {
        self.info("");
        self.screen = Screen::Join;
        self.sel = 0;
        self.focus = Field::None;
        if self.finder.is_none() {
            let bind = std::net::SocketAddr::from(([0, 0, 0, 0], net::DISCOVERY_PORT));
            match Finder::new(bind) {
                Ok(f) => {
                    self.finder = Some(f);
                    self.finder_err = None;
                }
                Err(e) => self.finder_err = Some(e),
            }
        }
    }

    pub fn set_found_games(&mut self, games: Vec<net::Found>) {
        self.preset_games = games;
    }

    fn found_games(&self) -> &[net::Found] {
        if !self.preset_games.is_empty() {
            &self.preset_games
        } else {
            self.finder.as_ref().map_or(&[], |f| &f.found)
        }
    }

    pub fn close_join(&mut self) {
        self.info("");
        self.screen = Screen::Main;
        self.sel = 0;
        self.finder = None;
        self.focus = Field::None;
    }

    pub fn poll(&mut self) {
        if let Some(f) = &mut self.finder {
            f.poll();
        }
    }

    fn activate(&mut self, b: Btn) -> MenuAction {
        if self.busy && b != Btn::Quit {
            return MenuAction::None;
        }
        match b {
            Btn::Single => {
                self.open_worlds();
                MenuAction::None
            }
            Btn::Host => MenuAction::Host,
            Btn::JoinScreen => {
                self.open_join();
                MenuAction::None
            }
            Btn::Looks => {
                self.info("");
                self.screen = Screen::Looks;
                self.sel = 0;
                self.focus = Field::None;
                MenuAction::None
            }
            Btn::Settings => {
                self.info("");
                self.screen = Screen::Settings;
                self.sel = 0;
                self.focus = Field::None;
                MenuAction::None
            }
            Btn::Setting(row) => {
                row.step(&mut self.settings, 1);
                MenuAction::None
            }
            Btn::Quit => MenuAction::Quit,
            Btn::Back => {
                match self.screen {
                    Screen::Main | Screen::Join | Screen::Settings | Screen::Looks | Screen::Worlds => self.close_join(),
                    _ => self.open_worlds(),
                }
                MenuAction::None
            }
            Btn::JoinAddr => {
                if self.addr.trim().is_empty() {
                    self.error("Address required");
                    self.focus = Field::Addr;
                    MenuAction::None
                } else {
                    MenuAction::Join(self.addr.trim().to_string())
                }
            }
            Btn::Found(i) => match self.found_games().get(i) {
                Some(f) if f.beacon.protocol != net::PROTOCOL || f.beacon.version != net::GAME_VERSION => {
                    self.error("Version mismatch");
                    MenuAction::None
                }
                Some(f) => MenuAction::Join(f.addr.to_string()),
                None => MenuAction::None,
            },
            Btn::NameField => {
                self.focus = Field::Name;
                MenuAction::None
            }
            Btn::AddrField => {
                self.focus = Field::Addr;
                MenuAction::None
            }
            b => self.activate_world(b),
        }
    }

    pub fn click(&mut self, x: f32, y: f32) -> MenuAction {
        if self.screen == Screen::Looks {
            match crate::player::look::click_picker(&mut self.look, self.screen_size, x, y) {
                crate::player::look::PickerAction::Changed => crate::player::look::save_local(self.look),
                crate::player::look::PickerAction::Back => self.close_join(),
                crate::player::look::PickerAction::None => {}
            }
            return MenuAction::None;
        }
        if self.worlds.page.open { self.worlds.page.click(self.worlds.page.size,&mut self.worlds.rules,x,y); return MenuAction::None; }
        let hit = self.buttons.iter().copied().find(|&(r, _)| hit_rect(r, x, y));
        match hit {
            Some((r, b)) => {
                if !matches!(b, Btn::NameField | Btn::AddrField | Btn::WorldNameField | Btn::SeedField) {
                    self.focus = Field::None;
                }
                if let Btn::Setting(row) = b {
                    if !self.busy {
                        crate::settings::click_row(r, row, &mut self.settings, x);
                    }
                    return MenuAction::None;
                }
                self.activate(b)
            }
            None => {
                self.focus = Field::None;
                MenuAction::None
            }
        }
    }

    pub fn hover(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if self.screen == Screen::Looks { return; }
        if self.worlds.page.open { self.worlds.page.pointer=(x,y); return; }
        if let Some(i) = self.buttons.iter().position(|&(r, _)| hit_rect(r, x, y)) {
            self.sel = i;
        }
    }

    pub fn scroll(&mut self, delta: f32) {
        if self.screen == Screen::Worlds {
            self.scroll_worlds(delta);
        }
    }

    /// Typed characters go to the focused text field.
    pub fn text(&mut self, t: &str) {
        let field = match self.focus {
            Field::Name => &mut self.name,
            Field::Addr => &mut self.addr,
            Field::WorldName | Field::Seed => return self.world_text(t),
            Field::None => return,
        };
        for c in t.chars() {
            let ok = match self.focus {
                Field::Name => c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.',
                _ => c.is_ascii_alphanumeric() || c == '.' || c == ':' || c == '-',
            };
            let max = if self.focus == Field::Name { 16 } else { 60 };
            if ok && field.len() < max {
                field.push(c);
            }
        }
    }

    pub fn key(&mut self, code: KeyCode) -> MenuAction {
        if self.screen == Screen::Looks {
            if code == KeyCode::Escape {
                self.close_join();
            }
            return MenuAction::None;
        }
        if self.worlds.page.open { if code==KeyCode::Escape { self.worlds.page.open=false; } return MenuAction::None; }
        if self.focus != Field::None {
            match code {
                KeyCode::Backspace => {
                    match self.focus {
                        Field::Name => self.name.pop(),
                        Field::Addr => self.addr.pop(),
                        Field::WorldName => self.worlds.new_name.pop(),
                        Field::Seed => self.worlds.seed.pop(),
                        Field::None => None,
                    };
                    return MenuAction::None;
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let was = self.focus;
                    self.focus = Field::None;
                    if was == Field::Addr {
                        return self.activate(Btn::JoinAddr);
                    }
                    if was == Field::WorldName && self.screen == Screen::Rename {
                        return self.activate(Btn::RenameGo);
                    }
                    return MenuAction::None;
                }
                KeyCode::Escape | KeyCode::Tab => {
                    self.focus = Field::None;
                    return MenuAction::None;
                }
                _ => return MenuAction::None,
            }
        }
        let n = self.buttons.len().max(1);
        match code {
            KeyCode::ArrowDown | KeyCode::Tab => self.sel = (self.sel + 1) % n,
            KeyCode::ArrowUp => self.sel = (self.sel + n - 1) % n,
            KeyCode::ArrowLeft if self.screen == Screen::Settings => {
                if let Some(&(_, Btn::Setting(row))) = self.buttons.get(self.sel) {
                    row.step(&mut self.settings, -1);
                }
            }
            KeyCode::ArrowRight if self.screen == Screen::Settings => {
                if let Some(&(_, Btn::Setting(row))) = self.buttons.get(self.sel) {
                    row.step(&mut self.settings, 1);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let Some(&(_, b)) = self.buttons.get(self.sel) {
                    return self.activate(b);
                }
            }
            KeyCode::Escape => match self.screen {
                Screen::Main => {}
                Screen::Join | Screen::Settings => self.close_join(),
                _ => self.world_back(),
            },
            _ => {}
        }
        MenuAction::None
    }

    fn draw_field(hud: &mut Hud, [x0, y, bw, bh]: [f32; 4], label: &str, value: &str, focused: bool) -> [f32; 4] {
        let s = hud.scale;
        let px = 2.0 * s;
        let lpx = Hud::fit_px(label, px * 0.8, bw);
        hud.text(x0, y, label, lpx, [0.8, 0.85, 0.9, 1.0]);
        let fy = y + 9.0 * lpx;
        hud.rect(x0, fy, x0 + bw, fy + bh, if focused { [0.2, 0.25, 0.4, 0.95] } else { [0.1, 0.1, 0.15, 0.9] });
        let shown = if focused { format!("{value}_") } else { value.to_string() };
        let vpx = Hud::fit_px(&shown, px, bw - 12.0 * s);
        hud.text(x0 + 6.0 * s, fy + (bh - 7.0 * vpx) * 0.5, &shown, vpx, [1.0; 4]);
        [x0, fy, x0 + bw, fy + bh]
    }

    fn draw_join_screen(&mut self, hud: &mut Hud, x0: f32, mut y: f32, bw: f32, bh: f32) {
        let s = hud.scale;
        let px = 2.0 * s;
        let found: Vec<(String, bool)> = self
            .found_games()
            .iter()
            .map(|g| {
                let ok = g.beacon.protocol == net::PROTOCOL && g.beacon.version == net::GAME_VERSION;
                (format!("{}   {}/{}", g.beacon.name, g.beacon.players, net::MAX_PLAYERS), ok)
            })
            .collect();
        if found.is_empty() {
            let msg = if self.finder_err.is_some() { "Discovery unavailable" } else { "Searching" };
            y += hud.text_wrapped_centered([hud.w * 0.5, y], msg, px * 0.8, bw, 9.0 * px * 0.8, [0.7, 0.7, 0.75, 1.0]);
            y += 6.0 * s;
        }
        for (i, _) in found.iter().enumerate().take(5) {
            self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::Found(i)));
            y += bh + 6.0 * s;
        }
        y += 10.0 * s;
        let r = Self::draw_field(hud, [x0, y, bw, bh], "Host address", &self.addr, self.focus == Field::Addr);
        self.buttons.push((r, Btn::AddrField));
        y = r[3] + 10.0 * s;
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::JoinAddr));
        y += bh + 10.0 * s;
        self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::Back));
        for (idx, &(r, b)) in self.buttons.iter().enumerate() {
            if let Btn::Found(i) = b {
                let (label, ok) = &found[i];
                let lpx = Hud::fit_px(label, px * 0.8, bw - 12.0 * s);
                let c = if *ok { [1.0; 4] } else { [0.7, 0.7, 0.7, 1.0] };
                let fill = if idx == self.sel { [0.18, 0.29, 0.24, 0.96] } else { [0.12, 0.2, 0.16, 0.9] };
                hud.rect(r[0], r[1], r[2], r[3], fill);
                hud.text(r[0] + 6.0 * s, r[1] + (bh - 7.0 * lpx) * 0.5, label, lpx, c);
            }
        }
    }

    fn draw_buttons(&self, hud: &mut Hud) {
        for (i, &(r, b)) in self.buttons.iter().enumerate() {
            let selected = i == self.sel;
            if let Btn::Setting(row) = b {
                crate::settings::draw_row(hud, r, row, &self.settings, selected);
                continue;
            }
            let label = match b {
                Btn::Single => "Single player".to_string(),
                Btn::Host => "Host LAN".into(),
                Btn::JoinScreen => "Join LAN".into(),
                Btn::Looks => "Looks".into(),
                Btn::Settings => "Settings".into(),
                Btn::Setting(_) => String::new(),
                Btn::Quit => "Quit".into(),
                Btn::Back => "Back".into(),
                Btn::JoinAddr => "Join".into(),
                b => self.world_label(b).unwrap_or_default(),
            };
            if label.is_empty() {
                if selected {
                    draw_selection_frame(hud, r);
                }
                continue;
            }
            let dim = self.busy && b != Btn::Quit;
            draw_button(hud, r, &label, selected, dim);
        }
    }

    pub fn draw(&mut self, hud: &mut Hud) {
        self.screen_size = (hud.w, hud.h);
        if self.screen == Screen::Looks {
            crate::player::look::draw_picker(hud, self.look, self.pointer);
            return;
        }
        if self.worlds.page.open { self.worlds.page.size=(hud.w,hud.h); self.worlds.page.draw(hud,self.worlds.rules); return; }
        let (w, h, s) = (hud.w, hud.h, hud.scale);
        let px = 2.0 * s;
        self.buttons.clear();
        hud.rect(0.0, 0.0, w, h, [0.02, 0.03, 0.06, 0.55]);
        let title = match self.screen {
            Screen::Main => "Hexorb",
            Screen::Join => "Join LAN",
            Screen::Settings => "Settings",
            Screen::Looks => "Looks",
            Screen::Worlds => "Worlds",
            Screen::Create => "New world",
            Screen::Rename => "Rename",
            Screen::Delete => "Delete world",
        };
        let title_px = Hud::fit_px(title, 6.0 * s, w * 0.8);
        hud.text((w - Hud::text_width(title, title_px)) * 0.5, h * 0.08, title, title_px, [1.0, 0.9, 0.5, 1.0]);
        let bw = (360.0 * s).min(w - 32.0);
        let bh = 30.0 * s;
        let x0 = (w - bw) * 0.5;
        let mut y = h * 0.08 + 7.0 * title_px + 20.0 * s;
        match self.screen {
            Screen::Main => {
                let r = Self::draw_field(hud, [x0, y, bw, bh], "Name", &self.name, self.focus == Field::Name);
                self.buttons.push((r, Btn::NameField));
                y = r[3] + 18.0 * s;
                for b in [Btn::Single, Btn::Host, Btn::JoinScreen, Btn::Looks, Btn::Settings, Btn::Quit] {
                    self.buttons.push(([x0, y, x0 + bw, y + bh], b));
                    y += bh + 8.0 * s;
                }
            }
            Screen::Join => self.draw_join_screen(hud, x0, y, bw, bh),
            Screen::Looks => {}
            Screen::Settings => {
                // each row takes up to a quarter of its height again as a gap
                let row_h = (27.0 * s).min((h - y - 40.0 * s) / (SettingRow::ALL.len() as f32 * 1.25 + 1.));
                let gap = (6.0 * s).min(row_h * 0.25);
                for row in SettingRow::ALL {
                    self.buttons.push(([x0, y, x0 + bw, y + row_h], Btn::Setting(row)));
                    y += row_h + gap;
                }
                y += 6.0 * s;
                self.buttons.push(([x0, y, x0 + bw, y + row_h], Btn::Back));
            }
            Screen::Worlds => self.draw_worlds_screen(hud, x0, y, bw, bh),
            Screen::Create => self.draw_create_screen(hud, x0, y, bw, bh),
            Screen::Rename => self.draw_rename_screen(hud, x0, y, bw, bh),
            Screen::Delete => self.draw_delete_screen(hud, x0, y, bw, bh),
        }
        self.draw_buttons(hud);
        let fade = self.error_since.map_or(1., |at| ((2. - at.elapsed().as_secs_f32()) * 2.).clamp(0., 1.));
        if !self.status.is_empty() && fade > 0. {
            let y = self.buttons.last().map_or(h * 0.7, |b| b.0[3]) + 16. * s;
            let color = if self.error_since.is_some() { [1., 0.55, 0.45, fade] } else { [0.85, 0.95, 1., 1.] };
            let px = Hud::fit_px(&self.status, px * 0.8, bw);
            let x = (w - Hud::text_width(&self.status, px)) / 2.;
            hud.rect(x - 9. * s, y - 5. * s, w - x + 9. * s, y + 7. * px + 5. * s, [0.03, 0.04, 0.07, 0.88 * fade]);
            hud.text(x, y, &self.status, px, color);
        }
    }
}

// Retain detailed transport diagnostics in the log. Older hosts also send
// free-form rejection reasons, so unknown errors need a short fallback.
pub fn join_error(reason: &str) -> &'static str {
    if reason.contains("already in this game") {
        "Name taken"
    } else if reason.contains("game is full") {
        "Game full"
    } else if reason.contains("Version mismatch") {
        "Version mismatch"
    } else if reason.contains("different planet") {
        "World mismatch"
    } else if reason.contains("did not answer") {
        "Host unavailable"
    } else {
        "Connection failed"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_errors_are_short_and_clear_on_exit() {
        let mut m = Menu::new("Player".into());
        m.screen = Screen::Join;
        m.activate(Btn::JoinAddr);
        assert_eq!(m.status, "Address required");
        m.close_join();
        assert!(m.status.is_empty() && m.error_since.is_none());
        assert_eq!(join_error("The host refused: A player named A is already in this game."), "Name taken");
        assert_eq!(join_error("unrecognized transport error"), "Connection failed");
    }

    #[test]
    fn main_menu_escape_never_quits_and_every_screen_has_back_or_quit() {
        let mut m = Menu::new("Player".into());
        assert!(matches!(m.key(KeyCode::Escape), MenuAction::None));
        let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
        m.draw(&mut hud);
        assert!(m.buttons.iter().any(|(_, b)| *b == Btn::Quit));
        let quit_rect = m.buttons.iter().find(|(_, b)| *b == Btn::Quit).unwrap().0;
        assert!(matches!(m.click((quit_rect[0] + quit_rect[2]) * 0.5, (quit_rect[1] + quit_rect[3]) * 0.5), MenuAction::Quit));
        for screen in [Screen::Join, Screen::Settings, Screen::Worlds, Screen::Create, Screen::Rename, Screen::Delete] {
            m.screen = screen;
            let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
            m.draw(&mut hud);
            assert!(m.buttons.iter().any(|(_, b)| *b == Btn::Back), "{screen:?} has no Back button");
        }
    }

    #[test]
    fn mouse_only_reaches_world_creation_and_fov_both_ways() {
        let mut m = Menu::new("Player".into());
        let click_btn = |m: &mut Menu, want: Btn| {
            let mut hud = Hud::from_buf(Vec::new(), 1280.0, 720.0);
            m.draw(&mut hud);
            let r = m.buttons.iter().find(|(_, b)| *b == want).expect("button present").0;
            m.click((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5)
        };
        click_btn(&mut m, Btn::Single);
        assert_eq!(m.screen, Screen::Worlds);
        click_btn(&mut m, Btn::NewWorld);
        assert_eq!(m.screen, Screen::Create);
        click_btn(&mut m, Btn::WorldNameField);
        assert_eq!(m.focus, Field::WorldName);
        click_btn(&mut m, Btn::SeedField);
        assert_eq!(m.focus, Field::Seed);
        let size0 = m.worlds.size;
        click_btn(&mut m, Btn::Size);
        assert_ne!(m.worlds.size, size0);
        click_btn(&mut m, Btn::Mode);
        click_btn(&mut m, Btn::Back);
        assert_eq!(m.screen, Screen::Worlds);
        click_btn(&mut m, Btn::Back);
        assert_eq!(m.screen, Screen::Main);
        click_btn(&mut m, Btn::Settings);
        assert_eq!(m.screen, Screen::Settings);
        let mut hud = Hud::from_buf(Vec::new(), 1280.0, 720.0);
        m.draw(&mut hud);
        let fov_r = m.buttons.iter().find(|(_, b)| *b == Btn::Setting(SettingRow::Fov)).unwrap().0;
        let cy = (fov_r[1] + fov_r[3]) * 0.5;
        m.click(fov_r[0] + (fov_r[2] - fov_r[0]) * 0.72, cy);
        assert_eq!(m.settings.fov_deg, crate::settings::FOV_MAX);
        m.click(fov_r[0] + (fov_r[2] - fov_r[0]) * 0.34, cy);
        assert_eq!(m.settings.fov_deg, crate::settings::FOV_MIN);
    }
}
