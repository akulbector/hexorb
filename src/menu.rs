//! The start screen: single player, host a LAN game, or join one.

use crate::net::{self, Finder};
use crate::text::Hud;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Main,
    Join,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    None,
    Name,
    Addr,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Btn {
    Single,
    Host,
    JoinScreen,
    Quit,
    Back,
    JoinAddr,
    Found(usize),
    NameField,
    AddrField,
}

pub enum MenuAction {
    None,
    Single,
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
    buttons: Vec<([f32; 4], Btn)>,
    sel: usize,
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
            buttons: Vec::new(),
            sel: 0,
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
            Btn::Single => MenuAction::Single,
            Btn::Host => MenuAction::Host,
            Btn::JoinScreen => {
                self.open_join();
                MenuAction::None
            }
            Btn::Quit => MenuAction::Quit,
            Btn::Back => {
                self.close_join();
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
            Btn::Found(i) => match self.finder.as_ref().and_then(|f| f.found.get(i)) {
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
        }
    }

    pub fn click(&mut self, x: f32, y: f32) -> MenuAction {
        let hit = self.buttons.iter().find(|(r, _)| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]).map(|b| b.1);
        match hit {
            Some(b) => {
                if !matches!(b, Btn::NameField | Btn::AddrField) {
                    self.focus = Field::None;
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
        if let Some(i) = self.buttons.iter().position(|(r, _)| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]) {
            self.sel = i;
        }
    }

    /// Typed characters go to the focused text field.
    pub fn text(&mut self, t: &str) {
        let field = match self.focus {
            Field::Name => &mut self.name,
            Field::Addr => &mut self.addr,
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
        if self.focus != Field::None {
            match code {
                KeyCode::Backspace => {
                    match self.focus {
                        Field::Name => self.name.pop(),
                        Field::Addr => self.addr.pop(),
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
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let Some(&(_, b)) = self.buttons.get(self.sel) {
                    return self.activate(b);
                }
            }
            KeyCode::Escape => {
                if self.screen == Screen::Join {
                    self.close_join();
                } else {
                    return MenuAction::Quit;
                }
            }
            _ => {}
        }
        MenuAction::None
    }

    pub fn draw(&mut self, hud: &mut Hud) {
        let (w, h) = (hud.w, hud.h);
        let s = hud.scale;
        let px = 2.0 * s;
        self.buttons.clear();
        hud.rect(0.0, 0.0, w, h, [0.02, 0.03, 0.06, 0.55]);
        let title = if self.screen == Screen::Main { "Hexorb" } else { "Join LAN" };
        let title_px = Hud::fit_px(title, 6.0 * s, w * 0.8);
        let tw = Hud::text_width(title, title_px);
        hud.text((w - tw) * 0.5, h * 0.08, title, title_px, [1.0, 0.9, 0.5, 1.0]);
        let bw = (360.0 * s).min(w - 32.0);
        let bh = 30.0 * s;
        let x0 = (w - bw) * 0.5;
        let mut y = h * 0.08 + 7.0 * title_px + 20.0 * s;
        let white = [1.0, 1.0, 1.0, 1.0];
        let field = |hud: &mut Hud, y: f32, label: &str, value: &str, focused: bool| {
            let lpx = Hud::fit_px(label, px * 0.8, bw);
            hud.text(x0, y, label, lpx, [0.8, 0.85, 0.9, 1.0]);
            let fy = y + 9.0 * lpx;
            hud.rect(x0, fy, x0 + bw, fy + bh, if focused { [0.2, 0.25, 0.4, 0.95] } else { [0.1, 0.1, 0.15, 0.9] });
            let shown = if focused { format!("{value}_") } else { value.to_string() };
            let vpx = Hud::fit_px(&shown, px, bw - 12.0 * s);
            hud.text(x0 + 6.0 * s, fy + (bh - 7.0 * vpx) * 0.5, &shown, vpx, white);
            [x0, fy, x0 + bw, fy + bh]
        };
        match self.screen {
            Screen::Main => {
                let r = field(hud, y, "Name", &self.name, self.focus == Field::Name);
                self.buttons.push((r, Btn::NameField));
                y = r[3] + 18.0 * s;
                for b in [Btn::Single, Btn::Host, Btn::JoinScreen, Btn::Quit] {
                    self.buttons.push(([x0, y, x0 + bw, y + bh], b));
                    y += bh + 10.0 * s;
                }
            }
            Screen::Join => {
                let found: Vec<(String, bool)> = self
                    .finder
                    .as_ref()
                    .map(|f| {
                        f.found
                            .iter()
                            .map(|g| {
                                let ok = g.beacon.protocol == net::PROTOCOL && g.beacon.version == net::GAME_VERSION;
                                (format!("{}   {}/{}", g.beacon.name, g.beacon.players, net::MAX_PLAYERS), ok)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if found.is_empty() {
                    let msg = match &self.finder_err {
                        Some(_) => "Discovery unavailable",
                        None => "Searching",
                    };
                    y += hud.text_wrapped_centered([w * 0.5, y], msg, px * 0.8, bw, 9.0 * px * 0.8, [0.7, 0.7, 0.75, 1.0]);
                    y += 6.0 * s;
                }
                for (i, _) in found.iter().enumerate().take(5) {
                    self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::Found(i)));
                    y += bh + 6.0 * s;
                }
                y += 10.0 * s;
                let r = field(hud, y, "Host address", &self.addr, self.focus == Field::Addr);
                self.buttons.push((r, Btn::AddrField));
                y = r[3] + 10.0 * s;
                self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::JoinAddr));
                y += bh + 10.0 * s;
                self.buttons.push(([x0, y, x0 + bw, y + bh], Btn::Back));
                // labels for the found games
                for (r, b) in self.buttons.clone() {
                    if let Btn::Found(i) = b {
                        let (label, ok) = &found[i];
                        let lpx = Hud::fit_px(label, px * 0.8, bw - 12.0 * s);
                        let c = if *ok { white } else { [0.7, 0.7, 0.7, 1.0] };
                        hud.rect(r[0], r[1], r[2], r[3], [0.12, 0.2, 0.16, 0.9]);
                        hud.text(r[0] + 6.0 * s, r[1] + (bh - 7.0 * lpx) * 0.5, label, lpx, c);
                    }
                }
            }
        }
        // plain buttons
        let sel = self.sel;
        for (i, (r, b)) in self.buttons.iter().enumerate() {
            let label = match b {
                Btn::Single => "Single player",
                Btn::Host => "Host LAN",
                Btn::JoinScreen => "Join LAN",
                Btn::Quit => "Quit",
                Btn::Back => "Back",
                Btn::JoinAddr => "Join",
                _ => "",
            };
            if i == sel {
                // a frame, not a filled box: a fill would cover the text of list rows and fields
                let (t, c) = (3.0 * s, [1.0, 0.9, 0.5, 0.9]);
                hud.rect(r[0] - t, r[1] - t, r[2] + t, r[1], c);
                hud.rect(r[0] - t, r[3], r[2] + t, r[3] + t, c);
                hud.rect(r[0] - t, r[1], r[0], r[3], c);
                hud.rect(r[2], r[1], r[2] + t, r[3], c);
            }
            if label.is_empty() {
                continue;
            }
            let dim = self.busy && *b != Btn::Quit;
            hud.rect(r[0], r[1], r[2], r[3], if dim { [0.15, 0.15, 0.17, 0.9] } else { [0.18, 0.22, 0.34, 0.95] });
            let lpx = Hud::fit_px(label, px, bw - 12.0 * s);
            let tw = Hud::text_width(label, lpx);
            hud.text((r[0] + r[2] - tw) * 0.5, r[1] + (bh - 7.0 * lpx) * 0.5, label, lpx, if dim { [0.6, 0.6, 0.6, 1.0] } else { white });
        }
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

impl Menu {
    /// A full discovery list for layout checks, without LAN broadcasts.
    pub fn smoke_games(&mut self) {
        let mut finder = Finder::new("127.0.0.1:0".parse().unwrap()).unwrap();
        for i in 1..=5 {
            finder.found.push(net::Found {
                addr: std::net::SocketAddr::from(([192, 168, 1, i], net::DEFAULT_PORT)),
                beacon: net::Beacon {
                    protocol: net::PROTOCOL,
                    version: net::GAME_VERSION.into(),
                    name: format!("Player{i}"),
                    players: i,
                    port: net::DEFAULT_PORT,
                },
                seen: std::time::Instant::now(),
            });
        }
        self.finder = Some(finder);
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
}
