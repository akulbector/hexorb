//! One entity representation for snapshots and the optional v3 section.
//! A creature body starts with health, hurt flash and speed. Snapshots add
//! the wind-up progress; saves add the simulation timers instead. Both end
//! with the livestock timers and the bond, which older saves may lack.
use super::drops::{Drop, GroundStack, LIFETIME};
use super::lan::Pose;
use super::*;
use crate::mobs::Mob;
use crate::net::{NetEntity, R, W};

const ITEM_KIND: u16 = 255;

/// Bytes of the creature body that snapshots and saves share.
const MOB_PREFIX: usize = 12;

/// A creature as an entity. A save stores its motion and timers; a
/// snapshot stores only what a guest draws.
/// The rider id of a creature nobody rides, in a snapshot.
const NO_RIDER: u16 = u16::MAX;

pub(super) fn mob_entity(spec: &PlanetSpec, m: &Mob, saving: bool) -> NetEntity {
    let mut body = W::default();
    body.f32(m.state.health);
    body.f32(m.state.hurt_flash);
    body.f32(m.body.vel.length());
    if saving {
        m.write_motion(&mut body);
    } else {
        body.f32(m.state.charge);
        body.u16(m.state.ride.rider.unwrap_or(NO_RIDER));
    }
    m.state.herd.write(&mut body);
    m.state.bond.write(&mut body);
    m.state.effects.write(&mut body);
    if saving && m.state.kind == Kind::Bee {
        m.state.bee.write(&mut body);
    }
    NetEntity {
        id: m.id,
        kind: m.state.kind.net_kind(),
        pos: m.body.feet_world(spec).into(),
        heading: m.state.heading.into(),
        body: body.0,
    }
}

/// The livestock timers, bond, effects and (for saved bees) hive trip that
/// end a creature body; older saves may lack later fields.
fn read_tail(r: &mut R, kind: Kind, saving: bool) -> Option<(mobs::Herd, mobs::Bond, crate::effects::Effects, mobs::Trip)> {
    if r.done() {
        return Some(Default::default());
    }
    let herd = mobs::Herd::read(r).ok()?;
    let bond = if r.done() { Default::default() } else { mobs::Bond::read_prefix(r).ok()? };
    let effects = if r.done() { Default::default() } else { crate::effects::Effects::read(r).ok()? };
    let bee = if saving && kind == Kind::Bee && !r.done() {
        mobs::Trip::read(r).ok()?
    } else {
        Default::default()
    };
    r.done().then_some((herd, bond, effects, bee))
}

/// The creature kind and pose in a snapshot or a saved entity
/// (`saving`), if it is a creature. Only a snapshot has the wind-up
/// progress.
pub(super) fn mob_pose(e: &NetEntity, saving: bool) -> Option<(Kind, Pose)> {
    let kind = Kind::from_net_kind(e.kind)?;
    let mut r = R::new(&e.body);
    let (health, hurt, speed) = (r.f32().ok()?, r.f32().ok()?, r.f32().ok()?);
    let (pos, heading) = (Vec3::from(e.pos), Vec3::from(e.heading));
    if !health.is_finite() || !hurt.is_finite() || !speed.is_finite() || !pos.is_finite() || !heading.is_finite() {
        return None;
    }
    let (charge, rider) = if saving {
        r.skip(Mob::MOTION_BYTES).ok()?;
        (0., NO_RIDER)
    } else {
        (r.f32().ok()?, r.u16().ok()?)
    };
    let (herd, bond, effects, _) = read_tail(&mut r, kind, saving)?;
    if !charge.is_finite() {
        return None;
    }
    Some((
        kind,
        Pose {
            effects,
            herd,
            bond,
            pos,
            heading,
            pitch: 0.0,
            health,
            hurt,
            speed,
            flags: 0,
            charge,
            rider: (rider != NO_RIDER).then_some(rider),
            armour: [NOTHING; craft::ARMOUR_SLOTS],
            held: NOTHING,
            off_hand: NOTHING,
            draw: 0.,
            look: 0,
            glide: false,
        },
    ))
}

pub(super) fn drop_entity(spec: &PlanetSpec, d: &Drop) -> NetEntity {
    let mut w = W::default();
    let stack = d.state.stack;
    stack.write(&mut w);
    w.f32(d.state.age);
    w.f32(d.state.delay);
    w.f32(d.body.vy);
    w.u32(d.body.tile);
    NetEntity {
        id: d.id,
        kind: ITEM_KIND,
        pos: d.body.feet_world(spec).into(),
        heading: d.body.vel.into(),
        body: w.0,
    }
}

pub(super) fn read_drop(world: &World, e: &NetEntity) -> Option<Drop> {
    if e.kind != ITEM_KIND || e.id >> 31 != 1 {
        return None;
    }
    let mut r = R::new(&e.body);
    let stack = craft::Stack::read(&mut r).ok()??;
    let (age, delay, vy, hint) = (r.f32().ok()?, r.f32().ok()?, r.f32().ok()?, r.u32().ok()?);
    let pos = Vec3::from(e.pos);
    let vel = Vec3::from(e.heading);
    if !pos.is_finite() || !vel.is_finite() || !vy.is_finite() {
        return None;
    }
    let y = world.spec().layer_of_radius(pos.length());
    if !(0.0..LIFETIME).contains(&age)
        || !(0.0..=1.).contains(&delay)
        || !(0.0..=world.spec().fly_ceiling() + 4.).contains(&y)
    {
        return None;
    }
    let mut body = player::Body::new_at(world, pos.normalize(), y, 0.13, 0.30, hint);
    body.step_up = false;
    body.vy = vy;
    body.vel = vel;
    Some(Drop {
        id: e.id,
        body,
        state: GroundStack { stack, age, delay },
    })
}

impl super::realm::Realm {
    /// Everything in this realm as entities, for a save (`saving`) or a snapshot.
    pub(super) fn entities(&self, saving: bool) -> Vec<NetEntity> {
        let spec = self.world.spec();
        let creatures = self.mobs.list.iter().map(|m| mob_entity(spec, m, saving));
        let shots = self.shots.list.iter().map(shots::shot_entity);
        let rafts = self.rafts.list.iter().map(|r| raft::raft_entity(spec, r));
        let carts = self.carts.list.iter().map(|c| cart::cart_entity(spec, c));
        let keeper = (self.id == crate::defs::realms::RealmId::HOLLOW).then(|| boss::keeper_entity(spec, &self.boss));
        let quake = self.quake.as_ref().map(|q| quake::quake_entity(spec, q));
        creatures.chain(self.drops.list.iter().map(|d| drop_entity(spec, d))).chain(shots).chain(rafts).chain(carts).chain(self.motes.snapshots(saving)).chain(keeper).chain(quake).collect()
    }

    /// Put saved or parked entities back; malformed and repeated ones are skipped.
    pub(super) fn restore_entities(&mut self, entities: &[NetEntity]) {
        let mut ids = HashSet::new();
        for e in entities {
            if !ids.insert(e.id) {
                continue;
            }
            if self.motes.restore(e) {
                continue;
            }
            if let Some(b) = boss::read_keeper(e) {
                self.boss = b;
                continue;
            }
            if let Some(q) = quake::read_quake(self.world.spec(), e) {
                self.quake = Some(q);
                continue;
            }
            if let Some(d) = read_drop(&self.world, e) {
                self.drops.restore(d);
            } else if let Some(s) = shots::read_shot(self.world.spec(), e) {
                self.shots.restore(s);
            } else if let Some(r) = raft::read_raft(&self.world, e) {
                self.rafts.restore(r);
            } else if let Some(c) = cart::read_cart(&self.world, e) {
                self.carts.restore(c);
            } else if let Some((kind, p)) = mob_pose(e, true) {
                let y = self.world.spec().layer_of_radius(p.pos.length());
                if e.id >> 31 != 0 || !(0.0..=self.world.spec().fly_ceiling() + 4.).contains(&y) || !p.heading.is_finite() || !p.health.is_finite() {
                    continue;
                }
                let mut m = Mobs::from_net(
                    &self.world,
                    mobs::NetMob {
                        id: e.id,
                        kind,
                        dir: p.pos.normalize(),
                        y,
                        heading: p.heading,
                        health: p.health,
                        hurt: p.hurt,
                        speed: p.speed,
                        hint: planet::NONE,
                    },
                );
                let Some(bytes)=e.body.get(MOB_PREFIX..) else {continue};
                let mut r=R::new(bytes);
                if m.read_motion(&mut r).is_ok() && let Some((herd, bond, effects, bee)) = read_tail(&mut r, kind, true) {
                    m.set_herd(herd);
                    m.state.bond = bond;
                    m.state.effects = effects;
                    m.state.bee = bee;
                    self.mobs.restore(m);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v3_entities_survive_reload_with_ids_age_motion_and_tool_wear() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        let up = g.player.up();
        let i = g.realm.mobs.spawn(&g.realm.world, Kind::Cow, up, 101.01);
        g.realm.mobs.hit(i, 3., up);
        g.realm.mobs.list[i].state.effects.apply(crate::effects::Effect::Guard, 2, false);
        g.realm.mobs.list[i].state.herd.cooldown=45.;
        g.realm.mobs.list[i].state.herd.young=77.;
        let snapshot=mob_entity(g.realm.world.spec(),&g.realm.mobs.list[i],false);
        assert_eq!(mob_pose(&snapshot, false).unwrap().1.effects, g.realm.mobs.list[i].state.effects);
        assert_eq!(mob_pose(&snapshot, false).unwrap().1.herd.young,77.);
        let mut stack = craft::Stack::with_durability(craft::STONE_PICK, 1, 17).unwrap();
        stack.mark = Some(craft::boon::Mark{boon:craft::boon::Boon::Cut,rank:3});
        let d = g.realm.drops.spawn(&g.realm.world, up * g.realm.world.spec().radius(103.), stack);
        d.body.vy = -2.;
        d.state.age = 175.;
        let saved = g.realm.entities(true);
        let path = std::env::temp_dir().join(format!("hexorb-entities-{}.bin", std::process::id()));
        let path = path.to_str().unwrap();
        g.realm.world.save(path, &g.save_state(), &[], &saved).unwrap();
        let file = World::read_save(path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(file.entities, saved);
        g.realm.drops = drops::Drops::default();
        g.realm.mobs = Mobs::new(1);
        g.realm.restore_entities(&file.entities);
        assert_eq!(g.realm.mobs.list[0].state.health, 9.);
        assert_eq!(g.realm.mobs.list[0].state.effects.level(crate::effects::Effect::Guard), 2.);
        assert_eq!(g.realm.mobs.list[0].state.herd.cooldown,45.);
        assert_eq!(g.realm.mobs.list[0].state.herd.young,77.);
        assert_eq!(g.realm.mobs.list[0].body.vy, 5.);
        let item = &g.realm.drops.list[0];
        assert_eq!((item.state.stack, item.state.age, item.body.vy), (stack, 175., -2.));
        assert_eq!(item.id, saved[1].id);
        assert_ne!(g.realm.drops.spawn(&g.realm.world, g.player.feet_world(g.realm.world.spec()), stack).id, saved[1].id);
        let j = g.realm.mobs.spawn(&g.realm.world, Kind::Pig, up, 101.);
        assert_ne!(g.realm.mobs.list[j].id, saved[0].id);
    }

    #[test]
    fn a_companion_keeps_its_bond_and_older_creatures_load_without_one() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        let up = g.player.up();
        let i = g.realm.mobs.spawn(&g.realm.world, Kind::Dog, up, 101.01);
        let bond = mobs::Bond { owner: Some(mobs::owner_key("Ana")), sitting: true, collar: 2, ..g.realm.mobs.list[i].state.bond };
        g.realm.mobs.list[i].state.bond = bond;
        let saved = g.realm.entities(true);
        let snapshot = mob_entity(g.realm.world.spec(), &g.realm.mobs.list[i], false);
        assert_eq!(mob_pose(&snapshot, false).unwrap().1.bond, bond, "a guest sees the bond");
        g.realm.mobs = Mobs::new(1);
        g.realm.restore_entities(&saved);
        assert_eq!(g.realm.mobs.list[0].state.bond, bond);
        // Saves before bonds end after the livestock timers, and before
        // livestock after the motion.
        for keep in [MOB_PREFIX + Mob::MOTION_BYTES + 17, MOB_PREFIX + Mob::MOTION_BYTES] {
            let old = NetEntity { body: saved[0].body[..keep].to_vec(), ..saved[0].clone() };
            g.realm.mobs = Mobs::new(1);
            g.realm.restore_entities(std::slice::from_ref(&old));
            assert_eq!(g.realm.mobs.list[0].state.bond, mobs::Bond::default());
            assert!(mob_pose(&old, true).is_some());
        }
        let cut = NetEntity { body: saved[0].body[..saved[0].body.len() - 3].to_vec(), ..saved[0].clone() };
        g.realm.mobs = Mobs::new(1);
        g.realm.restore_entities(&[cut]);
        assert!(g.realm.mobs.list.is_empty(), "a damaged bond is skipped");
    }

    #[test]
    fn every_kind_of_entity_has_its_own_kind_number() {
        let others = [ITEM_KIND, shots::SHOT_KIND, raft::RAFT_KIND, cart::CART_KIND, experience::MOTE, boss::KEEPER_KIND, quake::QUAKE_KIND];
        assert_eq!(others.iter().collect::<HashSet<_>>().len(), others.len());
        assert!(others.iter().all(|&k| Kind::from_net_kind(k).is_none()));
    }

    #[test]
    fn malformed_entities_are_skipped_without_panicking() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        let bad = vec![
            NetEntity { id: 1, kind: 0, pos: [f32::NAN; 3], heading: [1.0, 0.0, 0.0], body: vec![0; 40] },
            NetEntity { id: 2, kind: 0, pos: [0.0; 3], heading: [1.0, 0.0, 0.0], body: vec![0; 4] },
            NetEntity { id: 1 << 31 | 3, kind: ITEM_KIND, pos: [f32::INFINITY; 3], heading: [0.0; 3], body: vec![0; 30] },
            NetEntity { id: 3 << 30 | 4, kind: shots::SHOT_KIND, pos: [f32::NAN; 3], heading: [0.0; 3], body: vec![0; 20] },
            NetEntity { id: 5, kind: 999, pos: [0.0, 140.0, 0.0], heading: [1.0, 0.0, 0.0], body: vec![1, 2, 3] },
        ];
        g.realm.restore_entities(&bad);
        assert!(g.realm.mobs.list.is_empty());
        assert!(g.realm.drops.list.is_empty());
        assert!(g.realm.shots.list.is_empty());
    }
}
