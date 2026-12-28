//! Lobbing: the creature keeps between `TOO_CLOSE` times its reach and its
//! full reach from the nearest player, backing off when they come closer.
//! In range it stops, its throat swells for the wind-up with a rising
//! breath, and it throws its `shot` in an arc aimed where the player
//! stood. The shot is slow enough to step out of its way, and walls stop
//! it. A hit during the wind-up cancels the throw.
use super::*;
use crate::defs::shots::Shot;

/// It turns on players closer than this many blocks.
const NOTICE: f32 = 22.0;
/// It backs away from players closer than this fraction of its reach.
const TOO_CLOSE: f32 = 0.5;
/// Where it throws from: this share of its height above its feet, and
/// this many blocks ahead.
const MOUTH: (f32, f32) = (0.78, 0.35);

pub(super) fn step(m: &mut Mob, s: &Senses, events: &mut Vec<MobEvent>) -> f32 {
    let def = m.state.kind.def();
    let a = def.attack;
    let Some((who, dist)) = s.prey.filter(|p| p.1 < NOTICE) else {
        m.state.charge = 0.;
        if m.state.think <= 0. {
            ai::turn(m, s.r);
        }
        return def.speed * 0.4;
    };
    let target = s.players[who];
    let to = toward(m.body.dir, target.dir);
    if m.state.charge > 0. {
        m.state.heading = to;
        m.state.charge += s.dt / a.windup;
        if m.state.charge >= 1. {
            m.state.charge = 0.;
            m.state.attack_cd = a.cooldown;
            if let Some(shot) = def.shot {
                let scale = s.world.spec().radius(m.body.y + 1.) - s.world.spec().radius(m.body.y);
                let from = m.body.world_at(s.world.spec(), MOUTH.0 * def.height) + to * MOUTH.1 * scale;
                let aim = aim(s.world.spec(), from, target.world_at(s.world.spec(), 1.0), shot);
                events.push(MobEvent::Shoot { owner: m.id, shot, from, aim, tonic: m.state.kind.flask() });
                events.push(m.cry(s.world.spec(), Cry::Release));
            }
        }
        return 0.;
    }
    if dist < a.reach * TOO_CLOSE {
        m.state.heading = -to;
        return def.speed;
    }
    m.state.heading = to;
    if dist > a.reach {
        return def.speed;
    }
    if m.state.attack_cd <= 0. {
        m.state.charge = s.dt / a.windup;
        events.push(m.cry(s.world.spec(), Cry::Warn));
    }
    0.
}

/// The direction to throw `shot` from `from` so that it comes down on
/// `to`: the lower of the two arcs, or 45 degrees up when `to` is out of
/// reach. Distances are measured on the local tangent plane, which is
/// close enough over a throw.
pub fn aim(spec: &PlanetSpec, from: Vec3, to: Vec3, shot: Shot) -> Vec3 {
    let up = from.normalize();
    let y = spec.layer_of_radius(from.length());
    let delta = (to - from) / (spec.radius(y + 1.) - spec.radius(y));
    let rise = delta.dot(up);
    let flat = delta - up * rise;
    let (d, ahead) = (flat.length(), flat.normalize_or(tangent_frame(up).0));
    let angle = launch_angle(d, rise, shot.def().speed, crate::player::GRAVITY * shot.def().gravity);
    ahead * angle.cos() + up * angle.sin()
}

/// Lower launch angle that lands `d` blocks away and `rise` blocks higher
/// at speed `v` under gravity `g`.
fn launch_angle(d: f32, rise: f32, v: f32, g: f32) -> f32 {
    let v2 = v * v;
    let disc = v2 * v2 - g * (g * d * d + 2. * rise * v2);
    if disc < 0. || d < 1e-3 {
        return std::f32::consts::FRAC_PI_4;
    }
    ((v2 - disc.sqrt()) / (g * d)).atan()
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
    fn the_launch_angle_lands_on_the_mark() {
        let ember = Shot::Ember.def();
        let (v, g) = (ember.speed, crate::player::GRAVITY * ember.gravity);
        let reach = Kind::Cinderstilt.def().attack.reach;
        for (d, rise) in [(6.0, 0.0), (reach, -1.0), (reach, 2.0)] {
            let a = launch_angle(d, rise, v, g);
            let t = d / (v * a.cos());
            let y = v * a.sin() * t - 0.5 * g * t * t;
            assert!((y - rise).abs() < 1e-3, "{d} {rise}: landed at {y}");
        }
        assert_eq!(launch_angle(100.0, 0.0, v, g), std::f32::consts::FRAC_PI_4);
    }

    #[test]
    fn a_cinderstilt_keeps_its_distance_and_throws_after_a_wind_up() {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        let def = Kind::Cinderstilt.def();
        let fresh = |blocks: f32| {
            let mut mobs = Mobs::new(4);
            mobs.spawn(&world, Kind::Cinderstilt, at(pd, blocks), 51.01);
            mobs
        };
        // close by it backs away
        let mut mobs = fresh(3.0);
        for _ in 0..60 {
            mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0);
        }
        assert!(world.spec().blocks_between(mobs.list[0].body.dir, pd) > 4.0, "it backed off");
        // in range: a warning, a swelling throat, then a throw up and towards the player
        let mut mobs = fresh(10.0);
        let (mut warned, mut swelled, mut thrown) = (None, 0.0f32, None);
        for step in 0..120 {
            swelled = swelled.max(mobs.list[0].state.charge);
            for e in mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0) {
                match e {
                    MobEvent::Call { cry: Cry::Warn, .. } => warned = warned.or(Some(step)),
                    MobEvent::Shoot { shot, from, aim, owner, tonic } if thrown.is_none() => thrown = Some((step, shot, from, aim, owner, tonic)),
                    _ => {}
                }
            }
        }
        let (step, shot, from, aim, owner, tonic) = thrown.expect("it threw");
        assert!(swelled > 0.9 && warned.is_some_and(|w| w < step));
        assert!((step - warned.unwrap() + 1) as f32 / 60. >= def.attack.windup - 1e-3);
        assert_eq!((shot, owner, tonic), (Shot::Ember, mobs.list[0].id, None));
        assert!(aim.dot(from.normalize()) > 0.05, "thrown in an arc");
        assert!(aim.dot(toward(from.normalize(), pd)) > 0.5, "thrown at the player");
        // a hit while the throat swells cancels the throw
        let mut mobs = fresh(10.0);
        let mut throws = 0;
        for _ in 0..100 {
            if mobs.list[0].state.charge > 0.5 {
                mobs.hit(0, 1.0, pd);
            }
            let ev = mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0);
            throws += ev.iter().filter(|e| matches!(e, MobEvent::Shoot { .. })).count();
        }
        assert_eq!(throws, 0);
    }

    #[test]
    fn a_murkbrewer_swells_its_flasks_warns_and_throws_a_drag_burst() {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let pd = Vec3::new(0.3, 0.9, 0.1).normalize();
        let player = Body::new(&world, pd, 51.0001, 0.3, 1.8);
        let mut mobs = Mobs::new(4);
        mobs.spawn(&world, Kind::Murkbrewer, at(pd, 7.0), 51.01);
        let (mut warned, mut swelled, mut thrown) = (false, 0.0f32, None);
        for _ in 0..240 {
            swelled = swelled.max(mobs.list[0].state.charge);
            for e in mobs.update_safe(&world, &[&player], &[], -pd, &Spawning::OFF, 1.0 / 60.0) {
                match e {
                    MobEvent::Call { cry: Cry::Warn, .. } => warned |= thrown.is_none(),
                    MobEvent::Shoot { shot, from, tonic, .. } if thrown.is_none() => thrown = Some((shot, from, tonic)),
                    _ => {}
                }
            }
        }
        let (shot, from, tonic) = thrown.expect("it threw");
        assert!(warned && swelled > 0.9, "a warning and swelling flasks come first");
        assert_eq!(shot, Shot::Flask);
        assert_eq!(tonic.map(|t| (t.kind, t.thrown)), Some((crate::effects::Effect::Drag, true)));
        let feet = mobs.list[0].body.world_at(world.spec(), 0.0);
        let up = world.spec().layer_of_radius(from.length()) - world.spec().layer_of_radius(feet.length());
        assert!((0.8..1.3).contains(&up), "thrown from its back, {up} blocks up");
    }
}
