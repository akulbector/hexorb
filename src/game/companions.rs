//! The game's side of companions: the signs shown after a feeding.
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
