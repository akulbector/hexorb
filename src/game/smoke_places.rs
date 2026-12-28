//! Offscreen smoke screenshots of every v7 generated structure (`smoke_place_*.png`)
//! and of a Hexfolk court seen from far away with its banner beacon and wayglass mark.

use super::*;
use crate::world::regiongen::GenCtx;
use crate::world::structures::{PlaceKind, PlaceSite};

impl Game {
    pub(super) fn places_gallery(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.chat = Default::default();
        self.message.1 = 0.0;
        self.help = false;
        self.orbit = false;
        self.close_craft();
        self.realm.weather.wet = 0.0;

        let ctx = GenCtx::of(&self.realm.world);
        let mut picked: [Option<PlaceSite>; PlaceKind::ALL.len()] = [None; PlaceKind::ALL.len()];
        for reg in self.realm.world.loaded_regions() {
            world::structures::places(&ctx, reg, |ps| {
                let idx = ps.kind as usize;
                let better = match (ps.kind, picked[idx]) {
                    (_, None) => true,
                    // Prefer a beached or very shallow wreck for a clear sunlit view.
                    (PlaceKind::Wreck, Some(cur)) => {
                        let score = |p: PlaceSite| {
                            let bow = p.tile(&ctx.lat, (5, 0));
                            let bank = self.realm.world.surface_height(bow);
                            p.site.floor.min(ctx.spec.sea_level + 1) - (bank - p.site.floor).max(0) * 2
                        };
                        score(ps) > score(cur)
                    },
                    _ => false,
                };
                if better {
                    picked[idx] = Some(ps);
                }
            });
        }

        for kind in PlaceKind::ALL {
            let Some(ps) = picked[*kind as usize] else { continue };
            let name = kind.spec().name;
            match kind {
                PlaceKind::Mine => self.shoot_mine(r, ps),
                PlaceKind::Vault => self.shoot_vault(r, ps),
                PlaceKind::Wreck => self.shoot_wreck(r, ps),
                PlaceKind::Tower => self.shoot_surface_place(r, ps, "smoke_place_tower.png", 14, 7.5, 6.0),
                PlaceKind::SunSpire => self.shoot_surface_place(r, ps, "smoke_place_sun_spire.png", 15, 7.5, 5.0),
                PlaceKind::TrenchShrine => self.shoot_trench(r, ps),
                PlaceKind::DuneTemple => self.shoot_surface_place(r, ps, "smoke_place_dune_temple.png", 16, 7.5, 5.0),
                PlaceKind::MossTemple => self.shoot_surface_place(r, ps, "smoke_place_moss_temple.png", 16, 7.5, 5.0),
            }
            println!("place gallery: {name} at floor {}", ps.site.floor);
        }

        self.shoot_court_far(r);
        for (kind, file) in [(PlaceKind::Tower, "smoke_far_tower.png"), (PlaceKind::SunSpire, "smoke_far_spire.png")] {
            if let Some(ps) = picked[kind as usize] {
                self.shoot_surface_place(r, ps, file, 58, 22., 6.);
            }
        }
    }

    fn shoot_mine(&mut self, r: &mut Renderer, ps: PlaceSite) {
        let lat = &self.realm.world.grid.lat;
        let centre = ps.centre(lat);
        let stand = ps.tile(lat, (3, 0));
        let look = ps.tile(lat, (0, 0));
        let k = ps.site.floor as f32;
        self.inv = Inventory::new();
        self.inv.add(craft::PITCH_TORCH, 1);
        self.hotbar = 0;
        self.time = noon_at(self.realm.world.grid.center(centre));
        self.stand_looking(stand, k + 1.01, self.cell_point(look, k + 1.8));
        self.sync_viewpoint_chunks(r, self.player.up(), k + 1.5, true);
        self.render_shot(r, "smoke_place_mine.png", false, false);
    }

    fn shoot_vault(&mut self, r: &mut Renderer, ps: PlaceSite) {
        let lat = &self.realm.world.grid.lat;
        let centre = ps.centre(lat);
        // Stand against the opposite wall holding a lantern so the nest and both crates read clearly.
        let stand = ps.tile(lat, (-2, 0));
        let k = ps.site.floor as f32;
        self.inv = Inventory::new();
        self.inv.add(craft::LANTERN, 1);
        self.hotbar = 0;
        self.time = noon_at(self.realm.world.grid.center(centre));
        self.stand_looking(stand, k + 1.01, self.cell_point(centre, k + 1.4));
        self.sync_viewpoint_chunks(r, self.player.up(), k + 1.5, true);
        self.render_shot(r, "smoke_place_vault.png", false, false);
    }

    fn shoot_wreck(&mut self, r: &mut Renderer, ps: PlaceSite) {
        let lat = &self.realm.world.grid.lat;
        let centre = ps.centre(lat);
        let dir = self.realm.world.grid.center(centre);
        // From high off the starboard beam the whole hull shows, stern to
        // bow. Neighbours lie 60 degrees apart, so the walk takes turns
        // between the two on either side of the beam.
        let side = |off| self.realm.world.grid.center(ps.tile(lat, off)) - dir;
        let (fore, aft) = (side((1, -1)), side((0, -1)));
        let k = ps.site.floor as f32;
        self.inv = Inventory::new();
        self.hotbar = 0;
        self.time = noon_at(dir) - DAY_LENGTH * 0.06;
        let stand = self.tiles_toward(self.tiles_toward(centre, fore, 6), aft, 6);
        let ground = self.realm.world.surface_height(stand) as f32;
        self.stand_looking(stand, (k + 7.).max(ground + 2.5), self.cell_point(centre, k + 1.5));
        self.sync_viewpoint_chunks(r, self.player.up(), self.player.body.y, true);
        self.render_shot(r, "smoke_place_wreck.png", false, false);
    }

    fn shoot_trench(&mut self, r: &mut Renderer, ps: PlaceSite) {
        let lat = &self.realm.world.grid.lat;
        let centre = ps.centre(lat);
        let dir = self.realm.world.grid.center(centre);
        let k = ps.site.floor as f32;
        let sea = self.realm.world.spec().sea_level as f32;
        let stand = ps.tile(lat, (4, 0));
        let away = (self.realm.world.grid.center(stand) - dir).normalize_or(planet::tangent_frame(dir).0);
        let cam_t = self.tiles_toward(centre, away, 7);
        self.inv = Inventory::new();
        self.hotbar = 0;
        self.time = noon_at(dir);
        let cam_y = (k + 4.5).min(sea - 1.2);
        self.stand_looking(cam_t, cam_y, self.cell_point(centre, k + 3.2));
        self.sync_viewpoint_chunks(r, self.player.up(), cam_y, true);
        self.render_shot(r, "smoke_place_trench.png", false, false);
    }

    fn shoot_surface_place(&mut self, r: &mut Renderer, ps: PlaceSite, file: &str, dist: usize, lift: f32, look_lift: f32) {
        let centre = ps.centre(&self.realm.world.grid.lat);
        let dir = self.realm.world.grid.center(centre);
        let k = ps.site.floor as f32;
        self.inv = Inventory::new();
        self.hotbar = 0;
        self.time = noon_at(dir) - DAY_LENGTH * 0.06;
        let east = self.open_view_dir(centre, dist);
        let stand = self.tiles_toward(centre, east, dist);
        let ground = self.realm.world.surface_height(stand) as f32;
        self.stand_looking(stand, (k + lift).max(ground + 2.0), self.cell_point(centre, k + look_lift));
        self.sync_viewpoint_chunks(r, self.player.up(), self.player.body.y, true);
        self.render_shot(r, file, false, false);
    }

    fn shoot_court_far(&mut self, r: &mut Renderer) {
        let Some(site) = self.realm.world.loaded_regions().find_map(|reg| {
            self.realm.world.region(reg)?.sites.iter().copied().find(|s| s.biome == world::biomes::MEADOW)
        }).or_else(|| {
            self.realm.world.loaded_regions().find_map(|reg| self.realm.world.region(reg)?.sites.first().copied())
        }) else {
            return;
        };
        let centre = site.tile(&self.realm.world.grid.lat, (0, 0));
        let dir = self.realm.world.grid.center(centre);
        let k = site.floor as f32;
        let east = self.open_view_dir(centre, 58);
        let stand = self.tiles_toward(centre, east, 58);
        let ground = self.realm.world.surface_height(stand) as f32;
        // Put the court in known_courts and hold the wayglass so both the distant banner
        // spire and the golden wayglass mark show together.
        self.known_courts.clear();
        self.known_courts.insert(centre);
        self.inv = Inventory::new();
        self.inv.add(craft::WAYGLASS, 1);
        self.hotbar = 0;
        self.time = noon_at(dir) - DAY_LENGTH * 0.05;
        self.stand_looking(stand, (k + 22.0).max(ground + 12.0), self.cell_point(centre, k + 5.0));
        self.sync_viewpoint_chunks(r, self.player.up(), self.player.body.y, true);
        self.render_shot(r, "smoke_place_court_far.png", true, false);
        self.render_shot_sized(r, "smoke_wayglass_706.png", 706, 600, true, false);
        self.render_shot_sized(r, "smoke_wayglass_800.png", 800, 600, true, false);
    }

    fn open_view_dir(&self, centre: u32, dist: usize) -> Vec3 {
        let dir = self.realm.world.grid.center(centre);
        let east = planet::tangent_frame(dir).0;
        (0..12)
            .map(|i| glam::Quat::from_axis_angle(dir, i as f32 * std::f32::consts::TAU / 12.0) * east)
            .min_by_key(|&v| {
                (4..=dist)
                    .step_by(3)
                    .map(|d| self.realm.world.surface_height(self.tiles_toward(centre, v, d)))
                    .max()
            })
            .unwrap_or(east)
    }
}
