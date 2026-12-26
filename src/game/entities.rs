//! One entity representation for snapshots and the optional v3 section.
//! A creature body starts with health, hurt flash and speed. Snapshots add
//! the wind-up progress; saves add the simulation timers instead.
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
pub(super) fn mob_entity(m: &Mob, saving: bool) -> NetEntity {
    let mut body = W::default();
    body.f32(m.state.health);
    body.f32(m.state.hurt_flash);
    body.f32(m.body.vel.length());
    if saving {
        m.write_motion(&mut body);
    } else {
        body.f32(m.state.charge);
    }
    NetEntity {
        id: m.id,
        kind: m.state.kind.net_kind(),
        pos: m.body.feet_world().into(),
        heading: m.state.heading.into(),
        body: body.0,
    }
}

/// The creature kind and pose in a snapshot or saved entity, if it is a
/// creature. Only a snapshot has the wind-up progress.
pub(super) fn mob_pose(e: &NetEntity) -> Option<(Kind, Pose)> {
    let kind = Kind::from_net_kind(e.kind)?;
    let mut r = R::new(&e.body);
    let (health, hurt, speed) = (r.f32().ok()?, r.f32().ok()?, r.f32().ok()?);
    let (pos, heading) = (Vec3::from(e.pos), Vec3::from(e.heading));
    if !health.is_finite() || !hurt.is_finite() || !speed.is_finite() || !pos.is_finite() || !heading.is_finite() {
        return None;
    }
    let charge = if e.body.len() == MOB_PREFIX + 4 { r.f32().ok()?.clamp(0.0, 1.0) } else { 0.0 };
    if !charge.is_finite() {
        return None;
    }
    Some((
        kind,
        Pose {
            pos,
            heading,
            pitch: 0.0,
            health,
            hurt,
            speed,
            flags: 0,
            charge,
            armour: [NOTHING; craft::ARMOUR_SLOTS],
        },
    ))
}

fn drop_entity(d: &Drop) -> NetEntity {
    let mut w = W::default();
    let stack = d.state.stack;
    w.u16(stack.item.0);
    w.u16(stack.count);
    w.u16(stack.durability);
    w.f32(d.state.age);
    w.f32(d.state.delay);
    w.f32(d.body.vy);
    w.u32(d.body.tile);
    NetEntity {
        id: d.id,
        kind: ITEM_KIND,
        pos: d.body.feet_world().into(),
        heading: d.body.vel.into(),
        body: w.0,
    }
}

pub(super) fn read_drop(world: &World, e: &NetEntity) -> Option<Drop> {
    if e.kind != ITEM_KIND || e.id >> 31 != 1 {
        return None;
    }
    let mut r = R::new(&e.body);
    let item = Item::known(r.u16().ok()?)?;
    let stack = craft::Stack::with_durability(item, r.u16().ok()?, r.u16().ok()?)?;
    let (age, delay, vy, hint) = (r.f32().ok()?, r.f32().ok()?, r.f32().ok()?, r.u32().ok()?);
    let pos = Vec3::from(e.pos);
    let vel = Vec3::from(e.heading);
    if !pos.is_finite() || !vel.is_finite() || !vy.is_finite() {
        return None;
    }
    let y = planet::layer_of_radius(pos.length());
    if !(0.0..LIFETIME).contains(&age)
        || !(0.0..=1.).contains(&delay)
        || !(0.0..=player::MAX_FLY_LAYER + 4.).contains(&y)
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

impl Game {
    pub(super) fn entities(&self, saving: bool) -> Vec<NetEntity> {
        let creatures = self.mobs.list.iter().map(|m| mob_entity(m, saving));
        let shots = self.shots.list.iter().map(shots::shot_entity);
        creatures.chain(self.drops.list.iter().map(drop_entity)).chain(shots).collect()
    }

    pub(super) fn restore_entities(&mut self, entities: &[NetEntity]) {
        let mut ids = HashSet::new();
        for e in entities {
            if !ids.insert(e.id) {
                continue;
            }
            if let Some(d) = read_drop(&self.world, e) {
                self.drops.restore(d);
            } else if let Some(s) = shots::read_shot(e) {
                self.shots.restore(s);
            } else if let Some((kind, p)) = mob_pose(e) {
                let y = planet::layer_of_radius(p.pos.length());
                if e.id >> 31 != 0 || !(0.0..=player::MAX_FLY_LAYER + 4.).contains(&y) || !p.heading.is_finite() || !p.health.is_finite() {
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
                if m.read_motion(&mut R::new(&e.body[MOB_PREFIX..])).is_ok() {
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
        let mut g = Game::new(World::flat(Grid::new(), 100), GameOpts { smoke: true, load_save: false });
        let up = g.player.up();
        let i = g.mobs.spawn(&g.world, Kind::Cow, up, 101.01);
        g.mobs.hit(i, 3., up);
        let stack = craft::Stack::with_durability(craft::STONE_PICK, 1, 17).unwrap();
        let d = g.drops.spawn(&g.world, up * planet::radius(103.), stack);
        d.body.vy = -2.;
        d.state.age = 175.;
        let saved = g.entities(true);
        let path = std::env::temp_dir().join(format!("hexorb-entities-{}.bin", std::process::id()));
        let path = path.to_str().unwrap();
        g.world.save(path, &g.save_state(), &[], &saved).unwrap();
        let file = World::read_save(path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(file.entities, saved);
        g.drops = drops::Drops::default();
        g.mobs = Mobs::new(1);
        g.restore_entities(&file.entities);
        assert_eq!(g.mobs.list[0].state.health, 9.);
        assert_eq!(g.mobs.list[0].body.vy, 5.);
        let item = &g.drops.list[0];
        assert_eq!((item.state.stack, item.state.age, item.body.vy), (stack, 175., -2.));
        assert_eq!(item.id, saved[1].id);
        assert_ne!(g.drops.spawn(&g.world, g.player.feet_world(), stack).id, saved[1].id);
        let j = g.mobs.spawn(&g.world, Kind::Pig, up, 101.);
        assert_ne!(g.mobs.list[j].id, saved[0].id);
    }

    #[test]
    fn malformed_entities_are_skipped_without_panicking() {
        let mut g = Game::new(World::flat(Grid::new(), 100), GameOpts { smoke: true, load_save: false });
        let bad = vec![
            NetEntity { id: 1, kind: 0, pos: [f32::NAN; 3], heading: [1.0, 0.0, 0.0], body: vec![0; 40] },
            NetEntity { id: 2, kind: 0, pos: [0.0; 3], heading: [1.0, 0.0, 0.0], body: vec![0; 4] },
            NetEntity { id: 1 << 31 | 3, kind: ITEM_KIND, pos: [f32::INFINITY; 3], heading: [0.0; 3], body: vec![0; 30] },
            NetEntity { id: 3 << 30 | 4, kind: shots::SHOT_KIND, pos: [f32::NAN; 3], heading: [0.0; 3], body: vec![0; 20] },
            NetEntity { id: 5, kind: 999, pos: [0.0, 140.0, 0.0], heading: [1.0, 0.0, 0.0], body: vec![1, 2, 3] },
        ];
        g.restore_entities(&bad);
        assert!(g.mobs.list.is_empty());
        assert!(g.drops.list.is_empty());
        assert!(g.shots.list.is_empty());
    }
}
