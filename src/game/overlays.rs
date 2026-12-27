//! Modal controls reference and opt-in diagnostics. Neither changes the
//! simulation clock or replaces an open inventory's selection.
use super::*;

const GOLD: [f32; 4] = [1., 0.84, 0.42, 1.];
const WHITE: [f32; 4] = [0.94, 0.96, 1., 1.];
const PANEL: [f32; 4] = [0.025, 0.036, 0.063, 0.96];

const WORLD: &[(&str, &str)] = &[
    ("Click", "Capture mouse"),
    ("Mouse", "Look"),
    ("WASD", "Move"),
    ("WW / Ctrl / R", "Sprint"),
    ("Space", "Jump / swim / rise"),
    ("Shift", "Descend"),
    ("Left click", "Hit / dig (hold)"),
    ("Right click", "Place / use / trade"),
    ("Hold right", "Eat / draw / guard"),
    ("1-9 / wheel", "Select slot"),
    ("Q / Shift Q", "Drop one / stack"),
    ("E / C", "Inventory / craft"),
    ("Esc", "Release mouse"),
    ("Esc twice", "Save and quit"),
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
    ("Hold T", "Fast time"),
    ("P", "Save"),
    ("V", "Settings"),
    ("F3", "Debug"),
    ("H / Esc", "Close help"),
];

struct SettingsLayout {
    scale: f32,
    panel: [f32; 4],
    rows: Vec<([f32; 4], Option<crate::settings::SettingRow>)>,
}

impl Game {
    pub(super) fn overlay_key(&mut self, key: KeyCode) -> bool {
        if key == KeyCode::KeyH || (self.help && key == KeyCode::Escape) {
            self.help = !self.help;
            if self.help {
                self.settings_open = false;
            }
            self.pending_attack = false;
            self.pending_place = false;
            self.mouse_left = false;
            self.mouse_right = false;
            self.drawn = 0.0;
            return true;
        }
        if key == KeyCode::KeyV && !self.help && !self.craft_open {
            self.settings_open = !self.settings_open;
            if self.settings_open {
                self.ungrab = true;
            } else {
                self.regrab = true;
            }
            return true;
        }
        if self.settings_open {
            let n = crate::settings::SettingRow::ALL.len() + 1;
            match key {
                KeyCode::Escape => {
                    self.settings_open = false;
                    self.regrab = true;
                }
                KeyCode::ArrowUp | KeyCode::KeyW => self.settings_sel = (self.settings_sel + n - 1) % n,
                KeyCode::ArrowDown | KeyCode::KeyS | KeyCode::Tab => self.settings_sel = (self.settings_sel + 1) % n,
                KeyCode::ArrowLeft | KeyCode::KeyA => {
                    if let Some(&row) = crate::settings::SettingRow::ALL.get(self.settings_sel) {
                        row.step(&mut self.settings, -1);
                        if !self.smoke {
                            self.settings.save_default();
                        }
                    }
                }
                KeyCode::ArrowRight | KeyCode::KeyD => {
                    if let Some(&row) = crate::settings::SettingRow::ALL.get(self.settings_sel) {
                        row.step(&mut self.settings, 1);
                        if !self.smoke {
                            self.settings.save_default();
                        }
                    }
                }
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                    if let Some(&row) = crate::settings::SettingRow::ALL.get(self.settings_sel) {
                        row.step(&mut self.settings, 1);
                        if !self.smoke {
                            self.settings.save_default();
                        }
                    } else {
                        self.settings_open = false;
                        self.regrab = true;
                    }
                }
                _ => {}
            }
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
        let bw = (350.0 * s).min(w - 40.0 * s);
        let bh = 28.0 * s;
        let gap = 7.0 * s;
        let pw = (bw + 32.0 * s).min(w - 20.0 * s);
        let top_pad = 46.0 * s;
        let total_rows = rows.len() + 1;
        let ph = top_pad + total_rows as f32 * bh + (total_rows - 1) as f32 * gap + 18.0 * s;
        let left = (w - pw) * 0.5;
        let top = (h - ph) * 0.5;
        let x0 = (w - bw) * 0.5;
        let mut y = top + top_pad;
        let mut rects = Vec::with_capacity(total_rows);
        for row in rows {
            rects.push(([x0, y, x0 + bw, y + bh], Some(row)));
            y += bh + gap;
        }
        y += 4.0 * s;
        rects.push(([x0, y, x0 + bw, y + bh], None));
        SettingsLayout { scale: s, panel: [left, top, left + pw, top + ph], rows: rects }
    }

    pub(super) fn settings_click(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        let layout = Self::settings_layout(w, h);
        for (i, ([l, t, r, b], row)) in layout.rows.into_iter().enumerate() {
            if x >= l && x <= r && y >= t && y <= b {
                self.settings_sel = i;
                if let Some(row) = row {
                    let frac = (x - l) / (r - l).max(1.0);
                    if row == crate::settings::SettingRow::Fov {
                        let bar_frac = ((frac - 0.34) / 0.38).clamp(0.0, 1.0);
                        row.set_fraction(&mut self.settings, bar_frac);
                    } else {
                        row.step(&mut self.settings, 1);
                    }
                    if !self.smoke {
                        self.settings.save_default();
                    }
                } else {
                    self.settings_open = false;
                    self.regrab = true;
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
            if let Some(row) = row {
                crate::settings::draw_row(hud, rect, row, &self.settings, selected);
            } else {
                let [l, t, r, b] = rect;
                let fill = if selected { [0.22, 0.31, 0.47, 0.96] } else { [0.16, 0.20, 0.30, 0.96] };
                hud.rect(l, t, r, b, fill);
                let label = "Done";
                let px = Hud::fit_px(label, 1.9 * s, r - l - 14.0 * s);
                let tw = Hud::text_width(label, px);
                hud.text((l + r - tw) * 0.5, t + (b - t - 7.0 * px) * 0.5, label, px, WHITE);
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
                let spacing = if self.creative { 22. } else { 23.5 };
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
}
