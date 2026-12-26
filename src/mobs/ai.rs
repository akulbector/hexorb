use super::*;

fn turn(m: &mut Mob, r: [f32; 3]) {
    m.state.think = 2. + r[0] * 4.;
    m.state.heading = Quat::from_axis_angle(m.body.dir, (r[2] - 0.5) * 3.) * m.state.heading;
}

pub(super) fn wander(m: &mut Mob, player: &Body, r: [f32; 3]) -> f32 {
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

pub(super) fn chase(m: &mut Mob, players: &[&Body], prey: Option<(usize, f32)>, r: [f32; 3], events: &mut Vec<MobEvent>) -> f32 {
    let Some((target, dist)) = prey.filter(|(_, d)| *d < 22.) else {
        if m.state.think <= 0. {
            turn(m, r);
        }
        return 1.6;
    };
    let p = players[target];
    m.state.heading = toward(m.body.dir, p.dir);
    if dist < 1.25 && (p.y - m.body.y).abs() < 1.6 && m.state.attack_cd <= 0. {
        m.state.attack_cd = 1.;
        events.push(MobEvent::HitPlayer {
            target,
            damage: 3.,
            from: m.body.dir,
        });
    }
    if dist > 1. {
        m.state.kind.def().speed
    } else {
        0.
    }
}

pub(super) fn advance(m: &mut Mob, world: &World, speed: f32, dt: f32) {
    m.state.heading = (m.state.heading - m.body.dir * m.state.heading.dot(m.body.dir)).normalize_or(tangent_frame(m.body.dir).0);
    let wish = m.state.heading * speed;
    let jump = if m.body.blocked && m.body.on_ground && speed > 0.0 { Some(8.0) } else { None };
    let (gravity, over) = if m.body.swimming() {
        (0.0, Some((m.body.vy + 12.0 * dt).min(2.0)))
    } else {
        (28.0, None)
    };
    let accel = if m.body.on_ground { 10.0 } else { 3.0 };
    let q = m.body.step(world, wish, accel, gravity, jump, over, dt);
    m.state.heading = q * m.state.heading;
}
