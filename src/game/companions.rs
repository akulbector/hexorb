//! The game's side of companions: the signs shown after a feeding,
//! naming with a name tag, and going along through delving wells.
use super::*;
use crate::particles::ParticleShape;

/// Sparks the colour of a collar for a feeding that tamed or healed.
const GLAD: [f32; 3] = [1.0, 0.45, 0.62];
/// A grey puff for food a wild creature took without growing tame.
const REFUSED: [f32; 3] = [0.55, 0.55, 0.58];

impl Game {
    /// Sparks over a creature that just grew tame or was healed, a grey
    /// puff over one that took the food and stayed wild. A LAN guest sees
    /// the same, from the bond in each snapshot.
    pub(super) fn show_companion_signs(&mut self) {
        let spec = self.realm.world.spec();
        for m in self.realm.mobs.list.iter().filter(|m| m.state.bond.cheer != 0.) {
            let left = m.state.bond.cheer;
            let rise = (1.6 - left.abs()).max(0.) * 0.42;
            let at = m.body.world_at(spec, m.body.height + 0.25 + rise);
            let scale = at.length() * (spec.q - 1.);
            if left < 0. {
                self.particles.sign(at, scale * 0.095, REFUSED, ParticleShape::Soft);
            } else {
                let side = self.player.heading.cross(m.body.dir).normalize_or_zero();
                for i in [-1f32, 0., 1.] {
                    let offset = side * (i * 0.21) - m.body.dir * (i.abs() * 0.11);
                    self.particles.sign(at + offset * scale, scale * 0.09, GLAD, ParticleShape::Heart);
                }
            }
        }
    }
}

impl Game {
    /// Opens the text entry for naming creature `id`.
    pub(super) fn start_naming(&mut self, id: u32) {
        self.open_chat();
        self.chat.naming = Some(id);
    }

    pub(super) fn type_name(&mut self, key: KeyCode, text: &str) {
        let (Some(id), Some(line)) = (self.chat.naming, &mut self.chat.entry) else { return };
        match key {
            KeyCode::Escape => {}
            KeyCode::Backspace => { line.pop(); return; }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(name) = mobs::Name::new(line) {
                    let slot = self.hotbar;
                    if self.role.is_guest() {
                        self.send_inv_action(crate::net::InvAction::Name { slot: slot as u8, id, name });
                    } else if self.realm.mobs.name(&self.realm.world, &mut self.inv, slot, &self.player.body, id, name) {
                        self.audio.play(Sfx::Place);
                    }
                }
            }
            _ => {
                for c in text.chars() {
                    line.push(c);
                    if line.len() > mobs::NAME_MAX || !(' '..='~').contains(&c) { line.pop(); }
                }
                return;
            }
        }
        self.chat.naming = None;
        self.chat.entry = None;
    }
}

impl Game {
    /// The companions and led creatures of the player with `key` near the
    /// well at `from` go with them to the arrival, `at` and `y`, in `to`.
    pub(super) fn bring_followers(&mut self, from: wells::Spot, key: mobs::OwnerKey, to: crate::defs::realms::RealmId, at: Vec3, y: f32) {
        let going = self.in_realm(from.0, |g| {
            let well = g.realm.world.grid.center(from.1);
            let group = g.realm.mobs.take_followers(&g.realm.world, key, well);
            let cargo = group.iter().map(|m| {
                let key = crate::net::StoreKey::Creature(m.id);
                g.close_store(key);
                g.realm.storage.remove(key)
            }).collect::<Vec<_>>();
            (group, cargo)
        });
        if let Some((group, cargo)) = going.filter(|(g, _)| !g.is_empty()) {
            self.in_realm(to, |g| {
                let start = g.realm.mobs.list.len();
                g.realm.mobs.bring(&g.realm.world, group, at, y);
                for (m, contents) in g.realm.mobs.list[start..].iter().zip(cargo) {
                    if let Some(c) = contents {
                        g.realm.storage.boxes.insert(crate::net::StoreKey::Creature(m.id), c);
                    }
                }
            });
        }
    }

    pub(super) fn drop_tack(&mut self, id: u32, pos: Vec3, saddle: bool, pack: bool) {
        let key = crate::net::StoreKey::Creature(id);
        self.close_store(key);
        if let Some(c) = self.realm.storage.remove(key) {
            for st in c.slots.into_iter().flatten() {
                self.realm.drops.spawn(&self.realm.world, pos, st);
            }
        }
        for (fitted, item) in [(saddle, craft::SADDLE), (pack, craft::BAGS)] {
            if fitted && let Some(st) = craft::Stack::new(item, 1) {
                self.realm.drops.spawn(&self.realm.world, pos, st);
            }
        }
    }
}

#[test]
fn feedback_survives_all_particle_settings() {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.up(), 51.);
    let i = g.realm.mobs.spawn(&g.realm.world, Kind::Dog, g.player.up(), 51.);
    for amount in crate::settings::ParticleAmount::ALL {
        g.settings.particles = amount;
        for (cheer, count) in [(-1., 1), (1., 3), (0., 0)] {
            g.realm.mobs.list[i].state.bond.cheer = cheer;
            g.particles.gpu.clear();
            g.show_companion_signs();
            assert_eq!(g.particles.gpu.len(), count);
        }
        let cell = g.realm.world.cell_index(g.player.body.tile, g.player.body.y as i32);
        g.hear_chime(cell, 2);
        g.show_chimes();
        assert_eq!(g.particles.gpu.len(), 2);
        g.sim_steps += 43;
        g.particles.gpu.clear();
        g.show_chimes();
        assert!(g.particles.gpu.is_empty());
    }
}
