//! Kinchests: every kinchest in a realm with the same three dye marks
//! opens the same store.
//!
//! A dye used on a kinchest adds a mark and pushes the oldest one off, so
//! the code is the last three dyes used. The first player to open a chest
//! with a code owns that code, and only the owner can open chests with it.
//! A name tag used by the owner on one of them shares the code with every
//! player; another name tag makes it private again. The stores are saved
//! with the realm's other storage.

use super::*;
use crate::craft::Stack;
use crate::defs::blocks::{is_kinchest, kin_block, kin_code, kin_dyed, kin_marks, KIN_SLOTS, MARK_VALUES};
use crate::net::{R, W};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KinBox {
    pub owner: mobs::OwnerKey,
    pub shared: bool,
    pub slots: Vec<Option<Stack>>,
}

/// The kinchest stores of one realm by code.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Kin {
    boxes: BTreeMap<u8, KinBox>,
}

/// What a click on a kinchest did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kined {
    Dyed,
    Shared,
    Private,
    NotYours,
}

impl Kined {
    /// The short message for the player, if any.
    pub fn message(self) -> Option<&'static str> {
        match self {
            Kined::Dyed => None,
            Kined::Shared => Some("Shared"),
            Kined::Private => Some("Private"),
            Kined::NotYours => Some("Not your chest"),
        }
    }
}

/// The code of the kinchest at `cell`, if it is one with all marks dyed.
pub(super) fn code_at(w: &World, (t, k): Cell) -> Option<u8> {
    if !w.grid.is_tile(t) || !w.is_loaded(t) || !(0..w.spec().layers).contains(&k) {
        return None;
    }
    let v = w.voxel(t, k);
    kin_marks(v.block(), v.state()).and_then(kin_code)
}

/// The mark value a dye item gives, 1 to 6.
fn mark_of(item: craft::Item) -> Option<u8> {
    if item == craft::INK {
        return Some(MARK_VALUES - 1);
    }
    item.def().dye.filter(|d| (1..MARK_VALUES - 1).contains(d))
}

impl Kin {
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    /// True if player `who` may open code `code`. An unowned code becomes
    /// theirs.
    pub fn open_for(&mut self, code: u8, who: mobs::OwnerKey) -> bool {
        let b = self.boxes.entry(code).or_insert_with(|| KinBox { owner: who, shared: false, slots: vec![None; KIN_SLOTS as usize] });
        b.owner == who || b.shared
    }

    pub fn slots(&self, code: u8) -> Vec<Option<Stack>> {
        self.boxes.get(&code).map_or_else(|| vec![None; KIN_SLOTS as usize], |b| b.slots.clone())
    }

    /// The slots of code `code`, which must have been opened.
    pub fn slots_mut(&mut self, code: u8) -> Option<&mut Vec<Option<Stack>>> {
        self.boxes.get_mut(&code).map(|b| &mut b.slots)
    }

    pub fn write(&self, w: &mut W) {
        w.u16(self.boxes.len() as u16);
        for (&code, b) in &self.boxes {
            w.u8(code);
            w.u64(b.owner);
            w.u8(u8::from(b.shared));
            let filled: Vec<(u8, Stack)> = b.slots.iter().enumerate().filter_map(|(i, s)| s.map(|st| (i as u8, st))).collect();
            w.u8(filled.len() as u8);
            for (i, st) in filled {
                w.u8(i);
                st.write(w);
            }
        }
    }

    pub fn read(r: &mut R) -> Result<Kin, String> {
        let mut out = Kin::default();
        for _ in 0..r.u16()? {
            let code = r.u8()?;
            let owner = r.u64()?;
            let shared = r.u8()? != 0;
            let mut slots = vec![None; KIN_SLOTS as usize];
            for _ in 0..r.u8()? {
                let i = r.u8()? as usize;
                let st = Stack::read(r)?;
                *slots.get_mut(i).ok_or("Kinchest slot out of range")? = st;
            }
            if u16::from(code) < u16::from(MARK_VALUES - 1).pow(3) {
                out.boxes.insert(code, KinBox { owner, shared, slots });
            }
        }
        Ok(out)
    }
}

impl realm::Realm {
    /// Use hotbar `slot` of `inv` on the kinchest at `at` for player `who`
    /// at `body`: a dye adds a mark and a name tag shares or unshares the
    /// code. None if the click is not for a kinchest.
    pub(super) fn use_kinchest(&mut self, creative: bool, inv: &mut Inventory, slot: usize, body: &player::Body, at: Cell, who: mobs::OwnerKey) -> Option<Kined> {
        let held = inv.hotbar_item(slot);
        let v = self.world.voxel(at.0, at.1);
        let marks = kin_marks(v.block(), v.state())?;
        if slot >= craft::HOTBAR_SLOTS || !storage::in_reach(&self.world, body, at, 7.5) {
            return None;
        }
        if let Some(mark) = mark_of(held) {
            let (b, state) = kin_block(kin_dyed(marks, mark));
            if !creative && inv.take_from_slot(slot, 1).is_none() {
                return None;
            }
            self.world.set_edit(at.0, at.1, world::Voxel::new(b, state));
            return Some(Kined::Dyed);
        }
        if held != craft::NAME_TAG {
            return None;
        }
        let code = kin_code(marks)?;
        if !self.storage.kin.open_for(code, who) {
            return Some(Kined::NotYours);
        }
        let b = self.storage.kin.boxes.get_mut(&code)?;
        if b.owner != who {
            return Some(Kined::NotYours);
        }
        b.shared = !b.shared;
        Some(if b.shared { Kined::Shared } else { Kined::Private })
    }
}

impl Game {
    /// The right button on a kinchest with a dye or name tag. True if the
    /// click went to it.
    pub(super) fn use_kinchest(&mut self) -> bool {
        let Some((at, _)) = self.target else { return false };
        let held = self.held();
        if !is_kinchest(self.realm.world.get(at.0, at.1)) || (mark_of(held).is_none() && held != craft::NAME_TAG) {
            return false;
        }
        if self.role.is_guest() {
            let cell = self.realm.world.cell_index(at.0, at.1);
            self.send_inv_action(crate::net::InvAction::Use { slot: self.hotbar as u8, cell });
            return true;
        }
        match self.realm.use_kinchest(self.creative, &mut self.inv, self.hotbar, &self.player.body, at, mobs::owner_key("")) {
            Some(Kined::Dyed) => {
                self.audio.play(Sfx::Place);
                self.close_store(at.into());
            }
            Some(Kined::NotYours) => self.say_failed("Not your chest"),
            Some(done) => self.say(done.message().unwrap_or_default()),
            None => {}
        }
        true
    }
}

#[cfg(test)]
#[path = "kinchest_tests.rs"]
mod tests;
