//! The heart gates of Cinderdeep and the heartseeker that finds them.
//!
//! Each gate has three sockets. A heartkey set into a socket stays there
//! (the socket's `kindle` row); once all three hold a key the gate opens
//! for good and its centre fills with gate light, which leads to
//! Hollowheart like a well (travel.rs). The opened gate is kept in the
//! world's edits and in the wells list, so nothing else is saved for it.
//! Only a host or a lone player opens gates; guests see the new blocks.

use super::*;
use crate::defs::blocks::{GATE_LIGHT, GATE_SOCKET_SET};
use crate::defs::realms::RealmId;
use world::heart;

/// Steps between checks of the sockets.
const CHECK_EVERY: u64 = 30;
/// Layers of light over a gate's paving.
const GATE_LIGHT_TALL: i32 = 3;

/// Whether stepping into block `b` starts a journey.
pub(super) fn leads_away(b: world::Block) -> bool {
    b == crate::defs::blocks::WELL_LIGHT || b.def().leads.is_some()
}

impl Game {
    /// The cells over the gate centres, or over the keep's centre, in the
    /// loaded land of the realm in place.
    pub(super) fn heart_cells(&self) -> impl Iterator<Item = (u32, i32)> + '_ {
        let w = &self.realm.world;
        w.loaded_regions().flat_map(|r| w.region(r).into_iter().flat_map(|reg| reg.heart.iter().copied()))
    }

    /// Every half second in Cinderdeep, on a host or alone: open each
    /// loaded gate whose three sockets hold keys.
    pub(super) fn step_gates(&mut self) {
        if self.realm.id != RealmId::CORE || self.role.is_guest() || !self.sim_steps.is_multiple_of(CHECK_EVERY) {
            return;
        }
        let w = &self.realm.world;
        let centres = heart::gate_centres(&w.grid.lat, w.seed);
        let shut: Vec<(u32, i32)> = self
            .heart_cells()
            .filter(|&(t, k)| {
                w.get(t, k) != GATE_LIGHT && centres.iter().position(|&c| c == t).is_some_and(|g| heart::gate_sockets(&w.grid.lat, w.seed, g).iter().all(|&s| w.get(s, k + 2) == GATE_SOCKET_SET))
            })
            .collect();
        for c in shut {
            self.open_gate(c);
        }
    }

    fn open_gate(&mut self, (t, k): (u32, i32)) {
        for up in 0..GATE_LIGHT_TALL {
            self.change_block(t, k + up, GATE_LIGHT);
        }
        self.wells.record((self.realm.id, t, k));
        let pos = self.realm.world.grid.center(t) * self.realm.world.spec().radius(k as f32 + 1.0);
        self.particles.emit(crate::particles::ParticleKind::WellGlow, pos, None, self.settings.particles, t);
        self.audio.play(Sfx::GateOpen);
        if self.here() {
            self.say("Gate opened");
        }
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == RealmId::CORE) {
                c.conn.send(&crate::net::Msg::Notice { text: "Gate opened".into() });
            }
        }
        self.smoke_note(|| format!("opened the gate at {t}/{k}"));
    }

    /// Where the heartseeker points: in Cinderdeep the nearest gate, in
    /// Hollowheart the keep, elsewhere the nearest well.
    pub(super) fn seeker_goal(&self) -> Option<Vec3> {
        let w = &self.realm.world;
        let me = self.player.body.dir;
        let far = |d: &Vec3| w.spec().blocks_between(*d, me);
        match self.realm.id {
            RealmId::CORE => heart::gate_centres(&w.grid.lat, w.seed).into_iter().map(|t| w.grid.center(t)).min_by(|a, b| far(a).total_cmp(&far(b))),
            RealmId::HOLLOW => Some(w.grid.center(heart::keep_centre(&w.grid.lat, w.seed))),
            _ => self.nearest_well(),
        }
    }

    /// With a heartseeker held: a gold mark on the strip at the top of the
    /// screen, left or right as the goal lies, growing as it nears.
    pub(super) fn draw_seeker(&self, hud: &mut Hud) {
        if !self.held().def().seeks || self.travel.is_some() {
            return;
        }
        let Some(to) = self.seeker_goal() else { return };
        let s = hud.scale;
        let (cx, top) = (hud.w * 0.5, travel::wayglass_top(hud.w, s));
        let half = 120.0 * s;
        hud.rect(cx - half, top + 5.0 * s, cx + half, top + 7.0 * s, [0.0, 0.0, 0.0, 0.45]);
        let up = self.player.up();
        let flat = (to - up * to.dot(up)).normalize_or_zero();
        let fwd = self.player.heading;
        let angle = fwd.cross(flat).dot(up).atan2(fwd.dot(flat));
        let x = cx - (angle / std::f32::consts::PI).clamp(-1.0, 1.0) * half;
        let d = self.realm.world.spec().blocks_between(to, up);
        // the dot beats, faster the nearer the gate is
        let beat = (self.sim_steps as f32 * STEP * seeker_beat(d) * std::f32::consts::TAU).sin().max(0.0);
        let r = (9.0 - (d / 300.0).min(1.0) * 4.0 + beat * 2.5) * s;
        let g = crate::defs::blocks::GATE_GLOW;
        hud.hex(x, top + 6.0 * s, r + 1.5 * s, [0.08, 0.04, 0.12, 0.9]);
        hud.hex(x, top + 6.0 * s, r, [g[0], g[1], g[2], 1.0]);
    }
}

/// Beats a second of the heartseeker's dot `d` blocks from a gate: one
/// every two seconds far away, rising to four a second close by.
pub(super) fn seeker_beat(d: f32) -> f32 {
    let near = 1.0 - ((d - 8.0) / 400.0).clamp(0.0, 1.0);
    0.5 + 3.5 * near * near
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{blocks, items};

    fn core_game() -> (Game, heart::GatePlan) {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.enter_realm(RealmId::CORE, Vec3::Y, 120.0);
        let [plan, ..] = heart::gate_plans(&g.realm.world.grid.lat, g.realm.world.seed);
        let dir = g.realm.world.grid.center(plan.centre);
        g.enter_realm(RealmId::CORE, dir, 120.0);
        let map = world::stream::RegionMap::new(&g.realm.world.grid);
        g.realm.world.load_near(&map, &[dir], 30.0, 2);
        (g, plan)
    }

    fn check(g: &mut Game) {
        for _ in 0..CHECK_EVERY {
            g.sim_steps += 1;
            g.step_gates();
        }
    }

    #[test]
    fn three_heartkeys_open_a_gate_for_good() {
        let (mut g, plan) = core_game();
        let (t, k) = g.heart_cells().find(|c| c.0 == plan.centre).expect("the gate's centre is loaded");
        assert_eq!(g.realm.world.get(t, k - 1), blocks::GATE_STONE);
        let sockets = plan.sockets.map(|s| (s, k + 2));
        assert!(sockets.iter().all(|&(s, j)| g.realm.world.get(s, j) == blocks::GATE_SOCKET));
        g.inv.add(items::HEARTKEY, 3);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == items::HEARTKEY).unwrap();
        for (i, &(s, j)) in sockets.iter().enumerate() {
            let body = crate::player::Body::new(&g.realm.world, g.realm.world.grid.center(s), j as f32 - 2.0, 0.3, 1.8);
            assert!(farm::use_in_mode(false, &mut g.realm.world, &mut g.inv, g.hotbar, &body, (s, j)), "a key goes in socket {i}");
            check(&mut g);
            let open = g.realm.world.get(t, k) == GATE_LIGHT;
            assert_eq!(open, i == 2, "the gate opens with the third key only");
        }
        assert_eq!(g.inv.count(items::HEARTKEY), 0);
        assert!(g.wells.get((RealmId::CORE, t, k)).is_some(), "the open gate is kept with the wells");
        assert!(!blocks::GATE_SOCKET_SET.def().breakable() && !blocks::GATE_STONE.def().breakable(), "nobody can shut a gate again");
        assert!(leads_away(g.realm.world.get(t, k)));
        assert_eq!(g.realm.world.get(t, k).def().leads, Some(RealmId::HOLLOW));
    }

    #[test]
    fn the_seeker_points_at_the_nearest_gate_and_then_the_keep() {
        let (mut g, plan) = core_game();
        let goal = g.seeker_goal().unwrap();
        assert!(goal.dot(g.realm.world.grid.center(plan.centre)) > 0.9999, "the gate the player stands by");
        g.enter_realm(RealmId::HOLLOW, Vec3::X, 120.0);
        let keep = heart::keep_plan(&g.realm.world.grid.lat, g.realm.world.seed);
        assert!(g.seeker_goal().unwrap().dot(g.realm.world.grid.center(keep.centre)) > 0.9999);
        assert!(items::HEARTSEEKER.def().seeks && !craft::WAYGLASS.def().seeks);
        // the dot beats faster as the gate comes nearer
        let beats: Vec<f32> = [1000.0, 300.0, 100.0, 30.0, 5.0].map(seeker_beat).to_vec();
        assert!(beats.windows(2).all(|w| w[0] < w[1]), "{beats:?}");
        assert_eq!((seeker_beat(1000.0), seeker_beat(5.0)), (0.5, 4.0));
    }
}
