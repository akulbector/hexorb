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
    ("Ctrl / R", "Sprint"),
    ("Space", "Jump / swim / rise"),
    ("Shift", "Descend"),
    ("Left click", "Hit / dig (hold)"),
    ("Right click", "Place / use"),
    ("Hold right", "Eat / draw / guard"),
    ("1-9 / wheel", "Select slot"),
    ("Q / Shift Q", "Drop one / stack"),
    ("E / C", "Inventory / craft"),
    ("Esc", "Release mouse"),
    ("Esc twice", "Save and quit"),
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
            match key {
                KeyCode::Escape => {
                    self.settings_open = false;
                    self.regrab = true;
                }
                KeyCode::ArrowLeft | KeyCode::KeyA => self.view_distance = self.view_distance.prev(),
                KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                    self.view_distance = self.view_distance.next();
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

    pub(super) fn settings_buttons(w: f32, h: f32) -> [([f32; 4], bool); 2] {
        let s = text::ui_scale(w, h);
        let bw = (260. * s).min(w - 40. * s);
        let bh = 34. * s;
        let x0 = (w - bw) * 0.5;
        let y0 = h * 0.5 - 24. * s;
        [([x0, y0, x0 + bw, y0 + bh], true), ([x0, y0 + bh + 12. * s, x0 + bw, y0 + 2. * bh + 12. * s], false)]
    }

    pub(super) fn settings_click(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        for ([l, t, r, b], is_view) in Self::settings_buttons(w, h) {
            if x >= l && x <= r && y >= t && y <= b {
                if is_view {
                    self.view_distance = self.view_distance.next();
                } else {
                    self.settings_open = false;
                    self.regrab = true;
                }
                return;
            }
        }
    }

    pub(super) fn draw_settings(&self, hud: &mut Hud) {
        let (w, h, s) = (hud.w, hud.h, hud.scale);
        let pw = (310. * s).min(w - 24. * s);
        let ph = 158. * s;
        let left = (w - pw) * 0.5;
        let top = (h - ph) * 0.5;
        hud.rect(left, top, left + pw, top + ph, PANEL);
        let title = "Settings";
        let tpx = Hud::fit_px(title, 2.4 * s, pw - 20. * s);
        hud.text((w - Hud::text_width(title, tpx)) * 0.5, top + 14. * s, title, tpx, GOLD);
        let view_label = format!("View: {}", self.view_distance.name());
        for (i, ([l, t, r, b], is_view)) in Self::settings_buttons(w, h).into_iter().enumerate() {
            let label = if is_view { view_label.as_str() } else { "Done" };
            let fill = if i == 0 { [0.20, 0.28, 0.42, 0.96] } else { [0.16, 0.20, 0.30, 0.96] };
            hud.rect(l, t, r, b, fill);
            let px = Hud::fit_px(label, 2.0 * s, r - l - 14. * s);
            let tw = Hud::text_width(label, px);
            hud.text((l + r - tw) * 0.5, t + (b - t - 7. * px) * 0.5, label, px, WHITE);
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
                let y = top + (61. + i as f32 * 23.5) * s;
                if col == 1 && i == 7 {
                    hud.rect(x, y - 7. * s, x + 331. * s, y - 6. * s, [0.45, 0.52, 0.65, 0.7]);
                }
                let key_px = Hud::fit_px(key, 1.65 * s, 143. * s);
                hud.text(x, y, key, key_px, [0.56, 0.85, 1., 1.]);
                hud.text(x + 154. * s, y, action, Hud::fit_px(action, 1.65 * s, 181. * s), WHITE);
            }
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
        let p = b.feet_world(self.world.spec());
        let mut lines = vec![
            format!("{:.2} ms", self.frame_ms),
            format!("XYZ  {:.1}  {:.1}  {:.1}", p.x, p.y, p.z),
            format!("Tile {}   Layer {:.1}   {}", b.tile, b.y, self.world.biome(b.tile).name()),
            format!("Mobs {}   Drops {}", self.mobs.list.len(), self.drops.list.len()),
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
        if let Some(c) = &self.coarse {
            let st = c.stats;
            lines.push(format!(
                "View {}   Coarse {} ({}k tris, {} cached)",
                self.view_distance.name(),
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
}
