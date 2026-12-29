//! Modal controls reference and opt-in diagnostics. Neither changes the
//! simulation clock or replaces an open inventory's selection.
use super::*;

const GOLD: [f32; 4] = [1., 0.84, 0.42, 1.];
const WHITE: [f32; 4] = [0.94, 0.96, 1., 1.];
const PANEL: [f32; 4] = [0.025, 0.036, 0.063, 0.96];

const WORLD: &[(&str, &str)] = &[
    ("Click / mouse", "Capture / look"),
    ("WASD", "Move"),
    ("WW / Ctrl / R", "Sprint"),
    ("Space", "Jump / swim / rise"),
    ("Shift", "Descend / get off"),
    ("Left click", "Hit / dig (hold)"),
    ("Right click", "Place / use / trade"),
    ("  on an animal", "Feed / fit / ride"),
    ("Shift right", "Bags / remove tack"),
    ("Hold right", "Eat / draw / guard"),
    ("1-9 / wheel", "Select slot"),
    ("Q / Shift Q", "Drop one / stack"),
    ("E / C", "Inventory / craft"),
    ("T / Tab", "Chat / players"),
    ("Sign Tab", "Next line"),
    ("Esc", "Pause menu"),
    ("G", "Mode (solo / host)"),
];
const PANELS: &[(&str, &str)] = &[
    ("Arrows / WASD", "Navigate"),
    ("Tab", "Slots / grid / book"),
    ("Click / Enter", "Pick / place / take"),
    ("Right click / X", "Split / clear"),
    ("1-9", "Swap hotbar"),
    ("Wheel", "Recipes"),
    ("E / C / Esc", "Close"),
    ("F", "Flight"),
    ("O", "Orbit"),
    ("M", "Sound"),
    ("Hold B", "Fast time"),
    ("P", "Save"),
    ("V", "Settings"),
    ("F2 / F3 / F5", "Tutorial / debug / view"),
    ("Z", "Swap hands"),
    ("X", "Goals"),
    ("H / Esc", "Close help"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PauseBtn {
    Resume,
    Settings,
    SaveToMenu,
    QuitGame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PauseAction {
    None,
    SaveToMenu,
    QuitGame,
}

const PAUSE_BUTTONS: [(PauseBtn, &str); 4] = [
    (PauseBtn::Resume, "Resume"),
    (PauseBtn::Settings, "Settings"),
    (PauseBtn::SaveToMenu, "Save and quit to menu"),
    (PauseBtn::QuitGame, "Quit game"),
];

struct PauseLayout {
    scale: f32,
    panel: [f32; 4],
    buttons: [([f32; 4], PauseBtn, &'static str); 4],
}

/// A row of the in-game settings panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SettingsRow {
    Setting(crate::settings::SettingRow),
    RestartTutorial,
    Back,
}

struct SettingsLayout {
    scale: f32,
    panel: [f32; 4],
    rows: Vec<([f32; 4], SettingsRow)>,
}

impl Game {
    fn close_settings(&mut self) {
        self.settings_open = false;
        if !self.pause_open {
            self.regrab = true;
        }
    }

    fn pause_layout(w: f32, h: f32) -> PauseLayout {
        let s = text::ui_scale(w, h).min(h / 480.0);
        let bw = (360.0 * s).min(w - 40.0 * s);
        let bh = 34.0 * s;
        let gap = 10.0 * s;
        let pw = (bw + 32.0 * s).min(w - 20.0 * s);
        let top_pad = 50.0 * s;
        let n = PAUSE_BUTTONS.len();
        let ph = top_pad + n as f32 * bh + (n - 1) as f32 * gap + 20.0 * s;
        let left = (w - pw) * 0.5;
        let top = (h - ph) * 0.5;
        let x0 = (w - bw) * 0.5;
        let buttons = std::array::from_fn(|i| {
            let y = top + top_pad + i as f32 * (bh + gap);
            let (btn, label) = PAUSE_BUTTONS[i];
            ([x0, y, x0 + bw, y + bh], btn, label)
        });
        PauseLayout { scale: s, panel: [left, top, left + pw, top + ph], buttons }
    }

    fn pause_activate(&mut self, btn: PauseBtn) -> PauseAction {
        match btn {
            PauseBtn::Resume => {
                self.pause_open = false;
        self.looks_open = false;
                self.regrab = true;
                PauseAction::None
            }
            PauseBtn::Settings => {
                self.settings_open = true;
                self.settings_sel = 0;
                PauseAction::None
            }
            PauseBtn::SaveToMenu => PauseAction::SaveToMenu,
            PauseBtn::QuitGame => PauseAction::QuitGame,
        }
    }

    pub(super) fn pause_key(&mut self, key: KeyCode) -> PauseAction {
        if self.looks_open { if key == KeyCode::Escape { self.looks_open = false; } return PauseAction::None; }
        if self.stats.open { if key==KeyCode::Escape { self.stats.open=false; } return PauseAction::None; }
        if self.rules_page.open { if key==KeyCode::Escape { self.rules_page.open=false; } return PauseAction::None; }
        let n = PAUSE_BUTTONS.len();
        match key {
            KeyCode::Escape => self.pause_activate(PauseBtn::Resume),
            KeyCode::ArrowUp | KeyCode::KeyW => {
                self.pause_sel = (self.pause_sel + n - 1) % n;
                PauseAction::None
            }
            KeyCode::ArrowDown | KeyCode::KeyS | KeyCode::Tab => {
                self.pause_sel = (self.pause_sel + 1) % n;
                PauseAction::None
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                self.pause_activate(PAUSE_BUTTONS[self.pause_sel].0)
            }
            _ => PauseAction::None,
        }
    }

    pub(super) fn pause_hover(&mut self, x: f32, y: f32) {
        self.rules_page.pointer=(x,y);
        if self.rules_page.open || self.looks_open { return; }
        let (w, h) = self.screen;
        let layout = Self::pause_layout(w, h);
        if let Some(i) = layout.buttons.iter().position(|(r, _, _)| crate::menu::hit_rect(*r, x, y)) {
            self.pause_sel = i;
        }
    }

    pub(super) fn pause_click(&mut self, x: f32, y: f32) -> PauseAction {
        if self.looks_open {
            match player::look::click_picker(&mut self.player_look, self.screen, x, y) {
                player::look::PickerAction::Changed => {
                    if !self.smoke {
                        player::look::save_local(self.player_look);
                    }
                }
                player::look::PickerAction::Back => self.looks_open = false,
                player::look::PickerAction::None => {}
            }
            return PauseAction::None;
        }
        if self.stats.open {
            if crate::menu::hit_rect(stats::button(self.screen),x,y) { self.stats.open=false; }
            return PauseAction::None;
        }
        if !self.rules_page.open && crate::menu::hit_rect(Self::looks_button(self.screen), x, y) {
            self.looks_open = true;
            return PauseAction::None;
        }
        if !self.rules_page.open && crate::menu::hit_rect(stats::button(self.screen),x,y) {
            self.stats.open=true;
            return PauseAction::None;
        }
        if !self.role.is_guest() {
            if self.rules_page.open {
                let mut rules=rules::Rules(self.rules.bits(self.pvp));
                self.rules_page.click(self.screen,&mut rules,x,y);
                self.set_rules(rules.0);
                return PauseAction::None;
            }
            if crate::menu::hit_rect(Self::rules_button(self.screen),x,y) {
                self.rules_page.open=true;
                return PauseAction::None;
            }
        }
        let (w, h) = self.screen;
        let layout = Self::pause_layout(w, h);
        for (i, (r, btn, _)) in layout.buttons.into_iter().enumerate() {
            if crate::menu::hit_rect(r, x, y) {
                self.pause_sel = i;
                return self.pause_activate(btn);
            }
        }
        PauseAction::None
    }

    fn rules_button((w,h):(f32,f32))->[f32;4] {
        let s=text::ui_scale(w,h).min(h/480.);
        [w-112.*s,10.*s,w-10.*s,44.*s]
    }

    fn looks_button((w, h): (f32, f32)) -> [f32; 4] {
        let s = text::ui_scale(w, h).min(h / 480.);
        [120. * s, 10. * s, 222. * s, 44. * s]
    }

    pub(super) fn draw_pause(&self, hud: &mut Hud) {
        if self.looks_open { return player::look::draw_picker(hud, self.player_look, self.rules_page.pointer); }
        if self.stats.open { return self.stats.draw(hud,self.rules_page.pointer); }
        if self.rules_page.open { return self.rules_page.draw(hud,rules::Rules(self.rules.bits(self.pvp))); }
        hud.rect(0.0, 0.0, hud.w, hud.h, [0.02, 0.03, 0.06, 0.50]);
        let layout = Self::pause_layout(hud.w, hud.h);
        crate::menu::draw_button(hud,stats::button((hud.w,hud.h)),"Stats",false,false);
        crate::menu::draw_button(hud,Self::looks_button((hud.w,hud.h)),"Looks",false,false);
        if !self.role.is_guest() { crate::menu::draw_button(hud,Self::rules_button((hud.w,hud.h)),"Rules",false,false); }
        let s = layout.scale;
        let [left, top, right, bottom] = layout.panel;
        hud.rect(left, top, right, bottom, PANEL);
        let title = "Paused";
        let tpx = Hud::fit_px(title, 2.5 * s, right - left - 20.0 * s);
        hud.text((hud.w - Hud::text_width(title, tpx)) * 0.5, top + 14.0 * s, title, tpx, GOLD);
        for (i, (rect, _, label)) in layout.buttons.into_iter().enumerate() {
            crate::menu::draw_button(hud, rect, label, i == self.pause_sel, false);
        }
    }

    /// Enter or a click on settings row `row`.
    fn settings_activate(&mut self, row: SettingsRow) {
        match row {
            SettingsRow::Setting(row) => {
                row.step(&mut self.settings, 1);
                self.audio.set_volumes(self.settings.volumes());
                if !self.smoke {
                    self.settings.save_default();
                }
            }
            SettingsRow::RestartTutorial => {
                self.restart_tutorial();
                self.say("Tutorial restarted");
            }
            SettingsRow::Back => self.close_settings(),
        }
    }

    pub(super) fn overlay_key(&mut self, key: KeyCode) -> bool {
        if self.settings_open {
            let n = crate::settings::SettingRow::ALL.len() + 2;
            match key {
                KeyCode::Escape | KeyCode::KeyV => self.close_settings(),
                KeyCode::ArrowUp | KeyCode::KeyW => self.settings_sel = (self.settings_sel + n - 1) % n,
                KeyCode::ArrowDown | KeyCode::KeyS | KeyCode::Tab => self.settings_sel = (self.settings_sel + 1) % n,
                KeyCode::ArrowLeft | KeyCode::KeyA => {
                    if let Some(&row) = crate::settings::SettingRow::ALL.get(self.settings_sel) {
                        row.step(&mut self.settings, -1);
                        self.audio.set_volumes(self.settings.volumes());
                        if !self.smoke {
                            self.settings.save_default();
                        }
                    }
                }
                KeyCode::ArrowRight | KeyCode::KeyD => {
                    if let Some(&row) = crate::settings::SettingRow::ALL.get(self.settings_sel) {
                        row.step(&mut self.settings, 1);
                        self.audio.set_volumes(self.settings.volumes());
                        if !self.smoke {
                            self.settings.save_default();
                        }
                    }
                }
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                    let (w, h) = self.screen;
                    if let Some(&(_, row)) = Self::settings_layout(w, h).rows.get(self.settings_sel) {
                        self.settings_activate(row);
                    }
                }
                _ => {}
            }
            return true;
        }
        if key == KeyCode::KeyH || (self.help && key == KeyCode::Escape) {
            self.help = !self.help;
            if self.help {
                self.settings_open = false;
                self.regrab |= self.goals_open;
                self.goals_open = false;
            }
            self.pending_attack = false;
            self.pending_place = false;
            self.mouse_left = false;
            self.mouse_right = false;
            self.drawn = 0.0;
            return true;
        }
        if (key == KeyCode::KeyX && !self.craft_open && !self.help) || (self.goals_open && key == KeyCode::Escape) {
            self.goals_open = !self.goals_open;
            self.ungrab = self.goals_open;
            self.regrab = !self.goals_open;
            if self.goals_open {
                self.settings_open = false;
            }
            self.pending_attack = false;
            self.pending_place = false;
            self.mouse_left = false;
            self.mouse_right = false;
            self.drawn = 0.0;
            return true;
        }
        if self.goals_open { return true; }
        if key == KeyCode::KeyV && !self.help && !self.craft_open {
            self.settings_open = true;
            self.settings_sel = 0;
            self.ungrab = true;
            return true;
        }
        if key == KeyCode::F3 && !self.help {
            self.debug = !self.debug;
            return true;
        }
        self.help
    }

    fn settings_layout(w: f32, h: f32) -> SettingsLayout {
        let s = text::ui_scale(w, h).min(h / 480.0);
        let rows = crate::settings::SettingRow::ALL;
        let total_rows = rows.len() + 2;
        let top_pad = 42.0 * s;
        let bot_pad = 16.0 * s;
        let avail = (h - 24.0 * s - top_pad - bot_pad).max(160.0);
        let stride = (avail / total_rows as f32).min(33.0 * s);
        let gap = (stride * 0.16).clamp(3.0 * s, 6.0 * s);
        let bh = (stride - gap).max(16.0 * s);
        let bw = (350.0 * s).min(w - 40.0 * s);
        let pw = (bw + 32.0 * s).min(w - 20.0 * s);
        let ph = top_pad + total_rows as f32 * bh + (total_rows - 1) as f32 * gap + bot_pad;
        let left = (w - pw) * 0.5;
        let top = (h - ph) * 0.5;
        let x0 = (w - bw) * 0.5;
        let mut y = top + top_pad;
        let mut rects = Vec::with_capacity(total_rows);
        for row in rows {
            rects.push(([x0, y, x0 + bw, y + bh], SettingsRow::Setting(row)));
            y += bh + gap;
        }
        y += 2.0 * s;
        rects.push(([x0, y, x0 + bw, y + bh], SettingsRow::RestartTutorial));
        y += bh + gap;
        rects.push(([x0, y, x0 + bw, y + bh], SettingsRow::Back));
        SettingsLayout { scale: s, panel: [left, top, left + pw, top + ph], rows: rects }
    }

    pub(super) fn settings_hover(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        let layout = Self::settings_layout(w, h);
        if let Some(i) = layout.rows.iter().position(|(r, _)| crate::menu::hit_rect(*r, x, y)) {
            self.settings_sel = i;
        }
    }

    pub(super) fn settings_click(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        let layout = Self::settings_layout(w, h);
        for (i, (rect, row)) in layout.rows.into_iter().enumerate() {
            if crate::menu::hit_rect(rect, x, y) {
                self.settings_sel = i;
                if let SettingsRow::Setting(row) = row {
                    crate::settings::click_row(rect, row, &mut self.settings, x);
                    self.audio.set_volumes(self.settings.volumes());
                    if !self.smoke {
                        self.settings.save_default();
                    }
                } else {
                    self.settings_activate(row);
                }
                return;
            }
        }
    }

    pub(super) fn draw_settings(&self, hud: &mut Hud) {
        let layout = Self::settings_layout(hud.w, hud.h);
        let s = layout.scale;
        let [left, top, right, bottom] = layout.panel;
        hud.rect(left, top, right, bottom, PANEL);
        let title = "Settings";
        let tpx = Hud::fit_px(title, 2.3 * s, right - left - 20.0 * s);
        hud.text((hud.w - Hud::text_width(title, tpx)) * 0.5, top + 13.0 * s, title, tpx, GOLD);
        for (i, (rect, row)) in layout.rows.into_iter().enumerate() {
            let selected = i == self.settings_sel;
            match row {
                SettingsRow::Setting(row) => crate::settings::draw_row(hud, rect, row, &self.settings, selected),
                SettingsRow::RestartTutorial => crate::menu::draw_button(hud, rect, "Restart tutorial", selected, false),
                SettingsRow::Back => crate::menu::draw_button(hud, rect, "Back", selected, false),
            }
        }
    }

    pub(super) fn draw_help(&self, hud: &mut Hud) {
        let s = hud.scale.min(hud.w / 790.).min(hud.h / 560.);
        let left = (hud.w - 756. * s) / 2.;
        let top = (hud.h - 500. * s) / 2.;
        hud.rect(left, top, hud.w - left, hud.h - top, PANEL);
        for (col, (title, rows)) in [("World", WORLD), ("Inventory", PANELS)].into_iter().enumerate() {
            let x = left + (22. + col as f32 * 376.) * s;
            hud.text(x, top + 21. * s, title, 2.5 * s, GOLD);
            for (i, &(key, action)) in rows.iter().enumerate() {
                let spacing = if self.creative { 20. } else { 21.5 };
                let action = match (self.creative, key) {
                    (true, "E / C") => "Palette / craft",
                    (true, "Wheel") => "Pages / recipes",
                    (true, "Left click") => "Hit / break one",
                    _ => action,
                };
                let y = top + (61. + i as f32 * spacing) * s;
                if col == 1 && i == 7 {
                    hud.rect(x, y - 7. * s, x + 331. * s, y - 6. * s, [0.45, 0.52, 0.65, 0.7]);
                }
                let key_px = Hud::fit_px(key, 1.65 * s, 143. * s);
                hud.text(x, y, key, key_px, [0.56, 0.85, 1., 1.]);
                hud.text(x + 154. * s, y, action, Hud::fit_px(action, 1.65 * s, 181. * s), WHITE);
            }
        }
        if self.creative && !self.role.is_guest() {
            let sky = "J K L N   Dawn / noon / dusk / midnight      Y U I   Clear / rain / snow";
            hud.text(left + 22.*s, top + 401.*s, sky, Hud::fit_px(sky, 1.55*s, 704.*s), WHITE);
        }
        let x = left + 22. * s;
        let y = top + 424. * s;
        let (label, details) = match &self.role {
            Role::Host(h) => (format!("Host  {}", h.address), self.players_online().join(", ")),
            Role::Guest(g) => (format!("Host  {}", g.host_name), self.players_online().join(", ")),
            Role::Single => ("Menu".into(), "Arrows / Tab   Select     Enter   Confirm     Esc   Back".into()),
        };
        hud.text(x, y, &label, Hud::fit_px(&label, 1.8 * s, 704. * s), GOLD);
        hud.text_wrapped_centered([hud.w / 2., y + 23. * s], &details, 1.45 * s, 704. * s, 16. * s, WHITE);
    }

    pub(super) fn draw_debug(&self, hud: &mut Hud) {
        let b = &self.player.body;
        let p = b.feet_world(self.realm.world.spec());
        let mut lines = vec![
            format!("{:.2} ms", self.frame_ms),
            format!("XYZ  {:.1}  {:.1}  {:.1}", p.x, p.y, p.z),
            format!("Tile {}   Layer {:.1}   {}", b.tile, b.y, self.realm.world.biome(b.tile).name()),
            format!("Mobs {}   Drops {}   Particles {}", self.realm.mobs.list.len(), self.realm.drops.list.len(), self.particles.len()),
            match self.target_mob.and_then(|i| self.realm.mobs.list.get(i)) {
                Some(m) => format!("Target {} {}", m.state.kind.name(), m.id),
                None => "Target none".to_string(),
            },
            format!(
                "{}{}{}{}{}",
                if self.is_night() { "Night" } else { "Day" },
                if self.player.flying { "  Fly" } else { "" },
                if self.orbit { "  Orbit" } else { "" },
                if self.audio.muted() { "  Muted" } else { "" },
                if self.pvp { "  PvP" } else { "" }
            ),
            format!("Hexorb {}   LAN {}", crate::net::GAME_VERSION, crate::net::PROTOCOL),
        ];
        if let Some(c) = &self.realm.coarse {
            let st = c.stats;
            lines.push(format!(
                "View {}   Coarse {} ({}k tris, {} cached)",
                self.settings.view_distance.name(),
                st.patches_drawn,
                st.total_tris / 1000,
                st.patches_cached
            ));
        }
        if let Role::Guest(g) = &self.role {
            lines.push(format!("Regions {} pending   {} changed", g.checks_wanted, g.regions_differed));
        }
        let s = hud.scale;
        let x = 14. * s;
        let y = 42. * s;
        let width = (330. * s).min(hud.w - x * 2.);
        hud.rect(x, y, x + width, y + (14. + 19. * lines.len() as f32) * s, PANEL);
        for (i, line) in lines.iter().enumerate() {
            hud.text(x + 9. * s, y + (9. + 19. * i as f32) * s, line, Hud::fit_px(line, 1.55 * s, width - 18. * s), WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_blocks_actions_and_restores_the_inventory() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        assert!(!g.help && !g.debug);
        g.open_inventory(inv_ui::InvFocus::Craft);
        g.pending_attack = true;
        assert!(g.overlay_key(KeyCode::KeyH));
        assert!(g.help && !g.pending_attack && g.overlay_key(KeyCode::KeyQ));
        assert!(g.overlay_key(KeyCode::Escape));
        assert!(!g.help && g.craft_open);
        assert!(g.overlay_key(KeyCode::F3) && g.debug);
        assert!(g.overlay_key(KeyCode::F3) && !g.debug);
    }

    #[test]
    fn the_debug_overlay_names_the_creature_under_the_crosshair() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        let dir = g.player.body.dir;
        let i = g.realm.mobs.spawn(&g.realm.world, Kind::Cow, dir, 51.0);
        let id = g.realm.mobs.list[i].id;
        g.target_mob = Some(i);
        let mut hud = Hud::from_buf(Vec::new(), 1280., 720.);
        hud.labels = Some(Vec::new());
        g.draw_debug(&mut hud);
        let want = format!("Target Cow {id}");
        assert!(hud.labels.unwrap().iter().any(|(_, l)| *l == want), "no {want} line");
    }

    #[test]
    fn settings_overlay_labels_fit_without_overlap() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        for (w, h, help) in [(1280.,720.,false), (800.,600.,false), (1280.,720.,true), (800.,600.,true)] {
            let mut hud = Hud::from_buf(Vec::new(), w, h);
            hud.labels = Some(Vec::new());
            g.creative = help;
            if help { g.draw_help(&mut hud); } else { g.draw_settings(&mut hud); }
            let labels = hud.labels.as_ref().unwrap();
            assert!(labels.len() >= 10);
            for (i, ([l, t, r, b], lbl)) in labels.iter().enumerate() {
                assert!(*l >= 6. && *t >= 6. && *r <= w - 6. && *b <= h - 6., "{lbl} out of bounds at {w}x{h}");
                for ([x, y, u, v], other) in &labels[..i] {
                    assert!(r <= x || u <= l || b <= y || v <= t, "{other} overlaps {lbl} at {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn pause_menu_buttons_hover_keyboard_and_layout() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        for (w, h) in [(1280., 720.), (800., 600.)] {
            g.open_pause();
            let mut hud = Hud::from_buf(Vec::new(), w, h);
            hud.labels = Some(Vec::new());
            g.draw_pause(&mut hud);
            let labels = hud.labels.as_ref().unwrap();
            assert_eq!(labels.len(), 8);
            for (i, ([l, t, r, b], lbl)) in labels.iter().enumerate() {
                assert!(*l >= 6. && *t >= 6. && *r <= w - 6. && *b <= h - 6., "{lbl} out of bounds at {w}x{h}");
                for ([x, y, u, v], other) in &labels[..i] {
                    assert!(r <= x || u <= l || b <= y || v <= t, "{other} overlaps {lbl} at {w}x{h}");
                }
            }
        }
        g.screen = (1280., 720.);
        g.open_pause();
        let layout = Game::pause_layout(1280., 720.);
        let center = |i: usize| {
            let r = layout.buttons[i].0;
            ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5)
        };
        // Hover moves selection, Up/Down wrap, Enter activates
        let (x, y) = center(2);
        g.pause_hover(x, y);
        assert_eq!(g.pause_sel, 2);
        assert_eq!(g.pause_key(KeyCode::ArrowDown), PauseAction::None);
        assert_eq!(g.pause_sel, 3);
        assert_eq!(g.pause_key(KeyCode::Enter), PauseAction::QuitGame);
        assert_eq!(g.pause_key(KeyCode::ArrowUp), PauseAction::None);
        assert_eq!(g.pause_sel, 2);
        assert_eq!(g.pause_key(KeyCode::Enter), PauseAction::SaveToMenu);
        // Click Settings opens settings while keeping pause active; Back returns to pause
        let (sx, sy) = center(1);
        assert_eq!(g.pause_click(sx, sy), PauseAction::None);
        assert!(g.settings_open && g.pause_open);
        assert!(g.overlay_key(KeyCode::Escape));
        assert!(!g.settings_open && g.pause_open && !g.regrab);
        // Click Resume closes pause and requests regrab
        let (rx, ry) = center(0);
        assert_eq!(g.pause_click(rx, ry), PauseAction::None);
        assert!(!g.pause_open && g.regrab);
        // Escape while paused resumes
        g.open_pause();
        g.regrab = false;
        assert_eq!(g.pause_key(KeyCode::Escape), PauseAction::None);
        assert!(!g.pause_open && g.regrab);
    }

    #[test]
    fn single_player_pause_freezes_world_simulation() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: false });
        g.safe = 0.0;
        let tile = g.player.body.tile;
        // Put player in mid-air so gravity would pull them down
        g.player.body.y = 65.0;
        g.player.body.vy = -3.0;
        g.player.body.on_ground = false;
        // Place water above air so fluids would flow
        g.realm.world.set_edit(tile, 55, world::WATER);
        // Spawn a creature nearby
        let mob_dir = g.realm.world.grid.center(g.realm.world.grid.neighbors(tile)[0]);
        g.realm.mobs.spawn(&g.realm.world, Kind::Mossback, mob_dir, 51.01);
        let t0 = g.time;
        let y0 = g.player.body.y;
        let vy0 = g.player.body.vy;
        let food0 = g.needs.vitals.food;
        let mob0 = g.realm.mobs.list[0].body.dir;
        let water_below0 = g.realm.world.get(tile, 54);
        g.open_pause();
        assert!(g.is_paused());
        for _ in 0..30 {
            g.update(STEP);
        }
        assert_eq!(g.time, t0, "time froze");
        assert_eq!(g.player.body.y, y0, "falling froze");
        assert_eq!(g.player.body.vy, vy0, "velocity froze");
        assert_eq!(g.needs.vitals.food, food0, "hunger froze");
        assert_eq!(g.realm.mobs.list[0].body.dir, mob0, "creatures froze");
        assert_eq!(g.realm.world.get(tile, 54), water_below0, "fluids froze");
        g.close_pause();
        for _ in 0..30 {
            g.update(STEP);
        }
        assert!(g.time > t0, "time resumes");
        assert!(g.player.body.y < y0, "falling resumes");
    }
}
