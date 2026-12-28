//! What ties a creature to the players: who tamed it, whether it sits,
//! the colour of its collar, the name on its tag, what holds its lead and,
//! for a mount, its temper and gait. Every creature carries a `Bond`; a
//! wild one has the default. It is saved with the creature and sent to LAN
//! guests in snapshots, after the livestock timers (`Herd`).
use crate::net::{R, W};

/// The longest name a tag holds, in printable ASCII characters, the same
/// as one line of a sign.
pub const NAME_MAX: usize = 12;
const FORMAT: u8 = 1;

/// Stands for a player in a bond: a hash of the name the player is saved
/// under, lower case, with "" for the player of this computer.
pub type OwnerKey = u64;

pub fn owner_key(name: &str) -> OwnerKey {
    name.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lead {
    #[default]
    Loose,
    /// held by this player
    Held(OwnerKey),
    /// tied to the fence post in this cell
    Post(u32, i32),
}

/// A short typed name of at most `N` printable ASCII characters, kept
/// inline so a bond or an item stack stays `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label<const N: usize> {
    len: u8,
    bytes: [u8; N],
}

/// A name from a name tag.
pub type Name = Label<NAME_MAX>;

impl<const N: usize> Default for Label<N> {
    fn default() -> Self {
        Label { len: 0, bytes: [0; N] }
    }
}

impl<const N: usize> Label<N> {
    /// The name, or None if `text` is empty, too long or not printable ASCII.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text.len() > N || !text.bytes().all(|c| (32..127).contains(&c)) {
            return None;
        }
        let mut bytes = [0; N];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(Label { len: text.len() as u8, bytes })
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bond {
    pub owner: Option<OwnerKey>,
    pub sitting: bool,
    /// dye colour of the collar, an index into `MARKER_COLORS`
    pub collar: u8,
    pub name: Name,
    pub lead: Lead,
    /// seconds left of the sign shown after a feeding: positive when the
    /// creature grew tame or was healed, negative when it refused
    pub cheer: f32,
    /// how many more times a mount throws its rider before it is tame
    pub temper: u8,
    /// how this one animal differs from others of its kind, 0 to 255
    pub gait: u8,
    pub saddle: bool,
    pub pack: bool,
}

impl Bond {
    /// Whether the creature stays when every player is far away.
    pub fn keeps(&self) -> bool {
        self.owner.is_some() || !self.name.is_empty() || self.lead != Lead::Loose
    }

    pub fn write(&self, w: &mut W) {
        w.u8(FORMAT);
        w.u8(self.owner.is_some() as u8 | (self.sitting as u8) << 1 | (self.saddle as u8) << 2 | (self.pack as u8) << 3);
        w.u64(self.owner.unwrap_or(0));
        for b in [self.collar, self.temper, self.gait, self.name.len] {
            w.u8(b);
        }
        w.0.extend_from_slice(&self.name.bytes[..self.name.len as usize]);
        match self.lead {
            Lead::Loose => w.u8(0),
            Lead::Held(key) => {
                w.u8(1);
                w.u64(key);
            }
            Lead::Post(t, k) => {
                w.u8(2);
                w.u32(t);
                w.u32(k as u32);
            }
        }
        w.f32(self.cheer);
    }

    #[cfg(test)]
    pub fn read(r: &mut R) -> Result<Bond, String> {
        let bond = Self::read_prefix(r)?;
        if !r.done() { return Err("Extra bond bytes".into()); }
        Ok(bond)
    }

    pub fn read_prefix(r: &mut R) -> Result<Bond, String> {
        if r.u8()? != FORMAT {
            return Err("Unknown bond format".into());
        }
        let flags = r.u8()?;
        let owner = r.u64()?;
        let (collar, temper, gait, len) = (r.u8()?, r.u8()?, r.u8()?, r.u8()? as usize);
        if flags > 15 || collar >= 6 || len > NAME_MAX {
            return Err("Invalid bond".into());
        }
        let mut text = String::new();
        for _ in 0..len {
            text.push(r.u8()? as char);
        }
        let name = if len == 0 { Name::default() } else { Name::new(&text).filter(|n| n.as_str() == text).ok_or("Invalid name")? };
        let lead = match r.u8()? {
            0 => Lead::Loose,
            1 => Lead::Held(r.u64()?),
            2 => Lead::Post(r.u32()?, r.u32()? as i32),
            _ => return Err("Invalid lead".into()),
        };
        let cheer = r.f32()?;
        if !cheer.is_finite() || cheer.abs() > 10. {
            return Err("Invalid bond".into());
        }
        let has = |bit: u8| flags & bit != 0;
        Ok(Bond { owner: has(1).then_some(owner), sitting: has(2), collar, name, lead, cheer, temper, gait, saddle: has(4), pack: has(8) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bond_reads_back_and_refuses_bad_input() {
        let bond = Bond {
            owner: Some(owner_key("Ana")),
            sitting: true,
            collar: 3,
            name: Name::new("Biscuit").unwrap(),
            lead: Lead::Post(4021, 77),
            cheer: -1.5,
            temper: 4,
            gait: 200,
            saddle: true,
            pack: false,
        };
        let mut w = W::default();
        bond.write(&mut w);
        assert_eq!(Bond::read(&mut R::new(&w.0)), Ok(bond));
        for cut in 0..w.0.len() {
            assert!(Bond::read(&mut R::new(&w.0[..cut])).is_err(), "cut at {cut}");
        }
        let mut long = w.0.clone();
        long.push(0);
        assert!(Bond::read(&mut R::new(&long)).is_err(), "bytes left over");
        let mut bad = w.0.clone();
        bad[10] = 6;
        assert!(Bond::read(&mut R::new(&bad)).is_err(), "no such collar colour");
        let mut bad = w.0.clone();
        bad[14] = 7;
        assert!(Bond::read(&mut R::new(&bad)).is_err(), "a control character in the name");
        let mut w = W::default();
        Bond::default().write(&mut w);
        assert_eq!(Bond::read(&mut R::new(&w.0)), Ok(Bond::default()));
    }

    #[test]
    fn names_are_short_printable_and_owners_ignore_case() {
        assert_eq!(Name::new("  Rex ").unwrap().as_str(), "Rex");
        assert!(Name::new("").is_none() && Name::new("   ").is_none());
        assert!(Name::new("Thirteen char").is_none());
        assert!(Name::new("Tab\there").is_none());
        assert_eq!(owner_key("Ana"), owner_key("ana"));
        assert_ne!(owner_key("Ana"), owner_key(""));
    }

    #[test]
    fn only_wild_unnamed_loose_creatures_wander_off() {
        assert!(!Bond::default().keeps());
        assert!(Bond { owner: Some(1), ..Default::default() }.keeps());
        assert!(Bond { name: Name::new("Pip").unwrap(), ..Default::default() }.keeps());
        assert!(Bond { lead: Lead::Held(2), ..Default::default() }.keeps());
    }
}
