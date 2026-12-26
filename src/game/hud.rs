use super::*;

const HELP1: &str = "WASD move  Space jump/swim  Ctrl sprint  LMB dig/hit  RMB place  1-9/wheel select";
const HELP2: &str = "E/C inv/craft  F fly  O orbit  M mute  T fast time  P save  Esc free mouse, Esc again quit";

impl Game {
    pub(super) fn draw_item_icon(hud: &mut Hud, x: f32, y: f32, size: f32, item: Item) {
        let rgba = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        let u = size / 8.0;
        let handle = |hud: &mut Hud| {
            for i in 0..6 {
                let fx = x + (1.0 + i as f32) * u;
                let fy = y + (6.0 - i as f32) * u;
                hud.rect(fx, fy, fx + u, fy + u, [0.5, 0.36, 0.2, 1.0]);
            }
        };
        match item.def().icon {
            Icon::Block => {
                let c = item.def().places.map_or([1.0, 0.0, 1.0], |b| b.def().icon);
                hud.rect(x, y, x + size, y + size, rgba(c));
            }
            Icon::Stick => handle(hud),
            Icon::Pick(c) => {
                handle(hud);
                hud.rect(x + 3.0 * u, y + 0.5 * u, x + 7.5 * u, y + 1.6 * u, rgba(c));
                hud.rect(x + 6.4 * u, y + 0.5 * u, x + 7.5 * u, y + 4.5 * u, rgba(c));
            }
            Icon::Shovel(c) => {
                handle(hud);
                hud.rect(x + 5.0 * u, y + 0.5 * u, x + 7.5 * u, y + 3.0 * u, rgba(c));
            }
            Icon::Axe(c) => {
                handle(hud);
                hud.rect(x + 4.0 * u, y + 0.5 * u, x + 7.5 * u, y + 3.5 * u, rgba(c));
                hud.rect(x + 5.5 * u, y + 3.5 * u, x + 7.5 * u, y + 4.8 * u, rgba(c));
            }
            Icon::Sword(c) => {
                hud.rect(x + 0.8 * u, y + 5.8 * u, x + 2.4 * u, y + 7.4 * u, [0.5, 0.36, 0.2, 1.0]);
                hud.rect(x + 1.5 * u, y + 4.4 * u, x + 3.8 * u, y + 5.6 * u, [0.45, 0.34, 0.22, 1.0]);
                hud.rect(x + 2.4 * u, y + 5.0 * u, x + 3.6 * u, y + 6.4 * u, [0.45, 0.34, 0.22, 1.0]);
                for i in 0..5 {
                    let fx = x + (2.6 + i as f32 * 0.9) * u;
                    let fy = y + (4.2 - i as f32 * 0.9) * u;
                    hud.rect(fx, fy, fx + 1.4 * u, fy + 1.4 * u, rgba(c));
                }
            }
            Icon::Gem(c) => {
                hud.rect(x + size * 0.3, y + size * 0.2, x + size * 0.7, y + size * 0.8, rgba(c));
                hud.rect(x + size * 0.15, y + size * 0.4, x + size * 0.85, y + size * 0.6, rgba(c));
            }
            Icon::Chunk(c) => {
                hud.rect(x + 2.0 * u, y + 2.0 * u, x + 6.5 * u, y + 6.0 * u, rgba(c));
                hud.rect(x + 1.5 * u, y + 3.2 * u, x + 7.0 * u, y + 5.2 * u, rgba(c));
            }
            Icon::Ingot(c) => {
                hud.rect(x + 1.2 * u, y + 3.0 * u, x + 6.8 * u, y + 5.6 * u, rgba(c));
                let hi = [(c[0] * 1.15).min(1.0), (c[1] * 1.15).min(1.0), (c[2] * 1.15).min(1.0), 1.0];
                hud.rect(x + 2.0 * u, y + 2.2 * u, x + 6.0 * u, y + 3.2 * u, hi);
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
        let s = hud.scale;
        let px = 2.0 * s;
        let white = [1.0, 1.0, 1.0, 1.0];
        if !self.orbit {
            if self.eye_fluid == Some(false) {
                hud.rect(0.0, 0.0, w, h, [0.1, 0.25, 0.6, 0.35]);
            }
            if self.eye_fluid == Some(true) {
                hud.rect(0.0, 0.0, w, h, [1.0, 0.35, 0.05, 0.45]);
            }
            if self.player.hurt_timer > 0.0 {
                hud.rect(0.0, 0.0, w, h, [0.8, 0.0, 0.0, 0.35 * self.player.hurt_timer / 0.45]);
            }
            let (cx, cy) = (w * 0.5, h * 0.5);
            let l = 10.0 * s;
            let t = 1.5 * s;
            let cc = if self.target_mob.is_some() { [1.0, 0.4, 0.3, 0.95] } else { [1.0, 1.0, 1.0, 0.85] };
            hud.rect(cx - l, cy - t, cx + l, cy + t, cc);
            hud.rect(cx - t, cy - l, cx + t, cy + l, cc);
            if let Some((_, p)) = self.dig {
                let bw = 60.0 * s;
                hud.rect(cx - bw * 0.5, cy + 18.0 * s, cx + bw * 0.5, cy + 24.0 * s, [0.0, 0.0, 0.0, 0.6]);
                hud.rect(cx - bw * 0.5, cy + 18.0 * s, cx - bw * 0.5 + bw * p, cy + 24.0 * s, [1.0, 0.85, 0.3, 0.95]);
            }
        }
        // hotbar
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
                Self::draw_item_icon(&mut hud, x + 6.0 * s, y0 + 6.0 * s, slot - 12.0 * s, st.item);
                if st.item.is_tool() {
                    Self::draw_durability_bar(&mut hud, x + 3.0 * s, y0 + slot - 6.0 * s, slot - 6.0 * s, 3.0 * s, st.durability, st.max_durability());
                } else {
                    let t = format!("{}", st.count);
                    let tw = Hud::text_width(&t, s * 1.5);
                    hud.text(x + slot - tw - 2.0 * s, y0 + slot - 12.0 * s, &t, s * 1.5, white);
                }
            }
            hud.text(x + 3.0 * s, y0 + 3.0 * s, &format!("{}", i + 1), s, [1.0, 1.0, 1.0, 0.6]);
        }
        // health
        let hp = self.player.health.max(0.0);
        hud.text(14.0 * s, 14.0 * s, &format!("Health {:.0}/{MAX_HEALTH:.0}", hp.ceil()), px, white);
        for i in 0..10 {
            let x = 14.0 * s + i as f32 * 16.0 * s;
            let y = 34.0 * s;
            let fill = ((hp - i as f32 * 2.0) / 2.0).clamp(0.0, 1.0);
            hud.rect(x, y, x + 13.0 * s, y + 11.0 * s, [0.2, 0.0, 0.0, 0.7]);
            if fill > 0.0 {
                hud.rect(x, y, x + 13.0 * s * fill, y + 11.0 * s, [0.9, 0.12, 0.12, 1.0]);
            }
        }
        // selected item
        let sel = match self.inv.slot(self.hotbar) {
            None => "Empty hand".to_string(),
            Some(st) if st.item.is_tool() => format!("{} ({}/{})", st.item.name(), st.durability, st.max_durability()),
            Some(st) => format!("{} x{}", st.item.name(), st.count),
        };
        let tw = Hud::text_width(&sel, px);
        hud.text((w - tw) * 0.5, y0 - 26.0 * s, &sel, px, white);
        // status, top right
        let status = format!(
            "{}{}{}mobs {}",
            if self.player.flying { "FLY  " } else { "" },
            if self.audio.muted() { "MUTED  " } else { "" },
            if self.is_night() { "night  " } else { "day  " },
            self.mobs.list.len()
        );
        // the status must not run into the health text on narrow windows
        let left_used = 14.0 * s + Hud::text_width("Health 20/20", px) + 16.0 * s;
        let spx = Hud::fit_px(&status, px, w - left_used - 14.0 * s);
        let tw = Hud::text_width(&status, spx);
        hud.text(w - tw - 14.0 * s, 14.0 * s, &status, spx, white);
        // LAN: who is here, and the address to join
        let mut ly = 14.0 * s + 12.0 * px;
        let mut lan_lines: Vec<String> = Vec::new();
        match &self.role {
            Role::Host(hn) => lan_lines.push(format!("Hosting at {}", hn.address)),
            Role::Guest(g) => lan_lines.push(format!("Playing on {}'s world", g.host_name)),
            Role::Single => {}
        }
        if !matches!(self.role, Role::Single) {
            lan_lines.push(format!("Players: {}", self.players_online().join(", ")));
        }
        if let Some(n) = &self.mismatch_note {
            lan_lines.push(n.clone());
        }
        let lpx = px * 0.8;
        for l in &lan_lines {
            for part in Hud::wrap(l, lpx, w * 0.6) {
                let tw = Hud::text_width(&part, lpx);
                hud.text(w - tw - 14.0 * s, ly, &part, lpx, [0.85, 0.95, 1.0, 0.9]);
                ly += 10.0 * lpx;
            }
        }
        // names over other players
        if !self.orbit {
            let eye = self.player.eye_world();
            for r in &self.remotes {
                let top = r.up * planet::radius(r.y + 2.15);
                let dist = (top - eye).length();
                if dist > 80.0 {
                    continue;
                }
                let c = self.last_vp * top.extend(1.0);
                if c.w <= 0.01 {
                    continue;
                }
                let (nx, ny) = (c.x / c.w, c.y / c.w);
                if nx.abs() > 1.2 || ny.abs() > 1.2 {
                    continue;
                }
                let npx = (px * 6.0 / dist.max(3.0)).clamp(px * 0.6, px);
                let label = if self.pvp { format!("{} {:.0}", r.name, r.health.max(0.0).ceil()) } else { r.name.clone() };
                let tw = Hud::text_width(&label, npx);
                let (sx, sy) = ((nx * 0.5 + 0.5) * w, (0.5 - ny * 0.5) * h - 8.0 * npx);
                hud.rect(sx - tw * 0.5 - 3.0 * s, sy - 3.0 * s, sx + tw * 0.5 + 3.0 * s, sy + 7.0 * npx + 3.0 * s, [0.0, 0.0, 0.0, 0.45]);
                hud.text(sx - tw * 0.5, sy, &label, npx, white);
            }
        }
        // help lines, wrapped to the window width, growing upward from the
        // hotbar; the crafting screen has its own hint and message line
        let hp1 = s * 1.4;
        let mut lines: Vec<String> = Vec::new();
        if !self.craft_open {
            for line in [HELP1, HELP2] {
                lines.extend(Hud::wrap(line, hp1, w - 24.0 * s));
            }
        }
        let line_h = 12.0 * s;
        let base = y0 - 62.0 * s + line_h;
        let n = lines.len() as f32;
        for (i, line) in lines.iter().enumerate() {
            let tw = Hud::text_width(line, hp1);
            let y = base - (n - 1.0 - i as f32) * line_h;
            hud.text((w - tw) * 0.5, y, line, hp1, [1.0, 1.0, 1.0, 0.75]);
        }
        if self.craft_open {
            self.draw_inv_screen(&mut hud);
        }
        if self.message.1 > 0.0 {
            let c = [1.0, 0.95, 0.6, self.message.1.min(1.0)];
            if self.craft_open {
                // one line of its own between the panel and the hotbar label
                let y = inv_ui::inv_layout(w, h).msg_y;
                let mpx = Hud::fit_px(&self.message.0, px, w - 28.0 * s);
                let tw = Hud::text_width(&self.message.0, mpx);
                hud.text((w - tw) * 0.5, y, &self.message.0, mpx, c);
            } else {
                hud.text_wrapped_centered(w * 0.5, h * 0.3, &self.message.0, px, w - 28.0 * s, 10.0 * px, c);
            }
        }
        if let Some(why) = self.lost_reason() {
            let why = why.to_string();
            hud.rect(0.0, h * 0.35, w, h * 0.62, [0.0, 0.0, 0.0, 0.75]);
            let mut y = h * 0.38;
            y += hud.text_wrapped_centered(w * 0.5, y, &why, px, w - 40.0 * s, 10.0 * px, [1.0, 0.7, 0.5, 1.0]);
            hud.text_wrapped_centered(w * 0.5, y + 6.0 * s, "Press Enter for the main menu or Esc to quit", px, w - 40.0 * s, 10.0 * px, white);
        }
        self.hud_buf = hud.v;
    }
}
