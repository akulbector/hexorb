//! The quake cairn that calls the Quakeback up: a quakestone on a hex
//! column, a cinder brick on each of its six sides at the same layer, and
//! open air in the two cells above the quakestone. A raid banner set on
//! the quakestone of a whole cairn lights it; a cairn that is not whole,
//! or one in a realm whose Quakeback is already up, keeps the banner.

use super::*;
use crate::defs::blocks::CINDER_BRICK;

/// Whether the quakestone at `(t, k)` stands in a whole cairn.
pub(in crate::game) fn whole(w: &World, (t, k): Cell) -> bool {
    let n = w.grid.neighbors(t);
    w.get(t, k) == QUAKESTONE
        && n.len() == 6
        && n.iter().all(|&c| w.get(c, k) == CINDER_BRICK)
        && w.get(t, k + 1) == AIR
        && w.get(t, k + 2) == AIR
}

impl realm::Realm {
    /// Why a click with `item` on `cell` does not light it, if it is a
    /// quakestone that `item` would light.
    pub(in crate::game) fn cairn_refusal(&self, (t, k): Cell, item: craft::Item) -> Option<&'static str> {
        if item != craft::RAID_BANNER || !self.world.grid.is_tile(t) || self.world.get(t, k) != QUAKESTONE {
            return None;
        }
        if self.quake.is_some() {
            Some("Quakeback already awake")
        } else if !whole(&self.world, (t, k)) {
            Some("Cairn not whole")
        } else {
            None
        }
    }
}

impl Game {
    /// A click lit the quakestone at `altar`, made by a player at `by`:
    /// the Quakeback rouses, to come up a little beyond the cairn.
    pub(in crate::game) fn cairn_lit(&mut self, altar: Cell, by: Vec3) {
        if self.role.is_guest() || self.realm.quake.is_some() {
            return;
        }
        let mut fighters = Vec::new();
        self.fighters_into(&mut fighters);
        let w = &self.realm.world;
        let spec = w.spec().clone();
        let centre = w.grid.center(altar.0);
        let n = fighters.iter().filter(|f| spec.blocks_between(f.dir, centre) < machine::LEASH).count();
        let away = flat(centre, centre - by, planet::tangent_frame(centre).0);
        let at = forward(&spec, centre, away, RISE_FROM_CAIRN);
        let y = walk::rest(w, w.grid.locate(at), altar.1 + 3) as f32;
        let heading = flat(at, by - at, -away);
        self.realm.quake = Some(Quakeback::new(altar, at, y, heading, n.max(1)));
        self.particles.emit(crate::particles::ParticleKind::WellGlow, centre * spec.radius(altar.1 as f32 + 1.2), None, self.settings.particles, altar.0);
        self.audio.play(Sfx::Thunder(0.25));
        self.smoke_note(|| format!("the cairn at {}/{} rouses the quakeback for {n} players", altar.0, altar.1));
    }
}
