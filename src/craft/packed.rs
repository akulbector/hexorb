//! Stacks carried inside another item: what a carrysack holds, or what a
//! broken haul crate held. Only plain stacks go in (no boon, chart, book,
//! name or contents of their own), so nothing about them is lost.
//!
//! A carrysack holds one stack's worth in all: each item counts as its
//! share of its own full stack, so 64 stone, 16 of a 16-stack item or one
//! tool fill it. A carrysack never holds another carrysack.
use super::*;
use crate::net::{R, W};

/// Slots of a carrysack, and of the contents a haul crate keeps.
pub const PACKED_SLOTS: usize = 9;
/// What a carrysack holds in all, in units of a 64-item stack.
pub const SACK_ROOM: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plain {
    item: Item,
    count: u16,
    durability: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Packed([Option<Plain>; PACKED_SLOTS]);

/// True if `st` can be packed without losing anything.
pub fn plain(st: &Stack) -> bool {
    st.mark.is_none() && st.book == book::Book::BLANK && st.name.is_empty() && st.map_id == 0 && st.packed.is_empty()
}

/// The room `n` of `item` take in a carrysack.
pub fn weight(item: Item, n: u16) -> u32 {
    u32::from(n) * SACK_ROOM.div_ceil(u32::from(item.def().max_stack.max(1)))
}

/// The room the stacks in `slots` take in a carrysack.
pub fn load(slots: &[Option<Stack>]) -> u32 {
    slots.iter().flatten().map(|s| weight(s.item, s.count)).sum()
}

/// True if a carrysack can hold `slots`: plain stacks only, no other
/// carrysack, and no more than its room.
pub fn sack_holds(slots: &[Option<Stack>]) -> bool {
    slots.len() <= PACKED_SLOTS && slots.iter().flatten().all(|s| plain(s) && s.item != CARRYSACK) && load(slots) <= SACK_ROOM
}

impl Packed {
    pub const EMPTY: Self = Self([None; PACKED_SLOTS]);

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// The packed stacks as slots, `PACKED_SLOTS` long.
    pub fn slots(&self) -> Vec<Option<Stack>> {
        self.0.iter().map(|p| p.and_then(|p| Stack::with_durability(p.item, p.count, p.durability))).collect()
    }

    /// Pack the plain stacks of the first `PACKED_SLOTS` of `slots`, each
    /// in its own place. Returns them and every other stack.
    pub fn pack(slots: &[Option<Stack>]) -> (Self, Vec<Stack>) {
        let mut out = Self::EMPTY;
        let mut left = Vec::new();
        for (i, st) in slots.iter().enumerate().filter_map(|(i, s)| s.map(|s| (i, s))) {
            match out.0.get_mut(i) {
                Some(p) if plain(&st) => *p = Some(Plain { item: st.item, count: st.count, durability: st.durability }),
                _ => left.push(st),
            }
        }
        (out, left)
    }

    pub(super) fn write(&self, w: &mut W) {
        let filled: Vec<(usize, Plain)> = self.0.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p))).collect();
        w.u8(filled.len() as u8);
        for (i, p) in filled {
            w.u8(i as u8);
            w.u16(p.item.0);
            w.u16(p.count);
            w.u16(p.durability);
        }
    }

    pub(super) fn read(r: &mut R) -> Result<Self, String> {
        let n = r.u8()? as usize;
        if n > PACKED_SLOTS {
            return Err("Too many packed stacks".into());
        }
        let mut out = Self::EMPTY;
        for _ in 0..n {
            let (i, id, count, durability) = (r.u8()? as usize, r.u16()?, r.u16()?, r.u16()?);
            let st = Item::known(id).and_then(|item| Stack::with_durability(item, count, durability)).ok_or("Invalid packed stack")?;
            let slot = out.0.get_mut(i).ok_or("Packed slot out of range")?;
            if slot.is_some() || st.count != count {
                return Err("Invalid packed stack".into());
            }
            *slot = Some(Plain { item: st.item, count: st.count, durability: st.durability });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_carrysack_holds_one_stacks_worth_of_plain_items_and_no_other_sack() {
        let one = |item, n| Stack::new(item, n);
        assert_eq!(weight(STONE, 64), SACK_ROOM);
        assert_eq!(weight(NAME_TAG, 16), SACK_ROOM, "sixteen of a 16-stack item fill it");
        assert!(sack_holds(&[one(STONE, 32), one(NAME_TAG, 8)]));
        assert!(!sack_holds(&[one(STONE, 33), one(NAME_TAG, 8)]), "one more stone is too many");
        assert!(sack_holds(&[Stack::with_durability(IRON_PICK, 1, 40)]), "one tool fills it");
        assert!(!sack_holds(&[Stack::with_durability(IRON_PICK, 1, 40), one(STONE, 1)]));
        assert!(!sack_holds(&[one(CARRYSACK, 1)]), "a sack cannot hold a sack");
        let mut named = one(IRON_PICK, 1).unwrap();
        named.mark = Some(boon::Mark { boon: boon::Boon::Cut, rank: 1 });
        assert!(!sack_holds(&[Some(named)]), "only plain stacks go in");
    }

    #[test]
    fn packed_stacks_keep_count_and_wear_and_leave_out_what_is_not_plain() {
        let mut book = Stack::new(BOOK, 1).unwrap();
        assert!(book.book.write_page(0, "Hello"));
        let slots = [Stack::new(STONE, 20), None, Stack::with_durability(IRON_PICK, 1, 33), Some(book)];
        let (packed, left) = Packed::pack(&slots);
        assert_eq!(left, vec![book], "the written book stays out");
        assert_eq!(packed.slots()[..4], [Stack::new(STONE, 20), None, Stack::with_durability(IRON_PICK, 1, 33), None]);
        let mut w = W(Vec::new());
        packed.write(&mut w);
        assert_eq!(Packed::read(&mut R::new(&w.0)), Ok(packed));
        for n in 0..w.0.len() {
            assert!(Packed::read(&mut R::new(&w.0[..n])).is_err());
        }
    }
}
