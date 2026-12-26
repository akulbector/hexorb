//! Unified inventory and crafting screen: layout, drawing, and mouse/keyboard
//! slot operations (move, merge, swap, split, hotbar quick-swap, craft).

use super::*;
use craft::{HOTBAR_SLOTS, INV_SLOTS, STORAGE_ROWS};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum InvFocus {
    Craft,
    Slots,
}

pub(super) struct InvUi {
    pub focus: InvFocus,
    /// First visible recipe index in the scrollable recipe list.
    pub craft_scroll: usize,
    /// Highlighted inventory slot (0..INV_SLOTS) for keyboard navigation.
    pub slot_cursor: usize,
    /// Currently grabbed source slot and whether we are splitting half.
    pub held: Option<(usize, bool)>,
}

impl InvUi {
    pub fn new() -> InvUi {
        InvUi { focus: InvFocus::Slots, craft_scroll: 0, slot_cursor: 0, held: None }
    }
}

/// Grid row (0..=3, storage top then hotbar bottom) and column (0..9) -> slot index.
pub(super) fn slot_of_grid(row: usize, col: usize) -> usize {
    if row < STORAGE_ROWS { HOTBAR_SLOTS + row * HOTBAR_SLOTS + col } else { col }
}

/// Slot index -> grid (row, col), with storage rows 0..3 above hotbar row 3.
pub(super) fn grid_of_slot(slot: usize) -> (usize, usize) {
    if slot < HOTBAR_SLOTS {
        (STORAGE_ROWS, slot)
    } else {
        let s = slot - HOTBAR_SLOTS;
        (s / HOTBAR_SLOTS, s % HOTBAR_SLOTS)
    }
}

pub(super) struct InvLayout {
    pub px0: f32,
    pub py0: f32,
    pub px1: f32,
    pub bottom: f32,
    pub msg_y: f32,
    pub body_y0: f32,
    pub body_y1: f32,
    pub header_h: f32,
    // left column: crafting
    pub craft_x: f32,
    pub craft_w: f32,
    pub scroll_w: f32,
    pub list_y0: f32,
    pub row_h: f32,
    pub vis_rows: usize,
    // right column: 4x9 inventory grid + details
    pub inv_x: f32,
    pub inv_w: f32,
    pub grid_x: f32,
    pub grid_y: f32,
    pub cell: f32,
    pub gap: f32,
    pub hotbar_gap: f32,
    pub detail_y: f32,
}

pub(super) fn inv_layout(w: f32, h: f32) -> InvLayout {
    let s = text::ui_scale(w, h);
    let panel_w = (w * 0.92).min(1024. * s);
    let px0 = (w - panel_w) * 0.5;
    let px1 = px0 + panel_w;
    let py0 = (h * 0.12).max((h - 548. * s) * 0.5);
    let bottom = h - py0;
    let msg_y = bottom + 12. * s;
    let pad = (18. * s).min(panel_w * 0.025);
    let body_y0 = py0 + pad;
    let body_y1 = bottom - pad;
    let body_h = (body_y1 - body_y0).max(1.0);
    let header_h = (32.0 * s).min(body_h * 0.12);
    let col_gap = (16.0 * s).min(panel_w * 0.03);
    let inner_w = panel_w - 2.0 * pad;
    let inv_w = (inner_w - col_gap) * 0.52;
    let craft_w = inner_w - col_gap - inv_w;
    let craft_x = px0 + pad;
    let inv_x = craft_x + craft_w + col_gap;

    // crafting rows
    let scroll_w = 8.0 * s;
    let list_y0 = body_y0 + header_h;
    let list_h = (body_y1 - list_y0).max(1.0);
    let min_row = (32.0 * s).min(list_h / 4.0);
    let vis_rows = ((list_h / min_row).floor() as usize).clamp(1, RECIPES.len().max(1));
    let row_h = (list_h / vis_rows as f32).min(40.0 * s);

    // inventory 4x9 grid
    let detail_h = (52.0 * s).min(body_h * 0.30);
    let grid_avail_h = (body_h - header_h - detail_h).max(1.0);
    let gap = (4.0 * s).min(inv_w * 0.012);
    let hotbar_gap = gap * 2.5;
    let cell_w = (inv_w - 8.0 * gap) / HOTBAR_SLOTS as f32;
    let cell_h = (grid_avail_h - (STORAGE_ROWS - 1) as f32 * gap - hotbar_gap) / (STORAGE_ROWS + 1) as f32;
    let cell = cell_w.min(cell_h).min(52.0 * s).max(16.0);
    let grid_w = HOTBAR_SLOTS as f32 * cell + 8.0 * gap;
    let grid_x = inv_x + (inv_w - grid_w) * 0.5;
    let grid_y = body_y0 + header_h;
    let grid_h = (STORAGE_ROWS + 1) as f32 * cell + (STORAGE_ROWS - 1) as f32 * gap + hotbar_gap;
    let detail_y = grid_y + grid_h + (8.0 * s).min(detail_h * 0.2);

    InvLayout {
        px0,
        py0,
        px1,
        bottom,
        msg_y,
        body_y0,
        body_y1,
        header_h,
        craft_x,
        craft_w,
        scroll_w,
        list_y0,
        row_h,
        vis_rows,
        inv_x,
        inv_w,
        grid_x,
        grid_y,
        cell,
        gap,
        hotbar_gap,
        detail_y,
    }
}

impl InvLayout {
    /// Pixel rect `(x0, y0, x1, y1)` of slot `idx` in the 4x9 inventory grid.
    pub fn slot_rect(&self, idx: usize) -> (f32, f32, f32, f32) {
        let (row, col) = grid_of_slot(idx);
        let x0 = self.grid_x + col as f32 * (self.cell + self.gap);
        let y0 = if row < STORAGE_ROWS {
            self.grid_y + row as f32 * (self.cell + self.gap)
        } else {
            self.grid_y + STORAGE_ROWS as f32 * self.cell + (STORAGE_ROWS - 1) as f32 * self.gap + self.hotbar_gap
        };
        (x0, y0, x0 + self.cell, y0 + self.cell)
    }

    pub fn slot_at(&self, x: f32, y: f32) -> Option<usize> {
        for idx in 0..INV_SLOTS {
            let (x0, y0, x1, y1) = self.slot_rect(idx);
            if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                return Some(idx);
            }
        }
        None
    }

    pub fn craft_row_at(&self, x: f32, y: f32, scroll: usize) -> Option<usize> {
        if x < self.craft_x - 4.0 || x > self.craft_x + self.craft_w - self.scroll_w {
            return None;
        }
        if y < self.list_y0 || y >= self.list_y0 + self.vis_rows as f32 * self.row_h {
            return None;
        }
        let rel = ((y - self.list_y0) / self.row_h).floor() as usize;
        let idx = scroll + rel;
        (idx < RECIPES.len()).then_some(idx)
    }

    /// Keep `sel` visible within `[scroll, scroll + vis_rows)`.
    pub fn clamp_scroll(&self, sel: usize, scroll: usize) -> usize {
        let max_scroll = RECIPES.len().saturating_sub(self.vis_rows);
        let mut sc = scroll.min(max_scroll);
        if sel < sc {
            sc = sel;
        } else if sel >= sc + self.vis_rows {
            sc = sel + 1 - self.vis_rows;
        }
        sc.min(max_scroll)
    }
}

impl Game {
    pub(super) fn open_inventory(&mut self, focus: InvFocus) {
        self.craft_open = true;
        self.inv_ui.focus = focus;
        self.inv_ui.held = None;
        self.inv_ui.slot_cursor = self.hotbar;
        let lay = inv_layout(self.screen.0, self.screen.1);
        self.inv_ui.craft_scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
    }

    pub(super) fn inv_swap(&mut self, a: usize, b: usize) -> bool {
        let ok = self.inv.swap(a, b);
        if ok {
            self.send_inv_action(crate::net::InvAction::Swap { a: a as u8, b: b as u8 });
        }
        ok
    }

    pub(super) fn inv_move_or_swap(&mut self, from: usize, to: usize) -> bool {
        let ok = self.inv.move_or_swap(from, to);
        if ok {
            self.send_inv_action(crate::net::InvAction::MoveOrSwap { from: from as u8, to: to as u8 });
        }
        ok
    }

    pub(super) fn inv_split(&mut self, from: usize, to: usize) -> bool {
        let ok = self.inv.split(from, to);
        if ok {
            self.send_inv_action(crate::net::InvAction::Split { from: from as u8, to: to as u8 });
        }
        ok
    }

    pub(super) fn inv_hover(&mut self, x: f32, y: f32) {
        let lay = inv_layout(self.screen.0, self.screen.1);
        let scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
        if let Some(r) = lay.craft_row_at(x, y, scroll) {
            self.inv_ui.focus = InvFocus::Craft;
            self.craft_sel = r;
            self.inv_ui.craft_scroll = lay.clamp_scroll(r, scroll);
        } else if let Some(s) = lay.slot_at(x, y) {
            self.inv_ui.focus = InvFocus::Slots;
            self.inv_ui.slot_cursor = s;
        }
    }

    pub(super) fn inv_click(&mut self, x: f32, y: f32, right: bool) {
        let lay = inv_layout(self.screen.0, self.screen.1);
        let scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
        if !right {
            if let Some(r) = lay.craft_row_at(x, y, scroll) {
                self.inv_ui.focus = InvFocus::Craft;
                self.inv_ui.held = None;
                self.craft_sel = r;
                self.inv_ui.craft_scroll = lay.clamp_scroll(r, scroll);
                self.craft(r);
                return;
            }
        }
        if let Some(slot) = lay.slot_at(x, y) {
            self.inv_ui.focus = InvFocus::Slots;
            self.inv_ui.slot_cursor = slot;
            self.inv_activate_slot(slot, right);
        } else {
            self.inv_ui.held = None;
        }
    }

    pub(super) fn inv_activate_slot(&mut self, slot: usize, split_click: bool) {
        match self.inv_ui.held {
            None => {
                if let Some(st) = self.inv.slot(slot) {
                    if !split_click {
                        self.inv_ui.held = Some((slot, false));
                    } else if st.count >= 2 && st.item.def().max_stack > 1 {
                        self.inv_ui.held = Some((slot, true));
                    }
                }
            }
            Some((src, split_held)) => {
                self.inv_ui.held = None;
                if src == slot {
                    return;
                }
                if split_held || split_click {
                    self.inv_split(src, slot);
                } else {
                    self.inv_move_or_swap(src, slot);
                }
            }
        }
    }

    pub(super) fn inv_scroll(&mut self, delta: f32) {
        let lay = inv_layout(self.screen.0, self.screen.1);
        let n = RECIPES.len() as i32;
        if n > 0 {
            self.craft_sel = ((self.craft_sel as i32 - delta.signum() as i32).rem_euclid(n)) as usize;
            self.inv_ui.craft_scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
        }
    }

    /// Handle a key while the inventory/crafting screen is open. Returns true
    /// when the screen should close and regrab the mouse.
    pub(super) fn inv_key(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::KeyC | KeyCode::KeyE | KeyCode::Escape => {
                self.inv_ui.held = None;
                self.craft_open = false;
                return true;
            }
            KeyCode::Tab => {
                self.inv_ui.held = None;
                self.inv_ui.focus = match self.inv_ui.focus {
                    InvFocus::Craft => InvFocus::Slots,
                    InvFocus::Slots => InvFocus::Craft,
                };
                return false;
            }
            _ => {}
        }
        if let Some(hb) = digit_to_hotbar(code) {
            if self.inv_ui.focus == InvFocus::Slots {
                let cur = self.inv_ui.slot_cursor;
                self.inv_ui.held = None;
                self.inv_swap(cur, hb);
                return false;
            }
        }
        match self.inv_ui.focus {
            InvFocus::Craft => {
                let lay = inv_layout(self.screen.0, self.screen.1);
                match code {
                    KeyCode::ArrowUp | KeyCode::KeyW => {
                        self.craft_sel = (self.craft_sel + RECIPES.len() - 1) % RECIPES.len();
                        self.inv_ui.craft_scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
                    }
                    KeyCode::ArrowDown | KeyCode::KeyS => {
                        self.craft_sel = (self.craft_sel + 1) % RECIPES.len();
                        self.inv_ui.craft_scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
                    }
                    KeyCode::ArrowRight | KeyCode::KeyD => {
                        self.inv_ui.focus = InvFocus::Slots;
                    }
                    KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                        let r = self.craft_sel;
                        self.craft(r);
                    }
                    _ => {}
                }
            }
            InvFocus::Slots => {
                let (row, col) = grid_of_slot(self.inv_ui.slot_cursor);
                match code {
                    KeyCode::ArrowUp | KeyCode::KeyW => {
                        self.inv_ui.slot_cursor = slot_of_grid((row + STORAGE_ROWS) % (STORAGE_ROWS + 1), col);
                    }
                    KeyCode::ArrowDown | KeyCode::KeyS => {
                        self.inv_ui.slot_cursor = slot_of_grid((row + 1) % (STORAGE_ROWS + 1), col);
                    }
                    KeyCode::ArrowLeft | KeyCode::KeyA => {
                        self.inv_ui.slot_cursor = slot_of_grid(row, (col + HOTBAR_SLOTS - 1) % HOTBAR_SLOTS);
                    }
                    KeyCode::ArrowRight | KeyCode::KeyD => {
                        self.inv_ui.slot_cursor = slot_of_grid(row, (col + 1) % HOTBAR_SLOTS);
                    }
                    KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                        let cur = self.inv_ui.slot_cursor;
                        self.inv_activate_slot(cur, false);
                    }
                    KeyCode::KeyX => {
                        let cur = self.inv_ui.slot_cursor;
                        self.inv_activate_slot(cur, true);
                    }
                    _ => {}
                }
            }
        }
        false
    }

    pub(super) fn draw_inv_screen(&self, hud: &mut Hud) {
        let lay = inv_layout(hud.w, hud.h);
        let s = hud.scale;
        let gold = [1.0, 0.9, 0.5, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];

        hud.rect(lay.px0, lay.py0, lay.px1, lay.bottom, [0.05, 0.05, 0.08, 0.90]);
        self.draw_craft_column(hud, &lay, s, gold);
        self.draw_slots_column(hud, &lay, s, gold, white);
    }

    fn draw_craft_column(&self, hud: &mut Hud, lay: &InvLayout, s: f32, gold: [f32; 4]) {
        let hpx = (2.1 * s).min(lay.header_h * 0.11).max(1.0);
        let has_furnace = self.near_station(world::FURNACE);
        let hdr_col = if self.inv_ui.focus == InvFocus::Craft { gold } else { [0.75, 0.75, 0.8, 1.0] };
        hud.text(lay.craft_x, lay.body_y0, "Craft", hpx, hdr_col);

        let scroll = lay.clamp_scroll(self.craft_sel, self.inv_ui.craft_scroll);
        let row_w = lay.craft_w - lay.scroll_w - 4.0 * s;
        for k in 0..lay.vis_rows {
            let i = scroll + k;
            if i >= RECIPES.len() {
                break;
            }
            let r = &RECIPES[i];
            let y = lay.list_y0 + k as f32 * lay.row_h;
            if i == self.craft_sel {
                let bg = if self.inv_ui.focus == InvFocus::Craft { [0.28, 0.30, 0.48, 0.95] } else { [0.20, 0.20, 0.30, 0.8] };
                hud.rect(lay.craft_x - 3.0 * s, y, lay.craft_x + row_w, y + lay.row_h - 2.0 * s, bg);
            }
            let icon_sz = (lay.row_h * 0.65).min(18.0 * s);
            let iy = y + (lay.row_h - 2.0 * s - icon_sz) * 0.5;
            Self::draw_item_icon(hud, lay.craft_x + 2.0 * s, iy, icon_sz, r.output.0);
            let text_x = lay.craft_x + icon_sz + 7.0 * s;
            let step = (46. * s).min(row_w * 0.43 / r.inputs.len().max(1) as f32);
            let inputs_x = lay.craft_x + row_w - step * r.inputs.len() as f32;
            let text_max_w = (inputs_x - text_x - 5.0 * s).max(10.0);
            let line = format!("{} {}", r.output.1, r.output.0.name());
            let rpx = Hud::fit_px(&line, (1.65 * s).min(lay.row_h * 0.105).max(1.0), text_max_w);
            let ty = y + (lay.row_h - 2.0 * s - 7.0 * rpx) * 0.5;
            let col = if self.inv.can_craft_with(r, |b| b == world::FURNACE && has_furnace) { [0.6, 1.0, 0.6, 1.0] } else { [0.6, 0.6, 0.64, 1.0] };
            hud.text(text_x, ty, &line, rpx, col);
            for (j, &(item, count)) in r.inputs.iter().enumerate() {
                let x = inputs_x + j as f32 * step;
                let size = icon_sz.min(step * 0.4);
                Self::draw_item_icon(hud, x, iy + (icon_sz - size) * 0.5, size, item);
                let tint = if self.inv.count(item) >= count { [0.88, 0.95, 1., 1.] } else { [1., 0.58, 0.46, 1.] };
                let label = count.to_string();
                let px = Hud::fit_px(&label, 1.45 * s, step - size - 6. * s);
                hud.text(x + size + 3. * s, iy + (icon_sz - 7. * px) * 0.5, &label, px, tint);
            }
        }

        // slim scrollbar when recipes overflow visible rows
        if RECIPES.len() > lay.vis_rows {
            let track_x = lay.craft_x + lay.craft_w - lay.scroll_w;
            let track_h = lay.vis_rows as f32 * lay.row_h;
            hud.rect(track_x, lay.list_y0, track_x + lay.scroll_w * 0.6, lay.list_y0 + track_h, [0.15, 0.15, 0.2, 0.8]);
            let thumb_h = (track_h * lay.vis_rows as f32 / RECIPES.len() as f32).max(12.0 * s);
            let max_scroll = (RECIPES.len() - lay.vis_rows) as f32;
            let thumb_y = lay.list_y0 + (track_h - thumb_h) * (scroll as f32 / max_scroll);
            hud.rect(track_x, thumb_y, track_x + lay.scroll_w * 0.6, thumb_y + thumb_h, [0.55, 0.58, 0.72, 0.95]);
        }
    }

    fn draw_slots_column(&self, hud: &mut Hud, lay: &InvLayout, s: f32, gold: [f32; 4], white: [f32; 4]) {
        let hpx = (2.1 * s).min(lay.header_h * 0.11).max(1.0);
        let hdr_col = if self.inv_ui.focus == InvFocus::Slots { gold } else { [0.75, 0.75, 0.8, 1.0] };
        hud.text(lay.grid_x, lay.body_y0, "Inventory", hpx, hdr_col);

        for idx in 0..INV_SLOTS {
            let (x0, y0, x1, y1) = lay.slot_rect(idx);
            let is_cursor = idx == self.inv_ui.slot_cursor;
            let is_held = self.inv_ui.held.is_some_and(|(src, _)| src == idx);
            let border = if is_held {
                Some([1.0, 0.85, 0.25, 1.0])
            } else if is_cursor && self.inv_ui.focus == InvFocus::Slots {
                Some([0.45, 0.85, 1.0, 1.0])
            } else if is_cursor {
                Some([0.65, 0.65, 0.75, 0.8])
            } else if idx == self.hotbar {
                Some([0.55, 0.55, 0.6, 0.7])
            } else {
                None
            };
            if let Some(bc) = border {
                let b = (2.0 * s).max(1.5);
                hud.rect(x0 - b, y0 - b, x1 + b, y1 + b, bc);
            }
            let bg = if is_held { [0.22, 0.20, 0.14, 0.95] } else { [0.13, 0.13, 0.17, 0.95] };
            hud.rect(x0, y0, x1, y1, bg);

            if let Some(st) = self.inv.slot(idx) {
                let inset = lay.cell * 0.15;
                Self::draw_item_icon(hud, x0 + inset, y0 + inset, lay.cell - 2.0 * inset, st.item);
                if st.item.is_tool() {
                    let bh = (3.0 * s).min(lay.cell * 0.12).max(2.0);
                    Self::draw_durability_bar(hud, x0 + 2.5 * s, y1 - bh - 2.0 * s, lay.cell - 5.0 * s, bh, st.durability, st.max_durability());
                } else {
                    let shown = match self.inv_ui.held {
                        Some((src, true)) if src == idx => st.count - st.count.div_ceil(2),
                        _ => st.count,
                    };
                    let t = format!("{shown}");
                    let cpx = (lay.cell * 0.036).clamp(1.0, 1.5 * s);
                    let tw = Hud::text_width(&t, cpx);
                    hud.text(x1 - tw - 2.0, y1 - 7.0 * cpx - 2.0, &t, cpx, white);
                }
            }
        }
        let width = lay.inv_x + lay.inv_w - lay.grid_x;
        let px = (1.7 * s).min((lay.body_y1 - lay.detail_y) / 10.);
        let x = lay.grid_x;
        let y = lay.detail_y + 3. * s;
        if let Some((src, split)) = self.inv_ui.held {
            if let Some(st) = self.inv.slot(src) {
                let count = if split { st.count.div_ceil(2) } else { st.count };
                Self::draw_item_icon(hud, x, y, 12. * px, st.item);
                let label = format!("{} {}", count, st.item.name());
                hud.text(x + 16. * px, y + 2. * px, &label, Hud::fit_px(&label, px, width - 16. * px), gold);
            }
        } else if self.inv_ui.focus == InvFocus::Craft {
            if let Some(station) = RECIPES[self.craft_sel].station {
                let tint = if self.near_station(station) { gold } else { [1., 0.58, 0.46, 1.] };
                hud.text(x, y, station.name(), px, tint);
            }
        } else if let Some(st) = self.inv.slot(self.inv_ui.slot_cursor) {
            let label = match st.item.def().tool {
                Some(tool) => {
                    format!("{}   Tier {}   {}/{}   Damage {:.0}", st.item.name(), tool.tier, st.durability, st.max_durability(), st.item.def().damage)
                }
                None => st.item.name().to_string(),
            };
            hud.text(x, y, &label, Hud::fit_px(&label, px, width), white);
        }
    }
}

pub(super) fn digit_to_hotbar(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::Digit1 => Some(0),
        KeyCode::Digit2 => Some(1),
        KeyCode::Digit3 => Some(2),
        KeyCode::Digit4 => Some(3),
        KeyCode::Digit5 => Some(4),
        KeyCode::Digit6 => Some(5),
        KeyCode::Digit7 => Some(6),
        KeyCode::Digit8 => Some(7),
        KeyCode::Digit9 => Some(8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The unified inventory and crafting screen fits cleanly with no overlaps
    /// or cut-off text at every window size from 640x480 to 4K, including 800x600.
    #[test]
    fn inventory_screen_fits_every_window() {
        for w in (640..=3840).step_by(37).chain([800, 706, 1280]) {
            for h in [480, 600, 720, 881, 1080, 1440, 2160] {
                let (w, h) = (w as f32, h as f32);
                let s = text::ui_scale(w, h);
                let lay = inv_layout(w, h);
                assert!(lay.msg_y >= lay.bottom, "{w}x{h}: message overlaps panel");
                assert!(lay.msg_y + 16. * s < h, "{w}x{h}: message clipped");
                // left crafting column and right inventory column do not overlap
                assert!(lay.craft_x + lay.craft_w < lay.inv_x, "{w}x{h}: columns overlap");
                // visible crafting rows stay inside panel
                let list_bottom = lay.list_y0 + lay.vis_rows as f32 * lay.row_h;
                assert!(list_bottom <= lay.body_y1 + 0.5, "{w}x{h}: recipes overflow bottom");
                // all 36 inventory slots stay inside the inventory column and panel, with no overlap
                let mut rects = Vec::with_capacity(INV_SLOTS);
                for idx in 0..INV_SLOTS {
                    let r = lay.slot_rect(idx);
                    assert!(r.0 >= lay.inv_x - 0.5 && r.2 <= lay.inv_x + lay.inv_w + 0.5, "{w}x{h}: slot {idx} overflows X");
                    assert!(r.1 >= lay.body_y0 && r.3 <= lay.body_y1 + 0.5, "{w}x{h}: slot {idx} overflows Y");
                    for &(ox0, oy0, ox1, oy1) in &rects {
                        let sep = r.2 <= ox0 || ox1 <= r.0 || r.3 <= oy0 || oy1 <= r.1;
                        assert!(sep, "{w}x{h}: slot {idx} overlaps another slot");
                    }
                    rects.push(r);
                }
                assert!(lay.detail_y + 7.0 <= lay.body_y1 + 1.0, "{w}x{h}: detail text cut off");
            }
        }
    }

    #[test]
    fn grid_slot_mapping_is_bijective() {
        let mut seen = [false; INV_SLOTS];
        for row in 0..=STORAGE_ROWS {
            for col in 0..HOTBAR_SLOTS {
                let idx = slot_of_grid(row, col);
                assert_eq!(grid_of_slot(idx), (row, col));
                assert!(!seen[idx]);
                seen[idx] = true;
            }
        }
        assert!(seen.iter().all(|&v| v));
    }

    #[test]
    fn keyboard_and_mouse_move_split_and_swap_stacks() {
        let world = World::flat(Grid::new(), 40);
        let mut g = Game::new(world, GameOpts { smoke: true, load_save: false });
        g.inv.add(craft::STONE, 12);
        g.inv.add(craft::DIRT, 5);
        g.open_inventory(InvFocus::Slots);
        // cursor starts at hotbar slot 0 (12 stone): keyboard split to slot 10 (storage)
        assert!(!g.inv_key(KeyCode::KeyX)); // pick half of slot 0
        assert_eq!(g.inv_ui.held, Some((0, true)));
        assert!(!g.inv_key(KeyCode::ArrowDown)); // wraps from row 3 -> row 0 (slot 9)
        assert!(!g.inv_key(KeyCode::ArrowRight)); // slot 10
        assert_eq!(g.inv_ui.slot_cursor, 10);
        assert!(!g.inv_key(KeyCode::Enter)); // drops 6 stone into slot 10
        assert_eq!(g.inv.slot(0), craft::Stack::new(craft::STONE, 6));
        assert_eq!(g.inv.slot(10), craft::Stack::new(craft::STONE, 6));
        // quick-swap slot 10 with hotbar slot 2 (key Digit3)
        assert!(!g.inv_key(KeyCode::Digit3));
        assert_eq!(g.inv.slot(2), craft::Stack::new(craft::STONE, 6));
        assert_eq!(g.inv.slot(10), None);
        // mouse click slot 0 then slot 2 merges 6 + 6 = 12 stone
        let lay = inv_layout(g.screen.0, g.screen.1);
        let (ax0, ay0, ax1, ay1) = lay.slot_rect(0);
        let (bx0, by0, bx1, by1) = lay.slot_rect(2);
        g.inv_click((ax0 + ax1) * 0.5, (ay0 + ay1) * 0.5, false);
        g.inv_click((bx0 + bx1) * 0.5, (by0 + by1) * 0.5, false);
        assert_eq!(g.inv.slot(0), None);
        assert_eq!(g.inv.slot(2), craft::Stack::new(craft::STONE, 12));
        // Tab switches to crafting, Esc closes
        assert!(!g.inv_key(KeyCode::Tab));
        assert_eq!(g.inv_ui.focus, InvFocus::Craft);
        assert!(g.inv_key(KeyCode::Escape));
        assert!(!g.craft_open);
    }
}
