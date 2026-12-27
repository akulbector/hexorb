//! A book travels with the stack, even on the ground or in a guest's pack.
//! Fixed bounds keep malformed lengths out of both the editor and the HUD.
use super::*;
use crate::net::{R, W};

pub const PAGES: usize = 3;
pub const WIDTH: usize = 18;
pub const LINES: usize = 3;
const PAGE: usize = WIDTH * LINES + LINES - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Book {
    title: [u8; WIDTH],
    pages: [[u8; PAGE]; PAGES],
}

fn text(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).unwrap_or_default()
}

fn fill(dst: &mut [u8], s: &str, lines: usize) -> bool {
    if s.len() > dst.len() || s.split('\n').count() > lines
        || s.split('\n').any(|line| line.len() > WIDTH || !line.bytes().all(|b| (32..=126).contains(&b))) {
        return false;
    }
    dst.fill(0);
    dst[..s.len()].copy_from_slice(s.as_bytes());
    true
}

impl Book {
    pub const BLANK: Self = Self { title: [0; WIDTH], pages: [[0; PAGE]; PAGES] };

    pub fn title(&self) -> &str { text(&self.title) }
    pub fn signed(&self) -> bool { !self.title().is_empty() }
    pub fn page(&self, page: usize) -> &str {
        self.pages.get(page).map_or("", |p| text(p))
    }

    pub fn write_page(&mut self, page: usize, s: &str) -> bool {
        !self.signed() && self.pages.get_mut(page).is_some_and(|p| fill(p, s, LINES))
    }

    pub fn sign(&mut self, title: &str) -> bool {
        !self.signed() && !title.trim().is_empty() && self.pages.iter().any(|p| !text(p).trim().is_empty())
            && fill(&mut self.title, title, 1)
    }

    pub fn write(&self, w: &mut W) {
        for p in &self.pages { w.str(text(p)); }
        w.str(self.title());
    }

    pub fn read(r: &mut R) -> Result<Self, String> {
        let mut book = Self::BLANK;
        for i in 0..PAGES {
            if !book.write_page(i, r.ascii(PAGE)?) { return Err("Invalid page".into()); }
        }
        let title = r.ascii(WIDTH)?;
        if !title.is_empty() && !book.sign(title) { return Err("Invalid title".into()); }
        Ok(book)
    }
}

impl Inventory {
    pub fn write_book(&mut self, slot: usize, book: Book) -> bool {
        if slot >= HOTBAR_SLOTS || self.count(QUILL) == 0 { return false; }
        let Some(st) = self.slots.get_mut(slot).and_then(Option::as_mut) else { return false };
        if st.item != BOOK || st.book.signed() { return false; }
        st.book = book;
        true
    }

    pub(super) fn copy_book(&mut self) -> Result<(), CraftError> {
        let original = self.slots[..INV_SLOTS].iter().flatten().find(|s| s.item == BOOK && s.book.signed())
            .copied().ok_or(CraftError::MissingMaterials)?;
        let blank = self.slots[..INV_SLOTS].iter_mut().flatten().find(|s| s.item == BOOK && s.book == Book::BLANK)
            .ok_or(CraftError::MissingMaterials)?;
        *blank = original;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_signing_and_copying_keep_the_original_locked() {
        let mut inv = Inventory::new();
        inv.add(BOOK, 2);
        let mut b = Book::BLANK;
        assert!(!b.sign("Empty"));
        assert!(!b.write_page(PAGES, "Past the end"));
        assert!(!b.write_page(0, "a\nb\nc\nd"));
        assert!(!b.write_page(0, &"x".repeat(WIDTH + 1)));
        assert!(b.write_page(2, "The last page"));
        assert!(!inv.write_book(0, b));
        inv.add(QUILL, 1);
        assert!(inv.write_book(0, b));
        assert!(!b.sign("  "));
        assert!(b.sign("Last"));
        assert!(!b.write_page(2, "Changed"));
        assert!(inv.write_book(0, b));
        assert!(!inv.write_book(0, Book::BLANK));
        let recipe = RECIPES.iter().find(|r| r.output == (BOOK, 2)).unwrap();
        inv.craft_with(recipe, |_| true).unwrap();
        assert_eq!(inv.slot(1), inv.slot(0));
        assert_eq!(inv.copy_book(), Err(CraftError::MissingMaterials));
        let mut w = W::default();
        inv.slot(1).unwrap().write(&mut w);
        assert_eq!(Stack::read(&mut R::new(&w.0)), Ok(inv.slot(0)));
        for n in 0..w.0.len() {
            assert!(Stack::read(&mut R::new(&w.0[..n])).is_err());
        }
        w.0[6] = 255;
        assert!(Stack::read(&mut R::new(&w.0)).is_err());
        w.0[0..2].copy_from_slice(&STONE.0.to_le_bytes());
        assert!(Stack::read(&mut R::new(&w.0)).is_err());
    }
}
