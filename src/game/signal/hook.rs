//! Running the signals of the realm in place, and hearing its chimes.
use super::super::*;
use super::Around;

/// Chimes are heard this far away, in blocks.
const CHIME_REACH: f32 = 32.0;

impl Game {
    /// One step of the signals of the realm in place, on a host or alone.
    pub(in crate::game) fn step_signals(&mut self) {
        let here = self.here();
        let realm = &mut self.realm;
        let pipe_work = (!realm.world.signal_funnels.is_empty() && (!realm.drops.list.is_empty() || !realm.carts.list.is_empty()))
            || (!realm.world.signal_readers.is_empty() && !realm.carts.list.is_empty());
        if realm.world.signal_plates.is_empty() && realm.world.signal_dirty.is_empty() && !pipe_work && realm.signals.is_idle() {
            return;
        }
        let standing = &mut realm.signals.standing;
        standing.clear();
        if !realm.world.signal_plates.is_empty() {
            let feet = |b: &crate::player::Body| (b.tile, b.y.floor() as i32);
            if here {
                standing.push(feet(&self.player.body));
            }
            if let Role::Host(h) = &self.role {
                standing.extend(h.clients.iter().filter(|c| c.realm == realm.id).filter_map(|c| c.body.as_ref()).map(feet));
            }
            standing.extend(realm.mobs.list.iter().map(|m| feet(&m.body)));
            standing.extend(realm.drops.list.iter().map(|d| feet(&d.body)));
        }
        let sun = (realm.id.def().sky != crate::defs::realms::Sky::Vault).then(|| rest::sun_at(self.time));
        let mut around = Around { storage: &mut realm.storage, drops: &mut realm.drops, carts: &mut realm.carts, sun };
        realm.signals.step(&mut realm.world, &mut around);
        while let Some((pos,code))=self.realm.signals.launches.pop() { self.launch(pos,code); }
        while let Some((pos, aim, shot)) = self.realm.signals.fired.pop() {
            let spec = self.realm.world.spec().clone();
            self.realm.shots.fire(&spec, shot, pos, aim, 0.85, shots::Owner::Creature(0));
            self.audio.play(Sfx::StiltSpit(0.6));
        }
        for i in 0..self.realm.signals.rang.len() {
            let (c, note) = self.realm.signals.rang[i];
            self.hear_chime(c, note);
        }
        for i in 0..self.realm.signals.bells.len() {
            let cell = self.realm.world.cell_of(self.realm.signals.bells[i]);
            self.ring_court_bell(cell);
        }
        for i in 0..self.realm.signals.emptied.len() {
            let c = self.realm.world.cell_of(self.realm.signals.emptied[i]);
            self.store_changed(c);
        }
    }

    pub(in crate::game) fn show_chimes(&mut self) {
        use crate::particles::ParticleShape;
        let flashes = &mut self.realm.signals.flashes;
        flashes.retain(|&(_, start, _)| self.sim_steps.saturating_sub(start) < 42);
        for &(pos, start, note) in flashes.iter() {
            let t = self.sim_steps.saturating_sub(start) as f32 / 42.;
            let scale = pos.length() * (self.realm.world.spec().q - 1.);
            let up = pos.normalize();
            let tint = [1., 0.8, 0.12 + 0.1 * f32::from(note)];
            if t < 0.25 {
                self.particles.sign(pos + up * scale * 0.54, scale * 0.65, tint, ParticleShape::Soft);
            }
            self.particles.sign(pos + up * scale * (0.78 + t), scale * 0.19, tint, ParticleShape::Note);
        }
        // Subtle rising note particle over any playing Tune box nearby.
        if self.here() && !self.orbit && self.sim_steps.is_multiple_of(30) {
            let w = &self.realm.world;
            let spec = w.spec();
            let pdir = self.player.body.dir;
            let py = self.player.body.y;
            for (&(t, k), &state) in &w.music_boxes {
                if !w.is_loaded(t) {
                    continue;
                }
                let dir = w.grid.center(t);
                let far = spec.blocks_between(dir, pdir) + (k as f32 - py).abs();
                if far <= CHIME_REACH {
                    let pos = dir * spec.radius(k as f32 + 0.5);
                    let scale = pos.length() * (spec.q - 1.0);
                    let lights = crate::defs::blocks::TUNE_LIGHTS;
                    let tint = lights[(state & 7) as usize % lights.len()].def().colour;
                    self.particles.sign(pos + dir * scale * 0.85, scale * 0.22, tint, ParticleShape::Note);
                }
            }
        }
    }

    /// The chime in cell `c` rang `note`; play it if it is near enough.
    pub(in crate::game) fn hear_chime(&mut self, c: world::Cell, note: u8) {
        if !self.here() {
            return;
        }
        let w = &self.realm.world;
        let (t, k) = w.cell_of(c);
        let pos = w.grid.center(t) * w.spec().radius(k as f32 + 0.5);
        let far = w.spec().blocks_between(pos.normalize(), self.player.body.dir) + (k as f32 - self.player.body.y).abs();
        let gain = 1.0 - far / CHIME_REACH;
        if gain > 0.0 {
            self.audio.play(Sfx::Chime(gain, note));
            let flashes = &mut self.realm.signals.flashes;
            if flashes.len() >= 32 { flashes.remove(0); }
            flashes.push((pos, self.sim_steps, note));
        }
    }
}
