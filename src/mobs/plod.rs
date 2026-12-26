//! Plodding: a slow, heavy walker that keeps close to others of its kind,
//! strikes after a long wind-up and breaks nothing. In daylight it roots
//! where it stands and dries out, losing health (`sun_damage`) until dark.
use super::*;

/// It turns on a player this close; farther away it keeps to its group.
const NOTICE: f32 = 18.0;
/// It walks back to its group when farther than this from the middle.
const STRAY: f32 = 2.5;

pub(super) fn step(m: &mut Mob, s: &Senses, events: &mut Vec<MobEvent>) -> f32 {
    if s.sunlit {
        m.state.charge = 0.;
        m.body.vel = Vec3::ZERO;
        return 0.;
    }
    if let Some((who, dist)) = s.prey.filter(|p| p.1 < NOTICE) {
        let target = s.players[who];
        m.state.heading = toward(m.body.dir, target.dir);
        if ai::melee(s.world.spec(), m, target, who, dist, s.dt, events) || dist < 1.2 {
            return 0.;
        }
        return m.state.kind.def().speed;
    }
    m.state.charge = 0.;
    match s.kin {
        Some(middle) if s.world.spec().blocks_between(m.body.dir, middle) > STRAY => {
            m.state.heading = toward(m.body.dir, middle);
            m.state.kind.def().speed * 0.6
        }
        _ => {
            if m.state.think <= 0. {
                ai::turn(m, s.r);
                m.state.idle = s.r[1] < 0.6;
            }
            if m.state.idle { 0. } else { m.state.kind.def().speed * 0.4 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    fn at(pd: Vec3, blocks: f32) -> Vec3 {
        let (e1, _) = tangent_frame(pd);
        Quat::from_axis_angle(pd.cross(e1).normalize(), crate::planet::PlanetSpec::default_size().angle(blocks)) * pd
    }

    #[test]
    fn a_mirehulk_group_keeps_together_strikes_hard_and_roots_in_daylight() {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let far = Body::new(&world, at(pd, -40.0), 51.0001, 0.3, 1.8);
        let mut mobs = Mobs::new(5);
        mobs.spawn(&world, Kind::Mirehulk, at(pd, 0.0), 51.01);
        mobs.spawn(&world, Kind::Mirehulk, at(pd, 7.0), 51.01);
        // no player near: the two walk towards each other
        for _ in 0..60 * 12 {
            mobs.update_safe(&world, &[&far], &[], -pd, &Spawning::OFF, 1.0 / 60.0);
        }
        let gap = world.spec().blocks_between(mobs.list[0].body.dir, mobs.list[1].body.dir);
        assert!(gap < 2.0 * STRAY + 0.5, "the group gathered: {gap:.1} blocks apart");
        // a player next to them is struck after the long wind-up
        let near = Body::new(&world, at(mobs.list[0].body.dir, 1.2), 51.0001, 0.3, 1.8);
        let def = Kind::Mirehulk.def();
        let (mut first, mut blow) = (None, None);
        for step in 0..120 {
            for e in mobs.update_safe(&world, &[&near], &[], -pd, &Spawning::OFF, 1.0 / 60.0) {
                if let MobEvent::HitPlayer { blow: b, .. } = e {
                    first.get_or_insert(step);
                    blow = Some(b);
                }
            }
        }
        assert!((first.unwrap() + 1) as f32 / 60. >= def.attack.windup - 1e-3);
        assert_eq!(blow.unwrap().damage, def.attack.damage);
        assert!(blow.unwrap().damage > Kind::Gloomstalker.def().attack.damage);
        // in daylight they stand still, never strike and dry out
        let health = mobs.list[0].state.health;
        let start = mobs.list[0].body.dir;
        let mut hits = 0;
        for _ in 0..60 * 5 {
            let ev = mobs.update_safe(&world, &[&near], &[], pd, &Spawning::OFF, 1.0 / 60.0);
            hits += ev.iter().filter(|e| matches!(e, MobEvent::HitPlayer { .. })).count();
        }
        assert_eq!(hits, 0, "rooted in daylight");
        assert!(world.spec().blocks_between(mobs.list[0].body.dir, start) < 0.3);
        assert!((health - mobs.list[0].state.health - 5.0 * def.sun_damage).abs() < 0.1);
    }
}
