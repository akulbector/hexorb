//! Notes left in old stores. Line breaks are part of the page layout.
use crate::craft::book::Book;

const NOTES: &[(&str, [&str; 3])] = &[
    ("The grain bin", [
        "We came at dusk.\nThe grain bin was\nempty.",
        "I traded my wool.\nMy sister brought\nfood for all.",
        "At dawn they knew\nour names. We had\na place here.",
    ]),
    ("Night watch", [
        "The lamp went out\nat the edge of\nthe court.",
        "I stayed to drive\nthe hunters away\nuntil daybreak.",
        "I had little to\ntrade. They liked\nme just the same.",
    ]),
    ("Three fires", [
        "By the hearth I\nfound three cold\nbowls of stone.",
        "Each took a hot\ncinder. I had to\nrun to the last.",
        "All three burned\nat once. The old\nhearth woke.",
    ]),
    ("Under the vault", [
        "In Cinderdeep the\nseams shine even\nwhen we sleep.",
        "Three gates lie\nbelow that roof.\nWe need only one.",
        "Set a heartkey in\neach of its three\nempty sockets.",
    ]),
    ("Low tide", [
        "We could not hit\nthe eye above us\nwith our blades.",
        "I pulled on one\nof the lit stones\nbeside the altar.",
        "Down it came. We\nhad a moment till\nit rose again.",
    ]),
    ("A second light", [
        "I kept a cinder\nafter the three\nfires were lit.",
        "I held it to the\nhearth. It took\nthe light away.",
        "It glowed all the\nway home through\nthe well.",
    ]),
];

pub fn note(roll: u64) -> Book {
    let (title, pages) = NOTES[roll as usize % NOTES.len()];
    let mut book = Book::BLANK;
    for (i, page) in pages.into_iter().enumerate() {
        assert!(book.write_page(i, page));
    }
    assert!(book.sign(title));
    book
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::loot::{LootTable, roll_loot};

    #[test]
    fn vaults_and_watchcairns_hold_readable_notes() {
        for table in [LootTable::Vault, LootTable::Tower] {
            let mut titles = std::collections::HashSet::new();
            for tile in 0..300 {
                for st in roll_loot(133, tile, 111, table, 18).into_iter().flatten() {
                    if st.item != crate::craft::BOOK { continue; }
                    assert!(st.book.signed());
                    assert!((0..3).all(|i| !st.book.page(i).is_empty()));
                    titles.insert(st.book.title().to_owned());
                }
            }
            assert_eq!(titles.len(), NOTES.len());
        }
    }
}
