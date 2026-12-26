//! Ambushing: the creature sits still and silent, looking like a mossy
//! mound, and creeps towards a player who comes near. Once a player is in
//! reach it swells for the whole wind-up with a rising rattle, then bursts,
//! hurting every player within `BLAST` times its reach. A hit during the
//! wind-up stops the burst, and so does running out of range in time.
use super::*;

/// It creeps towards players closer than this.
const NOTICE: f32 = 12.0;
/// The burst reaches this many times the attack reach.
pub const BLAST: f32 = 1.5;

pub(super) fn step(m: &mut Mob, s: &Senses, events: &mut Vec<MobEvent>) -> f32 {
    let a = m.state.kind.def().attack;
    if m.state.charge > 0. {
        m.state.charge += s.dt / a.windup;
        if m.state.charge >= 1. {
            m.state.charge = 0.;
            m.state.attack_cd = a.cooldown;
            let pos = m.body.world_at(s.world.spec(), 0.5);
            events.push(MobEvent::Burst { pos, radius: a.reach * BLAST, damage: a.damage, knockback: a.knockback });
            events.push(m.cry(s.world.spec(), Cry::Release));
        }
        return 0.;
    }
    let Some((who, dist)) = s.prey.filter(|p| p.1 < NOTICE) else {
        return 0.;
    };
    let target = s.players[who];
    m.state.heading = toward(m.body.dir, target.dir);
    if dist < a.reach && (target.y - m.body.y).abs() < 2.0 && m.state.attack_cd <= 0. {
        m.state.charge = s.dt / a.windup;
        events.push(m.cry(s.world.spec(), Cry::Warn));
        return 0.;
    }
    if dist > a.reach * 0.5 { m.state.kind.def().speed } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    fn at(pd: Vec3, blocks: f32) -> Vec3 {
        let (e1, _) = tangent_frame(pd);
        Quat::from_axis_angle(pd.cross(e1).normalize(), crate::planet::PlanetSpec::default_size().angle(blocks)) * pd
    }

    /// Steps until the first burst or `limit` steps; whether it warned
    /// first and when it burst.
    fn run(mobs: &mut Mobs, world: &World, player: &Body, limit: usize, mut each: impl FnMut(usize, &mut Mobs)) -> (bool, Option<usize>) {
        let mut warned = false;
        for step in 0..limit {
            each(step, mobs);
            for e in mobs.update_safe(world, &[player], &[], -player.dir, &Spawning::OFF, 1.0 / 60.0) {
                match e {
                    MobEvent::Call { cry: Cry::Warn, .. } => warned = true,
                    MobEvent::Burst { .. } => return (warned, Some(step)),
                    _ => {}
                }
            }
        }
        (warned, None)
    }

    #[test]
    fn a_shardbloom_warns_swells_and_bursts_unless_hit_first() {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        let attack = Kind::Shardbloom.def().attack;
        let fresh = || {
            let mut mobs = Mobs::new(8);
            mobs.spawn(&world, Kind::Shardbloom, at(pd, 2.0), 51.01);
            mobs
        };
        // far away it stays put and silent
        let mut mobs = fresh();
        let lone = Body::new(&world, at(pd, 30.0), 51.0001, 0.3, 1.8);
        let (warned, burst) = run(&mut mobs, &world, &lone, 300, |_, _| {});
        assert!(!warned && burst.is_none());
        assert!(world.spec().blocks_between(mobs.list[0].body.dir, at(pd, 2.0)) < 0.05, "it did not move");
        // close by: a warning, a visible swell, then the burst
        let mut mobs = fresh();
        let mut swelled = 0.0f32;
        let (warned, burst) = run(&mut mobs, &world, &player, 300, |_, m| swelled = swelled.max(m.list[0].state.charge));
        let step = burst.expect("it burst");
        assert!(warned && swelled > 0.9);
        assert!((step + 1) as f32 / 60. >= attack.windup - 1e-3);
        // a hit during the swell stops it, and it waits its cooldown
        let mut mobs = fresh();
        let (_, burst) = run(&mut mobs, &world, &player, 300, |step, m| {
            if m.list[0].state.charge > 0.5 && step < 200 {
                assert!(m.hit(0, 1.0, pd));
            }
        });
        assert!(burst.is_none(), "the hit interrupted the burst");
        assert_eq!(mobs.list[0].state.charge, 0.0);
    }
}
