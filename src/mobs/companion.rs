//! Tame creatures. A creature with a `Taming` row grows tame when its
//! food is fed to it, by chance each time. Once tame it follows its owner,
//! sits or stands when the owner right-clicks it, comes to the owner when
//! left far behind, heals when fed, and does its `Duty`: a guard fights
//! the owner's foe, a warden keeps one kind of hostile creature away.
use super::*;
use crate::craft::{Inventory, NOTHING};
use crate::defs::creatures::Duty;

/// A companion closer than this to its owner stops following.
const NEAR: f32 = 2.6;
/// A companion farther than this from its owner comes to the owner.
const FAR_BEHIND: f32 = 20.;
/// A guard gives up on a foe farther than this.
const GUARD_RANGE: f32 = 18.;
/// Creatures a warden keeps away stay at least this far from it.
const WARD_RANGE: f32 = 9.;
/// Seconds the sign after a feeding lasts.
pub(super) const CHEER: f32 = 1.6;
/// Health a feeding gives back to a tame creature.
const MEAL: f32 = 6.;

/// Where a foe of a player is, for that player's guards.
pub(super) struct Foe {
    owner: OwnerKey,
    id: u32,
    dir: Vec3,
    y: f32,
}

/// Where the companions and foes are this step, gathered once before the
/// creatures move so no creature searches the others.
#[derive(Default)]
pub(super) struct Gathered {
    pub foes: Vec<Foe>,
    pub wards: Vec<(Kind, Vec3)>,
    pub hostiles: Vec<(u32, Vec3, f32)>,
    pub constructs: Vec<(u32, Vec3, f32)>,
}

impl Mobs {
    /// Remember `id` as a foe of the player with `key`: the creature they
    /// struck or that struck them. Their own companions are never foes.
    pub fn mark_foe(&mut self, key: OwnerKey, id: u32) {
        if self.list.iter().any(|m| m.id == id && m.state.bond.owner == Some(key)) {
            return;
        }
        self.foes.retain(|f| f.0 != key);
        if self.foes.len() < crate::net::MAX_PLAYERS {
            self.foes.push((key, id));
        }
    }

    /// Takes out the creatures that go with the player with `key` through
    /// the well at `well`: their companions that are near and not sitting,
    /// and the creatures they lead.
    pub fn take_followers(&mut self, w: &World, key: OwnerKey, well: Vec3) -> Vec<Mob> {
        let goes = |m: &Mob| {
            let b = &m.state.bond;
            ((b.owner == Some(key) && !b.sitting) || b.lead == super::Lead::Held(key))
                && w.spec().blocks_between(m.body.dir, well) < FAR_BEHIND + 4.
        };
        let (going, staying) = std::mem::take(&mut self.list).into_iter().partition(goes);
        self.list = staying;
        going
    }

    /// Puts creatures brought through a well at the arrival, `at` and `y`,
    /// each with a new id in this realm.
    pub fn bring(&mut self, w: &World, going: Vec<Mob>, at: Vec3, y: f32) {
        for mut m in going {
            m.id = self.next_id;
            self.next_id += 1;
            m.body = Body::new(w, at, y, m.body.half_w, m.body.height);
            m.state.waypoint = None;
            self.list.push(m);
        }
    }

    pub(super) fn gather(&mut self, out: &mut Gathered) {
        out.foes.clear();
        out.wards.clear();
        out.hostiles.clear();
        out.constructs.clear();
        self.foes.retain(|&(_, id)| self.list.iter().any(|m| m.id == id));
        for &(owner, id) in &self.foes {
            if let Some(m) = self.list.iter().find(|m| m.id == id) {
                out.foes.push(Foe { owner, id, dir: m.body.dir, y: m.body.y });
            }
        }
        let mut any_construct = false;
        for m in &self.list {
            if m.state.bond.owner.is_some()
                && let Some(Duty::Ward(kind)) = m.state.kind.def().tame.as_ref().map(|t| t.duty)
            {
                out.wards.push((kind, m.body.dir));
            }
            if m.state.kind.def().behaviour == Behaviour::Construct {
                any_construct = true;
                out.constructs.push((m.id, m.body.dir, m.body.y));
            }
        }
        if any_construct {
            for m in &self.list {
                if m.state.kind.hostile() || m.state.kind.raider() {
                    out.hostiles.push((m.id, m.body.dir, m.body.y));
                }
            }
        }
    }

    /// Feed, dye or seat creature `i` for the player with `key`. Returns
    /// None when the creature cannot be tamed, so other uses may apply.
    pub(super) fn befriend(&mut self, i: usize, inv: &mut Inventory, slot: usize, key: OwnerKey) -> Option<bool> {
        let roll = self.rand();
        let m = &mut self.list[i];
        let taming = m.state.kind.def().tame.as_ref()?;
        let held = inv.hotbar_item(slot);
        let bond = &mut m.state.bond;
        match bond.owner {
            None if held == taming.food => {
                inv.take_from_slot(slot, 1);
                if roll < taming.odds {
                    bond.owner = Some(key);
                    bond.cheer = CHEER;
                    m.state.health = m.state.kind.def().health;
                } else {
                    bond.cheer = -CHEER;
                }
                Some(true)
            }
            Some(owner) if owner == key => {
                let full = m.state.kind.def().health;
                if held == taming.food && m.state.health < full {
                    inv.take_from_slot(slot, 1);
                    m.state.health = (m.state.health + MEAL).min(full);
                    bond.cheer = CHEER;
                } else if let Some(dye) = held.def().dye.filter(|&d| d != bond.collar) {
                    inv.take_from_slot(slot, 1);
                    bond.collar = dye;
                } else if held == NOTHING || held.def().places.is_some() || held == taming.food {
                    bond.sitting = !bond.sitting;
                } else {
                    return Some(false);
                }
                Some(true)
            }
            _ => Some(false),
        }
    }
}

impl Mob {
    /// How fast a tame creature moves this step, where it heads, and what
    /// it bites; None for a wild one, which keeps its own behaviour.
    pub(super) fn companion(&mut self, ctx: &StepCtx, bites: &mut Vec<(u32, Blow)>) -> Option<f32> {
        let cheer = self.state.bond.cheer;
        self.state.bond.cheer = (cheer.abs() - ctx.dt).max(0.) * cheer.signum();
        let owner = self.state.bond.owner?;
        let taming = self.state.kind.def().tame.as_ref()?;
        self.state.charge = 0.;
        if self.state.bond.sitting {
            return Some(0.);
        }
        let spec = ctx.world.spec();
        let Some(j) = ctx.keys.iter().take(ctx.players.len()).position(|&k| k == owner) else {
            return Some(0.);
        };
        let them = ctx.players[j];
        if taming.duty == Duty::Guard
            && let Some(foe) = ctx.gathered.foes.iter().find(|f| f.owner == owner && f.id != self.id)
            && spec.blocks_between(foe.dir, them.dir) < GUARD_RANGE
        {
            return Some(self.fight(foe, spec, bites));
        }
        let dist = spec.blocks_between(self.body.dir, them.dir);
        if dist > FAR_BEHIND && them.on_ground && !them.swimming() {
            self.come_to(ctx.world, them);
            return Some(0.);
        }
        self.state.heading = toward(self.body.dir, them.dir);
        Some(if dist > NEAR { self.state.kind.def().speed * 1.8 } else { 0. })
    }

    fn fight(&mut self, foe: &Foe, spec: &PlanetSpec, bites: &mut Vec<(u32, Blow)>) -> f32 {
        let a = self.state.kind.def().attack;
        self.state.heading = toward(self.body.dir, foe.dir);
        let dist = spec.blocks_between(self.body.dir, foe.dir);
        if dist < a.reach && (foe.y - self.body.y).abs() < 1.6 {
            if self.state.attack_cd <= 0. {
                self.state.attack_cd = a.cooldown;
                bites.push((foe.id, Blow { damage: a.damage, knockback: a.knockback, from: self.body.dir }));
            }
            return 0.;
        }
        self.state.kind.def().speed * 2.
    }

    /// Stand on open ground beside `them`, if there is any.
    fn come_to(&mut self, world: &World, them: &Body) {
        let k = them.y.floor() as i32;
        let open = |t: u32| {
            world.get(t, k - 1).is_solid() && [k, k + 1].iter().all(|&j| !world.get(t, j).is_solid() && !world::is_fluid(world.get(t, j)))
        };
        if let Some(t) = world.grid.neighbors(them.tile).into_iter().find(|&t| world.is_loaded(t) && open(t)) {
            let (hw, h) = (self.body.half_w, self.body.height);
            self.body = Body::new(world, world.grid.center(t), k as f32 + 0.01, hw, h);
        }
    }

    /// How fast a creature runs from a warden of its kind; None when none is near.
    pub(super) fn warded(&mut self, ctx: &StepCtx) -> Option<f32> {
        let spec = ctx.world.spec();
        let dir = ctx
            .gathered
            .wards
            .iter()
            .filter(|(kind, _)| *kind == self.state.kind)
            .map(|&(_, d)| d)
            .find(|&d| spec.blocks_between(d, self.body.dir) < WARD_RANGE)?;
        self.state.charge = 0.;
        self.state.heading = -toward(self.body.dir, dir);
        Some(self.state.kind.def().speed.max(1.5))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::craft;
    use crate::planet::Grid;

    pub(in crate::mobs) fn field() -> (World, Vec3) {
        let w = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let dir = w.grid.center(300);
        (w, dir)
    }

    pub(in crate::mobs) fn away(w: &World, dir: Vec3, blocks: f32) -> Vec3 {
        (dir + tangent_frame(dir).0 * blocks / w.spec().r_sea).normalize()
    }

    fn feed_until_tame(w: &World, seed: u64, kind: Kind) -> usize {
        let dir = w.grid.center(300);
        let mut mobs = Mobs::new(seed);
        let i = mobs.spawn(w, kind, dir, 51.);
        let food = kind.def().tame.as_ref().unwrap().food;
        let mut inv = Inventory::new();
        inv.add(food, 64);
        for n in 1..=64 {
            assert_eq!(mobs.befriend(i, &mut inv, 0, 7), Some(true));
            let bond = mobs.list[i].state.bond;
            if bond.owner.is_some() {
                assert!(bond.cheer > 0., "success shows its sign");
                return n;
            }
            assert!(bond.cheer < 0., "a refusal shows its sign");
        }
        panic!("never tame");
    }

    #[test]
    fn taming_takes_a_few_feedings_decided_by_the_seed() {
        let (w, dir) = field();
        for kind in [Kind::Dog, Kind::Cat] {
            let tries: Vec<usize> = (1..=200).map(|seed| feed_until_tame(&w, seed, kind)).collect();
            assert_eq!(tries, (1..=200).map(|seed| feed_until_tame(&w, seed, kind)).collect::<Vec<_>>(), "the same seed tames alike");
            let mean = tries.iter().sum::<usize>() as f32 / tries.len() as f32;
            let odds = kind.def().tame.as_ref().unwrap().odds;
            assert!((mean - 1. / odds).abs() < 0.8, "{kind:?}: {mean} feedings on average");
            assert!(tries.contains(&1) && tries.iter().any(|&n| n > 2));
        }
        let mut mobs = Mobs::new(1);
        let i = mobs.spawn(&w, Kind::Cow, dir, 51.);
        assert_eq!(mobs.befriend(i, &mut Inventory::new(), 0, 7), None, "a cow is not a companion");
    }

    #[test]
    fn a_companion_follows_sits_on_a_click_heals_and_takes_a_dye() {
        let (w, dir) = field();
        let mut mobs = Mobs::new(3);
        let i = mobs.spawn(&w, Kind::Dog, dir, 51.01);
        mobs.list[i].state.bond.owner = Some(7);
        mobs.keys[0] = 7;
        let owner = Body::new(&w, away(&w, dir, 8.), 51.01, 0.3, 1.8);
        for _ in 0..240 {
            mobs.update_safe(&w, &[&owner], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        let gap = |mobs: &Mobs| w.spec().blocks_between(mobs.list[0].body.dir, owner.dir);
        assert!(gap(&mobs) < NEAR + 0.6, "it walked up to its owner, {} blocks away", gap(&mobs));
        let mut inv = Inventory::new();
        assert_eq!(mobs.befriend(0, &mut inv, 0, 7), Some(true));
        assert!(mobs.list[0].state.bond.sitting);
        let far = Body::new(&w, away(&w, dir, -6.), 51.01, 0.3, 1.8);
        let before = mobs.list[0].body.dir;
        for _ in 0..120 {
            mobs.update_safe(&w, &[&far], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        assert!(w.spec().blocks_between(before, mobs.list[0].body.dir) < 0.2, "a sitting companion stays");
        assert_eq!(mobs.befriend(0, &mut Inventory::new(), 0, 9), Some(false), "only its owner seats it");
        mobs.list[0].state.health = 5.;
        inv.add(craft::RAW_MEAT, 1);
        assert_eq!(mobs.befriend(0, &mut inv, 0, 7), Some(true));
        assert_eq!((mobs.list[0].state.health, inv.count(craft::RAW_MEAT)), (5. + MEAL, 0));
        inv.add(craft::ROSE_DYE, 1);
        assert_eq!(mobs.befriend(0, &mut inv, 0, 7), Some(true));
        assert_eq!(mobs.list[0].state.bond.collar, 3);
    }

    #[test]
    fn a_companion_left_far_behind_comes_to_its_owner() {
        let (w, dir) = field();
        let mut mobs = Mobs::new(3);
        mobs.spawn(&w, Kind::Cat, dir, 51.01);
        mobs.list[0].state.bond.owner = Some(7);
        mobs.keys[0] = 7;
        let mut owner = Body::new(&w, away(&w, dir, 30.), 51.01, 0.3, 1.8);
        owner.on_ground = true;
        mobs.update_safe(&w, &[&owner], &[], dir, &Spawning::OFF, 1. / 60.);
        assert!(w.spec().blocks_between(mobs.list[0].body.dir, owner.dir) < 2., "it came to its owner");
        mobs.keys[0] = 8;
        let start = mobs.list[0].body.dir;
        let other = Body::new(&w, away(&w, dir, 60.), 51.01, 0.3, 1.8);
        mobs.update_safe(&w, &[&other], &[], dir, &Spawning::OFF, 1. / 60.);
        assert_eq!(mobs.list[0].body.dir, start, "it never follows another player");
    }

    #[test]
    fn a_dog_fights_its_owners_foe_and_a_cat_keeps_shardblooms_away() {
        let (w, dir) = field();
        let mut mobs = Mobs::new(5);
        mobs.ignore_players = true;
        mobs.spawn(&w, Kind::Dog, dir, 51.01);
        mobs.list[0].state.bond.owner = Some(7);
        mobs.keys[0] = 7;
        let j = mobs.spawn(&w, Kind::Gloomstalker, away(&w, dir, 4.), 51.01);
        let foe = mobs.list[j].id;
        mobs.mark_foe(7, foe);
        mobs.mark_foe(7, mobs.list[0].id);
        assert_eq!(mobs.foes, vec![(7, foe)], "its own companion is never a player's foe");
        let owner = Body::new(&w, away(&w, dir, 2.), 51.01, 0.3, 1.8);
        for _ in 0..600 {
            mobs.update_safe(&w, &[&owner], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        assert!(mobs.index_of(foe).is_none(), "the dog killed the stalker");
        assert!(mobs.foes.is_empty());

        let mut mobs = Mobs::new(6);
        mobs.ignore_players = true;
        mobs.spawn(&w, Kind::Cat, dir, 51.01);
        mobs.list[0].state.bond = Bond { owner: Some(7), sitting: true, ..Default::default() };
        mobs.spawn(&w, Kind::Shardbloom, away(&w, dir, 3.), 51.01);
        let owner = Body::new(&w, dir, 51.01, 0.3, 1.8);
        for _ in 0..600 {
            mobs.update_safe(&w, &[&owner], &[], dir, &Spawning::OFF, 1. / 60.);
        }
        assert!(w.spec().blocks_between(mobs.list[1].body.dir, dir) > WARD_RANGE - 0.5, "the shardbloom backed away from the cat");
    }
}
