//! The goal in Cinderdeep: the ember hearth. Its three braziers stand
//! twelve tiles from it and each burns for twenty seconds once lit with a
//! cinder. When all three burn at once the hearth is kindled for good:
//! the braziers and the hearth stay lit, and from then on no hostile
//! creature appears near a lit well on the surface. One player can run
//! between the braziers in time; two or three share the work.
//!
//! The `hearth` section of the save is u8 version (1), u8 kindled (0 or 1).

use super::*;
use crate::defs::blocks::{BRAZIER_KINDLED, BRAZIER_LIT, HEARTH_LIT};
use crate::defs::realms::RealmId;
use crate::net::{R, W};

pub(super) const SECTION: &str = "hearth";
/// Steps between checks of the braziers.
const CHECK_EVERY: u64 = 30;
/// Blocks from the hearth within which the wayglass points at the nearest
/// brazier that is not burning.
const BRAZIER_GUIDE: f32 = 40.0;
/// Most surface wells that keep hostile creatures away.
pub(super) const WARDS: usize = 8;

pub(super) fn encode(kindled: bool) -> Vec<u8> {
    let mut w = W::default();
    w.u8(1);
    w.u8(kindled as u8);
    w.0
}

pub(super) fn decode(data: &[u8]) -> Result<bool, String> {
    let mut r = R::new(data);
    if r.u8()? != 1 {
        return Err("Unknown hearth format".into());
    }
    let kindled = match r.u8()? {
        0 => false,
        1 => true,
        _ => return Err("Bad hearth flag".into()),
    };
    if !r.done() {
        return Err("Extra hearth bytes".into());
    }
    Ok(kindled)
}

impl Game {
    /// The hearth and brazier cells in the loaded land of the realm in place.
    fn hearth_cells(&self) -> impl Iterator<Item = (u32, i32)> + '_ {
        let w = &self.realm.world;
        w.loaded_regions().flat_map(|r| w.region(r).into_iter().flat_map(|reg| reg.hearth.iter().copied()))
    }

    /// Every half second in Cinderdeep, on a host or alone: kindle the
    /// hearth if all three braziers burn.
    pub(super) fn step_hearth(&mut self) {
        if self.kindled || self.realm.id != RealmId::CORE || self.role.is_guest() || !self.sim_steps.is_multiple_of(CHECK_EVERY) {
            return;
        }
        let w = &self.realm.world;
        let (mut lit, mut centre) = (0, None);
        for (t, k) in self.hearth_cells() {
            match w.get(t, k) {
                BRAZIER_LIT => lit += 1,
                crate::defs::blocks::HEARTH => centre = Some((t, k)),
                _ => {}
            }
        }
        if lit == 3
            && let Some(c) = centre
        {
            self.kindle(c);
        }
    }

    fn kindle(&mut self, (t, k): (u32, i32)) {
        let braziers: Vec<(u32, i32)> = self.hearth_cells().filter(|c| *c != (t, k)).collect();
        for (bt, bk) in braziers {
            self.change_block(bt, bk, BRAZIER_KINDLED);
        }
        self.change_block(t, k, HEARTH_LIT);
        self.kindled = true;
        let pos = self.realm.world.grid.center(t) * self.realm.world.spec().radius(k as f32 + 1.0);
        self.particles.emit(crate::particles::ParticleKind::WellGlow, pos, None, self.settings.particles, t);
        self.audio.play(Sfx::WellBell);
        if self.here() {
            self.say("Hearth kindled");
        }
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == RealmId::CORE) {
                c.conn.send(&crate::net::Msg::Notice { text: "Hearth kindled".into() });
            }
        }
        self.smoke_note(|| format!("kindled the hearth at {t}/{k}"));
    }

    /// Where the wayglass points in Cinderdeep before the hearth is kindled.
    /// A guest is not told about the kindling, so it also looks for the lit
    /// hearth in the land it holds.
    pub(super) fn hearth_dir(&self) -> Option<Vec3> {
        if self.kindled || self.realm.id != RealmId::CORE {
            return None;
        }
        if self.hearth_cells().any(|(t, k)| self.realm.world.get(t, k) == HEARTH_LIT) {
            return None;
        }
        let plan = world::structures::hearth_plan(&self.realm.world.grid.lat, self.realm.world.seed);
        Some(self.realm.world.grid.center(plan.centre))
    }

    /// Where the wayglass points in Cinderdeep before the hearth is
    /// kindled: the hearth, and near it the nearest brazier not burning.
    pub(super) fn hearth_goal(&self) -> Option<Vec3> {
        let hearth = self.hearth_dir()?;
        let w = &self.realm.world;
        let me = self.player.body.dir;
        let far = |d: Vec3| w.spec().blocks_between(d, me);
        if far(hearth) > BRAZIER_GUIDE {
            return Some(hearth);
        }
        let cold = self.hearth_cells().filter(|&(t, k)| w.get(t, k) == crate::defs::blocks::BRAZIER).map(|(t, _)| w.grid.center(t));
        Some(cold.min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(hearth))
    }

    /// The lit wells on the surface that keep hostile creatures away once
    /// the hearth is kindled.
    pub(super) fn wards(&self) -> impl Iterator<Item = Vec3> + '_ {
        let on = self.kindled && self.realm.id == RealmId::SURFACE;
        let w = &self.realm.world;
        self.wells.list.iter().filter(move |x| on && x.at.0 == RealmId::SURFACE).map(move |x| w.grid.center(x.at.1)).take(WARDS)
    }

    /// Read the hearth from the surface's kept sections.
    pub(super) fn load_hearth(&mut self) {
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| decode(b));
        self.kindled = match saved {
            Some(Ok(k)) => k,
            Some(Err(e)) => {
                eprintln!("Skipped damaged hearth: {e}");
                false
            }
            None => false,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::blocks::{BRAZIER, HEARTH};

    #[test]
    fn the_hearth_section_reads_back_and_refuses_bad_input() {
        for k in [false, true] {
            assert_eq!(decode(&encode(k)), Ok(k));
        }
        for bad in [&[][..], &[1], &[2, 0], &[1, 2], &[1, 1, 0]] {
            assert!(decode(bad).is_err(), "{bad:?}");
        }
    }

    fn core_game() -> Game {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let plan = world::structures::hearth_plan(&g.realm.world.grid.lat, g.realm.world.seed);
        let dir = g.realm.world.grid.center(plan.centre);
        g.enter_realm(RealmId::CORE, dir, 120.0);
        let map = world::stream::RegionMap::new(&g.realm.world.grid);
        g.realm.world.load_near(&map, &[dir], 40.0, 2);
        g
    }

    /// Step until the check runs.
    fn check(g: &mut Game) {
        for _ in 0..CHECK_EVERY {
            g.sim_steps += 1;
            g.step_hearth();
        }
    }

    #[test]
    fn three_burning_braziers_kindle_the_hearth_for_good() {
        let mut g = core_game();
        let cells: Vec<(u32, i32)> = g.hearth_cells().collect();
        assert_eq!(cells.len(), 4, "the hearth and three braziers are in the loaded land");
        let centre = cells.iter().copied().find(|&(t, k)| g.realm.world.get(t, k) == HEARTH).expect("a cold hearth");
        let braziers: Vec<(u32, i32)> = cells.iter().copied().filter(|&c| c != centre).collect();
        assert!(braziers.iter().all(|&(t, k)| g.realm.world.get(t, k) == BRAZIER && g.realm.world.get(t, k - 1).is_solid()));
        // a cinder lights a brazier, which goes out again after its time
        let b = braziers[0];
        let body = crate::player::Body::new(&g.realm.world, g.realm.world.grid.center(b.0), b.1 as f32, 0.3, 1.8);
        g.player.body = body;
        g.inv.add(craft::CINDER, 3);
        let slot = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::CINDER).unwrap();
        assert!(farm::use_cell(&mut g.realm.world, &mut g.inv, slot, &g.player.body, b));
        assert_eq!(g.realm.world.get(b.0, b.1), BRAZIER_LIT);
        assert_eq!(g.inv.count(craft::CINDER), 2);
        for _ in 0..1300 {
            g.realm.world.tick_blocks(&[]);
        }
        assert_eq!(g.realm.world.get(b.0, b.1), BRAZIER, "it burns out");
        // two of three burning is not enough
        for &(t, k) in &braziers[..2] {
            g.realm.world.set_edit(t, k, BRAZIER_LIT);
        }
        check(&mut g);
        assert!(!g.kindled);
        g.realm.world.set_edit(braziers[2].0, braziers[2].1, BRAZIER_LIT);
        check(&mut g);
        assert!(g.kindled);
        assert_eq!(g.realm.world.get(centre.0, centre.1), HEARTH_LIT);
        for _ in 0..1300 {
            g.realm.world.tick_blocks(&[]);
        }
        assert!(braziers.iter().all(|&(t, k)| g.realm.world.get(t, k) == BRAZIER_KINDLED), "kindled braziers never go out");
        assert_eq!(g.hearth_dir(), None, "the wayglass points at wells again");
        // a guest sees only the lit hearth, and its wayglass stops pointing there too
        g.kindled = false;
        assert_eq!(g.hearth_dir(), None);
        g.realm.world.set_edit(centre.0, centre.1, HEARTH);
        assert!(g.hearth_dir().is_some());
    }

    #[test]
    fn a_kindled_hearth_keeps_hostile_creatures_from_the_surface_wells() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let t = g.player.body.tile;
        g.wells.record((RealmId::SURFACE, t, 51));
        g.wells.record((RealmId::CORE, t, 99));
        assert_eq!(g.wards().count(), 0, "not before the hearth is kindled");
        g.kindled = true;
        let wards: Vec<Vec3> = g.wards().collect();
        assert_eq!(wards, vec![g.realm.world.grid.center(t)], "only surface wells");
        let plan = world::structures::hearth_plan(&g.realm.world.grid.lat, g.realm.world.seed);
        assert!(g.hearth_dir().is_none());
        g.enter_realm(RealmId::CORE, g.realm.world.grid.center(plan.centre), 120.0);
        assert_eq!(g.wards().count(), 0, "no wards in the core");
    }

    #[test]
    fn a_click_on_a_plinth_lights_its_brazier_and_the_wayglass_finds_the_cold_ones() {
        let mut g = core_game();
        let plan = world::structures::hearth_plan(&g.realm.world.grid.lat, g.realm.world.seed);
        let centre = g.realm.world.grid.center(plan.centre);
        let braziers: Vec<(u32, i32)> = g.hearth_cells().filter(|&(t, k)| g.realm.world.get(t, k) == BRAZIER).collect();
        let b = braziers[0];
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(b.0), b.1 as f32 + 1.01);
        g.player.flying = true;
        g.inv.add(craft::CINDER, 3);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::CINDER).unwrap();
        g.target = Some(((b.0, b.1 - 2), None));
        g.pending_place = true;
        g.place_block();
        assert_eq!(g.realm.world.get(b.0, b.1), BRAZIER_LIT, "a click on the brick plinth lights the brazier on it");
        assert_eq!(g.inv.count(craft::CINDER), 2);
        assert!(g.message.1 <= 0.0, "and says nothing");
        // near the hearth the wayglass points at the nearest brazier still cold
        g.player = Player::new(&g.realm.world, centre, 120.0);
        let goal = g.hearth_goal().unwrap();
        let cold: Vec<Vec3> = braziers[1..].iter().map(|&(t, _)| g.realm.world.grid.center(t)).collect();
        assert!(cold.iter().any(|&c| c.dot(goal) > 0.9999), "the wayglass points at a cold brazier");
        let far = |d: Vec3| g.realm.world.spec().blocks_between(d, centre);
        let nearest = cold.iter().copied().fold(f32::MAX, |m, c| m.min(far(c)));
        assert!((far(goal) - nearest).abs() < 1e-3, "the nearest one");
        for &(t, k) in &braziers {
            g.realm.world.set_edit(t, k, BRAZIER_LIT);
        }
        assert!(g.hearth_goal().unwrap().dot(centre) > 0.9999, "with all burning it points at the hearth");
    }
}
