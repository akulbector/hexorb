use super::*;
use crate::defs::items::ArmourSlot;

/// Rectangles (left, top, right, bottom in eighths of the icon) that make
/// each armour icon.
fn armour_shape(slot: ArmourSlot) -> &'static [[f32; 4]] {
    match slot {
        ArmourSlot::Head => &[[2.5, 1.2, 5.5, 2.0], [1.5, 2.0, 6.5, 4.0], [1.5, 4.0, 2.6, 6.2], [5.4, 4.0, 6.5, 6.2]],
        ArmourSlot::Body => &[[0.8, 1.5, 7.2, 3.0], [2.0, 3.0, 6.0, 6.6]],
        ArmourSlot::Legs => &[[2.0, 1.2, 6.0, 2.6], [2.0, 2.6, 3.6, 6.8], [4.4, 2.6, 6.0, 6.8]],
        ArmourSlot::Feet => &[[1.2, 3.4, 3.2, 6.8], [0.6, 5.4, 3.2, 6.8], [4.8, 3.4, 6.8, 6.8], [4.8, 5.4, 7.4, 6.8]],
    }
}

/// The placed block's side face drawn pixel by pixel from its look, with
/// a fire opening for blocks that have one.
fn draw_block_icon(hud: &mut Hud, x: f32, y: f32, size: f32, item: Item) {
    let rgba = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
    let u = size / 8.0;
    let Some(block) = item.def().places else {
        hud.rect(x, y, x + size, y + size, [1.0, 0.0, 1.0, 1.0]);
        return;
    };
    let def = block.def();
    if def.marker {
        hud.rect(x + 3.4 * u, y + 3.0 * u, x + 4.6 * u, y + 7.5 * u, rgba(def.look.c));
        hud.rect(x + 2.0 * u, y + 0.8 * u, x + 6.0 * u, y + 3.6 * u, rgba(def.look.b));
        return;
    }
    if let Some(kind) = def.climb {
        match kind {
            crate::defs::blocks::Climb::Wall => {
                hud.rect(x + 1.2 * u, y + 0.5 * u, x + 2.4 * u, y + 7.5 * u, rgba(def.look.b));
                hud.rect(x + 5.6 * u, y + 0.5 * u, x + 6.8 * u, y + 7.5 * u, rgba(def.look.b));
                for r in [1.4, 3.1, 4.8, 6.4] {
                    hud.rect(x + 1.8 * u, y + r * u, x + 6.2 * u, y + (r + 0.8) * u, rgba(def.look.a));
                }
            }
            crate::defs::blocks::Climb::Hang => {
                hud.rect(x + 3.4 * u, y + 0.4 * u, x + 4.6 * u, y + 7.6 * u, rgba(def.look.a));
                for r in [1.6, 3.8, 6.0] {
                    hud.rect(x + 2.7 * u, y + r * u, x + 5.3 * u, y + (r + 0.9) * u, rgba(def.look.b));
                }
            }
        }
        return;
    }
    for py in 0..8 {
        for px in 0..8 {
            let skip = match def.shape {
                crate::defs::blocks::Shape::Half => py < 4,
                crate::defs::blocks::Shape::Step => py < 4 && px < 4,
                crate::defs::blocks::Shape::Hatch => !(1..=6).contains(&py),
                crate::defs::blocks::Shape::Full => false,
            };
            if skip {
                continue;
            }
            if let Some(c) = def.look.side_pixel(px, py, block.0 as u32) {
                let (l, t) = (x + px as f32 * u, y + py as f32 * u);
                hud.rect(l, t, l + u, t + u, rgba(c));
            }
        }
    }
    if def.shape == crate::defs::blocks::Shape::Hatch {
        hud.rect(x + 3.0 * u, y + 3.4 * u, x + 5.0 * u, y + 4.6 * u, [0.76, 0.78, 0.82, 1.0]);
    }
    if let Some(fire) = def.icon_fire {
        hud.rect(x + 1.5 * u, y + 3.0 * u, x + 6.5 * u, y + 7.0 * u, [0.08, 0.06, 0.06, 1.0]);
        hud.rect(x + 2.5 * u, y + 5.0 * u, x + 5.5 * u, y + 7.0 * u, rgba(fire));
        hud.rect(x + 3.5 * u, y + 4.0 * u, x + 4.5 * u, y + 5.0 * u, rgba(fire));
    }
}

impl Game {
    pub(super) fn draw_item_icon(hud: &mut Hud, x: f32, y: f32, size: f32, item: Item) {
        let rgba = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        let u = size / 8.0;
        if let Some(kind) = item.def().summons {
            super::calls::picture(hud, x, y, size, kind);
            return;
        }
        let handle = |hud: &mut Hud| {
            for i in 0..6 {
                let fx = x + (1.0 + i as f32) * u;
                let fy = y + (6.0 - i as f32) * u;
                hud.rect(fx, fy, fx + u, fy + u, [0.5, 0.36, 0.2, 1.0]);
            }
        };
        if (item.def().bucket.is_some() || item.def().returns.is_some()) && let Model::Ingot(colour)=item.def().model {
            hud.rect(x+u,y+2.*u,x+7.*u,y+6.*u,[0.69,0.36,0.15,1.]);
            hud.rect(x+2.*u,y+6.*u,x+6.*u,y+7.*u,[0.47,0.24,0.11,1.]);
            hud.rect(x+u,y+u,x+7.*u,y+2.*u,[1.,0.68,0.4,1.]);
            let liquid=if item.def().bucket==Some(AIR){[0.28,0.16,0.12]}else{colour};
            hud.rect(x+1.5*u,y+2.*u,x+6.5*u,y+4.*u,rgba(liquid));
            return;
        }
        match item.def().model {
            Model::Block => draw_block_icon(hud, x, y, size, item),
            Model::Stick => handle(hud),
            Model::Pick(c) => {
                handle(hud);
                hud.rect(x + 3.0 * u, y + 0.5 * u, x + 7.5 * u, y + 1.6 * u, rgba(c));
                hud.rect(x + 6.4 * u, y + 0.5 * u, x + 7.5 * u, y + 4.5 * u, rgba(c));
            }
            Model::Shovel(c) => {
                handle(hud);
                hud.rect(x + 5.0 * u, y + 0.5 * u, x + 7.5 * u, y + 3.0 * u, rgba(c));
            }
            Model::Axe(c) => {
                handle(hud);
                hud.rect(x + 4.0 * u, y + 0.5 * u, x + 7.5 * u, y + 3.5 * u, rgba(c));
                hud.rect(x + 5.5 * u, y + 3.5 * u, x + 7.5 * u, y + 4.8 * u, rgba(c));
            }
            Model::Sword(c) => {
                hud.rect(x + 0.8 * u, y + 5.8 * u, x + 2.4 * u, y + 7.4 * u, [0.5, 0.36, 0.2, 1.0]);
                hud.rect(x + 1.5 * u, y + 4.4 * u, x + 3.8 * u, y + 5.6 * u, [0.45, 0.34, 0.22, 1.0]);
                hud.rect(x + 2.4 * u, y + 5.0 * u, x + 3.6 * u, y + 6.4 * u, [0.45, 0.34, 0.22, 1.0]);
                for i in 0..5 {
                    let fx = x + (2.6 + i as f32 * 0.9) * u;
                    let fy = y + (4.2 - i as f32 * 0.9) * u;
                    hud.rect(fx, fy, fx + 1.4 * u, fy + 1.4 * u, rgba(c));
                }
            }
            Model::Gem(c) => {
                hud.rect(x + size * 0.3, y + size * 0.2, x + size * 0.7, y + size * 0.8, rgba(c));
                hud.rect(x + size * 0.15, y + size * 0.4, x + size * 0.85, y + size * 0.6, rgba(c));
            }
            Model::Chunk(c) => {
                hud.rect(x + 2.0 * u, y + 2.0 * u, x + 6.5 * u, y + 6.0 * u, rgba(c));
                hud.rect(x + 1.5 * u, y + 3.2 * u, x + 7.0 * u, y + 5.2 * u, rgba(c));
            }
            Model::Ingot(c) => {
                hud.rect(x + 1.2 * u, y + 3.0 * u, x + 6.8 * u, y + 5.6 * u, rgba(c));
                let hi = [(c[0] * 1.15).min(1.0), (c[1] * 1.15).min(1.0), (c[2] * 1.15).min(1.0), 1.0];
                hud.rect(x + 2.0 * u, y + 2.2 * u, x + 6.0 * u, y + 3.2 * u, hi);
            }
            Model::Armour(slot, c) => {
                for &[l, t, r, b] in armour_shape(slot) {
                    hud.rect(x + l * u, y + t * u, x + r * u, y + b * u, rgba(c));
                }
            }
            Model::Sling(c) => {
                let cord = [0.82, 0.78, 0.7, 1.0];
                for i in 0..4 {
                    let f = i as f32;
                    hud.rect(x + (1.0 + f) * u, y + (1.0 + f) * u, x + (1.8 + f) * u, y + (1.8 + f) * u, cord);
                    hud.rect(x + (6.2 - f) * u, y + (1.0 + f) * u, x + (7.0 - f) * u, y + (1.8 + f) * u, cord);
                }
                hud.rect(x + 2.6 * u, y + 4.6 * u, x + 5.4 * u, y + 6.8 * u, rgba(c));
            }
            Model::Seed(c) => {
                let tip = [(c[0] * 1.15).min(1.0), (c[1] * 1.15).min(1.0), (c[2] * 1.15).min(1.0), 1.0];
                for (dx, dy) in [(1.5, 4.2), (3.8, 2.0), (4.6, 4.8)] {
                    hud.rect(x + dx * u, y + dy * u, x + (dx + 1.8) * u, y + (dy + 1.8) * u, rgba(c));
                    hud.rect(x + (dx + 0.4) * u, y + (dy - 0.6) * u, x + (dx + 1.4) * u, y + dy * u, tip);
                }
            }
            Model::Raft(c) => {
                let dark = [c[0] * 0.65, c[1] * 0.65, c[2] * 0.65, 1.0];
                // Three lashed hexagonal logs + cross ties + steering oar.
                for dy in [2.0, 3.6, 5.2] {
                    hud.rect(x + 0.8 * u, y + dy * u, x + 7.2 * u, y + (dy + 1.2) * u, rgba(c));
                }
                hud.rect(x + 2.0 * u, y + 1.8 * u, x + 2.7 * u, y + 6.6 * u, dark);
                hud.rect(x + 5.3 * u, y + 1.8 * u, x + 6.0 * u, y + 6.6 * u, dark);
                hud.rect(x + 3.4 * u, y + 0.6 * u, x + 4.4 * u, y + 2.2 * u, [0.5, 0.36, 0.2, 1.0]);
            }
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
            draw_disconnected(hud);
            return;
        }
        if self.help {
            self.draw_help(hud);
            return;
        }
        if self.settings_open {
            self.draw_settings(hud);
            return;
        }
        if self.craft_open {
            if self.inv_ui.palette.open { self.draw_palette(hud); } else { self.draw_inv_screen(hud); }
            return;
        }
        if !self.orbit {
            self.draw_screen_tints_and_crosshair(hud);
            self.draw_wayglass(hud);
        }
        self.draw_travel(hud);
        let hotbar_top = self.draw_hotbar(hud);
        self.draw_health(hud);
        self.draw_needs(hud);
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
                Self::draw_item_icon(hud, x + 6.0 * s, y0 + 6.0 * s, slot - 12.0 * s, st.item);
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

pub(super) fn disconnect_buttons(w: f32, h: f32) -> [(KeyCode, &'static str, [f32; 4]); 2] {
    let s = text::ui_scale(w, h);
    [(KeyCode::Enter, "Menu", -138.), (KeyCode::Escape, "Quit", 8.)].map(|(key, label, dx)| {
        let x = w / 2. + dx * s;
        (key, label, [x, h / 2., x + 130. * s, h / 2. + 42. * s])
    })
}

fn draw_disconnected(hud: &mut Hud) {
    let (w, h, s) = (hud.w, hud.h, hud.scale);
    hud.rect(0., h / 2. - 74. * s, w, h / 2. + 68. * s, [0., 0., 0., 0.8]);
    let title = "Disconnected";
    hud.text((w - Hud::text_width(title, 2.5 * s)) / 2., h / 2. - 41. * s, title, 2.5 * s, [1., 0.7, 0.5, 1.]);
    for (_, label, [x, y, r, b]) in disconnect_buttons(w, h) {
        hud.rect(x, y, r, b, [0.18, 0.25, 0.36, 1.]);
        hud.text((x + r - Hud::text_width(label, 2. * s)) / 2., y + 14. * s, label, 2. * s, [1.; 4]);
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
        assert_eq!(labels, vec!["7"], "durable items draw durability bars, not a count of 1");
    }

    #[test]
    fn furnace_icon_shows_an_opening_that_plain_blocks_lack() {
        let rects = |item| {
            let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
            Game::draw_item_icon(&mut hud, 10.0, 10.0, 32.0, item);
            hud.v.len()
        };
        assert!(rects(craft::FURNACE) > rects(craft::STONE));
    }
}
