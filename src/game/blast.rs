//! Bursts from creatures. The host (or a single player) hurts every player
//! in range, less with distance, and breaks a few soft blocks right at the
//! burst. Only blocks the world generated break: a block a player placed
//! is never damaged.
use super::*;
use combat::Blow;

/// Blocks no harder than this can break in a burst.
const SOFT: f32 = 1.0;
/// Most blocks one burst breaks.
const MAX_BROKEN: usize = 4;
/// Cells whose centre is this close to the burst can break.
const BREAK_RADIUS: f32 = 1.6;

impl Game {
    pub(super) fn blast(&mut self, pos: Vec3, radius: f32, damage: f32, knockback: f32) {
        let blow = |at: Vec3| {
            let d = (at - pos).length();
            (d < radius).then(|| Blow { damage: damage * (1.0 - d / radius), knockback, from: pos.normalize() })
        };
        if let Some(b) = blow(self.player.body.world_at(self.realm.world.spec(), 0.9)).filter(|_| self.here())
            && self.strike(b)
        {
            let hp = self.player.health;
            self.smoke_note(|| format!("burst hit the player for {:.1}: health {hp:.0}", b.damage));
        }
        let (bodies, ids, _) = self.guest_bodies();
        for (body, id) in bodies.iter().zip(ids) {
            if let Some(b) = blow(body.world_at(self.realm.world.spec(), 0.9)) {
                self.hurt_guest(id, b);
            }
        }
        if self.rules.on(1) { self.shatter(pos); }
    }

    fn shatter(&mut self, pos: Vec3) {
        let t0 = self.realm.world.grid.locate(pos.normalize());
        let k0 = self.realm.world.spec().layer_of_radius(pos.length()).floor() as i32;
        let mut broken = 0;
        for t in self.realm.world.grid.ring(t0, 1) {
            for k in (k0 - 1).max(0)..=(k0 + 1).min(self.realm.world.spec().layers - 1) {
                let centre = self.realm.world.grid.center(t) * self.realm.world.spec().radius(k as f32 + 0.5);
                let old = self.realm.world.voxel(t, k);
                let b = old.block();
                let d = b.def();
                if !d.solid || !d.breakable() || d.hardness > SOFT || (centre - pos).length() > BREAK_RADIUS {
                    continue;
                }
                let natural = !self.realm.world.edits.contains_key(&self.realm.world.cell_index(t, k));
                if !natural {
                    continue;
                }
                self.realm.world.set_edit(t, k, AIR);
                self.realm.drop_block_contents((t, k), old, self.realm.world.grid.center(t));
                self.flush_detached();
                self.burst((t, k), b);
                broken += 1;
                if broken == MAX_BROKEN {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_hurts_less_with_distance_and_spares_placed_blocks() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 101.01);
        let t = g.player.body.tile;
        let ring = g.realm.world.grid.ring(t, 1);
        for &n in &ring {
            g.realm.world.set_raw(n, 100, world::DIRT);
        }
        // one neighbour holds a block the player placed
        g.realm.world.set_edit(ring[1], 101, world::DIRT);
        let centre = g.player.body.world_at(g.realm.world.spec(), 0.5);
        g.blast(centre, 4.8, 9.0, 12.0);
        let near = 20.0 - g.player.health;
        assert!(near > 7.0 && near < 9.0, "near the centre: {near}");
        assert_eq!(g.realm.world.get(ring[1], 101), world::DIRT, "a placed block stays");
        let open = ring.iter().filter(|&&n| g.realm.world.get(n, 100) == AIR).count();
        assert!((1..=MAX_BROKEN).contains(&open), "{open} natural blocks broke");
        // farther away, after the invulnerable time, less damage; out of range none
        g.player.health = 20.0;
        g.player.guard = combat::Guard::default();
        let side = g.ahead(3.0, 0.0) * g.realm.world.spec().radius(101.5);
        g.blast(side, 4.8, 9.0, 12.0);
        let far = 20.0 - g.player.health;
        assert!(far > 0.0 && far < near / 2.0, "farther away: {far}");
        g.player.guard = combat::Guard::default();
        g.blast(g.ahead(6.0, 0.0) * g.realm.world.spec().radius(101.5), 4.8, 9.0, 12.0);
        assert_eq!(20.0 - g.player.health, far, "out of range");
    }
}
