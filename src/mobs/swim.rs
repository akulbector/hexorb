//! Shared swimming behaviour for all aquatic creatures: 3D underwater steering,
//! water-staying boundary avoidance, and role-specific behaviours (schooling,
//! defensive inking, turtle beach nesting, raft following, and deep hunting).

use super::*;
use crate::defs::creatures::SwimRole;
use crate::world::{self, is_water_like};

/// One simulation step of an aquatic creature, returning `(horizontal_speed, desired_vy)`.
pub(super) fn step(
    m: &mut Mob,
    ctx: &StepCtx<'_>,
    i: usize,
    role: SwimRole,
    prey: Option<(usize, f32)>,
    r: [f32; 3],
    events: &mut Vec<MobEvent>,
) -> (f32, Option<f32>) {
    let w = ctx.world;
    let sea = w.spec().sea_level as f32;
    let in_water = water_cell(w, m.body.tile, m.body.y + m.body.height * 0.4);
    let floor_y = seabed_layer(w, m.body.tile, m.body.y.floor() as i32) as f32;
    let min_y = floor_y + 0.4;
    let max_y = (sea - 0.35).max(min_y);

    // Non-turtle sea creatures stranded on land flop gently toward water and lose health.
    if !in_water && role != SwimRole::ShoreEgg {
        if let Some(water_dir) = nearest_water_dir(w, m.body.tile, m.body.y.floor() as i32) {
            m.state.heading = toward(m.body.dir, water_dir);
        }
        m.state.health -= ctx.dt * 0.8;
        let hop = if m.body.on_ground && r[0] < 0.08 { Some(3.8) } else { None };
        return (1.2, hop);
    }

    let base_speed = m.state.kind.def().speed;
    let target_y;
    let mut speed = base_speed;

    match role {
        SwimRole::School => {
            if m.state.flee > 0.0 {
                if let Some((j, _)) = nearest_player(w.spec(), m.body.dir, ctx.players) {
                    m.state.heading = -toward(m.body.dir, ctx.players[j].dir);
                }
                speed = base_speed * 1.9;
            } else if let Some(kin) = kin_near(w.spec(), ctx.places, i) {
                let d_kin = w.spec().blocks_between(m.body.dir, kin);
                if d_kin > 3.2 {
                    let pull = toward(m.body.dir, kin);
                    m.state.heading = (m.state.heading * 0.72 + pull * 0.28).normalize_or(pull);
                } else if m.state.think <= 0.0 {
                    ai::turn(m, r);
                }
            } else if m.state.think <= 0.0 {
                ai::turn(m, r);
            }
            target_y = (sea - 2.2).clamp(min_y, max_y);
        }
        SwimRole::Ink => {
            if m.state.flee > 0.0 {
                if !m.state.inked {
                    m.state.inked = true;
                    events.push(MobEvent::InkCloud { pos: m.body.world_at(w.spec(), m.body.height * 0.5) });
                }
                if let Some((j, _)) = nearest_player(w.spec(), m.body.dir, ctx.players) {
                    m.state.heading = -toward(m.body.dir, ctx.players[j].dir);
                }
                speed = base_speed * 2.4;
                target_y = (min_y + 1.5).min(max_y);
            } else {
                m.state.inked = false;
                if m.state.think <= 0.0 {
                    ai::turn(m, r);
                }
                target_y = (floor_y + 2.5 + (r[1] - 0.5) * 2.0).clamp(min_y, max_y);
            }
        }
        SwimRole::ShoreEgg => {
            m.state.egg_cd = (m.state.egg_cd - ctx.dt).max(0.0);
            if !in_water {
                let k = m.body.y.floor() as i32;
                let under = w.get(m.body.tile, k - 1);
                if m.state.egg_cd <= 0.0 && under == world::SAND && w.get(m.body.tile, k) == world::AIR {
                    events.push(MobEvent::LayEgg { tile: m.body.tile, layer: k });
                    m.state.egg_cd = 180.0;
                }
                // After laying (or if wandering ashore), head back toward the water.
                if m.state.egg_cd > 0.0 {
                    if let Some(wd) = nearest_water_dir(w, m.body.tile, k) {
                        m.state.heading = toward(m.body.dir, wd);
                    }
                    return (base_speed * 0.55, None);
                }
                if let Some(sand_t) = find_nearby_sand_shore(w, m.body.tile) {
                    m.state.heading = toward(m.body.dir, w.grid.center(sand_t));
                    return (base_speed * 0.55, None);
                }
                return (base_speed * 0.4, None);
            }
            if m.state.egg_cd <= 0.0 && let Some(sand_t) = find_nearby_sand_shore(w, m.body.tile) {
                m.state.heading = toward(m.body.dir, w.grid.center(sand_t));
                target_y = sea + 0.2;
                speed = base_speed * 0.9;
                let vy = ((target_y - m.body.y) * 2.4).clamp(-1.8, 2.2);
                return (speed, Some(vy));
            }
            if m.state.think <= 0.0 {
                ai::turn(m, r);
            }
            target_y = (sea - 1.4).clamp(min_y, max_y);
        }
        SwimRole::RaftFollow => {
            let follow_raft = ctx
                .rafts
                .iter()
                .map(|&rd| (rd, w.spec().blocks_between(m.body.dir, rd)))
                .filter(|&(_, d)| d < 24.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((rdir, d)) = follow_raft {
                if d > 3.2 {
                    m.state.heading = toward(m.body.dir, rdir);
                    speed = (base_speed * 1.65).min(7.5);
                } else {
                    // Arc playfully alongside the raft.
                    let side = toward(m.body.dir, rdir).cross(m.body.dir).normalize_or(m.state.heading);
                    m.state.heading = (m.state.heading * 0.7 + side * 0.3).normalize_or(side);
                    speed = base_speed * 1.1;
                }
                target_y = (sea - 0.6).clamp(min_y, max_y);
            } else {
                if m.state.think <= 0.0 {
                    ai::turn(m, r);
                }
                target_y = (sea - 1.6).clamp(min_y, max_y);
            }
        }
        SwimRole::AmbushHunt => {
            let prey = prey.filter(|&(j, d)| d < 18.0 && (ctx.players[j].in_water || ctx.players[j].y <= sea + 0.5));
            if let Some((j, dist)) = prey {
                let p = ctx.players[j];
                m.state.heading = toward(m.body.dir, p.dir);
                target_y = p.y.clamp(min_y, max_y);
                if ai::melee(w.spec(), m, p, j, dist, ctx.dt, events) {
                    speed = 0.0;
                } else {
                    speed = if dist > 1.2 { base_speed * 1.4 } else { 0.0 };
                }
            } else {
                m.state.charge = 0.0;
                if m.state.think <= 0.0 {
                    ai::turn(m, r);
                }
                target_y = (floor_y + 2.2).clamp(min_y, (sea - 3.5).max(min_y));
            }
        }
    }

    // Keep aquatic creatures inside water columns by turning away from solid walls or shores.
    if speed > 0.0 && !water_ahead(w, m, m.state.heading) {
        let mut turned = false;
        for angle in [1.1, -1.1, 2.2, -2.2, std::f32::consts::PI] {
            let h = Quat::from_axis_angle(m.body.dir, angle) * m.state.heading;
            if water_ahead(w, m, h) {
                m.state.heading = h;
                turned = true;
                break;
            }
        }
        if !turned {
            speed = 0.0;
        }
    }

    let vy = ((target_y - m.body.y) * 2.2).clamp(-2.2, 2.2);
    (speed, Some(vy))
}

fn nearest_player(spec: &PlanetSpec, dir: Vec3, players: &[&Body]) -> Option<(usize, f32)> {
    players
        .iter()
        .enumerate()
        .map(|(j, p)| (j, spec.blocks_between(dir, p.dir)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

#[inline]
fn water_cell(w: &World, t: u32, y: f32) -> bool {
    is_water_like(w.get(t, y.floor() as i32))
}

fn water_ahead(w: &World, m: &Mob, heading: Vec3) -> bool {
    let k = (m.body.y + m.body.height * 0.4).floor() as i32;
    [0.6, 1.3].into_iter().all(|d| {
        let dir = (m.body.dir + heading * (d / w.spec().r_sea)).normalize();
        let tile = w.grid.locate_from(dir, m.body.tile);
        is_water_like(w.get(tile, k)) || is_water_like(w.get(tile, k + 1))
    })
}

fn seabed_layer(w: &World, t: u32, start_k: i32) -> i32 {
    let mut k = start_k.clamp(1, w.spec().layers - 2);
    for _ in 0..24 {
        if w.get(t, k - 1).is_solid() {
            return k;
        }
        if k <= 1 {
            break;
        }
        k -= 1;
    }
    k
}

fn nearest_water_dir(w: &World, tile: u32, k: i32) -> Option<Vec3> {
    let sea = w.spec().sea_level;
    for t in w.grid.ring(tile, 3) {
        if is_water_like(w.get(t, k)) || is_water_like(w.get(t, k - 1)) || is_water_like(w.get(t, sea)) {
            return Some(w.grid.center(t));
        }
    }
    None
}

/// Find a nearby open sand beach tile (at or just above sea level) where a turtle can lay eggs.
fn find_nearby_sand_shore(w: &World, tile: u32) -> Option<u32> {
    let sea = w.spec().sea_level;
    for t in w.grid.ring(tile, 6) {
        for k in sea..=sea + 2 {
            if w.get(t, k) == world::SAND && w.get(t, k + 1) == world::AIR && w.get(t, k + 2) == world::AIR {
                return Some(t);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    fn ocean_world() -> World {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 44);
        let sea = w.spec().sea_level;
        for t in w.tiles().collect::<Vec<_>>() {
            for k in 45..=sea {
                w.set_raw(t, k, world::WATER);
            }
            w.set_biome(t, world::biomes::SEA_SHALLOWS);
        }
        w
    }

    #[test]
    fn swimming_creatures_stay_in_water_and_school_together() {
        let w = ocean_world();
        let dir = w.grid.center(100);
        let (tx, _) = tangent_frame(dir);
        let p = Body::new(&w, dir, w.spec().sea_level as f32 - 2.0, 0.3, 1.8);
        let mut mobs = Mobs::new(11);
        let a = mobs.spawn(&w, Kind::ShoalFin, dir, w.spec().sea_level as f32 - 3.0);
        let b_dir = (dir + tx * (8.0 / w.spec().r_sea)).normalize();
        let b = mobs.spawn(&w, Kind::ShoalFin, b_dir, w.spec().sea_level as f32 - 3.0);
        let d0 = w.spec().blocks_between(mobs.list[a].body.dir, mobs.list[b].body.dir);
        for _ in 0..120 {
            mobs.update_safe(&w, &[&p], &[], dir, &Spawning::OFF, 1.0 / 60.0);
        }
        let d1 = w.spec().blocks_between(mobs.list[a].body.dir, mobs.list[b].body.dir);
        assert!(d1 < d0, "shoal fin should swim closer into a school ({d0:.2} -> {d1:.2})");
        assert!(mobs.list.iter().all(|m| m.body.y < w.spec().sea_level as f32));
    }

    #[test]
    fn ink_squid_releases_ink_cloud_and_flees_when_hit() {
        let w = ocean_world();
        let dir = w.grid.center(100);
        let p = Body::new(&w, dir, w.spec().sea_level as f32 - 2.0, 0.3, 1.8);
        let mut mobs = Mobs::new(17);
        let i = mobs.spawn(&w, Kind::InkSquid, dir, w.spec().sea_level as f32 - 3.0);
        assert!(mobs.hit(i, 2.0, dir));
        let ev = mobs.update_safe(&w, &[&p], &[], dir, &Spawning::OFF, 1.0 / 60.0);
        assert!(ev.iter().any(|e| matches!(e, MobEvent::InkCloud { .. })), "hit squid must ink");
    }

    #[test]
    fn sand_turtle_comes_ashore_and_lays_eggs_on_sand() {
        let mut w = ocean_world();
        let sea = w.spec().sea_level;
        let shore = 100u32;
        for t in w.grid.ring(shore, 1) {
            for k in 45..=sea {
                w.set_raw(t, k, world::SAND);
            }
            w.set_raw(t, sea + 1, world::AIR);
        }
        let dir = w.grid.center(shore);
        let p = Body::new(&w, dir, sea as f32 + 1.01, 0.3, 1.8);
        let mut mobs = Mobs::new(23);
        let i = mobs.spawn(&w, Kind::SandTurtle, dir, sea as f32 + 1.01);
        mobs.list[i].state.egg_cd = 0.0;
        let ev = mobs.update_safe(&w, &[&p], &[], dir, &Spawning::OFF, 1.0 / 60.0);
        assert!(ev.iter().any(|e| matches!(e, MobEvent::LayEgg { .. })), "sand turtle on sand must lay eggs");
    }

    #[test]
    fn tide_runner_follows_a_nearby_raft() {
        let w = ocean_world();
        let sea = w.spec().sea_level as f32;
        let dir = w.grid.center(100);
        let (tx, _) = tangent_frame(dir);
        let raft_dir = (dir + tx * (12.0 / w.spec().r_sea)).normalize();
        let p = Body::new(&w, raft_dir, sea + 0.1, 0.3, 1.8);
        let mut mobs = Mobs::new(29);
        mobs.spawn(&w, Kind::TideRunner, dir, sea - 1.5);
        mobs.rafts = vec![raft_dir];
        let d0 = w.spec().blocks_between(mobs.list[0].body.dir, raft_dir);
        for _ in 0..90 {
            mobs.rafts = vec![raft_dir];
            mobs.update_safe(&w, &[&p], &[], dir, &Spawning::OFF, 1.0 / 60.0);
        }
        let d1 = w.spec().blocks_between(mobs.list[0].body.dir, raft_dir);
        assert!(d1 < d0 - 2.0, "tide runner should swim toward raft ({d0:.2} -> {d1:.2})");
    }

    #[test]
    fn trench_maw_hunts_and_strikes_underwater_players() {
        let w = ocean_world();
        let sea = w.spec().sea_level as f32;
        let dir = w.grid.center(100);
        let (tx, _) = tangent_frame(dir);
        let near = (dir + tx * (4.0 / w.spec().r_sea)).normalize();
        let mut p = Body::new(&w, dir, sea - 4.0, 0.3, 1.8);
        p.in_water = true;
        let mut mobs = Mobs::new(31);
        mobs.spawn(&w, Kind::TrenchMaw, near, sea - 4.0);
        let mut hits = 0;
        for _ in 0..360 {
            for e in mobs.update_safe(&w, &[&p], &[], dir, &Spawning::OFF, 1.0 / 60.0) {
                if matches!(e, MobEvent::HitPlayer { .. }) {
                    hits += 1;
                }
            }
        }
        assert!(hits > 0, "trench maw must hunt and bite underwater player");
    }
}
