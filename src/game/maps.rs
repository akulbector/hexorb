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
                    if let Some(chart) = self.realm.world.maps.get_mut(id) {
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
                        if let Some(chart) = self.realm.world.maps.get_mut(id) {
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
        if self.orbit || self.sleeping || self.realm.id != RealmId::SURFACE {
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
