//! Each piece of gear carries at most one mark. The top five bits of the
//! stored count flag a boon byte, a chart id, book text, a typed name and
//! packed contents. Old stacks keep their six bytes.
use super::*;
use crate::net::{R,W};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Boon { Cut, Vein, Edge, Push, Tempo, Shell, Air, Mend, Brace, Draw, Forked, Skewer, Recall, Stormcall }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark { pub boon: Boon, pub rank: u8 }

impl Boon {
    pub(super) fn fits(self, item: Item) -> bool {
        let d = item.def();
        if d.durability == 0 || d.max_stack != 1 { return false; }
        match self {
            Self::Vein => d.tool.is_some_and(|t| t.class == crate::defs::ToolClass::Pick),
            Self::Cut => d.tool.is_some() && !item.is_sword(),
            Self::Edge | Self::Push | Self::Tempo => item.is_sword(),
            Self::Shell | Self::Air => d.wear.is_some(),
            Self::Brace => d.shield,
            Self::Draw => d.bow,
            Self::Forked | Self::Skewer => item == CRANK_BOW,
            Self::Recall | Self::Stormcall => item == TIDE_SPEAR,
            Self::Mend => true,
        }
    }
}

impl Stack {
    pub fn write(self, w: &mut W) {
        w.u16(self.item.0);
        let flags = if self.book != book::Book::BLANK { 0x2000 } else { 0 }
            | if self.mark.is_some() { 0x8000 } else { 0 }
            | if self.map_id != 0 && self.item.def().map_scale.is_some() { 0x4000 } else { 0 }
            | if self.name.is_empty() { 0 } else { 0x1000 }
            | if self.packed.is_empty() { 0 } else { 0x0800 }
            | if self.charge != 0 && self.item == CRANK_BOW { 0x0400 } else { 0 };
        w.u16(self.count | flags);
        w.u16(self.durability);
        if let Some(m) = self.mark {
            w.u8((m.boon as u8) * 4 + m.rank);
        }
        if flags & 0x4000 != 0 {
            w.u16(self.map_id);
        }
        if flags & 0x2000 != 0 { self.book.write(w); }
        if flags & 0x1000 != 0 { w.str(self.name.as_str()); }
        if flags & 0x0800 != 0 { self.packed.write(w); }
        if flags & 0x0400 != 0 { w.u8(self.charge); }
    }

    pub fn read(r: &mut R) -> Result<Option<Self>, String> {
        use Boon::*;
        let (id, count, dur) = (r.u16()?, r.u16()?, r.u16()?);
        let raw_count = count & 0x03ff;
        let mut stack = Item::known(id).and_then(|i| Self::with_durability(i, raw_count, dur));
        if count & 0x8000 != 0 {
            let code = r.u8()?;
            let rank = code % 4;
            let st = stack.as_mut().ok_or("Missing gear")?;
            let boon = *[Cut, Vein, Edge, Push, Tempo, Shell, Air, Mend, Brace, Draw, Forked, Skewer, Recall, Stormcall]
                .get((code / 4) as usize)
                .ok_or("Unknown boon")?;
            if raw_count != 1 || rank == 0 || !boon.fits(st.item) {
                return Err("Invalid boon".into());
            }
            st.mark = Some(Mark { boon, rank });
        }
        if count & 0x4000 != 0 {
            let map_id = r.u16()?;
            let st = stack.as_mut().ok_or("Missing chart")?;
            if raw_count != 1 || map_id == 0 || st.item.def().map_scale.is_none() {
                return Err("Invalid chart".into());
            }
            st.map_id = map_id;
        }
        if count & 0x2000 != 0 {
            let st = stack.as_mut().ok_or("Missing book")?;
            if raw_count != 1 || st.item != BOOK { return Err("Invalid book stack".into()); }
            st.book = book::Book::read(r)?;
        }
        if count & 0x1000 != 0 {
            let st = stack.as_mut().ok_or("Missing named item")?;
            let text = r.ascii(mend::ITEM_NAME_MAX)?;
            let name = mend::ItemName::new(text).filter(|n| n.as_str() == text);
            if raw_count != 1 || !mend::nameable(st.item) { return Err("Invalid named stack".into()); }
            st.name = name.ok_or("Invalid item name")?;
        }
        if count & 0x0800 != 0 {
            let st = stack.as_mut().ok_or("Missing packed item")?;
            st.packed = packed::Packed::read(r)?;
            let holds = match st.item {
                CARRYSACK => packed::sack_holds(&st.packed.slots()),
                HAUL_CRATE => true,
                _ => false,
            };
            if raw_count != 1 || !holds { return Err("Invalid packed stack".into()); }
        }
        if count & 0x0400 != 0 {
            let charge = r.u8()?;
            let st = stack.as_mut().ok_or("Missing charged weapon")?;
            let valid = charge > 0
                && crate::defs::shots::Shot::from_u8(charge - 1).is_some_and(|s| s.def().arrow.is_some());
            if raw_count != 1 || st.item != CRANK_BOW || !valid {
                return Err("Invalid weapon charge".into());
            }
            st.charge = charge;
        }
        Ok(stack)
    }
}

pub fn ore(b: Block) -> bool {
    crate::defs::ores::ORES.iter().any(|o| o.block == b)
        || matches!(b, crate::world::SEAM_ORE | crate::world::HEARTSTONE_ORE)
}

impl Inventory {
    pub fn rank(&self, slot: usize, boon: Boon) -> f32 {
        self.slot(slot).and_then(|s| s.mark).filter(|m| m.boon == boon).map_or(0.,|m| m.rank as f32)
    }
    pub fn worn_rank(&self, boon: Boon) -> f32 {
        (INV_SLOTS..OFF_HAND).map(|i| self.rank(i,boon)).sum()
    }
    pub fn air_time(&self, dt: f32) -> f32 {
        let gear: f32 = self.worn().iter().filter_map(|i| i.def().wear).map(|w| w.breath).sum();
        dt / (1. + gear + self.worn_rank(Boon::Air) * 0.25)
    }
    pub fn cooldown(&self, slot: usize) -> f32 {
        self.hotbar_item(slot).def().attack_cooldown / (1.+self.rank(slot,Boon::Tempo)*0.16)
    }
    pub fn dig_seconds(&self, slot: usize, b: Block) -> f32 {
        dig_time(b,self.hotbar_item(slot)) / (1.+self.rank(slot,Boon::Cut)*0.28)
    }
    pub fn extra_ore(&self, slot: usize, b: Block) -> u8 {
        if ore(b) { self.rank(slot,Boon::Vein) as u8 } else { 0 }
    }
    pub fn mend(&mut self, points: u32) -> bool {
        for st in self.slots.iter_mut().flatten() {
            if let Some(Mark{boon:Boon::Mend,rank}) = st.mark && st.durability < st.max_durability() {
                let gain = (points.min(24) as u16 * u16::from(rank)).div_ceil(3);
                st.durability = (st.durability + gain).min(st.max_durability());
                return true;
            }
        }
        false
    }
}

impl Mark {
    pub fn label(self) -> String { format!("{:?} {}",self.boon,self.rank) }
    pub fn cost(self) -> u32 { 1 + u32::from(self.rank) }
}

pub fn offers(seed: u64, item: Item) -> impl Iterator<Item=Mark> {
    use Boon::*;
    let mut pool = [Cut,Vein,Edge,Push,Tempo,Shell,Air,Mend,Brace,Draw,Forked,Skewer,Recall,Stormcall];
    let mut hash = seed ^ u64::from(item.0).wrapping_mul(0x9e3779b97f4a7c15);
    let n = pool.len();
    pool.rotate_left(hash as usize % n);
    pool.into_iter().filter(move |b| b.fits(item)).take(3).map(move |boon| {
        hash = hash.wrapping_mul(6364136223846793005).wrapping_add(1);
        Mark { boon, rank: 1+((hash >> 32)%3) as u8 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Msg;

    #[test]
    fn marked_tools_stay_separate_in_packs_and_on_the_wire() {
        let mut st = Stack::with_durability(IRON_PICK,1,75).unwrap();
        let mut inv = Inventory::new();
        inv.add_stack(st);
        st.mark = Some(Mark{boon:Boon::Cut,rank:2});
        inv.add_stack(st);
        assert_eq!(inv.slot(1),Some(st));
        let msg = Msg::Inventory{ slots:Box::new(*inv.slots()) };
        assert!(matches!(Msg::decode(&msg.encode()[4..]), Ok(Msg::Inventory{slots}) if *slots == *inv.slots()));
        let msg = Msg::StoreContents{cell:crate::net::StoreKey::Creature(5), slots:vec![Some(st)]};
        let mut bytes = msg.encode();
        assert!(matches!(Msg::decode(&bytes[4..]),Ok(Msg::StoreContents{slots,..}) if slots == [Some(st)]));
        *bytes.last_mut().unwrap() = 255;
        assert!(Msg::decode(&bytes[4..]).is_err());
        assert!(Msg::decode(&bytes[4..bytes.len()-1]).is_err());
    }
}
