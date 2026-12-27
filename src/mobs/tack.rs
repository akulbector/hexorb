//! Things a player fits to a creature: a name tag for now.
use super::*;
use crate::craft::{HOTBAR_SLOTS, Inventory};
use crate::defs::items::Fitting;

impl Mobs {
    /// The index of creature `id` if `player` is close enough to use
    /// something on it.
    pub(super) fn in_reach(&self, w: &World, player: &Body, id: u32) -> Option<usize> {
        let i = self.index_of(id)?;
        let b = &self.list[i].body;
        (w.spec().blocks_between(b.dir, player.dir) <= 5. && (b.y - player.y).abs() <= 4.).then_some(i)
    }

    /// Names creature `id` with the name tag in hotbar `slot`, using the tag up.
    pub fn name(&mut self, w: &World, inv: &mut Inventory, slot: usize, player: &Body, id: u32, name: Name) -> bool {
        if slot >= HOTBAR_SLOTS || inv.hotbar_item(slot).def().fitting != Some(Fitting::NameTag) {
            return false;
        }
        let Some(i) = self.in_reach(w, player, id) else { return false };
        self.list[i].state.bond.name = name;
        inv.take_from_slot(slot, 1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::companion::tests::{away, field};
    use crate::craft;

    #[test]
    fn a_name_tag_names_a_creature_in_reach_and_a_named_creature_stays() {
        let (w, dir) = field();
        let mut mobs = Mobs::new(4);
        let i = mobs.spawn(&w, Kind::Cow, dir, 51.01);
        let id = mobs.list[i].id;
        let pip = Name::new("Pip").unwrap();
        let mut inv = Inventory::new();
        let near = Body::new(&w, away(&w, dir, 2.), 51.01, 0.3, 1.8);
        assert!(!mobs.name(&w, &mut inv, 0, &near, id, pip), "an empty hand names nothing");
        inv.add(craft::NAME_TAG, 2);
        let far = Body::new(&w, away(&w, dir, 9.), 51.01, 0.3, 1.8);
        assert!(!mobs.name(&w, &mut inv, 0, &far, id, pip), "out of reach");
        assert!(mobs.name(&w, &mut inv, 0, &near, id, pip));
        assert_eq!((mobs.list[i].state.bond.name.as_str(), inv.count(craft::NAME_TAG)), ("Pip", 1));
        let plain = mobs.spawn(&w, Kind::Cow, away(&w, dir, 1.), 51.01);
        let plain = mobs.list[plain].id;
        let gone = Body::new(&w, away(&w, dir, -DESPAWN_DIST - 20.), 51.01, 0.3, 1.8);
        for _ in 0..30 {
            mobs.update_safe(&w, &[&gone], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        assert!(mobs.index_of(plain).is_none(), "an unnamed one does");
        assert!(mobs.index_of(id).is_some(), "a named creature never despawns");
    }
}
