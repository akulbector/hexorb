//! Things a player fits to a creature: a name tag, a lead and a saddle.
use super::*;
use super::bond::Lead;
use crate::craft::{HOTBAR_SLOTS, Inventory, LEAD};
use crate::defs::items::Fitting;

/// A creature on a lead walks freely this close to the other end.
pub const LEAD_LENGTH: f32 = 6.;
/// A lead held by a player snaps, and is lost, past this length.
const LEAD_SNAP: f32 = 12.;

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

    /// Puts a lead on creature `i` for the player with `key`, or takes it
    /// off and gives it back. None when neither applies, so other uses may.
    pub(super) fn leash(&mut self, i: usize, inv: &mut Inventory, slot: usize, key: OwnerKey) -> Option<bool> {
        let m = &mut self.list[i];
        if m.state.kind.def().mount.is_some() && (inv.hotbar_item(slot) == crate::craft::GRAIN
            || matches!(inv.hotbar_item(slot).def().fitting, Some(Fitting::Bags | Fitting::Saddle))) {
            return None;
        }
        let lead = &mut m.state.bond.lead;
        match *lead {
            Lead::Loose if inv.hotbar_item(slot).def().fitting == Some(Fitting::Lead) && !m.state.kind.hostile() => {
                inv.take_from_slot(slot, 1);
                *lead = Lead::Held(key);
                Some(true)
            }
            Lead::Loose => None,
            Lead::Held(k) if k != key => Some(false),
            _ => {
                if !inv.can_add(LEAD, 1) {
                    return Some(false);
                }
                inv.add(LEAD, 1);
                *lead = Lead::Loose;
                Some(true)
            }
        }
    }

    pub(super) fn tend_mount(&mut self, i: usize, inv: &mut Inventory, slot: usize, key: OwnerKey) -> Option<bool> {
        use crate::craft::{BAGS, GRAIN, NOTHING, SADDLE};
        let m = &mut self.list[i];
        let def = m.state.kind.def();
        def.mount.as_ref()?;
        let bond = &mut m.state.bond;
        if bond.owner != Some(key) || m.state.ride.rider.is_some() { return Some(false); }
        let held = inv.hotbar_item(slot);
        if held == NOTHING {
            let (item, fitted) = if bond.pack { (BAGS, &mut bond.pack) } else { (SADDLE, &mut bond.saddle) };
            if !*fitted || !inv.can_add(item, 1) { return Some(false); }
            inv.add(item, 1);
            *fitted = false;
            return Some(true);
        }
        if held == GRAIN && m.state.health < def.health {
            m.state.health = (m.state.health + 5.).min(def.health);
            bond.cheer = super::companion::CHEER;
        } else {
            match held.def().fitting {
                Some(Fitting::Saddle) if !bond.saddle => bond.saddle = true,
                Some(Fitting::Bags) if !bond.pack => bond.pack = true,
                _ => return Some(false),
            }
        }
        inv.take_from_slot(slot, 1);
        Some(true)
    }

    /// Ties every creature that `player`, with `key`, leads to the fence
    /// post at (t, k) when the player stands by the post.
    pub fn tie(&mut self, w: &World, player: &Body, key: OwnerKey, (t, k): (u32, i32)) -> bool {
        let post = w.grid.center(t);
        if !w.get(t, k).def().rail || w.spec().blocks_between(post, player.dir) > 6. {
            return false;
        }
        let mut tied = false;
        for m in self.list.iter_mut().filter(|m| m.state.bond.lead == Lead::Held(key)) {
            if w.spec().blocks_between(m.body.dir, post) <= LEAD_SNAP {
                m.state.bond.lead = Lead::Post(t, k);
                tied = true;
            }
        }
        tied
    }

    /// Whether the player with `key` leads any creature.
    pub fn leads(&self, key: OwnerKey) -> bool {
        self.list.iter().any(|m| m.state.bond.lead == Lead::Held(key))
    }
}

impl Mob {
    /// How fast a creature on a lead walks back toward the other end when
    /// the lead is taut; None while it is slack, so the creature keeps its
    /// own behaviour. A held lead snaps when stretched too far, and a lead
    /// tied to a post comes loose when the post is gone.
    pub(super) fn leashed(&mut self, ctx: &StepCtx) -> Option<f32> {
        let spec = ctx.world.spec();
        let (to, snaps) = match self.state.bond.lead {
            Lead::Loose => return None,
            Lead::Held(key) => match ctx.keys.iter().take(ctx.players.len()).position(|&k| k == key) {
                Some(j) => (ctx.players[j].dir, true),
                None => (Vec3::ZERO, true),
            },
            Lead::Post(t, _) if !ctx.world.is_loaded(t) => return Some(0.),
            Lead::Post(t, k) if ctx.world.get(t, k).def().rail => (ctx.world.grid.center(t), false),
            Lead::Post(..) => (Vec3::ZERO, false),
        };
        let dist = if to == Vec3::ZERO { f32::MAX } else { spec.blocks_between(self.body.dir, to) };
        if dist == f32::MAX || (snaps && dist > LEAD_SNAP) {
            self.state.bond.lead = Lead::Loose;
            return None;
        }
        if dist <= LEAD_LENGTH {
            return None;
        }
        self.state.charge = 0.;
        self.state.heading = toward(self.body.dir, to);
        let speed = self.state.kind.def().speed;
        Some(if dist > LEAD_LENGTH + 2. { (speed * 3.).max(4.5) } else { speed * 1.8 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::companion::tests::{away, field};
    use crate::craft;

    #[test]
    fn a_lead_pulls_ties_to_a_post_comes_off_and_snaps() {
        let (mut w, dir) = field();
        let mut mobs = Mobs::new(8);
        let i = mobs.spawn(&w, Kind::Cow, dir, 51.01);
        let mut inv = Inventory::new();
        inv.add(craft::LEAD, 1);
        assert_eq!(mobs.leash(i, &mut inv, 0, 7), Some(true));
        assert_eq!((mobs.list[i].state.bond.lead, inv.count(craft::LEAD)), (Lead::Held(7), 0));
        assert!(mobs.list[i].state.bond.keeps(), "a creature on a lead stays");
        mobs.keys[0] = 7;
        let owner = Body::new(&w, away(&w, dir, 10.), 51.01, 0.3, 1.8);
        for _ in 0..300 {
            mobs.update_safe(&w, &[&owner], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        let gap = w.spec().blocks_between(mobs.list[0].body.dir, owner.dir);
        assert!(gap <= LEAD_LENGTH + 0.5, "the lead pulled it along, {gap} blocks away");

        let t = w.grid.locate(away(&w, dir, 13.));
        w.set_edit(t, 51, crate::world::FENCE);
        assert!(!mobs.tie(&w, &owner, 9, (t, 51)), "only the player holding the lead ties it");
        assert!(!mobs.tie(&w, &Body::new(&w, dir, 51.01, 0.3, 1.8), 7, (t, 51)), "the player stands by the post");
        assert!(mobs.tie(&w, &owner, 7, (t, 51)));
        let far = Body::new(&w, away(&w, dir, 40.), 51.01, 0.3, 1.8);
        for _ in 0..300 {
            mobs.update_safe(&w, &[&far], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        assert!(w.spec().blocks_between(mobs.list[0].body.dir, w.grid.center(t)) <= LEAD_LENGTH + 0.5, "it stays by the post");
        assert_eq!(mobs.leash(0, &mut inv, 0, 9), Some(true), "anyone may untie it from a post");
        assert_eq!((mobs.list[0].state.bond.lead, inv.count(craft::LEAD)), (Lead::Loose, 1));

        assert_eq!(mobs.leash(0, &mut inv, 0, 7), Some(true));
        let gone = Body::new(&w, away(&w, dir, 45.), 51.01, 0.3, 1.8);
        mobs.update_safe(&w, &[&gone], &[], dir, &Spawning::OFF, 1. / 60.);
        assert_eq!(mobs.list[0].state.bond.lead, Lead::Loose, "a lead stretched too far snaps");
        let k = mobs.spawn(&w, Kind::Gloomstalker, dir, 51.01);
        assert_eq!(mobs.leash(k, &mut inv, 0, 7), None, "a hostile creature takes no lead");
    }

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
