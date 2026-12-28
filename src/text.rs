//! HUD drawing: rectangles and a 5x7 bitmap font made of rectangles.

use crate::render::HudVertex;

pub(crate) fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 12, 4, 8],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '>' => [8, 4, 2, 1, 2, 4, 8],
        '<' => [2, 4, 8, 16, 8, 4, 2],
        '[' => [14, 8, 8, 8, 8, 8, 14],
        ']' => [14, 2, 2, 2, 2, 2, 14],
        '%' => [24, 25, 2, 4, 8, 19, 3],
        '*' => [0, 4, 21, 14, 21, 4, 0],
        _ => [0; 7],
    }
}

/// HUD scale: 1 at 1280 x 720, larger on bigger windows, and never so large
/// that the hotbar (about 460 px at scale 1) stops fitting the width.
pub fn ui_scale(w: f32, h: f32) -> f32 {
    (h / 720.0).min(w / 700.0).max(1.0)
}

/// Collects HUD triangles in pixel coordinates (origin top left).
pub struct Hud {
    pub v: Vec<HudVertex>,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub pointer: Option<(f32, f32)>,
    hint: Option<&'static str>,
    /// Only the offscreen UI checks collect label bounds and copy.
    pub labels: Option<Vec<([f32; 4], String)>>,
}

impl Hud {
    pub fn from_buf(mut v: Vec<HudVertex>, w: f32, h: f32) -> Hud {
        v.clear();
        Hud { v, w, h, scale: ui_scale(w, h), labels: None, pointer: None, hint: None }
    }

    pub fn hover(&mut self, x: f32, y: f32, r: f32, name: &'static str) {
        if self.pointer.is_some_and(|(u, v)| (x-u).abs() <= r && (y-v).abs() <= r) {
            self.hint = Some(name);
        }
    }

    pub fn show_hint(&mut self) {
        let Some(name) = self.hint.take() else { return };
        let s = self.scale;
        let px = Self::fit_px(name, 2. * s, self.w - 32. * s);
        let width = Self::text_width(name, px);
        let left = (self.w - width) * 0.5;
        self.rect(left - 6.*s, 5.*s, left + width + 6.*s, 28.*s, [0.03, 0.04, 0.07, 1.]);
        self.text(left, 9.*s, name, px, [1.; 4]);
    }

    /// Lines of `s` that each fit in `max_w` at pixel size `px`. Breaks at
    /// double spaces (between key hints) first, then at single spaces, then
    /// inside words.
    pub fn wrap(s: &str, px: f32, max_w: f32) -> Vec<String> {
        let max_chars = ((max_w / (6.0 * px)).floor() as usize).max(1);
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        for group in s.split("  ").filter(|g| !g.is_empty()) {
            let glen = group.chars().count();
            let cur_len = cur.chars().count();
            if cur.is_empty() && glen <= max_chars {
                cur.push_str(group);
            } else if !cur.is_empty() && cur_len + 2 + glen <= max_chars {
                cur.push_str("  ");
                cur.push_str(group);
            } else if glen <= max_chars {
                lines.push(std::mem::take(&mut cur));
                cur.push_str(group);
            } else {
                // a group longer than a line: fall back to single spaces
                for word in group.split(' ') {
                    let mut word = word.to_string();
                    loop {
                        let wl = word.chars().count();
                        let cl = cur.chars().count();
                        if cl > 0 && cl + 1 + wl <= max_chars {
                            cur.push(' ');
                            cur.push_str(&word);
                            break;
                        }
                        if cl > 0 {
                            lines.push(std::mem::take(&mut cur));
                        }
                        if wl <= max_chars {
                            cur.push_str(&word);
                            break;
                        }
                        let head: String = word.chars().take(max_chars).collect();
                        lines.push(head);
                        word = word.chars().skip(max_chars).collect();
                    }
                }
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        lines
    }

    /// Pixel size at most `px` at which `s` fits in `max_w` on one line.
    pub fn fit_px(s: &str, px: f32, max_w: f32) -> f32 {
        let w = Self::text_width(s, px);
        if w <= max_w { px } else { px * max_w / w }
    }

    /// Centred, wrapped text from `at` (`[cx, y]`) downward; returns the height used.
    pub fn text_wrapped_centered(&mut self, at: [f32; 2], s: &str, px: f32, max_w: f32, line_h: f32, c: [f32; 4]) -> f32 {
        let lines = Self::wrap(s, px, max_w);
        for (i, l) in lines.iter().enumerate() {
            let tw = Self::text_width(l, px);
            self.text(at[0] - tw * 0.5, at[1] + i as f32 * line_h, l, px, c);
        }
        lines.len() as f32 * line_h
    }

    pub fn hex(&mut self, x: f32, y: f32, r: f32, color: [f32; 4]) {
        let point = |a: f32, b: f32| [(x + r * a) * 2. / self.w - 1., 1. - (y + r * b) * 2. / self.h];
        let h = 0.8660254;
        let corners = [(1., 0.), (0.5, h), (-0.5, h), (-1., 0.), (-0.5, -h), (0.5, -h)];
        for i in 1..5 {
            for (a, b) in [corners[0], corners[i], corners[i + 1]] {
                self.v.push(HudVertex { pos: point(a, b), color });
            }
        }
    }

    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: [f32; 4]) {
        let (w, h) = (self.w, self.h);
        let to = |x: f32, y: f32| [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0];
        let (a, b, cc, d) = (to(x0, y0), to(x1, y0), to(x1, y1), to(x0, y1));
        for p in [a, b, cc, a, cc, d] {
            self.v.push(HudVertex { pos: p, color: c });
        }
    }

    /// Width in pixels of `s` drawn at pixel size `px`.
    pub fn text_width(s: &str, px: f32) -> f32 {
        s.chars().count() as f32 * 6.0 * px
    }

    fn text_raw(&mut self, x: f32, y: f32, s: &str, px: f32, c: [f32; 4]) {
        let mut cx = x;
        for ch in s.chars() {
            let g = glyph(ch);
            for (row, bits) in g.iter().enumerate() {
                // merge runs of lit pixels in a row into one rectangle
                let mut col = 0;
                while col < 5 {
                    if bits & (16 >> col) != 0 {
                        let start = col;
                        while col < 5 && bits & (16 >> col) != 0 {
                            col += 1;
                        }
                        let y0 = y + row as f32 * px;
                        self.rect(cx + start as f32 * px, y0, cx + col as f32 * px, y0 + px, c);
                    } else {
                        col += 1;
                    }
                }
            }
            cx += 6.0 * px;
        }
    }

    /// Text with a dark drop shadow.
    pub fn text(&mut self, x: f32, y: f32, s: &str, px: f32, c: [f32; 4]) {
        let o = (px * 0.5).max(1.0);
        if let Some(labels) = &mut self.labels
            && !s.is_empty()
        {
            labels.push(([x, y, x + Self::text_width(s, px), y + 7. * px + o], s.to_owned()));
        }
        self.text_raw(x + o, y + o, s, px, [0.0, 0.0, 0.0, c[3] * 0.8]);
        self.text_raw(x, y, s, px, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_every_word_and_fits() {
        let s = "WASD move  Space jump/swim  Ctrl sprint  LMB dig/hit  RMB place  1-9/wheel select";
        for w in [640.0f32, 706.0, 1280.0, 300.0, 40.0] {
            let lines = Hud::wrap(s, 1.4, w);
            for l in &lines {
                assert!(Hud::text_width(l, 1.4) <= w.max(6.0 * 1.4), "{l:?} wider than {w}");
            }
            let joined: String = lines.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
            let orig: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
            if w >= 300.0 {
                assert_eq!(joined, orig);
            }
        }
        assert_eq!(Hud::wrap(s, 1.4, 1280.0), vec![s.to_string()]);
        // the window from the hand test: 706 x 881
        let sc = ui_scale(706.0, 881.0);
        let lines = Hud::wrap(s, 1.4 * sc, 706.0 - 24.0 * sc);
        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|l| Hud::text_width(l, 1.4 * sc) <= 706.0 - 24.0 * sc));
        assert_eq!(ui_scale(1280.0, 720.0), 1.0);
        assert!(ui_scale(706.0, 881.0) * 460.0 < 706.0);
        assert!(ui_scale(640.0, 1400.0) * 460.0 < 640.0);
    }
}
