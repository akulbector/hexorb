//! The same page is used for a held book and for a book on a stand.
//! A reader at a stand sees the live slot rather than a private copy.
use super::*;
use crate::net;
use craft::book::{Book, PAGES, WIDTH};

pub(super) struct Reader {
    book: Book,
    page: usize,
    title: Option<String>,
    editable: bool,
}

impl Reader {
    fn new(book: Book, editable: bool) -> Self {
        Self { book, editable: editable && !book.signed(), page: 0, title: None }
    }

    fn type_text(&mut self, key: KeyCode, input: &str) {
        if !self.editable { return; }
        let mut line = self.title.clone().unwrap_or_else(|| self.book.page(self.page).to_owned());
        if key == KeyCode::Backspace {
            line.pop();
        } else if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter) {
            if self.title.is_none() { line.push('\n'); }
        } else {
            for c in input.chars().filter(|c| c.is_ascii_graphic() || *c == ' ') {
                if self.title.is_none() && line.rsplit('\n').next().is_some_and(|s| s.len() == WIDTH) {
                    line.push('\n');
                }
                line.push(c);
            }
        }
        if self.title.is_some() {
            line.truncate(WIDTH);
            self.title = Some(line);
        } else {
            self.book.write_page(self.page, &line);
        }
    }
}

pub(super) fn scale(w: f32, h: f32) -> f32 { (w / 650.).min(h / 480.).min(1.6) }

/// The page of a book: an ink edge, a leather band and paper, centred on
/// (`x`, `y`) with half size `hw` by `hh` and scale `s`.
pub(super) fn parchment(hud: &mut Hud, x: f32, y: f32, hw: f32, hh: f32, s: f32) {
    let ink = [0.18, 0.105, 0.065, 1.];
    for (dx, dy, color) in [(0., 0., ink), (7., 8., [0.65, 0.36, 0.17, 1.]), (17., 14., [0.99, 0.9, 0.69, 1.])] {
        hud.rect(x - hw + dx * s, y - hh + dy * s, x + hw - dx * s, y + hh - dy * s, color);
    }
}

impl Game {
    pub(super) fn open_book(&mut self) {
        let Some(st) = self.inv.slot(self.hotbar).filter(|s| s.item == craft::BOOK) else { return };
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.inv_ui.reader = Some(Reader::new(st.book, self.inv.count(craft::QUILL) > 0));
        self.ungrab = true;
    }

    pub(super) fn refresh_stand(&mut self) {
        let Some(open) = &self.inv_ui.store else { return };
        if open.slots.len() != 1 { return; }
        let book = open.slot(0).filter(|s| s.item == craft::BOOK).map(|s| s.book);
        if self.inv_ui.reader.as_ref().map(|r| r.book) != book {
            self.inv_ui.reader = book.map(|b| Reader::new(b, false));
            self.inv_ui.held = None;
        }
    }

    fn finish_book(&mut self) {
        if let Some(r) = self.inv_ui.reader.take() && r.editable {
            let slot = self.hotbar;
            if self.inv.write_book(slot, r.book) {
                self.send_inv_action(net::InvAction::WriteBook { slot: slot as u8, book: r.book });
            }
        }
        self.close_craft();
    }

    pub(super) fn book_key(&mut self, key: KeyCode, input: &str) {
        if key == KeyCode::Escape { self.finish_book(); return; }
        if let Some(r) = &mut self.inv_ui.reader { r.type_text(key, input); }
    }

    pub(super) fn book_click(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        let s = scale(w, h);
        let (x, y) = ((x - w * 0.5) / s, (y - h * 0.5) / s);
        let Some(r) = &mut self.inv_ui.reader else { return };
        if (y - 113.).abs() > 18. { return; }
        if (x + 159.).abs() <= 42. {
            r.page = r.page.saturating_sub(1);
        } else if (x - 159.).abs() <= 42. {
            r.page = (r.page + 1).min(PAGES - 1);
        } else if (x - 51.).abs() <= 42. {
            self.finish_book();
        } else if (x + 51.).abs() <= 42. {
            if self.inv_ui.store.is_some() {
                self.store_op(net::StoreOp::QuickMove { slot: craft::SLOTS as u8 });
                self.refresh_stand();
            } else if r.editable {
                if let Some(title) = &r.title {
                    if r.book.sign(title) { self.finish_book(); }
                } else if r.book != Book::BLANK {
                    r.title = Some(String::new());
                }
            }
        }
    }

    pub(super) fn draw_book(&self, hud: &mut Hud, r: &Reader) {
        let (x, y, s) = (hud.w * 0.5, hud.h * 0.5, scale(hud.w, hud.h));
        let ink = [0.18, 0.105, 0.065, 1.];
        hud.rect(0., 0., hud.w, hud.h, [0.02, 0.03, 0.05, 0.54]);
        parchment(hud, x, y, 239.*s, 164.*s, s);
        let title = match &r.title {
            Some(t) if t.is_empty() => "Title".to_owned(),
            Some(t) => format!("{t}_"),
            None => r.book.title().to_owned(),
        };
        let px = 2.7*s;
        hud.text(x - Hud::text_width(&title, px)*0.5, y-129.*s, &title, px, ink);
        hud.rect(x-190.*s, y-98.*s, x+190.*s, y-96.*s, [0.73, 0.49, 0.27, 1.]);
        let cursor = if r.editable && r.title.is_none() { "_" } else { "" };
        for (i, line) in format!("{}{cursor}", r.book.page(r.page)).split('\n').enumerate() {
            hud.text(x-183.*s, y+(-73.+40.*i as f32)*s, line, 3.*s, ink);
        }
        let page = format!("{} / {PAGES}", r.page + 1);
        hud.text(x-Hud::text_width(&page, 2.*s)*0.5, y+59.*s, &page, 2.*s, ink);
        let action = if self.inv_ui.store.is_some() { "Take" } else if r.editable { "Sign" } else { "" };
        for (dx, label) in [(-159., "Prev"), (-51., action), (51., "Done"), (159., "Next")] {
            if label.is_empty() || (dx < -100. && r.page == 0) || (dx > 100. && r.page + 1 == PAGES) { continue; }
            let cx = x + dx*s;
            hud.rect(cx-42.*s, y+95.*s, cx+42.*s, y+131.*s, [0.29, 0.16, 0.10, 1.]);
            hud.text(cx-Hud::text_width(label, 2.*s)*0.5, y+106.*s, label, 2.*s, [1.; 4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_turn_and_a_signed_book_cannot_be_rewritten() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.inv = Inventory::new();
        g.inv.add(craft::BOOK, 1);
        g.inv.add(craft::QUILL, 1);
        g.screen = (800., 600.);
        g.open_book();
        let click = |g: &mut Game, dx| {
            let s = scale(800., 600.);
            g.book_click(400. + dx*s, 300. + 113.*s);
        };
        g.book_key(KeyCode::KeyA, "First");
        click(&mut g, 159.);
        g.book_key(KeyCode::KeyA, "Second");
        click(&mut g, -51.);
        g.book_key(KeyCode::KeyA, "Pages");
        click(&mut g, -51.);
        assert!(!g.craft_open);
        let book = g.inv.slot(0).unwrap().book;
        assert_eq!((book.title(), book.page(0), book.page(1)), ("Pages", "First", "Second"));
        g.open_book();
        g.book_key(KeyCode::Backspace, "");
        g.book_key(KeyCode::Escape, "");
        assert_eq!(g.inv.slot(0).unwrap().book, book);
    }
}
