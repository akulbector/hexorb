//! The two behaviours of Cinderdeep creatures that neither flee nor hunt.
//! A `Provoked` creature grazes until it or one of its kind close by is
//! hit, then chases the nearest player and strikes until it calms down. A
//! `Trade` creature keeps away from players unless they hold what it
//! wants; then it comes close, and the player can hand it over (`tend`).
use super::*;

/// Seconds a provoked creature stays angry after the last hit.
pub(super) const ANGER: f32 = 12.0;
/// Others of its kind this many blocks away or nearer are provoked too.
const HERD_RANGE: f32 = 10.0;
/// A shy creature moves off from players nearer than this many blocks.
pub(super) const SHY: f32 = 5.0;
/// An angry creature runs this many times its grazing speed.
const RAGE_SPEED: f32 = 2.0;

pub(super) fn provoked(m: &mut Mob, s: &Senses, player: &Body, events: &mut Vec<MobEvent>) -> f32 {
    m.state.anger = (m.state.anger - s.dt).max(0.0);
    if m.state.anger <= 0.0 {
        m.state.charge = 0.0;
        return ai::wander(m, s.world, player, s.r);
    }
    ai::chase(s.world.spec(), m, s.players, s.prey, s.r, s.dt, events) * RAGE_SPEED
}

pub(super) fn shy(m: &mut Mob, ctx: &StepCtx, player: &Body, r: [f32; 3]) -> f32 {
    if let Some(speed) = m.follow(ctx) {
        return speed;
    }
    if m.state.flee <= 0.0 && ctx.world.spec().blocks_between(m.body.dir, player.dir) < SHY {
        m.state.heading = -toward(m.body.dir, player.dir);
        return if ai::safe_path(m, ctx.world, m.state.heading) { m.state.kind.def().speed } else { 0.0 };
    }
    ai::wander(m, ctx.world, player, r)
}

impl Mobs {
    /// Mob `i` was hit: it and the others of its kind close by get angry.
    pub(super) fn provoke(&mut self, spec: &PlanetSpec, i: usize) {
        let (kind, dir) = (self.list[i].state.kind, self.list[i].body.dir);
        for m in self.list.iter_mut().filter(|m| m.state.kind == kind && spec.blocks_between(m.body.dir, dir) <= HERD_RANGE) {
            m.state.anger = ANGER;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;

    fn ground() -> World {
        World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50)
    }

    /// Run `secs` of steps and count the strikes on the player.
    fn run(mobs: &mut Mobs, w: &World, p: &Body, secs: f32) -> usize {
        let mut hits = 0;
        for _ in 0..(secs * 60.0) as usize {
            hits += mobs.update_safe(w, &[p], &[], -p.dir, &Spawning::OFF, 1.0 / 60.0).iter().filter(|e| matches!(e, MobEvent::HitPlayer { .. })).count();
        }
        hits
    }

    #[test]
    fn slag_rams_leave_players_alone_until_one_of_them_is_hit() {
        let w = ground();
        let pd = w.grid.center(900);
        let (e1, _) = tangent_frame(pd);
        let at = |d: f32| Quat::from_axis_angle(pd.cross(e1).normalize(), d / w.spec().r_sea) * pd;
        let p = Body::new(&w, pd, 51.0, 0.3, 1.8);
        let mut mobs = Mobs::new(4);
        mobs.spawn(&w, Kind::SlagRam, at(2.0), 51.01);
        mobs.spawn(&w, Kind::SlagRam, at(5.0), 51.01);
        mobs.spawn(&w, Kind::SlagRam, at(-40.0), 51.01);
        assert!(!Kind::SlagRam.hostile());
        assert_eq!(run(&mut mobs, &w, &p, 6.0), 0, "a calm ram never strikes");
        assert!(mobs.hit(0, 1.0, pd));
        let (near, far) = (mobs.list[1].state.anger, mobs.list[2].state.anger);
        assert!(near > 0.0 && far == 0.0, "only the herd close by is provoked: {near} {far}");
        assert!(run(&mut mobs, &w, &p, 8.0) > 0, "angry rams strike");
        // the anger fades and they graze again
        run(&mut mobs, &w, &p, ANGER);
        assert!(mobs.list.iter().all(|m| m.state.anger == 0.0));
        assert_eq!(run(&mut mobs, &w, &p, 6.0), 0);
    }

    #[test]
    fn a_shardshell_keeps_away_until_a_player_holds_a_cinder_pearl_and_trades_for_it() {
        let w = ground();
        let pd = w.grid.center(900);
        let (e1, _) = tangent_frame(pd);
        let at = |d: f32| Quat::from_axis_angle(pd.cross(e1).normalize(), d / w.spec().r_sea) * pd;
        let p = Body::new(&w, pd, 51.0, 0.3, 1.8);
        let mut mobs = Mobs::new(4);
        mobs.spawn(&w, Kind::Shardshell, at(3.0), 51.01);
        run(&mut mobs, &w, &p, 3.0);
        let away = w.spec().blocks_between(mobs.list[0].body.dir, pd);
        assert!(away > 3.5, "it moves off: {away}");
        let t = Kind::Shardshell.def().trade.as_ref().unwrap();
        mobs.held[0] = t.want;
        run(&mut mobs, &w, &p, 4.0);
        let near = w.spec().blocks_between(mobs.list[0].body.dir, pd);
        assert!(near < 2.5, "it comes to the pearl: {near}");
        let mut inv = crate::craft::Inventory::new();
        inv.add(t.want, 1);
        let id = mobs.list[0].id;
        assert!(mobs.tend(&w, &mut inv, 0, &p, id, 0));
        assert_eq!((inv.count(t.want), inv.count(t.give)), (0, t.count));
        assert!(mobs.list[0].state.herd.kept, "a creature traded with stays");
        assert!(!mobs.tend(&w, &mut inv, 0, &p, id, 0), "nothing to give");
    }
}
