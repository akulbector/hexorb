//! The tutorial panel in the top-right corner, below the goal toast and
//! clear of the boss bars: the step's picture, one short line, the keys it
//! needs as key caps and, for a recipe, the recipe's picture. Also the
//! world marker that points at the nearest example when the player is
//! stuck, and the picture recipe shared with the guide book.
use super::tutorial::{IDLE_SECS, SLIDE_SECS};
use super::*;
use crate::defs::recipes::Recipe;
use crate::defs::tutorial::{self as td, Cap, Picture, Step, HINTS, STEPS};

const PANEL_W: f32 = 244.0;
const PANEL_TOP: f32 = 92.0;
const MARGIN: f32 = 14.0;
const PAD: f32 = 10.0;
const PICTURE: f32 = 44.0;
const TEXT_PX: f32 = 1.5;
const LINE_H: f32 = 13.0;
const CAP: f32 = 22.0;
const RECIPE_H: f32 = 64.0;
const FILL: [f32; 4] = [0.03, 0.04, 0.07, 0.9];
const EDGE: [f32; 4] = [0.82, 0.66, 0.28, 0.9];
const HINT_EDGE: [f32; 4] = [0.42, 0.72, 0.96, 0.9];
const DONE: [f32; 4] = [0.36, 0.92, 0.45, 1.0];
const WHITE: [f32; 4] = [0.95, 0.96, 1.0, 1.0];

/// What one panel shows.
struct Card {
    picture: Picture,
    text: &'static str,
    keys: &'static [Cap],
    recipe: Option<Item>,
}

impl Card {
    fn step(s: &Step) -> Self {
        Self { picture: s.picture, text: s.text, keys: s.keys, recipe: s.recipe }
    }
}

/// The recipe that makes `item`, if any.
pub(super) fn recipe_of(item: Item) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.output.0 == item)
}

/// Centre of recipe cell `k` (0 is the centre, then clockwise from north)
/// of a flower of hexes of radius `r` centred on (`cx`, `cy`).
pub(super) fn recipe_cell(cx: f32, cy: f32, r: f32, k: usize) -> (f32, f32) {
    if k == 0 {
        return (cx, cy);
    }
    let a = (k - 1) as f32 * std::f32::consts::FRAC_PI_3;
    let d = r * 1.85;
    (cx + d * a.sin(), cy - d * a.cos())
}

/// Draw recipe `recipe` as a flower of seven hexes of radius `r` centred
/// on (`cx`, `cy`), then an arrow and the result. Returns the right edge.
pub(super) fn draw_recipe(hud: &mut Hud, cx: f32, cy: f32, r: f32, recipe: &Recipe) -> f32 {
    let furnace = recipe.station == Some(world::FURNACE);
    let cells = if furnace { 2 } else { 7 };
    for k in 0..cells {
        let (x, y) = if furnace { (cx, cy - r * 1.1 + k as f32 * r * 2.2) } else { recipe_cell(cx, cy, r, k) };
        hud.hex(x, y, r, [0.30, 0.33, 0.42, 1.0]);
        hud.hex(x, y, r - 1.5 * hud.scale, [0.08, 0.09, 0.13, 1.0]);
        let item = recipe.cells[k];
        if item != NOTHING {
            let size = r * 1.15;
            Game::draw_item_icon(hud, x - size / 2., y - size / 2., size, item);
        }
    }
    let s = hud.scale;
    // the arrow starts just right of the cells: one column for a furnace
    let ax = cx + r * if furnace { 1.6 } else { 2.9 };
    hud.rect(ax, cy - 1.5 * s, ax + r * 1.1, cy + 1.5 * s, EDGE);
    hud.rect(ax + r * 0.8, cy - 4. * s, ax + r * 1.1, cy + 4. * s, EDGE);
    let rx = ax + r * 2.3;
    hud.hex(rx, cy, r * 1.15, EDGE);
    hud.hex(rx, cy, r * 1.15 - 2. * s, [0.16, 0.13, 0.08, 1.0]);
    let (item, n) = recipe.output;
    let size = r * 1.3;
    Game::draw_item_icon(hud, rx - size / 2., cy - size / 2., size, item);
    if n > 1 {
        let label = n.to_string();
        let px = 1.3 * s;
        hud.text(rx + r * 0.55, cy + r * 0.35, &label, px, WHITE);
    }
    rx + r * 1.15
}

/// Width of key cap `cap` at scale `s`.
fn cap_width(cap: Cap, s: f32) -> f32 {
    match cap {
        Cap::Key(label) => (CAP * s).max(Hud::text_width(label, TEXT_PX * s) + 10. * s),
        Cap::Left | Cap::Right | Cap::Look => 18. * s,
    }
}

/// Draw key cap `cap` with its top-left corner at (`x`, `y`).
fn draw_cap(hud: &mut Hud, x: f32, y: f32, cap: Cap) {
    let s = hud.scale;
    let w = cap_width(cap, s);
    let h = CAP * s;
    match cap {
        Cap::Key(label) => {
            hud.rect(x, y, x + w, y + h, [0.55, 0.58, 0.66, 1.0]);
            hud.rect(x + 1.5 * s, y + 1.5 * s, x + w - 1.5 * s, y + h - 3.5 * s, [0.86, 0.88, 0.92, 1.0]);
            let px = TEXT_PX * s;
            hud.text(x + (w - Hud::text_width(label, px)) * 0.5, y + (h - 2. * s - 7. * px) * 0.5, label, px, [0.1, 0.12, 0.16, 1.0]);
        }
        Cap::Left | Cap::Right | Cap::Look => {
            let body = [0.86, 0.88, 0.92, 1.0];
            let lit = [1.0, 0.72, 0.22, 1.0];
            hud.rect(x, y, x + w, y + h, [0.55, 0.58, 0.66, 1.0]);
            hud.rect(x + 1.5 * s, y + 1.5 * s, x + w - 1.5 * s, y + h - 1.5 * s, body);
            let mid = x + w * 0.5;
            let top = y + h * 0.42;
            hud.rect(mid - 0.75 * s, y + 1.5 * s, mid + 0.75 * s, top, [0.55, 0.58, 0.66, 1.0]);
            hud.rect(x + 1.5 * s, top, x + w - 1.5 * s, top + 1.5 * s, [0.55, 0.58, 0.66, 1.0]);
            match cap {
                Cap::Left => hud.rect(x + 1.5 * s, y + 1.5 * s, mid - 0.75 * s, top, lit),
                Cap::Right => hud.rect(mid + 0.75 * s, y + 1.5 * s, x + w - 1.5 * s, top, lit),
                _ => {
                    // arrows to each side for moving the mouse
                    let cy = y + h * 0.72;
                    hud.rect(x - 5. * s, cy - 1. * s, x - 1. * s, cy + 1. * s, lit);
                    hud.rect(x + w + 1. * s, cy - 1. * s, x + w + 5. * s, cy + 1. * s, lit);
                }
            }
        }
    }
}

/// A green tick in the square at (`x`, `y`) of side `size`.
fn draw_tick(hud: &mut Hud, x: f32, y: f32, size: f32) {
    let u = size / 8.;
    for (i, j) in [(1., 4.), (2., 5.), (3., 6.), (4., 5.), (5., 4.), (6., 3.), (7., 2.)] {
        hud.rect(x + i * u - u * 0.6, y + j * u - u * 0.6, x + i * u + u * 0.6, y + j * u + u * 0.6, DONE);
    }
}

impl Game {
    /// What the panel shows: a hint first, then a step that was just done
    /// (with its tick), the night advice, or the current step.
    fn tutorial_card(&self) -> Option<(Card, bool, bool)> {
        let t = &self.tutorial;
        let screen_open = self.craft_open || self.pause_open || self.settings_open || self.goals_open || self.help;
        if !self.tutorial_on() || t.rec.flags & super::tutorial::HIDDEN != 0 || screen_open {
            return None;
        }
        if let Some((id, _)) = t.hint {
            let h = &HINTS[id as usize];
            return Some((Card { picture: h.picture, text: h.text, keys: h.keys, recipe: None }, true, false));
        }
        if let Some((id, _)) = t.flash {
            return Some((Card::step(&STEPS[id as usize]), false, true));
        }
        if self.night_guidance() {
            return Some((Card::step(&td::NIGHT), false, false));
        }
        self.current_step().map(|s| (Card::step(s), false, false))
    }

    #[cfg(test)]
    pub(super) fn tutorial_card_shown(&self) -> bool {
        self.tutorial_card().is_some()
    }

    pub(super) fn draw_tutorial(&self, hud: &mut Hud) {
        let Some((card, hint, done)) = self.tutorial_card() else { return };
        let s = hud.scale;
        let t = &self.tutorial;
        let slide = (t.slide / SLIDE_SECS).clamp(0., 1.) * (PANEL_W + MARGIN) * s;
        let x1 = hud.w - MARGIN * s + slide;
        let x0 = x1 - PANEL_W * s;
        let y0 = PANEL_TOP * s;
        let text_x = x0 + (PAD + PICTURE + 10.) * s;
        let text_w = x1 - PAD * s - text_x;
        let px = TEXT_PX * s;
        let lines = Hud::wrap(card.text, px, text_w);
        let text_h = lines.len() as f32 * LINE_H * s;
        let caps_y = y0 + PAD * s + text_h + 6. * s;
        let mut y1 = (caps_y + if card.keys.is_empty() { 0. } else { CAP * s }).max(y0 + (PAD + PICTURE) * s) + PAD * s;
        let recipe = card.recipe.and_then(recipe_of);
        if recipe.is_some() {
            y1 += RECIPE_H * s;
        }
        let pulse = !hint && !done && t.idle >= IDLE_SECS;
        let mut edge = if hint { HINT_EDGE } else if done { DONE } else { EDGE };
        if pulse {
            edge[3] = 0.55 + 0.45 * (t.idle * 4.).sin().abs();
        }
        let b = if pulse || done { 3. * s } else { 2. * s };
        // the edge as four strips, so it does not show through the fill
        hud.rect(x0 - b, y0 - b, x1 + b, y0, edge);
        hud.rect(x0 - b, y1, x1 + b, y1 + b, edge);
        hud.rect(x0 - b, y0, x0, y1, edge);
        hud.rect(x1, y0, x1 + b, y1, edge);
        let fill = if done { [0.05, 0.12, 0.06, 0.92] } else { FILL };
        hud.rect(x0, y0, x1, y1, fill);
        if self.tutorial.rec.unread != 0 {
            hud.hex(x1 - 6. * s, y0 + 6. * s, 3.5 * s, [1.0, 0.82, 0.3, 1.0]);
        }
        let (px0, py0) = (x0 + PAD * s, y0 + PAD * s);
        let size = PICTURE * s;
        hud.rect(px0, py0, px0 + size, py0 + size, [0.08, 0.09, 0.13, 1.0]);
        match card.picture {
            Picture::Item(item) => Self::draw_item_icon(hud, px0 + 4. * s, py0 + 4. * s, size - 8. * s, item),
            Picture::Sign(sign) => hud::draw_pixels(hud, px0 + 4. * s, py0 + 4. * s, size - 8. * s, sign.pixels()),
        }
        if done {
            draw_tick(hud, px0 + size * 0.45, py0 + size * 0.45, size * 0.6);
        }
        for (i, line) in lines.iter().enumerate() {
            hud.text(text_x, py0 + i as f32 * LINE_H * s, line, px, WHITE);
        }
        let mut x = text_x + if card.keys.first().is_some_and(|&c| c == Cap::Look) { 6. * s } else { 0. };
        for &cap in card.keys {
            draw_cap(hud, x, caps_y, cap);
            x += cap_width(cap, s) + if cap == Cap::Look { 12. * s } else { 4. * s };
        }
        if let Some(r) = recipe {
            let r_hex = 10. * s;
            draw_recipe(hud, x0 + (PAD + 26.) * s, y1 - PAD * s - RECIPE_H * s * 0.5, r_hex, r);
        }
    }

    /// The marker over the nearest example of what the stuck player needs.
    pub(super) fn draw_tutorial_marker(&self, hud: &mut Hud) {
        let Some(pos) = self.tutorial.marker else { return };
        if self.tutorial_card().is_none_or(|(_, hint, done)| hint || done) {
            return;
        }
        let s = hud.scale;
        let (vp, ..) = self.camera(hud.w / hud.h.max(1.0));
        let r = 8. * s;
        let (x, y, edge) = hud::screen_mark(hud, vp, pos, r * 2.);
        // a mark held at the screen edge stays above the hotbar
        let y = if edge { y.min(hud.h * 0.7) } else { y };
        let bob = if edge { 0. } else { (self.tutorial.idle * 3.).sin() * 3. * s };
        hud::diamond(hud, x, y + bob, r + 2. * s, [0.08, 0.06, 0.02, 0.9]);
        hud::diamond(hud, x, y + bob, r, [1.0, 0.82, 0.30, 0.95]);
        if !edge {
            hud.rect(x - 1. * s, y + bob + r + 2. * s, x + 1. * s, y + bob + r + 10. * s, [1.0, 0.82, 0.30, 0.8]);
        }
    }
}
