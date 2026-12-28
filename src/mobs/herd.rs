use super::*;
use crate::{
    craft::{HOTBAR_SLOTS, Inventory, NOTHING},
    net::{R, W},
};

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Herd {
    pub young: f32,
    pub cooldown: f32,
    fed: f32,
    pub graze: f32,
    pub kept: bool,
}
impl Herd {
    pub fn scale(self) -> f32 {
        if self.young > 0. { 0.57 } else { 1. }
    }
    pub fn write(self, w: &mut W) {
        for f in [self.young, self.cooldown, self.fed, self.graze] {
            w.f32(f);
        }
        w.u8(self.kept as u8);
    }
    pub fn read(r: &mut R) -> Result<Self, String> {
        let mut h = Self::default();
        for f in [&mut h.young, &mut h.cooldown, &mut h.fed, &mut h.graze] {
            *f = r.f32()?;
            if !f.is_finite() || !(0. ..=240.).contains(f) {
                return Err("Invalid livestock timer".into());
            }
        }
        let kept = r.u8()?;
        if kept > 1 {
            return Err("Invalid livestock flag".into());
        }
        h.kept = kept == 1;
        Ok(h)
    }
}

impl Mob {
    pub fn set_herd(&mut self, h: Herd) {
        self.state.herd = h;
        let d = self.state.kind.def();
        self.body.half_w = d.half_width * h.scale();
        self.body.height = d.height * h.scale();
    }
    pub(super) fn age(&mut self, w: &World, dt: f32) {
        if self.state.kind.def().farm.is_none() && self.state.kind.def().behaviour != Behaviour::Resident {
            return;
        }
        let mut h = self.state.herd;
        h.young = (h.young - dt).max(0.);
        h.cooldown = (h.cooldown - dt).max(0.);
        h.fed = (h.fed - dt).max(0.);
        if h.graze > 0. && w.get(self.body.tile, self.body.y.floor() as i32 - 1) == world::GRASS {
            h.graze = (h.graze - dt).max(0.);
        }
        self.set_herd(h);
    }
    pub(super) fn follow(&mut self, ctx: &StepCtx) -> Option<f32> {
        let food = self.state.kind.lure()?;
        if self.state.flee > 0. {
            return None;
        }
        let (p, d) = ctx
            .players
            .iter()
            .zip(ctx.held)
            .filter(|(_, i)| **i == food)
            .map(|(p, _)| (p, ctx.world.spec().blocks_between(self.body.dir, p.dir)))
            .filter(|(_, d)| *d < 11.)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        self.state.heading = toward(self.body.dir, p.dir);
        Some(
            if d > 1.6 && ai::safe_path(self, ctx.world, self.state.heading) {
                2.25
            } else {
                0.
            },
        )
    }
}

impl Mob {
    /// Whether a right-click holding `held` is for this creature: to feed,
    /// milk, shear, trade with, tame, seat or dye it.
    pub fn tended_with(&self, held: crate::craft::Item) -> bool {
        let d = self.state.kind.def();
        let catchable = d.behaviour == Behaviour::Swim(crate::defs::creatures::SwimRole::School)
            && matches!(held, NOTHING | crate::craft::LINE | crate::craft::BUCKET);
        catchable
            || (self.state.kind == Kind::Poolskip && held == crate::craft::BUCKET)
            || (self.state.kind == Kind::IronWarden && held == crate::craft::IRON_BAR)
            || (self.state.kind == Kind::Driftling && matches!(held, crate::craft::SNOW | crate::craft::CLAY_MUD))
            || self.state.kind.lure() == Some(held)
            || d.farm.as_ref().is_some_and(|f| f.collect.is_some_and(|(need, _)| need == held))
            || d.tame.as_ref().is_some_and(|t| t.food == held)
            || self.state.bond.owner.is_some()
            || self.state.bond.lead != super::bond::Lead::Loose
            || (held.def().fitting == Some(crate::craft::Fitting::Lead) && !self.state.kind.hostile())
            || (held.def().fitting == Some(crate::craft::Fitting::Saddle) && d.mount.is_some())
    }
}

impl Kind {
    /// What a player can hold to bring this creature over: its feed or
    /// what it trades for.
    pub fn lure(self) -> Option<crate::craft::Item> {
        let d = self.def();
        d.farm.as_ref().map(|f| f.feed).or(d.trade.as_ref().map(|t| t.want))
    }
}

impl Mobs {
    // Pair only on feeding. A feeding event does one bounded search, never
    // a search from every animal during the simulation step.
    pub fn tend(
        &mut self,
        w: &World,
        inv: &mut Inventory,
        slot: usize,
        player: &Body,
        id: u32,
        key: OwnerKey,
    ) -> bool {
        let Some(i) = self.in_reach(w, player, id).filter(|_| slot < HOTBAR_SLOTS) else {
            return false;
        };
        let kind = self.list[i].state.kind;
        let (dir, y) = (self.list[i].body.dir, self.list[i].body.y);
        let done = self.leash(i, inv, slot, key)
            .or_else(|| self.tend_mount(i, inv, slot, key))
            .or_else(|| self.befriend(i, inv, slot, key));
        if let Some(done) = done {
            return done;
        }
        let m = &mut self.list[i];
        let held = inv.hotbar_item(slot);
        let repair = match kind {
            Kind::IronWarden if held == crate::craft::IRON_BAR => Some(20.0),
            Kind::Driftling if matches!(held, crate::craft::SNOW | crate::craft::CLAY_MUD) => Some(6.0),
            _ => None,
        };
        if let Some(heal) = repair {
            let full = kind.def().health;
            if m.state.health >= full {
                return false;
            }
            inv.take_from_slot(slot, 1);
            m.state.health = (m.state.health + heal).min(full);
            m.state.bond.cheer = super::companion::CHEER;
            return true;
        }
        if kind == Kind::Poolskip && held == crate::craft::BUCKET {
            inv.replace_single(slot, crate::craft::POOLSKIP_PAIL);
            m.state.alive = false;
            return true;
        }
        if kind.def().behaviour == Behaviour::Swim(crate::defs::creatures::SwimRole::School)
            && matches!(held, NOTHING | crate::craft::LINE | crate::craft::BUCKET)
        {
            let fish = w.biome(m.body.tile).def().fish;
            let catch = if fish == NOTHING { crate::craft::FIN } else { fish };
            if !inv.can_add(catch, 1) {
                return false;
            }
            inv.add(catch, 1);
            m.state.alive = false;
            return true;
        }
        if let Some(t) = &kind.def().trade {
            if held != t.want || !inv.can_add(t.give, t.count) {
                return false;
            }
            inv.take_from_slot(slot, 1);
            inv.add(t.give, t.count);
            m.state.herd.kept = true;
            return true;
        }
        let Some(f) = &kind.def().farm else {
            return false;
        };
        let h = &mut m.state.herd;
        if h.young > 0. {
            return false;
        }
        if let Some((need, out)) = f.collect
            && held == need
            && h.graze == 0.
        {
            if need == NOTHING {
                if !inv.can_add(out, 1) {
                    return false;
                }
                h.graze = 18.;
            } else {
                inv.replace_single(slot, out);
            }
            if need == NOTHING {
                inv.add(out, 1);
            }
            h.kept = true;
            return true;
        }
        if held != f.feed || h.cooldown > 0. || h.fed > 0. {
            return false;
        }
        h.kept = true;
        h.fed = 25.;
        inv.take_from_slot(slot, 1);
        if self.list.len() < 96
            && let Some(j) = self.list.iter().position(|a| {
                a.id != id
                    && a.state.kind == kind
                    && a.state.herd.fed > 0.
                    && a.state.herd.cooldown == 0.
                    && a.state.herd.young == 0.
                    && (a.body.y - y).abs() < 2.
                    && w.spec().blocks_between(a.body.dir, dir) < 6.
            })
        {
            for n in [i, j] {
                let h = &mut self.list[n].state.herd;
                h.cooldown = 100.;
                h.fed = 0.;
            }
            let kid = self.spawn(w, kind, dir, y);
            self.list[kid].set_herd(Herd {
                kept: true,
                young: 150.,
                ..Default::default()
            });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follow_pair_grow_and_graze() {
        let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let dir = w.grid.center(300);
        let p = Body::new(
            &w,
            (dir + tangent_frame(dir).0 * 4. / w.spec().r_sea).normalize(),
            51.,
            0.3,
            1.8,
        );
        for &kind in Kind::ALL {
            let Some(f) = &kind.def().farm else { continue };
            let mut a = Mobs::new(2);
            let mut inv = Inventory::new();
            inv.add(f.feed, 3);
            a.held[0] = f.feed;
            for _ in 0..2 {
                a.spawn(&w, kind, dir, 51.01);
            }
            a.update_safe(&w, &[&p], &[], dir, &Spawning::OFF, 0.01);
            assert!(a.list[0].state.heading.dot(toward(dir, p.dir)) > 0.98);
            for id in 1..=2 {
                assert!(a.tend(&w, &mut inv, 0, &p, id, 0));
            }
            assert!(!a.tend(&w, &mut inv, 0, &p, 1, 0));
            assert_eq!(a.list.len(), 3);
            assert!(a.list[2].body.height < kind.def().height);
            a.list[2].age(&w, 151.);
            assert_eq!(a.list[2].body.height, kind.def().height);
            if let Some((need, out)) = f.collect {
                let mut inv = Inventory::new();
                if need != NOTHING {
                    inv.add(need, 1);
                }
                assert!(a.tend(&w, &mut inv, 0, &p, 1, 0));
                assert_eq!(inv.count(out), 1);
                if need == NOTHING {
                    assert!(!a.tend(&w, &mut inv, 1, &p, 1, 0));
                    w.set_edit(300, 50, world::GRASS);
                    a.list[0].age(&w, 20.);
                    assert!(a.tend(&w, &mut inv, 1, &p, 1, 0));
                }
            }
        }
    }
    #[test]
    fn timers_are_checked_and_old_animals_are_adults() {
        let mut w = W::default();
        let h = Herd {
            young: 14.,
            cooldown: 12.,
            kept: true,
            ..Default::default()
        };
        h.write(&mut w);
        assert_eq!(Herd::read(&mut R::new(&w.0)), Ok(h));
        for n in 1..17 {
            assert!(Herd::read(&mut R::new(&w.0[..n])).is_err());
        }
        w.0[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Herd::read(&mut R::new(&w.0)).is_err());
    }

    #[test]
    fn a_poolskip_fits_in_a_single_copper_bucket() {
        let w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 44);
        let dir = w.grid.center(100);
        let p = Body::new(&w, dir, 45., 0.3, 1.8);
        let mut mobs = Mobs::new(9);
        let i = mobs.spawn(&w, Kind::Poolskip, dir, 45.);
        let id = mobs.list[i].id;
        let mut inv = Inventory::new();
        inv.add(crate::craft::BUCKET, 1);
        assert!(mobs.tend(&w, &mut inv, 0, &p, id, 0));
        assert!(!mobs.list[i].state.alive);
        assert_eq!(inv.hotbar_item(0), crate::craft::POOLSKIP_PAIL);
    }

    #[test]
    fn catching_a_shoal_fin_gives_fish_and_removes_it() {
        let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::new(40)), 44);
        let sea = w.spec().sea_level;
        for t in w.tiles().collect::<Vec<_>>() {
            for k in 45..=sea {
                w.set_raw(t, k, world::WATER);
            }
            w.set_biome(t, world::biomes::WARM_REEF);
        }
        let dir = w.grid.center(100);
        let p = Body::new(&w, dir, sea as f32 - 2.0, 0.3, 1.8);
        let mut mobs = Mobs::new(9);
        let i = mobs.spawn(&w, Kind::ShoalFin, dir, sea as f32 - 2.0);
        let id = mobs.list[i].id;
        assert!(mobs.list[i].tended_with(NOTHING));
        let mut inv = Inventory::new();
        assert!(mobs.tend(&w, &mut inv, 0, &p, id, 0));
        assert!(!mobs.list[i].state.alive);
        assert_eq!(inv.count(world::biomes::WARM_REEF.def().fish), 1);
    }
}
