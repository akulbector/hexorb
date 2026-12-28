//! Behaviour for buildable helper constructs: Iron wardens and Driftlings.
use super::*;

/// Hostile detection range for an Iron warden, in blocks.
const WARDEN_RANGE: f32 = 18.0;
/// Hostile detection range for a Driftling, in blocks.
const DRIFTLING_RANGE: f32 = 16.0;
/// Max vertical gap between a construct and a target it engages.
const MAX_VERT: f32 = 6.0;
/// Seconds between harmless pellet throws by a Driftling.
const PELLET_CD: f32 = 1.6;
/// Seconds a hostile creature stays drawn toward a Driftling after a pellet hit.
pub const TAUNT_SECS: f32 = 6.0;

/// Step one construct (`IronWarden` or `Driftling`), returning horizontal speed.
pub(super) fn step(
    m: &mut Mob,
    ctx: &StepCtx<'_>,
    r: [f32; 3],
    events: &mut Vec<MobEvent>,
    bites: &mut Vec<(u32, Blow)>,
) -> f32 {
    let cheer = m.state.bond.cheer;
    m.state.bond.cheer = (cheer.abs() - ctx.dt).max(0.) * cheer.signum();
    match m.state.kind {
        Kind::IronWarden => step_warden(m, ctx, r, events, bites),
        Kind::Driftling => step_driftling(m, ctx, r, events),
        _ => 0.,
    }
}

/// Find the closest hostile creature or raider within `range` blocks.
fn nearest_hostile(m: &Mob, ctx: &StepCtx<'_>, range: f32) -> Option<(u32, Vec3, f32, f32)> {
    let spec = ctx.world.spec();
    ctx.gathered
        .hostiles
        .iter()
        .filter(|&&(id, _, y)| id != m.id && (y - m.body.y).abs() < MAX_VERT)
        .map(|&(id, dir, y)| (id, dir, y, spec.blocks_between(m.body.dir, dir)))
        .filter(|&(_, _, _, d)| d < range)
        .min_by(|a, b| a.3.total_cmp(&b.3))
}

fn patrol(m: &mut Mob, ctx: &StepCtx<'_>, r: [f32; 3], walk_speed: f32) -> f32 {
    if m.state.think <= 0. {
        ai::turn(m, r);
        m.state.idle = r[1] < 0.55;
    }
    if m.state.idle {
        return 0.;
    }
    if m.body.on_ground && !ai::safe_path(m, ctx.world, m.state.heading) {
        m.body.vel = Vec3::ZERO;
        for angle in [1.15, -1.15, std::f32::consts::PI] {
            let h = Quat::from_axis_angle(m.body.dir, angle) * m.state.heading;
            if ai::safe_path(m, ctx.world, h) {
                m.state.heading = h;
                return walk_speed;
            }
        }
        return 0.;
    }
    walk_speed
}

fn step_warden(
    m: &mut Mob,
    ctx: &StepCtx<'_>,
    r: [f32; 3],
    events: &mut Vec<MobEvent>,
    bites: &mut Vec<(u32, Blow)>,
) -> f32 {
    let def = m.state.kind.def();
    let a = def.attack;
    let Some((foe_id, foe_dir, foe_y, dist)) = nearest_hostile(m, ctx, WARDEN_RANGE) else {
        m.state.charge = 0.;
        return patrol(m, ctx, r, def.speed * 0.45);
    };
    m.state.heading = toward(m.body.dir, foe_dir);
    let level = (foe_y - m.body.y).abs() < 2.2;
    if m.state.charge > 0. {
        m.state.charge += ctx.dt / a.windup;
        if m.state.charge < 1. {
            return 0.;
        }
        m.state.charge = 0.;
        m.state.attack_cd = a.cooldown;
        if dist < a.reach * 1.25 && level {
            bites.push((foe_id, Blow { damage: a.damage * m.state.effects.attack(), knockback: a.knockback, from: m.body.dir }));
        }
        return 0.;
    }
    if dist < a.reach && level && m.state.attack_cd <= 0. {
        m.state.charge = ctx.dt / a.windup;
        if def.warn.is_some() {
            events.push(m.cry(ctx.world.spec(), Cry::Warn));
        }
        return 0.;
    }
    if dist > 1.3 { def.speed } else { 0. }
}

fn step_driftling(
    m: &mut Mob,
    ctx: &StepCtx<'_>,
    r: [f32; 3],
    events: &mut Vec<MobEvent>,
) -> f32 {
    // Leave a thin snow (collar 0) or silt (collar 1) trail on dry solid ground.
    if m.body.on_ground && !m.body.in_water && !m.body.in_lava {
        let k = m.body.y.round() as i32;
        if k > 0
            && ctx.world.get(m.body.tile, k) == crate::defs::blocks::AIR
            && ctx.world.get(m.body.tile, k - 1).is_opaque()
        {
            let block = if m.state.bond.collar == 1 {
                crate::defs::blocks::SILT_TRACE
            } else {
                crate::defs::blocks::RIME_TRACE
            };
            events.push(MobEvent::Trail { tile: m.body.tile, layer: k, block });
        }
    }
    let def = m.state.kind.def();
    let Some((_, foe_dir, foe_y, dist)) = nearest_hostile(m, ctx, DRIFTLING_RANGE) else {
        m.state.charge = 0.;
        return patrol(m, ctx, r, def.speed * 0.55);
    };
    let to_foe = toward(m.body.dir, foe_dir);
    m.state.heading = to_foe;
    if m.state.attack_cd <= 0. && dist >= 2.0 {
        m.state.attack_cd = PELLET_CD;
        let spec = ctx.world.spec();
        let from = m.body.world_at(spec, m.body.height * 0.72);
        let to = foe_dir * spec.radius(foe_y + 0.9);
        let diff = to - from;
        let aim = (diff + m.body.dir * (diff.length() * 0.14)).normalize_or(to_foe);
        events.push(MobEvent::Shoot {
            owner: m.id,
            shot: crate::defs::shots::Shot::Pellet,
            from,
            aim,
            tonic: None,
        });
        if def.release.is_some() {
            events.push(m.cry(spec, Cry::Release));
        }
    }
    // Back away if the foe gets close so the Driftling lures it outward.
    if dist < 6.0 {
        let away = -to_foe;
        if !m.body.on_ground || ai::safe_path(m, ctx.world, away) {
            m.state.heading = away;
            return def.speed;
        }
        return 0.;
    }
    if dist > 11.5 { def.speed * 0.8 } else { 0. }
}

/// If a hostile or raider creature is currently taunted by a living Driftling,
/// chase and strike that construct instead of players.
pub(super) fn chase_taunt(
    m: &mut Mob,
    ctx: &StepCtx<'_>,
    bites: &mut Vec<(u32, Blow)>,
) -> Option<f32> {
    let (target_id, _) = m.state.taunt?;
    let &(_, dir, y) = ctx.gathered.constructs.iter().find(|&&(id, _, _)| id == target_id)?;
    let spec = ctx.world.spec();
    let dist = spec.blocks_between(m.body.dir, dir);
    if dist > 24.0 {
        m.state.taunt = None;
        return None;
    }
    m.state.heading = toward(m.body.dir, dir);
    let def = m.state.kind.def();
    let a = def.attack;
    if a.damage > 0. && dist < a.reach.max(1.8) && (y - m.body.y).abs() < 2.0 && m.state.attack_cd <= 0. {
        m.state.attack_cd = a.cooldown.max(0.8);
        bites.push((target_id, Blow { damage: a.damage * m.state.effects.attack(), knockback: a.knockback, from: m.body.dir }));
        return Some(0.);
    }
    Some(if dist > 1.2 { def.speed } else { 0. })
}
