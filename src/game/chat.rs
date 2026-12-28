use super::*;
use crate::net::Msg;
use std::collections::VecDeque;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Chat {
    pub roster: Option<[(u16,u8); crate::net::MAX_PLAYERS]>,
    pub sign: Option<world::Cell>,
    /// the creature being named with a name tag
    pub naming: Option<u32>,
    pub entry: Option<String>,
    lines: VecDeque<(Instant, String)>,
    last: Option<Instant>,
}

fn clean(line: &str, limit: usize) -> String {
    line.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(limit).collect()
}

fn ready(last: &mut Option<Instant>) -> bool {
    if last.is_some_and(|t| t.elapsed().as_millis() < 500) { return false; }
    *last = Some(Instant::now());
    true
}

impl Chat {
    pub fn push(&mut self, line: String) {
        if self.lines.len() == 10 { self.lines.pop_front(); }
        self.lines.push_back((Instant::now(), clean(&line, 118)));
    }
}

impl Game {
    pub(super) fn open_chat(&mut self) {
        self.chat.sign = None;
        self.chat.naming = None;
        self.keys.clear();
        self.pending_attack = false;
        self.pending_place = false;
        self.mouse_left = false;
        self.mouse_right = false;
        self.drawn = 0.;
        self.sprint = Default::default();
        self.chat.entry = Some(String::new());
    }

    pub(super) fn type_line(&mut self, key: KeyCode, text: &str) {
        if self.chat.sign.is_some() { return self.type_sign(key, text); }
        if self.chat.naming.is_some() { return self.type_name(key, text); }
        let Some(line) = &mut self.chat.entry else { return };
        match key {
            KeyCode::Escape => self.chat.entry = None,
            KeyCode::Backspace => { line.pop(); }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let line = self.chat.entry.take().unwrap_or_default();
                let s = line.trim();
                if s.starts_with('/') { self.command(s); }
                else if !s.is_empty() && ready(&mut self.chat.last) {
                    if let Role::Guest(g) = &mut self.role { g.conn.send(&Msg::Chat(s.into())); }
                    else { self.announce(format!("{}: {s}", self.name)); }
                }
            }
            _ => line.push_str(&clean(text, 100 - line.len())),
        }
    }

    pub(super) fn guest_chat(&mut self, id: u16, line: &str) {
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        if !ready(&mut c.last_chat) { return; }
        let line = clean(line, 100);
        let line = line.trim();
        if line.is_empty() || line.starts_with('/') { return; }
        let name = c.name.clone();
        self.announce(format!("{name}: {line}"));
    }

    pub(super) fn announce(&mut self, line: String) {
        if let Role::Host(h) = &mut self.role {
            let msg = Msg::Chat(line.clone());
            for c in &mut h.clients { c.conn.send(&msg); }
        }
        self.chat.push(line);
    }

    fn command(&mut self, s: &str) {
        use KeyCode::*;
        if !self.role.is_guest() && self.admin(s) { return; }
        if !self.creative || self.role.is_guest() { return self.chat.push("No permission".into()); }
        let key = match s {
            "/time day" => KeyK, "/time night" => KeyN,
            "/weather clear" => KeyY, "/weather rain" => KeyU, "/weather snow" => KeyI,
            "/weather storm" => {
                if self.under_vault() {
                    self.chat.push("No sky".into());
                } else {
                    self.realm.weather.set_forced_storm();
                    self.broadcast_weather();
                }
                return;
            }
            "/seed" => return self.chat.push(format!("Seed {}", self.world_seed)),
            _ => {
                if let Some(name) = s.strip_prefix("/tp ") && matches!(self.role, Role::Host(_)) {
                    if let Some(p) = self.remotes.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
                        self.player = Player::new(&self.realm.world, p.up, p.y);
                        self.load_land_round_player();
                    } else { self.chat.push("Player unavailable".into()); }
                    return;
                }
                return self.chat.push("Unknown command".into());
            }
        };
        if !self.creative_key(key) { self.chat.push("No sky".into()); }
    }

    pub(super) fn draw_chat(&self, hud: &mut Hud, top: f32) -> bool {
        let s = hud.scale;
        if self.keys.contains(&KeyCode::Tab) {
            let x = hud.w * 0.5;
            let mut i = 0;
            let mut row = |name: &str, hp: f32| {
                let y = (36. + i as f32 * 25.) * s;
                hud.rect(x-134.*s, y, x+134.*s, y+25.*s, [0.03,0.05,0.09,0.88]);
                hud.text(x-122.*s, y+6.*s, name, 1.7*s, [1.;4]);
                hud.text(x+84.*s, y+6.*s, &format!("{:.0}", hp.clamp(0.,MAX_HEALTH).ceil()), 1.7*s, [1.,0.53,0.48,1.]);
                i += 1;
            };
            row(&self.name,self.player.health);
            match &self.role {
                Role::Host(h) => for c in &h.clients {
                    row(&c.name,c.last.as_ref().map_or(MAX_HEALTH,|p| p.health));
                }
                Role::Guest(g) => for (&id,p) in &g.players {
                    let hp = self.chat.roster.as_ref().and_then(|r| r.iter().find(|r| r.0 == id));
                    row(&p.name,hp.map_or(p.view.health, |r| f32::from(r.1)));
                }
                Role::Single => {}
            }
            return true;
        }
        if (self.chat.sign.is_some() || self.chat.naming.is_some()) && let Some(line) = &self.chat.entry { signs::panel(hud, line); return true; }
        let open = self.chat.entry.is_some();
        if self.debug && !open { return false; }
        let mut y = top - 58.*s;
        let mut row = |line: &str, alpha: f32| {
            let px = Hud::fit_px(line, 1.6*s, hud.w-44.*s);
            hud.rect(10.*s, y-4.*s, 26.*s+Hud::text_width(line,px), y+15.*s, [0.02,0.04,0.07,0.76*alpha]);
            hud.text(18.*s, y, line, px, [1.,1.,1.,alpha]);
            y -= 21.*s;
        };
        if let Some(line) = &self.chat.entry { row(&format!("> {line}_"), 1.); }
        for (t, line) in self.chat.lines.iter().rev().take(if open {10} else {2}) {
            let a = if open {1.} else {((2. - t.elapsed().as_secs_f32()) * 2.).clamp(0.,1.)};
            if a > 0. { row(line, a); }
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_limits_and_permissions() {
        assert_eq!(clean("ab\nc\td", 3), "abc");
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.command("/time night");
        assert_eq!(g.chat.lines.back().unwrap().1, "No permission");
        g.creative = true;
        g.command("/time night");
        g.command("/bad");
        assert_eq!(g.chat.lines.back().unwrap().1, "Unknown command");
        for _ in 0..2 {
            g.open_chat();
            g.type_line(KeyCode::KeyA, &"a".repeat(110));
            g.type_line(KeyCode::Enter, "");
        }
        assert_eq!(g.chat.lines.len(), 3);
        assert!(g.chat.lines.back().unwrap().1.ends_with(&"a".repeat(100)));
        g.open_chat();
        g.type_line(KeyCode::Escape, "");
        assert!(g.chat.entry.is_none());
        assert!(Msg::decode(&[41,0,1]).is_err());
        assert!(Msg::decode(&Msg::Chat("a".repeat(119)).encode()[4..]).is_err());
        assert!(matches!(Msg::decode(&Msg::Chat("hi".into()).encode()[4..]), Ok(Msg::Chat(s)) if s == "hi"));
    }
}
