//! The realms of one game. `Game::realm` is the realm the local player is
//! in; `Game::away` holds the others this game has opened. A host also
//! simulates an away realm while a guest stands in it, by putting it in
//! place of the player's realm for the length of one step (`in_realm`).
//! While it is in place, `visiting` is set: the local player is not in
//! that realm, so nothing there can hurt them, and its sounds and
//! particles go to `elsewhere` instead of the speakers and the screen.

use super::*;
use crate::defs::realms::RealmId;
use realm::Realm;

impl Game {
    /// Whether the local player is in the realm in place.
    pub(super) fn here(&self) -> bool {
        !self.visiting
    }

    /// Run `f` with realm `id` in place of the player's realm; None when
    /// this game has not opened realm `id`.
    pub(super) fn in_realm<T>(&mut self, id: RealmId, f: impl FnOnce(&mut Game) -> T) -> Option<T> {
        if id == self.realm.id {
            return Some(f(self));
        }
        let i = self.away.iter().position(|r| r.id == id)?;
        std::mem::swap(&mut self.realm, &mut self.away[i]);
        let mut quiet = self.elsewhere.take();
        if let Some(q) = quiet.as_mut() {
            std::mem::swap(&mut self.audio, &mut q.0);
            std::mem::swap(&mut self.particles, &mut q.1);
            self.visiting = true;
            let out = f(self);
            self.visiting = false;
            std::mem::swap(&mut self.audio, &mut q.0);
            std::mem::swap(&mut self.particles, &mut q.1);
            q.1.clear();
            self.elsewhere = quiet;
            std::mem::swap(&mut self.realm, &mut self.away[i]);
            return Some(out);
        }
        // a nested visit: the quiet sound and particles are already in place
        let out = f(self);
        std::mem::swap(&mut self.realm, &mut self.away[i]);
        Some(out)
    }

    /// Open realm `id` if this game has not been there yet.
    pub(super) fn ensure_realm(&mut self, id: RealmId) {
        if id != self.realm.id && !self.away.iter().any(|r| r.id == id) {
            // Original Hollowheart worlds keep their unbuilt outskirts.
            let surface = std::iter::once(&self.realm).chain(&self.away).find(|r| r.id == RealmId::SURFACE);
            let version = if id == RealmId::HOLLOW && surface.is_some_and(|r| r.world.gen_version <= 10) {
                10
            } else { world::GENERATOR_VERSION };
            let mut r = Realm::open(id, self.world_seed, self.surface_freq, version);
            if matches!(self.role, Role::Host(_)) {
                r.world.net_dirty = Some(Vec::new());
            }
            if let Some(p) = &self.place {
                Game::load_realm(&mut r, &p.dir);
            }
            self.away.push(r);
        }
    }

    /// The realm each guest is in, on a host.
    pub(super) fn guest_realms(&self) -> Vec<RealmId> {
        match &self.role {
            Role::Host(h) => h.clients.iter().map(|c| c.realm).collect(),
            _ => Vec::new(),
        }
    }

    /// Each step on a host: simulate the away realms that have a guest in them.
    pub(super) fn step_away(&mut self, dt: f32) {
        if !matches!(self.role, Role::Host(_)) {
            return;
        }
        for i in 0..self.away.len() {
            let id = self.away[i].id;
            let busy = matches!(&self.role, Role::Host(h) if h.clients.iter().any(|c| c.realm == id));
            if busy {
                self.in_realm(id, |g| g.simulate_unseen(dt));
            } else {
                self.away[i].boss.k.rest();
                self.away[i].quake_away();
            }
        }
    }

    /// One step of the realm in place, which only guests are in.
    fn simulate_unseen(&mut self, dt: f32) {
        self.realm_weather(false, dt);
        self.tick_realm(dt);
        self.update_mobs(dt, false);
        self.update_drops(dt);
        self.update_shots(dt);
        self.update_rafts(dt);
        self.update_carts(dt);
        self.step_keeper(dt);
        self.step_quake(dt);
        self.guest_needs(dt);
        self.step_steepers(dt);
        if self.sim_steps.is_multiple_of(4) {
            self.step_held_maps();
        }
        if self.sim_steps.is_multiple_of(15) {
            self.check_open_stores();
        }
        self.realm.world.update_light(world::light::STEP_BUDGET);
        // nothing here draws this realm, so no chunk needs meshing
        self.realm.world.changed.clear();
    }

    /// Each frame: stream every away realm around the players in it. A
    /// realm nobody is in stops its workers and unloads its regions a few
    /// per frame without spawning workers just to unload; its edits and
    /// set-aside creatures stay in memory until it is saved. A whole
    /// realm is left as it is.
    pub(super) fn stream_away(&mut self) {
        let mut dirs = std::mem::take(&mut self.stream_dirs);
        for i in 0..self.away.len() {
            let id = self.away[i].id;
            dirs.clear();
            self.in_realm(id, |g| g.fill_player_dirs(&mut dirs));
            let r = &mut self.away[i];
            // a whole planet has no streamer to bring its land back and no
            // far terrain to stand in for it, so it keeps every region
            if r.whole() {
                continue;
            }
            if dirs.is_empty() {
                if let Some(s) = r.stream.as_mut() {
                    s.request_stop();
                    if s.idle() || s.stopped() {
                        r.stream = None;
                    }
                }
                r.unload_some(realm::AWAY_UNLOADS_PER_FRAME);
                continue;
            }
            if r.stream.as_ref().is_none_or(|s| s.is_stopping()) {
                r.stream = Some(world::stream::Streamer::new(&r.world));
            }
            r.stream_unseen(&dirs);
        }
        self.stream_dirs = dirs;
    }

    /// Move the local player to realm `id`, standing at direction `dir` and
    /// layer `y`. The renderer drops every chunk of the old realm at the
    /// end of the frame (see `realm_changed`).
    pub(super) fn enter_realm(&mut self, id: RealmId, dir: Vec3, y: f32) {
        self.leave_raft();
        self.leave_cart();
        self.leave_mount();
        if id != self.realm.id {
            self.ensure_realm(id);
            let Some(i) = self.away.iter().position(|r| r.id == id) else { return };
            std::mem::swap(&mut self.realm, &mut self.away[i]);
            // a keeper left with nobody to fight heals and rests
            let left = self.away[i].id;
            if !matches!(&self.role, Role::Host(h) if h.clients.iter().any(|c| c.realm == left)) {
                self.away[i].boss.k.rest();
                self.away[i].quake_away();
            }
            if self.realm.stream.as_ref().is_some_and(|s| s.is_stopping()) {
                self.realm.stream = None;
            }
            if (self.realm.stream.is_none() && !self.realm.whole()) || self.realm.id.def().always_streams {
                self.realm.stream.get_or_insert_with(|| world::stream::Streamer::new(&self.realm.world));
            }
            self.reset_view();
        }
        let body = &mut self.player.body;
        *body = player::Body::new(&self.realm.world, dir, y, body.half_w, body.height);
        self.target = None;
        self.target_mob = None;
        self.target_raft = None;
        self.target_cart = None;
        self.dig = None;
        self.particles.clear();
    }

    /// Forget every chunk drawn of the realm the player left.
    fn reset_view(&mut self) {
        let chunks = mesh::chunk_count(&self.realm.world);
        let regions = self.realm.world.grid.region_count();
        self.chunk_mode = vec![0; chunks];
        self.region_meshed = vec![false; regions];
        self.region_pending.clear();
        self.remesh.clear();
        self.remesh_lazy.clear();
        self.remesh_light.clear();
        self.remesh_new.clear();
        self.remesh_new_dirty = false;
        self.remesh_new_dir = Vec3::ZERO;
        self.loaded_ready = coarse::LoadedRegions::empty(&self.realm.world.grid.lat);
        self.loaded_dirty = true;
        self.coarse_edit_rev = 0;
        self.last_detail_dir = Vec3::ZERO;
        self.last_detail_y = -1000.0;
        self.realm.world.changed.clear();
        self.realm_changed = true;
        // the regions the new realm already holds need meshes again
        let loaded: Vec<usize> = self.realm.world.loaded_regions().collect();
        for r in loaded {
            self.queue_region_meshes(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let spec = crate::planet::PlanetSpec::new(40);
        Game::new(World::flat(Grid::new(spec), 50), GameOpts { smoke: true })
    }

    #[test]
    fn a_generator_ten_world_keeps_its_unbuilt_outskirts() {
        let mut g = game();
        g.realm.world.gen_version = 10;
        let path = std::env::temp_dir().join(format!("old-hollow-{}.bin", std::process::id()));
        g.realm.world.save(path.to_str().unwrap(), &g.save_state(), &[], &[]).unwrap();
        let f = World::read_save(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut restored = game();
        restored.realm.world.gen_version = f.gen_version;
        restored.ensure_realm(RealmId::CORE);
        restored.ensure_realm(RealmId::HOLLOW);
        restored.in_realm(RealmId::HOLLOW, |game| {
            assert_eq!(game.realm.world.gen_version, 10);
            let w = &game.realm.world;
            let t = world::hollow::places::PLACES[0].tile(&w.grid.lat, w.seed, 0, 2);
            game.realm.load_round(w.grid.center(t), 2);
            assert!(game.realm.world.is_loaded(t));
            assert_ne!(game.realm.world.get(t, 104), world::COFFER);
        }).unwrap();
    }

    #[test]
    fn realms_keep_their_own_blocks_and_creatures() {
        let mut g = game();
        g.ensure_realm(RealmId::CORE);
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 60, world::STONE);
        let seen = g.in_realm(RealmId::CORE, |g| (g.realm.id, g.here(), g.realm.world.region(Grid::region_of(t)).is_some()));
        assert_eq!(seen, Some((RealmId::CORE, false, false)), "the core starts with nothing loaded");
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert!(g.here());
        assert_eq!(g.realm.world.get(t, 60), world::STONE);
        assert!(g.in_realm(RealmId(9), |_| ()).is_none());
    }

    #[test]
    fn nothing_in_an_away_realm_can_hurt_the_player_or_be_heard() {
        let mut g = game();
        g.safe = 0.0;
        g.ensure_realm(RealmId::CORE);
        let hp = g.player.health;
        g.in_realm(RealmId::CORE, |g| g.hurt(5.0, None));
        assert_eq!(g.player.health, hp);
        g.in_realm(RealmId::CORE, |g| {
            let at = g.player.eye_world(g.realm.world.spec());
            g.particles.emit(crate::particles::ParticleKind::Splash, at, None, crate::settings::ParticleAmount::Full, 0);
        });
        assert_eq!(g.particles.len(), 0, "particles of an away realm are dropped");
        g.hurt(5.0, None);
        assert!(g.player.health < hp);
    }

    #[test]
    fn dying_in_the_core_wakes_the_player_at_their_surface_bed() {
        let mut g = game();
        let home = g.player.body.tile;
        let bed = g.realm.world.grid.neighbors(home)[0];
        let ground = g.realm.world.surface_height(bed);
        g.realm.world.set_edit(bed, ground, world::BED);
        g.use_bed((bed, ground));
        let spawn = g.spawn;
        let dir = g.player.up();
        g.enter_realm(RealmId::CORE, dir, 70.0);
        // a bed in the core is only furniture
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 69, world::BED);
        g.use_bed((t, 69));
        assert_eq!(g.spawn, spawn);
        g.player.health = 0.0;
        g.update(crate::game::STEP);
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert_eq!(g.deaths, 1);
        assert_eq!(g.player.body.tile, g.realm.world.grid.locate(spawn.0));
        assert!((g.player.body.y - spawn.1).abs() < 1.0, "at the bed: {} vs {}", g.player.body.y, spawn.1);
        assert!(g.away.iter().any(|r| r.id == RealmId::CORE), "the core waits aside");
    }

    /// Whether the region under the player is loaded and has its chunks
    /// drawn or queued for drawing.
    fn ground_ready(g: &Game) -> bool {
        let r = Grid::region_of(g.player.body.tile);
        g.realm.world.is_loaded(g.player.body.tile) && (g.region_meshed[r] || g.region_pending.contains_key(&r))
    }

    #[test]
    fn dying_in_the_core_long_after_leaving_a_whole_surface_finds_its_ground() {
        let mut g = game();
        let all = g.realm.world.loaded_count();
        let dir = g.player.up();
        g.enter_realm(RealmId::CORE, dir, 70.0);
        for _ in 0..50 {
            g.stream_away();
        }
        assert_eq!(g.away[0].world.loaded_count(), all, "a whole surface keeps its land while nobody is on it");
        g.player.health = 0.0;
        g.update(crate::game::STEP);
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert!(ground_ready(&g), "the ground at the spawn point is there and queued for drawing");
    }

    #[test]
    fn dying_in_the_core_of_a_streamed_planet_loads_home_at_once_with_its_creatures() {
        let mut w = World::unloaded(Grid::new(crate::planet::PlanetSize::by_name("Huge").unwrap().spec()), 11);
        let map = world::stream::RegionMap::new(&w.grid);
        w.load_near(&map, &[first_spawn_dir()], 48.0, 4);
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.start_streaming();
        let up = g.player.up();
        let k = g.realm.world.surface_height(g.player.body.tile) + 1;
        g.realm.mobs.spawn(&g.realm.world, Kind::Cow, up, k as f32 + 0.01);
        g.enter_realm(RealmId::CORE, up, 70.0);
        for _ in 0..50 {
            g.stream_away();
        }
        assert_eq!(g.away[0].world.loaded_count(), 0, "the streamed surface unloads while nobody is on it");
        g.player.health = 0.0;
        g.update(crate::game::STEP);
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert!(ground_ready(&g));
        assert!(g.realm.mobs.list.iter().any(|m| m.state.kind == Kind::Cow), "the cow that waited comes back");
    }

    #[test]
    fn entering_a_realm_moves_the_player_and_keeps_the_old_one() {
        let mut g = game();
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 60, world::STONE);
        let dir = g.player.up();
        g.enter_realm(RealmId::CORE, dir, 70.0);
        assert_eq!(g.realm.id, RealmId::CORE);
        assert!(g.realm_changed);
        assert!(g.realm.stream.is_some(), "the core always streams");
        assert_eq!(g.chunk_mode.len(), mesh::chunk_count(&g.realm.world));
        assert_eq!(g.away.len(), 1);
        g.enter_realm(RealmId::SURFACE, dir, 60.0);
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert_eq!(g.realm.world.get(t, 60), world::STONE, "the surface kept its edit");
    }

    #[test]
    fn an_empty_away_realm_unloads_and_stops_its_workers() {
        let mut g = game();
        let dir = g.player.up();
        g.enter_realm(RealmId::CORE, dir, 70.0);
        let map = world::stream::RegionMap::new(&g.realm.world.grid);
        g.realm.world.load_near(&map, &[dir], 40.0, 2);
        assert!(g.realm.world.loaded_count() > 0);
        g.enter_realm(RealmId::SURFACE, dir, 60.0);
        // Surface had no streamer; leaving Core should unload Core gradually without spawning a new one
        let before = g.away[0].world.loaded_count();
        assert!(before > 0);
        for _ in 0..((before / realm::AWAY_UNLOADS_PER_FRAME) + 2) {
            g.stream_away();
        }
        let core = &g.away[0];
        assert_eq!(core.world.loaded_count(), 0);
        assert!(core.stream.is_none());
    }

    #[test]
    fn empty_away_realm_unloads_gradually_without_spawning_workers() {
        let mut g = game();
        let dir = g.player.up();
        g.enter_realm(RealmId::CORE, dir, 70.0);
        let map = world::stream::RegionMap::new(&g.realm.world.grid);
        g.realm.world.load_near(&map, &[dir], 120.0, 2);
        let total = g.realm.world.loaded_count();
        assert!(total > realm::AWAY_UNLOADS_PER_FRAME);
        g.realm.stream = None;
        g.enter_realm(RealmId::SURFACE, dir, 60.0);
        g.stream_away();
        assert!(g.away[0].stream.is_none(), "must not spawn a streamer just to unload");
        assert_eq!(g.away[0].world.loaded_count(), total - realm::AWAY_UNLOADS_PER_FRAME);
        for _ in 0..(total / realm::AWAY_UNLOADS_PER_FRAME + 1) {
            g.stream_away();
        }
        assert_eq!(g.away[0].world.loaded_count(), 0);
        assert!(g.away[0].stream.is_none());
    }

    #[test]
    fn scald_vents_hurt_only_a_player_standing_on_them() {
        let mut g = game();
        g.safe = 0.0;
        let t = g.player.body.tile;
        g.player.body.y = 51.0;
        g.player.body.on_ground = true;
        g.realm
            .world
            .set_edit(t, 50, crate::defs::blocks::SCALD_VENT);
        let hp = g.player.health;
        g.burn(0.1);
        assert!(g.player.health < hp, "standing on a vent hurts");
        let hp = g.player.health;
        g.burn(0.1);
        assert_eq!(g.player.health, hp, "at most one hurt each half second");
        g.player.flying = true;
        g.burn(1.0);
        assert_eq!(g.player.health, hp, "flying over a vent is safe");
    }

    #[test]
    fn under_the_vault_the_light_comes_from_overhead_all_day() {
        let mut g = game();
        let dir = g.player.up();
        g.enter_realm(RealmId::CORE, dir, 110.0);
        for time in [0.0, 300.0, 600.0, 900.0] {
            g.time = time;
            assert!(!g.is_night(), "never night under the vault");
            assert!(g.sun_dir().dot(g.player.up()) > 0.99);
        }
    }
}
