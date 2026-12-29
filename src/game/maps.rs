//! Live held charts: bind newly crafted charts, explore surrounding terrain,
//! broadcast updates on LAN, and upload the held chart quad + texture.

use super::*;
use crate::defs::realms::RealmId;
use crate::world::maps::{ChartMarks, MAP_PIXELS, MAX_CHARTS};

/// Reusable buffers so drawing a held map allocates zero memory per frame.
pub(super) struct MapScratch {
    rgba: Box<[u8; MAP_PIXELS * 4]>,
    others: Vec<(Vec3, u16)>,
    courts: Vec<Vec3>,
    markers: Vec<(Vec3, u8)>,
}

impl Default for MapScratch {
    fn default() -> Self {
        Self {
            rgba: Box::new([0; MAP_PIXELS * 4]),
            others: Vec::with_capacity(8),
            courts: Vec::with_capacity(16),
            markers: Vec::with_capacity(16),
        }
    }
}

/// Pick a loaded dry tile 24 to 64 blocks away from `origin`, bury a treasure
/// crate two layers below its surface, stock it with `LootTable::Cache`, lay
/// a flat stone on the ground over it, and return its unit direction so a
/// Treasure chart can mark it with an X.
fn bury_treasure_cache(world: &mut World, storage: &mut storage::Storage, origin: Vec3, tag: u64) -> Vec3 {
    let spec = world.spec().clone();
    let (east, north) = crate::world::maps::tangent_en(origin);
    let mut best: Option<(u32, i32)> = None;
    for attempt in 0..32u64 {
        let h = crate::noise::splitmix(world.seed ^ tag.wrapping_mul(0x9E37_79B9) ^ attempt.wrapping_mul(0xBF58_476D_1CE4_E5B9));
        let angle = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
        let dist = 24.0 + ((h >> 16) & 0xff) as f32 / 255.0 * 40.0;
        let c = (dist / spec.r_sea).min(0.6);
        let dir = (origin * c.cos() + (east * angle.cos() + north * angle.sin()) * c.sin()).normalize();
        let t = world.grid.locate(dir);
        if !world.is_loaded(t) {
            continue;
        }
        let surf = world.height(t) as i32;
        if surf < spec.sea_level || surf < 6 || surf + 2 >= spec.layers {
            continue;
        }
        let top = world.get(t, surf);
        if matches!(top, world::SAND | world::RED_SAND | world::GRASS | world::DIRT | world::SNOW | world::CLAY_MUD) {
            best = Some((t, surf));
            break;
        }
        if best.is_none() && top.is_solid() {
            best = Some((t, surf));
        }
    }
    let (t, surf) = best.unwrap_or_else(|| {
        let t = world.grid.locate(origin);
        (t, (world.height(t) as i32).max(5))
    });
    let bury_k = (surf - 2).max(2);
    world.set_edit(t, bury_k, world::CRATE);
    let above = world.get(t, surf + 1);
    if surf + 1 < spec.layers && (above == world::AIR || above.is_plant()) {
        world.set_edit(t, surf + 1, world::STONE_SLAB);
    }
    let cap = world::CRATE.def().storage as usize;
    let slots = crate::defs::loot::roll_loot(world.seed, t, bury_k, crate::defs::loot::LootTable::Cache, cap);
    storage.rolled.insert((t, bury_k));
    storage.boxes.insert((t, bury_k).into(), storage::Container { slots });
    world.grid.center(t)
}

impl Game {
    /// Shared first-person hand state for both arm/backing mesh and map quad.
    pub(super) fn hand_state(&self) -> hand::HandState {
        hand::HandState {
            off_hand: self.inv.off_hand(),
            marked: self.inv.slot(self.hotbar).is_some_and(|s| s.mark.is_some()),
            item: self.held(),
            swing: self.hand_swing,
            guarding: self.guarding(),
            eat_phase: self.needs.bite,
            draw_frac: self.draw_fraction(),
            bob_phase: self.bob_phase,
            bob_amp: self.bob_amp,
            view_bob: self.settings.view_bob,
            time: self.time,
            dial: self.dial_turns(self.held()),
        }
    }

    /// Bind unbound held charts and fill in pixels around every player holding
    /// one on the Surface realm. Authoritative on single-player and LAN host.
    pub(super) fn step_held_maps(&mut self) {
        if self.role.is_guest() || self.realm.id != RealmId::SURFACE {
            return;
        }
        let seed = self.realm.world.seed;
        let spec = self.realm.world.spec().clone();
        let mut created = Vec::new();
        let mut patches = Vec::new();

        // Local player (only when actually standing on the Surface realm).
        if self.here() {
            let dir = self.player.up();
            for slot in [self.hotbar, craft::OFF_HAND] {
                let Some(st) = self.inv.slot(slot) else { continue };
                let Some(scale) = st.item.def().map_scale else { continue };
                if st.map_id == 0 {
                    if self.realm.world.maps.charts.len() >= MAX_CHARTS {
                        continue;
                    }
                    let id = self.realm.world.maps.create(scale, dir, spec.r_sea);
                    self.inv.set_map_id(slot, id);
                    if st.item == craft::TREASURE_CHART {
                        let cache = bury_treasure_cache(&mut self.realm.world, &mut self.realm.storage, dir, id as u64);
                        if let Some(chart) = self.realm.world.maps.get_mut(id) {
                            chart.origin = (dir + cache).normalize_or(cache);
                            chart.treasure = Some(cache);
                            let _ = chart.explore(seed, &spec, dir, 128);
                        }
                    } else if let Some(chart) = self.realm.world.maps.get_mut(id) {
                        let _ = chart.explore(seed, &spec, dir, 128);
                    }
                    created.push(id);
                } else if let Some(chart) = self.realm.world.maps.get_mut(st.map_id) {
                    let delta = chart.explore(seed, &spec, dir, 48);
                    if !delta.is_empty() {
                        patches.push((st.map_id, delta));
                    }
                }
            }
        }

        // LAN guests currently on the Surface realm.
        if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                if c.realm != RealmId::SURFACE {
                    continue;
                }
                let dir = c.body.as_ref().map(|b| b.dir).unwrap_or(c.start_dir);
                let main_slot = c.last.as_ref().map_or(0, |p| p.slot as usize);
                let mut inv_changed = false;
                for slot in [main_slot, craft::OFF_HAND] {
                    let Some(st) = c.inv.slot(slot) else { continue };
                    let Some(scale) = st.item.def().map_scale else { continue };
                    if st.map_id == 0 {
                        if self.realm.world.maps.charts.len() >= MAX_CHARTS {
                            continue;
                        }
                        let id = self.realm.world.maps.create(scale, dir, spec.r_sea);
                        c.inv.set_map_id(slot, id);
                        inv_changed = true;
                        if st.item == craft::TREASURE_CHART {
                            let cache = bury_treasure_cache(&mut self.realm.world, &mut self.realm.storage, dir, id as u64);
                            if let Some(chart) = self.realm.world.maps.get_mut(id) {
                                chart.origin = (dir + cache).normalize_or(cache);
                                chart.treasure = Some(cache);
                                let _ = chart.explore(seed, &spec, dir, 128);
                            }
                        } else if let Some(chart) = self.realm.world.maps.get_mut(id) {
                            let _ = chart.explore(seed, &spec, dir, 128);
                        }
                        created.push(id);
                    } else if let Some(chart) = self.realm.world.maps.get_mut(st.map_id) {
                        let delta = chart.explore(seed, &spec, dir, 48);
                        if !delta.is_empty() {
                            patches.push((st.map_id, delta));
                        }
                    }
                }
                if inv_changed {
                    c.sync_inventory();
                }
            }
            for id in created {
                if let Some(chart) = self.realm.world.maps.get(id) {
                    let mut w = crate::net::W::default();
                    chart.write(&mut w);
                    let msg = crate::net::Msg::MapData { data: w.0 };
                    for c in &mut h.clients {
                        c.conn.send(&msg);
                    }
                }
            }
            for (id, pixels) in patches {
                let msg = crate::net::Msg::MapPatch { id, pixels };
                for c in &mut h.clients {
                    c.conn.send(&msg);
                }
            }
        }
    }

    /// Render the currently held chart (main hand or off hand) into the GPU
    /// map texture and update the renderer's held-map quad.
    pub(super) fn upload_held_map(&mut self, renderer: &mut Renderer) {
        if self.orbit || self.sleeping || self.view_now() != CameraView::First || self.realm.id != RealmId::SURFACE {
            renderer.set_held_map(None);
            return;
        }
        let held_chart = self
            .inv
            .slot(self.hotbar)
            .filter(|s| s.item.def().map_scale.is_some() && s.map_id != 0)
            .map(|s| (s.map_id, true))
            .or_else(|| {
                self.inv
                    .slot(craft::OFF_HAND)
                    .filter(|s| s.item.def().map_scale.is_some() && s.map_id != 0)
                    .map(|s| (s.map_id, false))
            });
        let Some((map_id, in_main)) = held_chart else {
            renderer.set_held_map(None);
            return;
        };
        let Some(chart) = self.realm.world.maps.get(map_id) else {
            renderer.set_held_map(None);
            return;
        };
        self.map_scratch.others.clear();
        for r in &self.remotes {
            self.map_scratch.others.push((r.up, r.id));
        }
        self.map_scratch.courts.clear();
        for &t in &self.known_courts {
            if self.realm.world.grid.is_tile(t) {
                self.map_scratch.courts.push(self.realm.world.grid.center(t));
            }
        }
        self.map_scratch.markers.clear();
        for (&(t, _), &colour) in &self.realm.world.markers {
            if self.realm.world.grid.is_tile(t) {
                self.map_scratch.markers.push((self.realm.world.grid.center(t), colour));
            }
        }
        let marks = ChartMarks {
            player: Some((self.player.up(), self.player.heading)),
            others: &self.map_scratch.others,
            courts: &self.map_scratch.courts,
            markers: &self.map_scratch.markers,
            bed: Some(self.spawn.0),
        };
        chart.render_rgba(&marks, &mut self.map_scratch.rgba);

        let eye = self.player.eye_world(self.realm.world.spec()) + self.camera_bob_offset();
        let st = self.hand_state();
        let verts = hand::held_map_quad(
            &self.realm.world,
            eye,
            self.player.look_dir(),
            self.player.up(),
            self.player.body.tile,
            &st,
            in_main,
        );
        renderer.set_held_map(Some(render::MapDraw { verts, rgba: &*self.map_scratch.rgba }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::structures::{PlaceKind, PlaceSite};
    use std::collections::HashSet;

    #[test]
    fn treasure_chart_buries_cache_draws_red_x_and_round_trips() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g.inv.stock(0, craft::TREASURE_CHART);
        g.hotbar = 0;
        g.step_held_maps();

        let map_id = g.inv.slot(0).unwrap().map_id;
        assert_ne!(map_id, 0, "treasure chart should bind when held");
        let chart = g.realm.world.maps.get(map_id).unwrap().clone();
        let cache_dir = chart.treasure.expect("treasure chart must mark a buried cache");

        // Verify the buried crate exists and holds Cache loot.
        let t = g.realm.world.grid.locate(cache_dir);
        let crate_k = (1..=50).find(|&k| g.realm.world.get(t, k) == world::CRATE).expect("buried cache crate exists");
        assert!(crate_k < 50, "cache crate should be buried below the surface");
        let slots = g.realm.storage.slots_at((t, crate_k), world::CRATE.def().storage as usize);
        assert!(slots.iter().any(Option::is_some), "buried cache crate should hold loot");
        assert_eq!(g.realm.world.get(t, crate_k + 3), world::STONE_SLAB, "a flat stone lies on the ground over the cache");
        assert!(chart.blocks_per_pixel() <= 1.5, "the chart is fine enough to find the tile: {}", chart.blocks_per_pixel());

        // Render and check bright crimson X pixels appear.
        let mut rgba = Box::new([0u8; MAP_PIXELS * 4]);
        let marks = ChartMarks { player: None, others: &[], courts: &[], markers: &[], bed: None };
        chart.render_rgba(&marks, &mut rgba);
        let red_px = rgba.chunks_exact(4).filter(|p| p[0] == 226 && p[1] == 38 && p[2] == 34).count();
        assert!(red_px >= 9, "expected crimson X on rendered treasure chart, got {red_px} red px");
        // The X crosses on the pixel whose ground holds the cache.
        use crate::world::maps::MAP_SIZE;
        let (u, v) = chart.project(cache_dir).unwrap();
        let (px, py) = ((u * MAP_SIZE as f32) as usize, (v * MAP_SIZE as f32) as usize);
        let red = |x: usize, y: usize| rgba[(y * MAP_SIZE + x) * 4..][..3] == [226, 38, 34];
        assert!(red(px, py), "the centre of the X is on the cache's pixel");
        assert!(red(px - 1, py - 1) && red(px + 1, py + 1) && red(px - 1, py + 1) && red(px + 1, py - 1), "the X's arms cross there");

        // Serialize and read back with treasure intact.
        let mut w = crate::net::W::default();
        chart.write(&mut w);
        let back = crate::world::maps::Chart::read(&mut crate::net::R::new(&w.0)).unwrap();
        assert_eq!(back.treasure, chart.treasure);
    }

    fn find_place(w: &World, kind: PlaceKind) -> PlaceSite {
        let ctx = world::regiongen::GenCtx::of(w);
        let mut found = None;
        for r in w.loaded_regions() {
            world::structures::places(&ctx, r, |ps| {
                if ps.kind == kind && found.is_none() {
                    found = Some(ps);
                }
            });
        }
        found.unwrap_or_else(|| panic!("expected a {:?} on generated world", kind))
    }

    /// Walk from `from` toward `to` in a temple, holding forward and
    /// jumping when blocked; the tiles crossed.
    fn walk_in(g: &mut Game, ps: &PlaceSite, from: (i32, i32), to: (i32, i32)) -> Vec<u32> {
        let lat = g.realm.world.grid.lat.clone();
        let start = g.realm.world.grid.center(ps.tile(&lat, from));
        let goal = g.realm.world.grid.center(ps.tile(&lat, to));
        g.player = Player::new(&g.realm.world, start, ps.site.floor as f32 + 1.01);
        let mut seen = vec![g.player.body.tile];
        for _ in 0..(6.0 / STEP) as usize {
            g.player.heading = mobs::toward(g.player.body.dir, goal);
            let input = player::Input { forward: 1.0, jump: g.player.body.blocked, ..player::Input::none() };
            g.move_player(&input, STEP, false);
            if seen.last() != Some(&g.player.body.tile) {
                seen.push(g.player.body.tile);
            }
        }
        seen
    }

    #[test]
    fn both_temples_can_be_walked_into_from_outside_onto_the_plate() {
        for kind in [PlaceKind::DuneTemple, PlaceKind::MossTemple] {
            let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
            let ps = find_place(&w, kind);
            let mut g = Game::new(w, GameOpts { smoke: true });
            let lat = g.realm.world.grid.lat.clone();
            let path = walk_in(&mut g, &ps, (7, 0), (0, 0));
            let plate = ps.tile(&lat, world::structures::TEMPLE_PLATE);
            assert!(path.contains(&plate), "{kind:?}: the walk in stops before the plate");
            assert!(path.contains(&ps.tile(&lat, (1, 0))), "{kind:?}: the walk in stops at the plate");
        }
    }

    #[test]
    fn the_moss_vault_crates_are_shut_away_until_the_levers_open_it() {
        let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
        let ps = find_place(&w, PlaceKind::MossTemple);
        let lat = w.grid.lat.clone();
        let k = ps.site.floor;
        let shutter = ps.tile(&lat, world::structures::MOSS_SHUTTER);
        assert_eq!(w.get(shutter, k + 1), world::VAULT_SHUTTER);
        assert!(world::VAULT_SHUTTER.def().signal_only, "a hand does not open it");
        let crates: Vec<u32> = [(-3, 0), (-3, 1)].map(|h| ps.tile(&lat, h)).to_vec();
        // every cell an aim can pass through (air or water; any other block
        // stops it), from the chamber and from outside, with the shutter shut
        let centre = ps.tile(&lat, (0, 0));
        let near: HashSet<u32> = w.grid.ring(centre, 7).into_iter().collect();
        let mut seen = HashSet::new();
        let mut todo = vec![(centre, k + 1), (ps.tile(&lat, (7, 0)), k + 1), (ps.tile(&lat, (-7, 0)), k + 3)];
        while let Some((t, y)) = todo.pop() {
            let clear = |b: world::Block| b == world::AIR || world::is_fluid(b);
            if !near.contains(&t) || !(k + 1..=k + 4).contains(&y) || !clear(w.get(t, y)) || !seen.insert((t, y)) {
                continue;
            }
            todo.extend(w.grid.neighbors(t).iter().map(|&n| (n, y)));
            todo.extend([(t, y + 1), (t, y - 1)]);
        }
        for &c in &crates {
            assert!(!seen.contains(&(c, k + 2)), "nothing open over a crate");
            for n in w.grid.neighbors(c) {
                let hex = (-5..=5).flat_map(|q| (-5..=5).map(move |r| (q, r))).filter(|&(q, r): &(i32, i32)| (q + r).abs() <= 5).find(|&h| ps.tile(&lat, h) == n);
                assert!(!seen.contains(&(n, k + 1)), "an open cell beside a crate at {hex:?}: {:?}", w.get(n, k + 1).def().name);
            }
        }
    }

    #[test]
    fn dune_temple_traps_fire_arrows_and_open_pit_hatch() {
        let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
        let ps = find_place(&w, PlaceKind::DuneTemple);
        let mut g = Game::new(w, GameOpts { smoke: true });
        let lat = g.realm.world.grid.lat.clone();
        let k = ps.site.floor;

        // Step on entry plate -> arrow-firing dropper fires a real arrow.
        let plate_t = ps.tile(&lat, world::structures::TEMPLE_PLATE);
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(plate_t), k as f32 + 1.01);
        for _ in 0..16 {
            g.step_signals();
        }
        assert!(
            g.realm.shots.list.iter().any(|s| s.kind.def().arrow.is_some()),
            "Stepping on Sun Crypt entry plate must fire an arrow from the trap dropper"
        );

        // Step on central pit plate -> pit hatch opens over the fang pit.
        let pit_plate_t = ps.tile(&lat, world::structures::DUNE_PIT_PLATE);
        let hatch_t = ps.tile(&lat, world::structures::DUNE_PIT_HATCH);
        assert_eq!(g.realm.world.voxel(hatch_t, k).state(), 0, "pit hatch starts closed");
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(pit_plate_t), k as f32 + 1.01);
        for _ in 0..16 {
            g.step_signals();
        }
        assert_eq!(g.realm.world.voxel(hatch_t, k).state(), 1, "pit hatch opens when plate is stepped on");
    }

    #[test]
    fn moss_temple_lever_puzzle_opens_vault_only_on_correct_combination() {
        let w = World::generate(Grid::new(planet::PlanetSpec::default_size()), 20261225, 4);
        let ps = find_place(&w, PlaceKind::MossTemple);
        let mut g = Game::new(w, GameOpts { smoke: true });
        let lat = g.realm.world.grid.lat.clone();
        let k = ps.site.floor;
        let shutter_t = ps.tile(&lat, world::structures::MOSS_SHUTTER);
        let levers = world::structures::MOSS_LEVERS.map(|off| ps.tile(&lat, off));

        // Shutter starts closed.
        assert_eq!(g.realm.world.voxel(shutter_t, k + 1).state(), 0, "vault shutter starts closed");

        // Flip only lever A: bus still powered by Torch C -> shutter stays closed.
        assert!(signal::click(&mut g.realm.world, (levers[0], k + 1)));
        for _ in 0..30 {
            g.step_signals();
        }
        assert_eq!(g.realm.world.voxel(shutter_t, k + 1).state(), 0, "only lever A should not unlock vault");

        // Flip lever C too (A=ON, B=OFF, C=ON): bus drops -> final torch lights -> shutter opens!
        assert!(signal::click(&mut g.realm.world, (levers[2], k + 1)));
        for _ in 0..40 {
            g.step_signals();
        }
        assert_eq!(g.realm.world.voxel(shutter_t, k + 1).state(), 1, "A=ON, B=OFF, C=ON must open vault shutter");

        // Flip lever B on (A=ON, B=ON, C=ON): bus powers back up -> shutter closes again.
        assert!(signal::click(&mut g.realm.world, (levers[1], k + 1)));
        for _ in 0..40 {
            g.step_signals();
        }
        assert_eq!(g.realm.world.voxel(shutter_t, k + 1).state(), 0, "wrong lever B closes vault shutter again");
    }
}
