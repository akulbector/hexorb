//! The game's side of companions: the signs shown after a feeding,
//! naming with a name tag, and going along through delving wells.
use super::*;
use crate::particles::ParticleKind;

/// Sparks the colour of a collar for a feeding that tamed or healed.
const GLAD: [f32; 3] = [1.0, 0.45, 0.62];
/// A grey puff for food a wild creature took without growing tame.
const REFUSED: [f32; 3] = [0.55, 0.55, 0.58];

impl Game {
    /// Sparks over a creature that just grew tame or was healed, a grey
    /// puff over one that took the food and stayed wild. A LAN guest sees
    /// the same, from the bond in each snapshot.
    pub(super) fn show_companion_signs(&mut self) {
        if !self.sim_steps.is_multiple_of(8) {
            return;
        }
        let spec = self.realm.world.spec();
        for m in self.realm.mobs.list.iter().filter(|m| m.state.bond.cheer != 0.) {
            let (kind, colour) = if m.state.bond.cheer > 0. { (ParticleKind::WellGlow, GLAD) } else { (ParticleKind::VentSteam, REFUSED) };
            let at = m.body.world_at(spec, m.body.height + 0.2);
            self.particles.emit(kind, at, Some(colour), self.settings.particles, m.body.tile);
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
            g.realm.mobs.take_followers(&g.realm.world, key, well)
        });
        if let Some(going) = going.filter(|g| !g.is_empty()) {
            self.in_realm(to, |g| g.realm.mobs.bring(&g.realm.world, going, at, y));
        }
    }
}
