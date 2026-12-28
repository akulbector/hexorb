//! Player look customization: skin tone, hair colour, tunic and trouser
//! colours, and three body-part style axes (hair, outfit trim, headwear).
//! Packed into a single `u32` for saving (`HEXW0016`) and LAN sync, and shared
//! between the main menu and pause menu picture-swatch picker.

use crate::defs::looks::{self, Material};
use crate::menu::{draw_button, draw_selection_frame, hit_rect};
use crate::text::{self, Hud};

pub const SKIN_COUNT: u8 = 6;
pub const HAIR_COL_COUNT: u8 = 6;
pub const SHIRT_COUNT: u8 = 6;
pub const PANTS_COUNT: u8 = 6;
pub const STYLE_COUNT: u8 = 4;

pub const SKIN_COLS: [[f32; 3]; 6] = [
    [0.86, 0.68, 0.52], // warm peach (classic default)
    [0.95, 0.83, 0.72], // ivory
    [0.78, 0.58, 0.40], // golden tan
    [0.64, 0.47, 0.34], // olive bronze
    [0.48, 0.32, 0.21], // chestnut
    [0.31, 0.20, 0.14], // deep umber
];

pub const HAIR_COLS: [[f32; 3]; 6] = [
    [0.20, 0.11, 0.06], // dark brown (classic default)
    [0.10, 0.10, 0.13], // charcoal
    [0.62, 0.25, 0.12], // auburn
    [0.86, 0.72, 0.34], // flaxen
    [0.84, 0.86, 0.90], // silver
    [0.24, 0.32, 0.66], // indigo
];

pub const SHIRT_COLS: [[f32; 3]; 6] = [
    [0.21, 0.32, 0.50], // slate blue (classic default)
    [0.76, 0.22, 0.22], // crimson
    [0.22, 0.54, 0.30], // forest
    [0.82, 0.58, 0.18], // ochre gold
    [0.52, 0.26, 0.58], // plum
    [0.18, 0.58, 0.58], // teal
];

pub const PANTS_COLS: [[f32; 3]; 6] = [
    [0.36, 0.26, 0.18], // leather brown (classic default)
    [0.18, 0.24, 0.38], // navy
    [0.22, 0.22, 0.25], // charcoal
    [0.26, 0.36, 0.22], // moss
    [0.68, 0.58, 0.42], // sand
    [0.46, 0.18, 0.22], // burgundy
];

/// Compact player appearance choice; `pack()` of `Default` is `0`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerLook {
    pub skin: u8,
    pub hair_col: u8,
    pub shirt: u8,
    pub pants: u8,
    /// 0 = Crop, 1 = Long drape, 2 = Crest, 3 = Twin tufts
    pub hair_style: u8,
    /// 0 = Plain tunic, 1 = Back cape, 2 = Waist sash, 3 = Collar & cuffs
    pub cloak_style: u8,
    /// 0 = Bare head, 1 = Headband, 2 = Brim hat, 3 = Hood
    pub head_style: u8,
}

impl PlayerLook {
    pub const DEFAULT: Self = Self {
        skin: 0,
        hair_col: 0,
        shirt: 0,
        pants: 0,
        hair_style: 0,
        cloak_style: 0,
        head_style: 0,
    };

    pub fn pack(self) -> u32 {
        u32::from(self.skin % SKIN_COUNT)
            | (u32::from(self.hair_col % HAIR_COL_COUNT) << 3)
            | (u32::from(self.shirt % SHIRT_COUNT) << 6)
            | (u32::from(self.pants % PANTS_COUNT) << 9)
            | (u32::from(self.hair_style % STYLE_COUNT) << 12)
            | (u32::from(self.cloak_style % STYLE_COUNT) << 14)
            | (u32::from(self.head_style % STYLE_COUNT) << 16)
    }

    pub fn unpack(bits: u32) -> Self {
        Self {
            skin: (bits & 7) as u8 % SKIN_COUNT,
            hair_col: ((bits >> 3) & 7) as u8 % HAIR_COL_COUNT,
            shirt: ((bits >> 6) & 7) as u8 % SHIRT_COUNT,
            pants: ((bits >> 9) & 7) as u8 % PANTS_COUNT,
            hair_style: ((bits >> 12) & 3) as u8,
            cloak_style: ((bits >> 14) & 3) as u8,
            head_style: ((bits >> 16) & 3) as u8,
        }
    }

    pub fn skin_mat(self) -> Material {
        looks::LOOK_SKIN_BASE + u16::from(self.skin % SKIN_COUNT)
    }
    pub fn hair_mat(self) -> Material {
        looks::LOOK_HAIR_BASE + u16::from(self.hair_col % HAIR_COL_COUNT)
    }
    pub fn shirt_mat(self) -> Material {
        looks::LOOK_SHIRT_BASE + u16::from(self.shirt % SHIRT_COUNT)
    }
    pub fn pants_mat(self) -> Material {
        looks::LOOK_PANTS_BASE + u16::from(self.pants % PANTS_COUNT)
    }

    pub fn skin_rgb(self) -> [f32; 3] {
        SKIN_COLS[(self.skin % SKIN_COUNT) as usize]
    }
    pub fn hair_rgb(self) -> [f32; 3] {
        HAIR_COLS[(self.hair_col % HAIR_COL_COUNT) as usize]
    }
    pub fn shirt_rgb(self) -> [f32; 3] {
        SHIRT_COLS[(self.shirt % SHIRT_COUNT) as usize]
    }
    pub fn pants_rgb(self) -> [f32; 3] {
        PANTS_COLS[(self.pants % PANTS_COUNT) as usize]
    }
}

const LOOK_FILE: &str = "hexorb_look.txt";

pub fn load_local() -> PlayerLook {
    std::fs::read_to_string(LOOK_FILE)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map(PlayerLook::unpack)
        .unwrap_or(PlayerLook::DEFAULT)
}

pub fn save_local(look: PlayerLook) {
    let _ = std::fs::write(LOOK_FILE, format!("{}\n", look.pack()));
}

/// Action returned by clicking the shared Looks picker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickerAction {
    None,
    Changed,
    Back,
}

struct PickerLayout {
    s: f32,
    panel: [f32; 4],
    preview: [f32; 4],
    rows_x: f32,
    rows_y: [f32; 7],
    cell: f32,
    gap: f32,
    back: [f32; 4],
}

fn picker_layout(w: f32, h: f32) -> PickerLayout {
    let s = text::ui_scale(w, h).min(w / 620.0).min(h / 450.0);
    let pw = 560.0 * s;
    let ph = 390.0 * s;
    let left = (w - pw) * 0.5;
    let top = (h - ph) * 0.5;
    let preview = [left + 18.0 * s, top + 20.0 * s, left + 204.0 * s, top + ph - 66.0 * s];
    let back = [left + 18.0 * s, top + ph - 52.0 * s, left + 204.0 * s, top + ph - 16.0 * s];
    let rows_x = left + 224.0 * s;
    let cell = 42.0 * s;
    let gap = 8.0 * s;
    let mut rows_y = [0.0; 7];
    for (i, ry) in rows_y.iter_mut().enumerate() {
        *ry = top + 24.0 * s + i as f32 * (cell + 9.0 * s);
    }
    PickerLayout { s, panel: [left, top, left + pw, top + ph], preview, rows_x, rows_y, cell, gap, back }
}

fn swatch_rect(lay: &PickerLayout, row: usize, col: usize) -> [f32; 4] {
    let x = lay.rows_x + col as f32 * (lay.cell + lay.gap);
    let y = lay.rows_y[row];
    [x, y, x + lay.cell, y + lay.cell]
}

fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

fn shade(c: [f32; 3], f: f32) -> [f32; 4] {
    [(c[0] * f).min(1.0), (c[1] * f).min(1.0), (c[2] * f).min(1.0), 1.0]
}

/// Draw a live front preview of the player figure inside `box_rect`.
fn draw_preview_figure(hud: &mut Hud, r: [f32; 4], look: PlayerLook) {
    hud.rect(r[0], r[1], r[2], r[3], [0.09, 0.12, 0.19, 0.98]);
    let cx = (r[0] + r[2]) * 0.5;
    let bot = r[3] - 20.0 * ((r[3] - r[1]) / 300.0);
    let u = ((r[3] - r[1]) / 2.25).min((r[2] - r[0]) / 1.4);
    let skin = rgba(look.skin_rgb());
    let skin_sh = shade(look.skin_rgb(), 0.84);
    let hair = rgba(look.hair_rgb());
    let hair_hi = shade(look.hair_rgb(), 1.25);
    let shirt = rgba(look.shirt_rgb());
    let shirt_sh = shade(look.shirt_rgb(), 0.78);
    let pants = rgba(look.pants_rgb());
    let pants_sh = shade(look.pants_rgb(), 0.78);
    let boot = [0.09, 0.09, 0.11, 1.0];
    let trim = shade(look.shirt_rgb(), 1.38);
    let mut bx = |x0: f32, y0: f32, x1: f32, y1: f32, col: [f32; 4]| {
        hud.rect(cx + x0 * u, bot - y1 * u, cx + x1 * u, bot - y0 * u, col);
    };

    // Back cape behind torso when cloak_style == 1.
    if look.cloak_style == 1 {
        bx(-0.34, 0.30, 0.34, 1.38, shirt_sh);
    }
    // Boots and legs.
    for side in [-1.0f32, 1.0] {
        let lx0 = side * 0.12 - 0.10;
        let lx1 = side * 0.12 + 0.10;
        bx(lx0, 0.0, lx1, 0.14, boot);
        bx(lx0, 0.14, lx1, 0.78, if side < 0.0 { pants } else { pants_sh });
    }
    // Torso.
    bx(-0.24, 0.78, 0.24, 1.42, shirt);
    bx(0.14, 0.78, 0.24, 1.42, shirt_sh);
    // Cloak/outfit trim accents.
    match look.cloak_style {
        1 => {
            // Cape clasp at shoulders.
            bx(-0.24, 1.32, 0.24, 1.42, trim);
        }
        2 => {
            // Waist sash and diagonal belt.
            bx(-0.25, 0.78, 0.25, 0.90, [0.92, 0.76, 0.30, 1.0]);
            bx(-0.06, 0.78, 0.06, 0.90, [0.98, 0.92, 0.62, 1.0]);
        }
        3 => {
            // High collar and cuff trim.
            bx(-0.18, 1.34, 0.18, 1.46, trim);
        }
        _ => {}
    }
    // Arms.
    for side in [-1.0f32, 1.0] {
        let ax0 = side * 0.33 - 0.09;
        let ax1 = side * 0.33 + 0.09;
        bx(ax0, 1.02, ax1, 1.40, if side < 0.0 { shirt } else { shirt_sh });
        if look.cloak_style == 3 {
            bx(ax0, 1.00, ax1, 1.07, trim);
        }
        bx(ax0, 0.80, ax1, 1.02, if side < 0.0 { skin } else { skin_sh });
    }
    // Long hair behind head/shoulders when hair_style == 1.
    if look.hair_style == 1 {
        bx(-0.24, 1.18, 0.24, 1.74, hair);
    }
    // Head and face.
    bx(-0.20, 1.44, 0.20, 1.84, skin);
    bx(0.13, 1.44, 0.20, 1.84, skin_sh);
    bx(-0.11, 1.59, -0.05, 1.66, [0.07, 0.07, 0.09, 1.0]);
    bx(0.05, 1.59, 0.11, 1.66, [0.07, 0.07, 0.09, 1.0]);
    bx(-0.05, 1.50, 0.05, 1.52, hair);
    // Hair styles.
    match look.hair_style {
        0 => {
            bx(-0.21, 1.76, 0.21, 1.87, hair);
            bx(-0.21, 1.66, -0.17, 1.78, hair);
            bx(0.17, 1.66, 0.21, 1.78, hair);
        }
        1 => {
            bx(-0.22, 1.76, 0.22, 1.88, hair);
            bx(-0.23, 1.38, -0.16, 1.78, hair);
            bx(0.16, 1.38, 0.23, 1.78, hair);
        }
        2 => {
            bx(-0.08, 1.80, 0.08, 1.98, hair_hi);
            bx(-0.16, 1.77, 0.16, 1.85, hair);
        }
        _ => {
            bx(-0.21, 1.76, 0.21, 1.86, hair);
            bx(-0.31, 1.64, -0.19, 1.82, hair_hi);
            bx(0.19, 1.64, 0.31, 1.82, hair_hi);
        }
    }
    // Headwear styles.
    match look.head_style {
        1 => {
            // Coloured headband across brow.
            bx(-0.22, 1.71, 0.22, 1.77, trim);
        }
        2 => {
            // Wide brim explorer hat.
            bx(-0.34, 1.81, 0.34, 1.87, shirt_sh);
            bx(-0.20, 1.87, 0.20, 1.98, shirt);
            bx(-0.20, 1.87, 0.20, 1.91, [0.92, 0.76, 0.30, 1.0]);
        }
        3 => {
            // Hooded cowl framing the face.
            bx(-0.24, 1.44, -0.18, 1.89, shirt_sh);
            bx(0.18, 1.44, 0.24, 1.89, shirt_sh);
            bx(-0.24, 1.82, 0.24, 1.92, shirt);
        }
        _ => {}
    }
}

/// Draw a small silhouette picture inside a style swatch cell.
fn draw_style_swatch(hud: &mut Hud, r: [f32; 4], row: usize, idx: u8, look: PlayerLook) {
    let w = r[2] - r[0];
    let h = r[3] - r[1];
    let mut bx = |x0: f32, y0: f32, x1: f32, y1: f32, col: [f32; 4]| {
        hud.rect(r[0] + x0 * w, r[1] + y0 * h, r[0] + x1 * w, r[1] + y1 * h, col);
    };
    let skin = rgba(look.skin_rgb());
    let hair = rgba(look.hair_rgb());
    let shirt = rgba(look.shirt_rgb());
    let trim = shade(look.shirt_rgb(), 1.38);
    match row {
        4 => {
            // Hair styles
            bx(0.28, 0.34, 0.72, 0.80, skin);
            match idx {
                0 => bx(0.26, 0.26, 0.74, 0.42, hair),
                1 => {
                    bx(0.22, 0.26, 0.78, 0.42, hair);
                    bx(0.20, 0.36, 0.32, 0.86, hair);
                    bx(0.68, 0.36, 0.80, 0.86, hair);
                }
                2 => {
                    bx(0.40, 0.12, 0.60, 0.40, hair);
                    bx(0.28, 0.30, 0.72, 0.40, hair);
                }
                _ => {
                    bx(0.26, 0.28, 0.74, 0.40, hair);
                    bx(0.10, 0.32, 0.28, 0.56, hair);
                    bx(0.72, 0.32, 0.90, 0.56, hair);
                }
            }
        }
        5 => {
            // Cloak/outfit trim styles
            bx(0.26, 0.22, 0.74, 0.80, shirt);
            match idx {
                1 => {
                    bx(0.16, 0.22, 0.84, 0.88, shade(look.shirt_rgb(), 0.65));
                    bx(0.28, 0.22, 0.72, 0.78, shirt);
                    bx(0.28, 0.22, 0.72, 0.34, trim);
                }
                2 => {
                    bx(0.24, 0.62, 0.76, 0.76, [0.92, 0.76, 0.30, 1.0]);
                }
                3 => {
                    bx(0.32, 0.16, 0.68, 0.32, trim);
                    bx(0.16, 0.64, 0.30, 0.76, trim);
                    bx(0.70, 0.64, 0.84, 0.76, trim);
                }
                _ => {}
            }
        }
        _ => {
            // Headwear styles
            bx(0.30, 0.36, 0.70, 0.80, skin);
            match idx {
                1 => bx(0.26, 0.42, 0.74, 0.52, trim),
                2 => {
                    bx(0.12, 0.32, 0.88, 0.42, shade(look.shirt_rgb(), 0.72));
                    bx(0.28, 0.16, 0.72, 0.34, shirt);
                }
                3 => {
                    bx(0.22, 0.24, 0.78, 0.38, shirt);
                    bx(0.22, 0.32, 0.32, 0.82, shade(look.shirt_rgb(), 0.72));
                    bx(0.68, 0.32, 0.78, 0.82, shade(look.shirt_rgb(), 0.72));
                }
                _ => {}
            }
        }
    }
}

/// Draw the picture-swatch player looks picker with live preview figure.
pub fn draw_picker(hud: &mut Hud, look: PlayerLook, pointer: (f32, f32)) {
    hud.pointer = Some(pointer);
    hud.rect(0.0, 0.0, hud.w, hud.h, [0.02, 0.03, 0.06, 0.58]);
    let lay = picker_layout(hud.w, hud.h);
    hud.rect(lay.panel[0], lay.panel[1], lay.panel[2], lay.panel[3], [0.05, 0.07, 0.12, 0.96]);
    draw_preview_figure(hud, lay.preview, look);
    let over_back = hit_rect(lay.back, pointer.0, pointer.1);
    draw_button(hud, lay.back, "Back", over_back, false);

    let colour_rows: [(&[[f32; 3]], u8, &str); 4] = [
        (&SKIN_COLS, look.skin, "Skin tone"),
        (&HAIR_COLS, look.hair_col, "Hair colour"),
        (&SHIRT_COLS, look.shirt, "Tunic colour"),
        (&PANTS_COLS, look.pants, "Trousers colour"),
    ];
    for (row, (cols, cur, label)) in colour_rows.iter().enumerate() {
        for (i, &c) in cols.iter().enumerate() {
            let r = swatch_rect(&lay, row, i);
            let pad = 3.0 * lay.s;
            hud.rect(r[0], r[1], r[2], r[3], [0.16, 0.20, 0.28, 1.0]);
            hud.rect(r[0] + pad, r[1] + pad, r[2] - pad, r[3] - pad, rgba(c));
            if *cur as usize == i {
                draw_selection_frame(hud, r);
            }
            hud.hover((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5, lay.cell * 0.5, label);
        }
    }

    let style_rows: [(u8, [&str; 4]); 3] = [
        (look.hair_style, ["Crop hair", "Long hair", "Crest hair", "Tuft hair"]),
        (look.cloak_style, ["Plain tunic", "Shoulder cape", "Waist sash", "Collar trim"]),
        (look.head_style, ["Bare head", "Headband", "Brim hat", "Hood"]),
    ];
    for (offset, (cur, names)) in style_rows.iter().enumerate() {
        let row = 4 + offset;
        for (i, &label) in names.iter().enumerate() {
            let r = swatch_rect(&lay, row, i);
            hud.rect(r[0], r[1], r[2], r[3], [0.14, 0.18, 0.26, 1.0]);
            draw_style_swatch(hud, r, row, i as u8, look);
            if *cur as usize == i {
                draw_selection_frame(hud, r);
            }
            hud.hover((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5, lay.cell * 0.5, label);
        }
    }
    hud.show_hint();
}

/// Handle a left click at `(x, y)` on the shared Looks picker.
pub fn click_picker(look: &mut PlayerLook, screen: (f32, f32), x: f32, y: f32) -> PickerAction {
    let lay = picker_layout(screen.0, screen.1);
    if hit_rect(lay.back, x, y) {
        return PickerAction::Back;
    }
    for row in 0..4 {
        for col in 0..6 {
            if hit_rect(swatch_rect(&lay, row, col), x, y) {
                let c = col as u8;
                match row {
                    0 => look.skin = c,
                    1 => look.hair_col = c,
                    2 => look.shirt = c,
                    _ => look.pants = c,
                }
                return PickerAction::Changed;
            }
        }
    }
    for offset in 0..3 {
        let row = 4 + offset;
        for col in 0..4 {
            if hit_rect(swatch_rect(&lay, row, col), x, y) {
                let c = col as u8;
                match offset {
                    0 => look.hair_style = c,
                    1 => look.cloak_style = c,
                    _ => look.head_style = c,
                }
                return PickerAction::Changed;
            }
        }
    }
    PickerAction::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_look_packs_and_unpacks_every_field() {
        let look = PlayerLook {
            skin: 5,
            hair_col: 4,
            shirt: 3,
            pants: 2,
            hair_style: 3,
            cloak_style: 2,
            head_style: 1,
        };
        assert_eq!(PlayerLook::unpack(look.pack()), look);
        assert_eq!(PlayerLook::DEFAULT.pack(), 0);
        assert_eq!(PlayerLook::unpack(0), PlayerLook::DEFAULT);
    }

    #[test]
    fn picker_clicks_and_draws_cleanly_at_two_sizes() {
        for (w, h) in [(800.0, 600.0), (1280.0, 720.0)] {
            let lay = picker_layout(w, h);
            let mut look = PlayerLook::DEFAULT;
            let r_skin = swatch_rect(&lay, 0, 3);
            assert_eq!(click_picker(&mut look, (w, h), (r_skin[0] + r_skin[2]) * 0.5, (r_skin[1] + r_skin[3]) * 0.5), PickerAction::Changed);
            assert_eq!(look.skin, 3);
            let r_hat = swatch_rect(&lay, 6, 2);
            assert_eq!(click_picker(&mut look, (w, h), (r_hat[0] + r_hat[2]) * 0.5, (r_hat[1] + r_hat[3]) * 0.5), PickerAction::Changed);
            assert_eq!(look.head_style, 2);
            let mut hud = Hud::from_buf(Vec::new(), w, h);
            draw_picker(&mut hud, look, (0.0, 0.0));
            assert!(!hud.v.is_empty());
            assert_eq!(
                click_picker(&mut look, (w, h), (lay.back[0] + lay.back[2]) * 0.5, (lay.back[1] + lay.back[3]) * 0.5),
                PickerAction::Back
            );
        }
    }
}
