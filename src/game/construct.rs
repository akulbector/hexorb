//! Assembling and waking buildable helper constructs (`IronWarden` and `Driftling`).
use super::*;

/// Seconds a court waits before raising another Iron warden if one falls.
pub(super) const COURT_WARDEN_CD: f32 = 120.0;
/// Minimum living residents in a Hexfolk court to raise an Iron warden.
pub(super) const COURT_WARDEN_MIN_RESIDENTS: usize = 4;
/// Radius in blocks within which an existing Iron warden counts as guarding a court.
pub(super) const COURT_WARDEN_RADIUS: f32 = 26.0;

/// Check if placing `WAKER_HEAD` at `(t, k)` completes an Iron warden or
/// Driftling frame. Returns the kind, the cells to clear, and the `collar`
/// variant (`0` = snow/metal, `1` = silt/clay).
fn match_frame(w: &World, (t, k): Cell) -> Option<(Kind, Vec<Cell>, u8)> {
    if k < 2 || w.get(t, k) != world::WAKER_HEAD {
        return None;
    }
    let mid = w.get(t, k - 1);
    let base = w.get(t, k - 2);
    if mid == world::IRON_BLOCK && base == world::IRON_BLOCK {
        let nbrs = w.grid.neighbors(t);
        let arms: Vec<u32> = nbrs
            .iter()
            .copied()
            .filter(|&n| w.is_loaded(n) && w.get(n, k - 1) == world::IRON_BLOCK)
            .collect();
        if arms.len() >= 2 {
            // Prefer two non-adjacent arms around the hex column (opposite sides).
            let pair = (0..arms.len())
                .find_map(|a| {
                    (a + 1..arms.len()).find_map(|b| {
                        (!w.grid.neighbors(arms[a]).contains(&arms[b])).then_some((arms[a], arms[b]))
                    })
                })
                .unwrap_or((arms[0], arms[1]));
            return Some((
                Kind::IronWarden,
                vec![(t, k), (t, k - 1), (t, k - 2), (pair.0, k - 1), (pair.1, k - 1)],
                0,
            ));
        }
    }
    if mid == world::SNOW && base == world::SNOW {
        return Some((Kind::Driftling, vec![(t, k), (t, k - 1), (t, k - 2)], 0));
    }
    if mid == world::CLAY_MUD && base == world::CLAY_MUD {
        return Some((Kind::Driftling, vec![(t, k), (t, k - 1), (t, k - 2)], 1));
    }
    None
}

impl Game {
    /// If `cell` holds a newly placed `WAKER_HEAD` atop a valid construct frame,
    /// consume the frame blocks and wake the construct. Host / single-player only.
    pub(super) fn wake_construct(&mut self, cell: Cell) -> bool {
        if self.role.is_guest() {
            return false;
        }
        let Some((kind, cells, variant)) = match_frame(&self.realm.world, cell) else {
            return false;
        };
        for &(ct, ck) in &cells {
            self.realm.world.set_edit(ct, ck, AIR);
        }
        let dir = self.realm.world.grid.center(cell.0);
        let y = (cell.1 - 2) as f32 + 0.01;
        let i = self.realm.mobs.spawn(&self.realm.world, kind, dir, y);
        let m = &mut self.realm.mobs.list[i];
        m.state.herd.kept = true;
        m.state.bond.collar = variant;
        let pos = dir * self.realm.world.spec().radius(cell.1 as f32);
        self.particles.emit(
            crate::particles::ParticleKind::WellGlow,
            pos,
            None,
            self.settings.particles,
            cell.0,
        );
        self.audio.play(Sfx::KeeperClank);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_game() -> Game {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g
    }

    #[test]
    fn building_iron_warden_clears_frame_fights_hostiles_and_repairs() {
        let mut g = flat_game();
        let t = g.realm.world.grid.locate(g.ahead(4.0, 0.));
        let n = g.realm.world.grid.neighbors(t);
        let (arm_a, arm_b) = (n[0], n[3]);
        g.realm.world.set_edit(t, 51, world::IRON_BLOCK);
        g.realm.world.set_edit(t, 52, world::IRON_BLOCK);
        g.realm.world.set_edit(arm_a, 52, world::IRON_BLOCK);
        g.realm.world.set_edit(arm_b, 52, world::IRON_BLOCK);
        g.realm.world.set_edit(t, 53, world::WAKER_HEAD);
        assert!(g.wake_construct((t, 53)));
        for c in [(t, 51), (t, 52), (t, 53), (arm_a, 52), (arm_b, 52)] {
            assert_eq!(g.realm.world.get(c.0, c.1), AIR, "frame block {c:?} should clear");
        }
        let wi = g.realm.mobs.list.iter().position(|m| m.state.kind == Kind::IronWarden).expect("warden spawned");
        assert!(g.realm.mobs.list[wi].state.herd.kept);
        let warden_id = g.realm.mobs.list[wi].id;

        // Place a raider nearby and step: the warden must damage it.
        let rdir = g.realm.world.grid.center(n[0]);
        let ri = g.realm.mobs.spawn(&g.realm.world, Kind::Hexreaver, rdir, 51.01);
        let rid = g.realm.mobs.list[ri].id;
        let hp0 = g.realm.mobs.list[ri].state.health;
        for _ in 0..80 {
            g.update_mobs(STEP, false);
        }
        let hurt_or_dead = g.realm.mobs.index_of(rid).is_none_or(|i| g.realm.mobs.list[i].state.health < hp0);
        assert!(hurt_or_dead, "Iron warden should engage and damage nearby raiders");

        // Damage the warden and repair it with an iron bar.
        let wi = g.realm.mobs.index_of(warden_id).expect("warden survived");
        g.realm.mobs.list[wi].state.health = 40.0;
        let wdir = g.realm.mobs.list[wi].body.dir;
        g.player = Player::new(&g.realm.world, wdir, 51.01);
        g.inv.add(craft::IRON_BAR, 2);
        let slot = (0..craft::HOTBAR_SLOTS).find(|&s| g.inv.hotbar_item(s) == craft::IRON_BAR).unwrap();
        assert!(g.realm.mobs.list[wi].tended_with(craft::IRON_BAR));
        assert!(g.realm.tend(&mut g.inv, slot, &g.player.body, warden_id, mobs::owner_key("")));
        assert_eq!(g.realm.mobs.list[wi].state.health, 60.0);
        assert_eq!(g.inv.count(craft::IRON_BAR), 1);
    }

    #[test]
    fn driftling_leaves_trail_throws_harmless_taunting_pellets_and_saves() {
        let mut g = flat_game();
        let t = g.realm.world.grid.locate(g.ahead(4.0, 0.));
        g.realm.world.set_edit(t, 51, world::CLAY_MUD);
        g.realm.world.set_edit(t, 52, world::CLAY_MUD);
        g.realm.world.set_edit(t, 53, world::WAKER_HEAD);
        assert!(g.wake_construct((t, 53)));
        let di = g.realm.mobs.list.iter().position(|m| m.state.kind == Kind::Driftling).expect("driftling spawned");
        assert_eq!(g.realm.mobs.list[di].state.bond.collar, 1, "clay variant recorded");
        let did = g.realm.mobs.list[di].id;

        // Spawn a hostile creature nearby; driftling should lay a silt trace and throw a harmless taunting pellet.
        let mut htile = t;
        for _ in 0..4 {
            htile = g.realm.world.grid.neighbors(htile)[0];
        }
        let hi = g.realm.mobs.spawn(&g.realm.world, Kind::Hexreaver, g.realm.world.grid.center(htile), 51.01);
        let hid = g.realm.mobs.list[hi].id;
        let hp0 = g.realm.mobs.list[hi].state.health;
        let mut saw_pellet = false;
        let mut saw_taunt = false;
        for _ in 0..140 {
            g.update_mobs(STEP, false);
            if g.realm.shots.list.iter().any(|s| s.kind == crate::defs::shots::Shot::Pellet) {
                saw_pellet = true;
            }
            g.update_shots(STEP);
            if let Some(i) = g.realm.mobs.index_of(hid)
                && g.realm.mobs.list[i].state.taunt.is_some_and(|(id, _)| id == did)
            {
                saw_taunt = true;
            }
        }
        assert!(saw_pellet, "Driftling should throw pellets at hostiles");
        assert!(saw_taunt, "Pellet hit should draw the hostile toward the Driftling");
        if let Some(i) = g.realm.mobs.index_of(hid) {
            assert_eq!(g.realm.mobs.list[i].state.health, hp0, "Pellet must be harmless");
        }
        assert_eq!(g.realm.world.get(t, 51), world::SILT_TRACE, "Clay driftling should leave a silt trace");

        // Save and reload entities: Driftling and its variant survive.
        let saved = g.realm.entities(true);
        g.realm.mobs.list.clear();
        g.realm.restore_entities(&saved);
        let restored = g.realm.mobs.list.iter().find(|m| m.id == did).expect("driftling restored");
        assert_eq!(restored.state.kind, Kind::Driftling);
        assert_eq!(restored.state.bond.collar, 1);
    }

    #[test]
    fn court_with_enough_residents_raises_an_iron_warden() {
        let mut g = Game::new(World::generate(Grid::new(planet::PlanetSpec::new(40)), 7, 1), GameOpts { smoke: true });
        // Find a loaded court site on the generated planet.
        let site = g.realm.world.loaded_regions()
            .filter_map(|r| g.realm.world.region(r))
            .flat_map(|reg| reg.sites.iter().copied())
            .next()
            .expect("planet has a court");
        let centre = site.tile(&g.realm.world.grid.lat, (0, 0));
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(centre), site.floor as f32 + 1.01);
        for _ in 0..10 {
            g.realm.courts.step(
                &mut g.realm.world,
                &mut g.realm.mobs,
                &mut g.realm.storage,
                &[&g.player.body],
                (Vec3::Y, 0.0),
                0.3,
            );
        }
        assert!(
            g.realm.mobs.list.iter().any(|m| m.state.kind == Kind::IronWarden),
            "Court with 6 settled residents should raise an Iron warden"
        );
    }
}
