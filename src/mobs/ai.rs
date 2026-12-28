use super::*;

pub(super) fn turn(m: &mut Mob, r: [f32; 3]) {
    m.state.think = 2. + r[0] * 4.;
    m.state.heading = Quat::from_axis_angle(m.body.dir, (r[2] - 0.5) * 3.) * m.state.heading;
}

pub(super) fn safe_path(m: &Mob, world: &World, heading: Vec3) -> bool {
    let b = &m.body;
    let k = b.y.floor() as i32;
    // Check both the next step and braking distance, even when crossing
    // narrow corners of a hex. One layer up or down is walkable.
    [0.22, 0.55, 0.92].into_iter().all(|d| {
        let tile = world.grid.locate_from((b.dir + heading * (d / world.spec().r_sea)).normalize(), b.tile);
        !(k - 1..=k + 1).any(|j| world::is_lava(world.get(tile, j))) && (k - 2..=k).any(|j| world.get(tile, j).is_solid())
    })
}

pub(super) fn wander(m: &mut Mob, world: &World, player: &Body, r: [f32; 3]) -> f32 {
    let speed = choose_heading(m, player, r);
    if speed > 0. && m.body.on_ground && !safe_path(m, world, m.state.heading) {
        m.body.vel = Vec3::ZERO;
        for angle in [1.15, -1.15, std::f32::consts::PI] {
            let heading = Quat::from_axis_angle(m.body.dir, angle) * m.state.heading;
            if safe_path(m, world, heading) {
                m.state.heading = heading;
                return speed;
            }
        }
        return 0.;
    }
    speed
}

fn choose_heading(m: &mut Mob, player: &Body, r: [f32; 3]) -> f32 {
    if m.state.flee > 0. {
        m.state.heading = -toward(m.body.dir, player.dir);
        return 4.;
    }
    if m.state.think <= 0. {
        turn(m, r);
        m.state.idle = r[1] < 0.4;
    }
    if m.state.idle {
        0.
    } else {
        m.state.kind.def().speed
    }
}

pub(super) fn chase(spec: &PlanetSpec, m: &mut Mob, players: &[&Body], prey: Option<(usize, f32)>, r: [f32; 3], dt: f32, events: &mut Vec<MobEvent>) -> f32 {
    let Some((target, dist)) = prey.filter(|(_, d)| *d < 22.) else {
        m.state.charge = 0.;
        if m.state.think <= 0. {
            turn(m, r);
        }
        return 1.6;
    };
    m.state.heading = toward(m.body.dir, players[target].dir);
    if melee(spec, m, players[target], target, dist, dt, events) {
        return 0.;
    }
    if dist > 1. {
        m.state.kind.def().speed
    } else {
        0.
    }
}

/// Start a wind-up when `target` (player index `who`, `dist` blocks away)
/// is in reach, and strike when it ends if they are still close. Returns
/// true while winding up; the creature stands still then.
pub(super) fn melee(spec: &PlanetSpec, m: &mut Mob, target: &Body, who: usize, dist: f32, dt: f32, events: &mut Vec<MobEvent>) -> bool {
    let a = m.state.kind.def().attack;
    let level = (target.y - m.body.y).abs() < 1.6;
    if m.state.charge > 0. {
        m.state.charge += dt / a.windup;
        if m.state.charge < 1. {
            return true;
        }
        m.state.charge = 0.;
        m.state.attack_cd = a.cooldown;
        // stepping back a little during the wind-up is enough to dodge
        if dist < a.reach * 1.2 && level {
            let blow = crate::combat::Blow { damage: a.damage * m.state.effects.attack(), knockback: a.knockback, from: m.body.dir };
            events.push(MobEvent::HitPlayer { target: who, blow });
        }
        return false;
    }
    if dist < a.reach && level && m.state.attack_cd <= 0. {
        m.state.charge = dt / a.windup;
        if m.state.kind.def().warn.is_some() {
            events.push(m.cry(spec, Cry::Warn));
        }
        return true;
    }
    false
}

pub(super) fn advance_with_vy(m: &mut Mob, world: &World, speed: f32, swim_vy: Option<f32>, dt: f32) {
    m.state.heading = (m.state.heading - m.body.dir * m.state.heading.dot(m.body.dir)).normalize_or(tangent_frame(m.body.dir).0);
    let wish = m.state.heading * speed;
    let jump = if m.body.blocked && m.body.on_ground && speed > 0.0 && swim_vy.is_none() { Some(8.0) } else { None };
    let (gravity, over) = if let Some(vy) = swim_vy {
        (0.0, Some(vy))
    } else if m.body.swimming() && m.state.kind.def().swims {
        (0.0, Some((m.body.vy + 12.0 * dt).min(2.0)))
    } else {
        (28.0, None)
    };
    let accel = if swim_vy.is_some() { 8.0 } else if m.body.on_ground { 10.0 } else { 3.0 };
    let mut motion = crate::player::Move { wish_vel: wish, accel, gravity, jump_vy: jump, vy_override: over };
    m.state.effects.motion(&mut motion, m.body.vy);
    let q = m.body.step(world, motion, dt);
    m.state.heading = q * m.state.heading;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grazers_walk_flee_and_turn_before_cliffs_and_lava() {
        let mut w = World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let tile = 500;
        let next = w.grid.neighbors(tile)[0];
        let dir = w.grid.center(tile);
        let heading = toward(dir, w.grid.center(next));
        let player = Body::new(&w, (dir - heading * 0.02).normalize(), 51., 0.3, 1.8);
        let mut mobs = Mobs::new(9);
        for &kind in Kind::ALL.iter().filter(|k| !k.hostile() && !matches!(k.def().behaviour, Behaviour::Provoked | Behaviour::Hive | Behaviour::Construct)) {
            let i = mobs.spawn(&w, kind, dir, 51.);
            let m = &mut mobs.list[i];
            m.body.on_ground = true;
            m.state.think = 0.;
            m.state.heading = heading;
            assert_eq!(wander(m, &w, &player, [0.5; 3]), kind.def().speed);
            mobs.hit(i, 1., player.dir);
            let m = &mut mobs.list[i];
            assert!(wander(m, &w, &player, [0.; 3]) > kind.def().speed && m.state.heading.dot(heading) > 0.99);
            assert_eq!(m.state.flee, 3.);
            for hazard in [world::LAVA, world::AIR] {
                w.set_raw(next, 50, hazard);
                w.set_raw(next, 49, world::AIR);
                assert!(!safe_path(m, &w, heading));
                wander(m, &w, &player, [0.; 3]);
                assert!(safe_path(m, &w, m.state.heading));
                w.set_raw(next, 50, world::STONE);
                w.set_raw(next, 49, world::STONE);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn only_swimmers_float_in_deep_water(){
    let mut w=World::flat(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()),50);
    let dir=w.grid.center(100);
    for k in 51..=56{w.set_edit(100,k,world::WATER);}
    let mut a=Mobs::new(9);
    let p=Body::new(&w,dir,51.,0.3,1.8);
    for kind in [Kind::Cow,Kind::Dunestrider]{a.spawn(&w,kind,dir,51.1);}
    for _ in 0..12{a.update_safe(&w,&[&p],&[],dir,&Spawning::OFF,1./60.);}
    assert!(a.list[0].body.y>a.list[1].body.y);
    assert_eq!(a.list[0].state.health,Kind::Cow.def().health);
    assert!(a.list[1].state.health<Kind::Dunestrider.def().health);
}
