//! Each piece of gear carries at most one mark. The high bit of the
//! stored count flags an extra byte. Old stacks keep their six bytes.
use super::*;
use crate::net::{R,W};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Boon { Cut, Vein, Edge, Push, Tempo, Shell, Air, Mend }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark { pub boon: Boon, pub rank: u8 }

impl Boon {
    fn fits(self, item: Item) -> bool {
        let d = item.def();
        if d.durability == 0 || d.max_stack != 1 { return false; }
        match self {
            Self::Cut | Self::Vein => d.tool.is_some() && !item.is_sword(),
            Self::Edge | Self::Push | Self::Tempo => item.is_sword(),
            Self::Shell | Self::Air => d.wear.is_some(),
            Self::Mend => true,
        }
    }
}

impl Stack {
    pub fn write(self, w: &mut W) {
        w.u16(self.item.0);
        w.u16(self.count | if self.mark.is_some() { 0x8000 } else { 0 });
        w.u16(self.durability);
        if let Some(m) = self.mark { w.u8((m.boon as u8)*4 + m.rank); }
    }

    pub fn read(r: &mut R) -> Result<Option<Self>,String> {
        use Boon::*;
        let (id,count,dur) = (r.u16()?,r.u16()?,r.u16()?);
        let mut stack = Item::known(id).and_then(|i| Self::with_durability(i,count & 0x7fff,dur));
        if count & 0x8000 != 0 {
            let code = r.u8()?;
            let rank = code % 4;
            let st = stack.as_mut().ok_or("Missing gear")?;
            let boon = *[Cut,Vein,Edge,Push,Tempo,Shell,Air,Mend].get((code/4) as usize).ok_or("Unknown boon")?;
            if count != 0x8001 || rank == 0 || !boon.fits(st.item) { return Err("Invalid boon".into()); }
            st.mark = Some(Mark { boon,rank });
        }
        Ok(stack)
    }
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
        let msg = Msg::StoreContents{cell:5, slots:vec![Some(st)]};
        let mut bytes = msg.encode();
        assert!(matches!(Msg::decode(&bytes[4..]),Ok(Msg::StoreContents{slots,..}) if slots == [Some(st)]));
        *bytes.last_mut().unwrap() = 255;
        assert!(Msg::decode(&bytes[4..]).is_err());
        assert!(Msg::decode(&bytes[4..bytes.len()-1]).is_err());
    }
}
