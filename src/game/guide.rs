//! The guide book: a contents column of picture tabs and one page per
//! topic (`defs::guide`). F1 opens it at any time, and so does a right-click
//! with the guide book item. Pages open as the player meets each thing;
//! a locked page shows a dim outline and where the thing is found.
use super::tutorial_draw::{draw_recipe, recipe_of};
use super::*;
use crate::defs::guide::{Extra, Unlock, KEYS_PANELS, KEYS_WORLD, PAGES};
use crate::defs::tutorial::{BlockMatch, MobMatch};

/// Half the width and height of the book, in book units.
const HALF_W: f32 = 390.;
const HALF_H: f32 = 262.;
/// Contents tabs: columns, side of a tab, and the left edge of the page.
const TAB_COLS: usize = 4;
const TAB: f32 = 40.;
const PAGE_X: f32 = -178.;
const RECIPE_R: f32 = 12.;
/// Height of one line of page text.
const LINE: f32 = 16.;
const INK: [f32; 4] = [0.18, 0.105, 0.065, 1.];
const FAINT: [f32; 4] = [0.55, 0.42, 0.30, 1.];
const GOLD: [f32; 4] = [1.0, 0.78, 0.25, 1.];

/// The open guide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GuideView {
    pub page: usize,
}

/// Book units per pixel for a window of `w` by `h`.
fn scale(w: f32, h: f32) -> f32 {
    ((w - 24.) / (2. * HALF_W)).min((h - 24.) / (2. * HALF_H)).min(1.6)
}

/// What is under a point of the open book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Tab(usize),
    Item(Item),
    Prev,
    Next,
    Done,
}

/// Top-left corner of contents tab `i`, in book units from the centre.
fn tab_at(i: usize) -> (f32, f32) {
    let col = (i % TAB_COLS) as f32;
    let row = (i / TAB_COLS) as f32;
    (-HALF_W + 18. + col * (TAB + 4.), -HALF_H + 50. + row * (TAB + 4.))
}

/// Centre of bottom button `k` (0 Prev, 1 Done, 2 Next).
fn button_at(k: usize) -> (f32, f32) {
    (PAGE_X + 90. + k as f32 * 190., HALF_H - 34.)
}

/// Height of the centre of a page's recipe pictures, below its text.
const RECIPES_Y: f32 = 126.;

/// The pages that show `item`: as a tab, a picture or a recipe result.
fn page_of(item: Item) -> Option<usize> {
    PAGES.iter().position(|p| p.tab == item)
        .or_else(|| PAGES.iter().position(|p| p.recipes.contains(&item)))
        .or_else(|| PAGES.iter().position(|p| p.items.contains(&item)))
}

impl Game {
    /// Whether page `i` can be read: found, or every page is open.
    pub(super) fn page_open(&self, i: usize) -> bool {
        self.creative || self.settings.all_pages || self.tutorial.rec.pages & (1 << i) != 0
    }

    pub(super) fn open_guide(&mut self) {
        if self.lost_reason().is_some() {
            return;
        }
        let page = self.inv_ui.guide.map_or(0, |g| g.page);
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.inv_ui.guide = Some(GuideView { page });
        self.ungrab = true;
        self.read_page(page);
    }

    /// Show page `i` and mark it read.
    pub(super) fn read_page(&mut self, i: usize) {
        self.inv_ui.guide = Some(GuideView { page: i });
        if self.tutorial.rec.unread & (1 << i) != 0 {
            self.tutorial.rec.unread &= !(1 << i);
            self.tutorial.mark_dirty();
        }
    }

    pub(super) fn guide_key(&mut self, key: KeyCode) {
        let Some(g) = self.inv_ui.guide else { return };
        let n = PAGES.len();
        match key {
            KeyCode::Escape | KeyCode::F1 | KeyCode::KeyE => self.close_craft(),
            KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::PageUp => self.read_page((g.page + n - 1) % n),
            KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::PageDown => self.read_page((g.page + 1) % n),
            KeyCode::ArrowUp | KeyCode::KeyW => self.read_page((g.page + n - TAB_COLS) % n),
            KeyCode::ArrowDown | KeyCode::KeyS => self.read_page((g.page + TAB_COLS) % n),
            _ => {}
        }
    }

    pub(super) fn guide_click(&mut self, x: f32, y: f32) {
        let Some(g) = self.inv_ui.guide else { return };
        let n = PAGES.len();
        match self.guide_spot(x, y) {
            Some(Spot::Tab(i)) => self.read_page(i),
            Some(Spot::Item(item)) => {
                if let Some(i) = page_of(item).filter(|&i| i != g.page) {
                    self.read_page(i);
                }
            }
            Some(Spot::Prev) => self.read_page((g.page + n - 1) % n),
            Some(Spot::Next) => self.read_page((g.page + 1) % n),
            Some(Spot::Done) => self.close_craft(),
            None => {}
        }
    }

    /// What is under the pixel (`x`, `y`).
    fn guide_spot(&self, x: f32, y: f32) -> Option<Spot> {
        let (w, h) = self.screen;
        let s = scale(w, h);
        let (u, v) = ((x - w * 0.5) / s, (y - h * 0.5) / s);
        for i in 0..PAGES.len() {
            let (tx, ty) = tab_at(i);
            if (tx..tx + TAB).contains(&u) && (ty..ty + TAB).contains(&v) {
                return Some(Spot::Tab(i));
            }
        }
        for (k, spot) in [Spot::Prev, Spot::Done, Spot::Next].into_iter().enumerate() {
            let (bx, by) = button_at(k);
            if (u - bx).abs() <= 46. && (v - by).abs() <= 16. {
                return Some(spot);
            }
        }
        let page = &PAGES[self.inv_ui.guide?.page];
        if !self.page_open(self.inv_ui.guide?.page) {
            return None;
        }
        for (j, &out) in page.recipes.iter().enumerate() {
            let r = recipe_of(out)?;
            let (cx, cy) = recipe_spot(j);
            let cells = if r.station == Some(world::FURNACE) { 2 } else { 7 };
            for k in 0..cells {
                let (px, py) = recipe_cell_spot(cx, cy, k, cells == 2);
                if (u - px).hypot(v - py) <= RECIPE_R && r.cells[k] != NOTHING {
                    return Some(Spot::Item(r.cells[k]));
                }
            }
        }
        None
    }

    pub(super) fn draw_guide(&self, hud: &mut Hud, view: GuideView) {
        let s = scale(hud.w, hud.h);
        let (cx, cy) = (hud.w * 0.5, hud.h * 0.5);
        hud.rect(0., 0., hud.w, hud.h, [0.02, 0.03, 0.05, 0.54]);
        super::books::parchment(hud, cx, cy, HALF_W * s, HALF_H * s, s);
        let at = |u: f32, v: f32| (cx + u * s, cy + v * s);
        let (x, y) = at(-HALF_W + 18., -HALF_H + 18.);
        hud.text(x, y, "Guide", 2.4 * s, INK);
        let (l, t) = at(PAGE_X - 10., -HALF_H + 18.);
        let (_, b) = at(0., HALF_H - 18.);
        hud.rect(l, t, l + 2. * s, b, [0.73, 0.49, 0.27, 1.]);
        for (i, p) in PAGES.iter().enumerate() {
            let (tx, ty) = at(tab_at(i).0, tab_at(i).1);
            let size = TAB * s;
            let fill = if i == view.page { [0.86, 0.70, 0.45, 1.] } else { [0.93, 0.83, 0.62, 1.] };
            hud.rect(tx, ty, tx + size, ty + size, fill);
            if self.page_open(i) {
                Self::draw_item_icon(hud, tx + 5. * s, ty + 5. * s, size - 10. * s, p.tab);
            } else {
                hud.hex(tx + size * 0.5, ty + size * 0.5, size * 0.36, FAINT);
                hud.hex(tx + size * 0.5, ty + size * 0.5, size * 0.36 - 2. * s, fill);
            }
            if self.tutorial.rec.unread & (1 << i) != 0 {
                hud.hex(tx + size - 5. * s, ty + 5. * s, 4. * s, GOLD);
            }
        }
        self.draw_page(hud, view.page, s);
        let n = PAGES.len();
        for (k, label) in ["Prev", "Done", "Next"].into_iter().enumerate() {
            let (bx, by) = at(button_at(k).0, button_at(k).1);
            hud.rect(bx - 46. * s, by - 16. * s, bx + 46. * s, by + 16. * s, [0.29, 0.16, 0.10, 1.]);
            let px = 2. * s;
            hud.text(bx - Hud::text_width(label, px) * 0.5, by - 7. * px * 0.5, label, px, [1.; 4]);
        }
        let page = format!("{} / {n}", view.page + 1);
        let (px, py) = at(PAGE_X + 280., HALF_H - 66.);
        hud.text(px - Hud::text_width(&page, 1.6 * s) * 0.5, py, &page, 1.6 * s, FAINT);
    }

    fn draw_page(&self, hud: &mut Hud, i: usize, s: f32) {
        let p = &PAGES[i];
        let (cx, cy) = (hud.w * 0.5, hud.h * 0.5);
        let at = |u: f32, v: f32| (cx + u * s, cy + v * s);
        let (x, y) = at(PAGE_X + 10., -HALF_H + 18.);
        let title_px = 2.6 * s;
        hud.text(x, y, p.title, title_px, INK);
        if !self.page_open(i) {
            let (ox, oy) = at(PAGE_X + 280., -40.);
            hud.hex(ox, oy, 46. * s, FAINT);
            hud.hex(ox, oy, 43. * s, [0.99, 0.9, 0.69, 1.]);
            let px = 2. * s;
            hud.text(ox - Hud::text_width(p.found, px) * 0.5, oy + 64. * s, p.found, px, FAINT);
            return;
        }
        let icon = 40. * s;
        for (k, &item) in p.items.iter().enumerate() {
            let (ix, iy) = at(PAGE_X + 10. + k as f32 * 48., -HALF_H + 52.);
            hud.rect(ix, iy, ix + icon, iy + icon, [0.93, 0.83, 0.62, 1.]);
            Self::draw_item_icon(hud, ix + 4. * s, iy + 4. * s, icon - 8. * s, item);
        }
        let px = 1.8 * s;
        let (tx, mut ty) = at(PAGE_X + 10., text_top(p));
        let width = (HALF_W - PAGE_X - 30.) * s;
        for sentence in p.text {
            for line in Hud::wrap(sentence, px, width) {
                hud.text(tx, ty, &line, px, INK);
                ty += LINE * s;
            }
            ty += 5. * s;
        }
        match p.extra {
            Extra::Nothing => {}
            Extra::Effects => self.draw_effect_table(hud, s, (ty - cy) / s + 6.),
            Extra::Keys => draw_key_table(hud, s, (ty - cy) / s + 4.),
        }
        for (j, &out) in p.recipes.iter().enumerate() {
            if let Some(r) = recipe_of(out) {
                let (rx, ry) = recipe_spot(j);
                let (rx, ry) = at(rx, ry);
                draw_recipe(hud, rx, ry, RECIPE_R * s, r);
            }
        }
    }

    /// Every effect's symbol with its name, in three columns.
    fn draw_effect_table(&self, hud: &mut Hud, s: f32, top: f32) {
        let (cx, cy) = (hud.w * 0.5, hud.h * 0.5);
        for (k, kind) in crate::effects::ALL.into_iter().enumerate() {
            let (col, row) = ((k % 3) as f32, (k / 3) as f32);
            let x = cx + (PAGE_X + 10. + col * 186.) * s;
            let y = cy + (top + row * 30.) * s;
            Self::effect_symbol(hud, x, y, 24. * s, kind);
            hud.text(x + 30. * s, y + 7. * s, crate::defs::items::tonics::effect_name(kind), 1.8 * s, INK);
        }
    }
}

/// Every key, in two columns of key and action.
fn draw_key_table(hud: &mut Hud, s: f32, top: f32) {
    let (cx, cy) = (hud.w * 0.5, hud.h * 0.5);
    let px = 1.4 * s;
    for (col, rows) in [KEYS_WORLD, KEYS_PANELS].into_iter().enumerate() {
        let x = cx + (PAGE_X + 10. + col as f32 * 276.) * s;
        for (k, &(key, action)) in rows.iter().enumerate() {
            let y = cy + (top + k as f32 * 12.) * s;
            hud.text(x, y, key, Hud::fit_px(key, px, 92. * s), INK);
            hud.text(x + 100. * s, y, action, Hud::fit_px(action, px, 160. * s), INK);
        }
    }
}

/// Where a page's text starts: below its pictures, if it has any.
fn text_top(p: &crate::defs::guide::Page) -> f32 {
    if p.items.is_empty() { -HALF_H + 58. } else { -HALF_H + 108. }
}

/// Centre of recipe picture `j` of a page, in book units.
fn recipe_spot(j: usize) -> (f32, f32) {
    (PAGE_X + 40. + j as f32 * 190., RECIPES_Y)
}

/// Centre of cell `k` of a recipe picture centred on (`cx`, `cy`), as
/// `draw_recipe` places it.
fn recipe_cell_spot(cx: f32, cy: f32, k: usize, furnace: bool) -> (f32, f32) {
    if furnace {
        (cx, cy - RECIPE_R * 1.1 + k as f32 * RECIPE_R * 2.2)
    } else {
        super::tutorial_draw::recipe_cell(cx, cy, RECIPE_R, k)
    }
}

/// Whether the page's unlock is met by what is near the player and what
/// they carry and have done.
pub(super) fn unlocked(g: &Game, unlock: Unlock, near: &super::tutorial::Near) -> bool {
    match unlock {
        Unlock::Always => true,
        Unlock::Has(items) => g.inv.slots().iter().flatten().any(|s| items.contains(&s.item)),
        Unlock::NearBlock(m) => near.blocks.contains(&m),
        Unlock::NearMob(m) => near.mobs.contains(&m),
        Unlock::Goal(id) => g.goals.bits & (1u64 << id) != 0,
    }
}

/// Every block and creature match the page table asks about.
pub(super) fn wanted(blocks: &mut Vec<BlockMatch>, mobs: &mut Vec<MobMatch>) {
    for p in &PAGES {
        match p.unlock {
            Unlock::NearBlock(m) => blocks.push(m),
            Unlock::NearMob(m) => mobs.push(m),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "guide_tests.rs"]
mod tests;
