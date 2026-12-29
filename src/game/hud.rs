use super::*;
use crate::defs::{icons, sprites};

/// A 16 by 16 picture filling the square at (x, y) of side `size`. Each
/// row is drawn as runs of one colour.
pub(super) fn draw_pixels(hud: &mut Hud, x: f32, y: f32, size: f32, pixels: &icons::Pixels) {
    let u = size / sprites::SIZE as f32;
    for (row, line) in pixels.iter().enumerate() {
        let mut col = 0;
        while col < line.len() {
            let Some(c) = line[col] else {
                col += 1;
                continue;
            };
            let start = col;
            while col < line.len() && line[col] == Some(c) {
                col += 1;
            }
            let top = y + row as f32 * u;
            hud.rect(x + start as f32 * u, top, x + col as f32 * u, top + u, [c[0], c[1], c[2], 1.0]);
        }
    }
}

/// Where world position `pos` falls on the screen for view-projection
/// `vp`, kept at least `margin` from the edges, and whether it is off
/// screen (then the point sits at the edge on its side, or at the bottom
/// edge when it is behind the camera).
pub(super) fn screen_mark(hud: &Hud, vp: Mat4, pos: Vec3, margin: f32) -> (f32, f32, bool) {
    let clip = vp * pos.extend(1.0);
    let behind = clip.w <= 1e-4;
    let (mut nx, mut ny) = (clip.x / clip.w.abs().max(1e-4), clip.y / clip.w.abs().max(1e-4));
    if behind {
        nx = -nx.signum();
        ny = -1.0;
    }
    let edge = behind || nx.abs() > 0.95 || ny.abs() > 0.92;
    let x = ((nx.clamp(-0.95, 0.95) + 1.0) * 0.5 * hud.w).clamp(margin, hud.w - margin);
    let y = ((1.0 - ny.clamp(-0.92, 0.92)) * 0.5 * hud.h).clamp(margin, hud.h - margin);
    (x, y, edge)
}

/// A filled diamond of half size `r` centred on (`x`, `y`), from rows of
/// rectangles.
pub(super) fn diamond(hud: &mut Hud, x: f32, y: f32, r: f32, col: [f32; 4]) {
    let rows = 6;
    let h = r / rows as f32;
    for j in 0..rows {
        // narrow at the tips, widest in the middle
        let half = r * (j + 1) as f32 / rows as f32;
        let top = y - r + j as f32 * h;
        hud.rect(x - half, top, x + half, top + h, col);
        let bottom = y + r - (j + 1) as f32 * h;
        hud.rect(x - half, bottom, x + half, bottom + h, col);
    }
}

/// Sprite `s` filling the square at (x, y) of side `size`.
pub(super) fn draw_sprite(hud: &mut Hud, x: f32, y: f32, size: f32, s: &sprites::Sprite) {
    draw_pixels(hud, x, y, size, &icons::sprite_pixels(s));
}

impl Game {
    /// The inventory picture of `item` filling the square at (x, y) of side
    /// `size`.
    pub(super) fn draw_item_icon(hud: &mut Hud, x: f32, y: f32, size: f32, item: Item) {
        hud.hover(x + size/2., y + size/2., size * 0.65, item.name());
        if let Some(kind) = item.def().summons {
            super::calls::picture(hud, x, y, size, kind);
            return;
        }
        if let Some(pixels) = icons::pixels(item) {
            draw_pixels(hud, x, y, size, pixels);
        }
    }

    pub(super) fn draw_durability_bar(hud: &mut Hud, x: f32, y: f32, w: f32, h: f32, cur: u16, max: u16) {
        if max == 0 {
            return;
        }
        let frac = (cur as f32 / max as f32).clamp(0.0, 1.0);
        let col = if frac > 0.5 {
            [0.25, 0.85, 0.30, 1.0]
        } else if frac > 0.25 {
            [0.95, 0.80, 0.20, 1.0]
        } else {
            [0.92, 0.25, 0.20, 1.0]
        };
        hud.rect(x, y, x + w, y + h, [0.08, 0.08, 0.08, 0.85]);
        if frac > 0.0 {
            hud.rect(x, y, x + w * frac, y + h, col);
        }
    }

    pub(super) fn hud(&mut self, w: f32, h: f32) {
        let mut hud = Hud::from_buf(std::mem::take(&mut self.hud_buf), w, h);
        self.paint_hud(&mut hud);
        self.hud_buf = hud.v;
    }

    pub(super) fn paint_hud(&self, hud: &mut Hud) {
        if self.lost_reason().is_some() {
            draw_disconnected(hud, self.disconnect_sel);
            return;
        }
        if self.help {
            self.draw_help(hud);
            return;
        }
        if self.goals_open {
            hud.pointer = Some(self.cursor);
            self.draw_goals_screen(hud);
            hud.show_hint();
            return;
        }
        if self.settings_open {
            self.draw_settings(hud);
            return;
        }
        if self.pause_open {
            self.draw_pause(hud);
            return;
        }
        if self.craft_open {
            if let Some(reader) = &self.inv_ui.reader { return self.draw_book(hud, reader); }
            if let Some(view) = self.inv_ui.guide { return self.draw_guide(hud, view); }
            let ui = &self.inv_ui;
            if ui.bench.is_some() || ui.mending.is_some() || ui.upgrade.is_some() || ui.beacon.is_some() || ui.deal.is_some() || ui.store.is_some() {
                hud.pointer = Some(self.cursor);
            }
            if ui.palette.open { self.draw_palette(hud); } else { self.draw_inv_screen(hud); }
            hud.show_hint();
            return;
        }
        if !self.orbit {
            self.draw_farglass(hud);
            self.draw_screen_tints_and_crosshair(hud);
            self.draw_wayglass(hud);
            self.draw_seeker(hud);
            self.draw_keeper_bar(hud);
            self.draw_quake_bar(hud);
            self.draw_raid_bar(hud);
            self.draw_raider_marks(hud);
            self.draw_tutorial_marker(hud);
        }
        self.draw_travel(hud);
        self.draw_ending(hud);
        let hotbar_top = self.draw_hotbar(hud);
        self.draw_xp(hud,hotbar_top);
        self.draw_health(hud);
        self.draw_needs(hud);
        self.draw_goal_toast(hud);
        self.draw_tutorial(hud);
        if self.draw_chat(hud, hotbar_top) { return; }
        if self.debug {
            self.draw_debug(hud);
        }
        let s = hud.scale;
        let y = hotbar_top - 32. * s;
        if self.message.1 > 0. {
            self.draw_notice(hud, y);
        } else if let Some(r) = self.remotes.iter().find(|r| Some(r.id) == self.target_player) {
            let px = Hud::fit_px(&r.name, 2. * s, hud.w - 28. * s);
            hud.text((hud.w - Hud::text_width(&r.name, px)) / 2., y, &r.name, px, [1.0; 4]);
            Self::draw_durability_bar(hud, hud.w / 2. - 40. * s, y + 16. * s, 80. * s, 4. * s, r.health.ceil() as u16, MAX_HEALTH as u16);
        }
    }

    fn draw_screen_tints_and_crosshair(&self, hud: &mut Hud) {
        let (w, h, s) = (hud.w, hud.h, hud.scale);
        if self.eye_fluid == Some(false) {
            hud.rect(0.0, 0.0, w, h, [0.06, 0.24, 0.44, 0.16]);
        }
        if self.eye_fluid == Some(true) {
            hud.rect(0.0, 0.0, w, h, [1.0, 0.32, 0.04, 0.32]);
        }
        if self.sleeping {
            hud.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.03, 0.7]);
            let (asleep, total) = self.sleep_count();
            if total > 1 && asleep < total {
                let label = format!("{asleep}/{total}");
                let px = 3. * s;
                hud.text((w - Hud::text_width(&label, px)) * 0.5, h * 0.5 - 46. * s, &label, px, [1.; 4]);
            }
        }
        let (cx, cy) = (w * 0.5, h * 0.5);
        let l = 10.0 * s;
        let t = 1.5 * s;
        let cc = if self.target_mob.is_some() { [1.0, 0.4, 0.3, 0.95] } else { [1.0, 1.0, 1.0, 0.85] };
        hud.rect(cx - l, cy - t, cx + l, cy + t, cc);
        hud.rect(cx - t, cy - l, cx + t, cy + l, cc);
        // dig progress, or how far a launcher is drawn (white when a throw would fly)
        let bar = match self.dig {
            Some((_, p)) => Some((p, [1.0, 0.85, 0.3, 0.95])),
            None if self.needs.bite>0. => Some((self.needs.bite,[1.,0.73,0.23,1.])),
            None if self.inv.slot(self.hotbar).is_some_and(|st| st.charge != 0) => Some((1.0, [0.35, 0.96, 0.56, 0.95])),
            None => Some(self.draw_fraction()).filter(|&f| f > 0.0).map(|f| {
                (f, if f >= shots::MIN_POWER { [1.0, 1.0, 1.0, 0.95] } else { [0.6, 0.6, 0.6, 0.8] })
            }),
        };
        if let Some((p, colour)) = bar {
            let bw = 60.0 * s;
            hud.rect(cx - bw * 0.5, cy + 18.0 * s, cx + bw * 0.5, cy + 24.0 * s, [0.0, 0.0, 0.0, 0.6]);
            hud.rect(cx - bw * 0.5, cy + 18.0 * s, cx - bw * 0.5 + bw * p, cy + 24.0 * s, colour);
        }
        if let Some(tool) = self.tool_needed() {
            // a red-framed picture of the tool that would give a drop, right of the dig bar
            let (x, y, size) = (cx + 36.0 * s, cy + 10.0 * s, 22.0 * s);
            hud.rect(x - 2.0 * s, y - 2.0 * s, x + size + 2.0 * s, y + size + 2.0 * s, [0.85, 0.15, 0.12, 0.9]);
            hud.rect(x, y, x + size, y + size, [0.0, 0.0, 0.0, 0.7]);
            Self::draw_item_icon(hud, x + 2.0 * s, y + 2.0 * s, size - 4.0 * s, tool);
        }
    }

    /// While digging a block the held item cannot harvest, the weakest tool that can.
    pub(super) fn tool_needed(&self) -> Option<Item> {
        let ((tile, layer), _) = self.dig?;
        craft::tool_needed(self.realm.world.get(tile, layer), self.held())
    }

    fn draw_hotbar(&self, hud: &mut Hud) -> f32 {
        let (w, h, s) = (hud.w, hud.h, hud.scale);
        let slot = 44.0 * s;
        let gap = 6.0 * s;
        let total = 9.0 * slot + 8.0 * gap;
        let x0 = (w - total) * 0.5;
        let y0 = h - slot - 14.0 * s;
        hud.rect(x0 - gap, y0 - gap, x0 + total + gap, y0 + slot + gap, [0.0, 0.0, 0.0, 0.45]);
        for i in 0..9 {
            let x = x0 + i as f32 * (slot + gap);
            if i == self.hotbar {
                hud.rect(x - 3.0 * s, y0 - 3.0 * s, x + slot + 3.0 * s, y0 + slot + 3.0 * s, [1.0, 1.0, 1.0, 0.95]);
                hud.rect(x, y0, x + slot, y0 + slot, [0.15, 0.15, 0.15, 1.0]);
            }
            if let Some(st) = self.inv.slot(i) {
                self.gear_icon(hud,x+slot/2.,y0+slot/2.,slot-12.*s,st);
                if st.item == craft::GUIDE_BOOK && self.tutorial.rec.unread != 0 {
                    // a new page to read
                    hud.hex(x + slot - 7. * s, y0 + 7. * s, 4.5 * s, [1.0, 0.82, 0.3, 1.0]);
                }
                if st.max_durability() > 0 {
                    Self::draw_durability_bar(hud, x + 3.0 * s, y0 + slot - 6.0 * s, slot - 6.0 * s, 3.0 * s, st.durability, st.max_durability());
                } else {
                    let t = format!("{}", st.count);
                    let tw = Hud::text_width(&t, s * 1.5);
                    hud.text(x + slot - tw - 2.0 * s, y0 + slot - 12.0 * s, &t, s * 1.5, [1.0; 4]);
                }
            }
        }
        y0
    }

    fn draw_health(&self, hud: &mut Hud) {
        let s = hud.scale;
        let hp = self.player.health.max(0.0);
        for i in 0..10 {
            let x = 14.0 * s + i as f32 * 16.0 * s;
            let y = 14.0 * s;
            let fill = ((hp - i as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
            hud.rect(x, y, x + 13.0 * s, y + 11.0 * s, [0.2, 0.0, 0.0, 0.7]);
            if fill > 0.0 {
                hud.rect(x, y, x + 13.0 * s * fill, y + 11.0 * s, [0.9, 0.12, 0.12, 1.0]);
            }
        }
    }

    fn draw_notice(&self, hud: &mut Hud, y: f32) {
        let (msg, ttl) = &self.message;
        if *ttl <= 0. {
            return;
        }
        let s = hud.scale;
        let px = Hud::fit_px(msg, 2. * s, hud.w - 36. * s);
        let x = (hud.w - Hud::text_width(msg, px)) / 2.;
        let alpha = (ttl * 2.).min(1.);
        hud.rect(x - 8. * s, y - 4. * s, hud.w - x + 8. * s, y + 7. * px + 4. * s, [0., 0., 0., 0.72 * alpha]);
        hud.text(x, y, msg, px, [1., 0.95, 0.6, alpha]);
    }
}

pub(super) fn disconnect_buttons(w: f32, h: f32) -> [(bool, &'static str, [f32; 4]); 2] {
    let s = text::ui_scale(w, h);
    [(false, "Menu", -138.), (true, "Quit", 8.)].map(|(quit, label, dx)| {
        let x = w / 2. + dx * s;
        (quit, label, [x, h / 2., x + 130. * s, h / 2. + 42. * s])
    })
}

fn draw_disconnected(hud: &mut Hud, sel: Option<usize>) {
    let (w, h, s) = (hud.w, hud.h, hud.scale);
    hud.rect(0., h / 2. - 74. * s, w, h / 2. + 68. * s, [0., 0., 0., 0.8]);
    let title = "Disconnected";
    hud.text((w - Hud::text_width(title, 2.5 * s)) / 2., h / 2. - 41. * s, title, 2.5 * s, [1., 0.7, 0.5, 1.]);
    for (i, (_, label, rect)) in disconnect_buttons(w, h).into_iter().enumerate() {
        crate::menu::draw_button(hud, rect, label, sel == Some(i), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotbar_shows_durability_bars_for_slings_and_armour() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true });
        g.inv.add(craft::SLING, 1);
        g.inv.add(craft::IRON_CUIRASS, 1);
        g.inv.add(craft::STONE, 7);
        let mut hud = Hud::from_buf(Vec::new(), 1280.0, 720.0);
        hud.labels = Some(Vec::new());
        g.paint_hud(&mut hud);
        let labels: Vec<&str> = hud.labels.as_ref().unwrap().iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(labels, vec!["7","0"], "only the block count and level appear");
    }

    #[test]
    fn an_icon_is_drawn_as_runs_of_its_pixels() {
        let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
        Game::draw_item_icon(&mut hud, 0.0, 0.0, 32.0, craft::RAW_MEAT);
        let runs: usize = icons::pixels(craft::RAW_MEAT).unwrap().iter().map(|row| {
            row.iter().enumerate().filter(|&(x, c)| c.is_some() && (x == 0 || row[x - 1] != *c)).count()
        }).sum();
        assert_eq!(hud.v.len(), runs * 6);
    }
}
