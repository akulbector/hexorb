//! Things that carry other things: the carrysack, whose panel opens from
//! the hand like a small container (`StoreKey::Sack`), and the haul crate,
//! which drops as one item holding its plain stacks and puts them back
//! when it is placed again (`craft::packed`).
use super::*;
use crate::craft::packed::{self, Packed, PACKED_SLOTS};
use crate::craft::{Stack, SLOTS};
use crate::net::{StoreKey, StoreOp};

/// The slots of the carrysack in pack slot `slot`, 0 if there is none.
pub(super) fn sack_slots(inv: &Inventory, slot: u8) -> usize {
    let at = slot as usize;
    if at < craft::INV_SLOTS && inv.slot(at).is_some_and(|s| s.item == craft::CARRYSACK) { PACKED_SLOTS } else { 0 }
}

/// What the carrysack in pack slot `slot` holds.
pub(super) fn sack_contents(inv: &Inventory, slot: u8) -> Vec<Option<Stack>> {
    inv.slot(slot as usize).map_or_else(Vec::new, |s| s.packed.slots())
}

/// Apply `op` between the pack and the carrysack in its slot `slot`. The
/// sack's own slot takes no part, and a stack moved in whole that would
/// overfill the sack goes in as far as it fits.
pub(super) fn sack_op(inv: &mut Inventory, slot: usize, op: StoreOp) -> bool {
    if sack_slots(inv, slot as u8) == 0 {
        return false;
    }
    let touches = match op {
        StoreOp::MoveOrSwap { from, to } | StoreOp::Split { from, to } => from as usize == slot || to as usize == slot,
        StoreOp::QuickMove { slot: s } => s as usize == slot,
    };
    if touches {
        return false;
    }
    let Some(sack) = inv.slot(slot) else { return false };
    let mut contents = sack.packed.slots();
    let mut next = inv.clone();
    // a quick move from the pack takes only what fits
    let mut rest = None;
    if let StoreOp::QuickMove { slot: from } = op
        && (from as usize) < SLOTS
        && let Some(st) = inv.slot(from as usize)
    {
        let fit = (packed::SACK_ROOM.saturating_sub(packed::load(&contents)) / packed::weight(st.item, 1)) as u16;
        if fit == 0 {
            return false;
        }
        if fit < st.count {
            let mut all = *next.slots();
            all[from as usize] = Some(Stack { count: fit, ..st });
            next.set_slots(all);
            rest = Some((from as usize, Stack { count: st.count - fit, ..st }));
        }
    }
    if !storage::apply_store_op(&mut next, &mut contents, op) || !packed::sack_holds(&contents) {
        return false;
    }
    let mut all = *next.slots();
    if let Some((from, left)) = rest {
        all[from] = Some(match all[from] {
            Some(moved) => Stack { count: moved.count + left.count, ..moved },
            None => left,
        });
    }
    all[slot] = Some(Stack { packed: Packed::pack(&contents).0, ..sack });
    inv.set_slots(all);
    true
}

/// What a broken haul crate drops: the crate with every plain stack in
/// `slots` inside it, then each stack that is not plain on its own.
pub(super) fn packed_crate(slots: &[Option<Stack>]) -> Vec<Stack> {
    let (packed, left) = Packed::pack(slots);
    let mut out: Vec<Stack> = Stack::new(craft::HAUL_CRATE, 1).map(|st| Stack { packed, ..st }).into_iter().collect();
    out.extend(left);
    out
}

impl Game {
    /// With a carrysack in hand, open its panel.
    pub(super) fn open_sack(&mut self) -> bool {
        if self.held() != craft::CARRYSACK {
            return false;
        }
        self.open_storage(StoreKey::Sack(self.hotbar as u8));
        true
    }
}

impl realm::Realm {
    /// A haul crate stack `st` was just placed at `cell`: put back what it held.
    pub(super) fn unpack_crate(&mut self, cell: Cell, st: Option<Stack>) {
        if let Some(st) = st.filter(|s| s.item == craft::HAUL_CRATE && !s.packed.is_empty())
            && self.world.get(cell.0, cell.1) == world::HAUL_CRATE
        {
            self.storage.ensure(cell, PACKED_SLOTS).slots = st.packed.slots();
        }
    }
}
