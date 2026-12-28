//! Fishing with a line. A click with the right button casts the float (hold
//! the button to cast further). Once the float settles in water, fish bite
//! now and then: the float dips under and splashes for `BITE` seconds.
//! A second click reels the line in; during a bite it brings up a catch
//! from the table in `defs::loot::catch`, at other times nothing. Bites
//! come sooner in rain and in open water.
//!
//! The float is a projectile (`Shot::Float`) and travels to guests in each
//! snapshot with its age, and the bite times come from its id and age
//! alone, so everyone sees the same float dip at the same moments. Each
//! computer draws the line from its owner's hand to the float.

use super::shots::{Flying, Owner};
use super::*;
use crate::defs::loot::catch::{self, Spot};

/// Seconds a bite lasts; reeling in during one lands the catch.
pub(super) const BITE: f32 = 0.9;
/// How far a quick click casts, as a fraction of a full cast.
pub(super) const CLICK_CAST: f32 = 0.45;
/// Blocks a float may be from its owner and still be drawn on a line.
const LINE_REACH: f32 = 26.0;

/// How far into a bite a float is, 0 to 1, `age` seconds after it settled,
/// or None between bites. `quick` scales the waits between bites.
pub(super) fn biting(id: u32, age: f32, quick: f32) -> Option<f32> {
    let mut start = 0.0;
    for n in 0..512 {
        start += (4.0 + 8.0 * crate::noise::hash01(id as i64, n, 0, 0xF15B)) * quick;
        if age < start {
            return None;
        }
        if age < start + BITE {
            return Some((age - start) / BITE);
        }
        start += BITE;
    }
    None
}

impl Game {
    /// Where a settled float lies, for the catch table and the bite times:
    /// None while it is still flying or out of water.
    pub(super) fn float_spot(&self, s: &Flying) -> Option<Spot> {
        if s.vel != Vec3::ZERO {
            return None;
        }
        let w = &self.realm.world;
        let t = w.grid.locate(s.pos.normalize());
        let y = w.spec().layer_of_radius(s.pos.length());
        let (false, surface) = world::fluid_at(w, t, y - 0.1)? else { return None };
        let k = surface.ceil() as i32 - 1;
        let biome = w.biome(t);
        let sea = biome.def().sea || k <= w.spec().sea_level;
        let wet = |t: u32, k: i32| world::is_fluid(w.get(t, k)) && !world::is_lava(w.get(t, k));
        let open = w.grid.ring(t, 2).into_iter().all(|n| w.is_loaded(n) && wet(n, k)) && (1..=3).all(|d| wet(t, k - d));
        let rain = self.realm.weather.sample(t_dir(w, t), biome, k, w.spec().sea_level).wet > 0.35;
        Some(Spot { sea, fish: biome.def().fish, rain, open })
    }

    /// How far into a bite the float `s` is, if it is biting now.
    pub(super) fn float_bite(&self, s: &Flying) -> Option<f32> {
        let spot = self.float_spot(s)?;
        let quick = if spot.rain { 0.7 } else { 1.0 } * if spot.open { 0.75 } else { 1.0 };
        biting(s.id, s.age, quick)
    }

    /// Reel in the line of `owner`, on a host or alone. During a bite the
    /// catch drops at the owner's feet. Returns whether there was a line out.
    pub(super) fn reel(&mut self, owner: Owner) -> bool {
        let Some(i) = self.realm.shots.list.iter().position(|s| s.owner == owner && s.kind.def().fishes) else { return false };
        let s = self.realm.shots.list[i].clone();
        let catch = self.float_bite(&s).and_then(|_| {
            let spot = self.float_spot(&s)?;
            catch::roll_catch(crate::noise::hash01(s.id as i64, (s.age * 10.0) as i64, 1, self.realm.world.seed), spot)
        });
        self.realm.shots.list.remove(i);
        match catch {
            Some(item) => {
                if let Owner::Player(pid) = owner {
                    self.earn_goal_for(pid, crate::defs::goals::CATCH_FISH);
                    if pid==0 { self.stats.add("",7,1); }
                    else if let Role::Host(h)=&self.role && let Some(c)=h.clients.iter().find(|c|c.id==pid) {
                        self.stats.add(&c.name,7,1);
                    }
                }
                self.shot_landed(shots::Struck::Catch(item), &s, s.pos);
            }
            None => self.particles.emit(crate::particles::ParticleKind::Splash, s.pos, None, self.settings.particles, self.player.body.tile),
        }
        true
    }

    /// The right button with a line held: reel in a line that is out
    /// instead of drawing a new cast. True when the click was used, and
    /// until the button is let go after it.
    pub(super) fn reel_click(&mut self) -> bool {
        if !self.held().def().cast.is_some_and(|c| c.def().fishes) {
            self.reeled = false;
            return false;
        }
        if self.reeled {
            self.reeled = self.mouse_right;
            self.drawn = 0.0;
            return true;
        }
        let me = Owner::Player(self.local_player_id());
        if !self.mouse_right || self.drawn > 0.0 || !self.realm.shots.list.iter().any(|s| s.owner == me && s.kind.def().fishes) {
            return false;
        }
        self.reeled = true;
        self.hand_swing = 0.01;
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&crate::net::Msg::Reel);
            // the host takes the float away; it goes here at once
            self.realm.shots.list.retain(|s| !(s.owner == me && s.kind.def().fishes));
        } else {
            self.reel(me);
        }
        true
    }

    /// Floats and their lines for this frame. A float bobs on the water and
    /// dips under during a bite, with a splash as it goes.
    pub(super) fn mesh_floats(&mut self) {
        let spec = self.realm.world.spec().clone();
        let scale = |y: f32| spec.radius(y + 1.0) - spec.radius(y);
        let me = self.local_player_id();
        let t = self.sim_steps as f32 * STEP;
        let floats: Vec<(Flying, Option<f32>)> = self.realm.shots.list.iter().filter(|s| s.kind.def().fishes).map(|s| (s.clone(), self.float_bite(s))).collect();
        for (s, bite) in floats {
            let up = s.pos.normalize();
            let size = scale(spec.layer_of_radius(s.pos.length()));
            let bob = if s.vel == Vec3::ZERO { (t * 2.3 + s.id as f32).sin() * 0.04 } else { 0.0 };
            let dip = bite.map_or(0.0, |b| -0.22 * (b * std::f32::consts::PI).sin().max(0.4));
            let at = s.pos + up * (bob + dip) * size;
            let (e1, e2) = planet::tangent_frame(up);
            let h = s.kind.def().size * size;
            mesh::push_cube(&mut self.mob_buf, at, [e1 * h, up * h * 1.2, e2 * h], s.kind.def().look);
            mesh::push_cube(&mut self.mob_buf, at + up * h * 1.6, [e1 * h * 0.3, up * h * 0.5, e2 * h * 0.3], crate::defs::looks::CREAM);
            if bite.is_some() && self.sim_steps.is_multiple_of(9) {
                self.particles.emit(crate::particles::ParticleKind::Splash, at, None, self.settings.particles, self.player.body.tile);
            }
            let Owner::Player(id) = s.owner else { continue };
            let hand = if id == me && self.here() {
                Some(self.player.body.world_at(&spec, 1.3) + self.player.look_dir() * 0.6 * scale(self.player.body.y))
            } else {
                self.remotes.iter().find(|r| r.id == id).map(|r| r.feet + r.up * 1.3 * scale(r.y) + r.heading * 0.6 * scale(r.y))
            };
            if let Some(from) = hand.filter(|h| h.distance(at) < LINE_REACH * size) {
                frame::push_rope(&mut self.mob_buf, from, at + up * h * 2.0, size, 0.012, crate::world::ROPE.material());
            }
        }
    }
}

fn t_dir(w: &World, t: u32) -> Vec3 {
    w.grid.center(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::shots::Shot;

    #[test]
    fn bites_come_and_go_and_come_sooner_when_quick() {
        let first = |quick: f32| (0..6000).map(|i| i as f32 * 0.01).find(|&a| biting(77, a, quick).is_some()).unwrap();
        let (slow, fast) = (first(1.0), first(0.5));
        assert!((4.0..=12.0).contains(&slow), "first bite after {slow} s");
        assert!(fast < slow);
        // a bite lasts BITE seconds and is followed by a wait
        let end = (0..6000).map(|i| slow + i as f32 * 0.01).find(|&a| biting(77, a, 1.0).is_none()).unwrap();
        assert!((end - slow - BITE).abs() < 0.05);
        assert!((0..300).map(|i| end + i as f32 * 0.01).any(|a| biting(77, a, 1.0).is_none()));
    }

    fn water_game() -> (Game, u32) {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::new(40)), 100), GameOpts { smoke: true });
        let t = g.player.body.tile;
        g.realm.world.set_biome(t, world::biomes::MIRE_FEN);
        for n in g.realm.world.grid.ring(t, 3) {
            for k in 97..=101 {
                g.realm.world.set_edit(n, k, world::WATER);
            }
        }
        (g, t)
    }

    fn settle(g: &mut Game, t: u32) {
        let dir = g.realm.world.grid.center(t);
        let at = dir * g.realm.world.spec().radius(103.0);
        g.realm.shots.fire(g.realm.world.spec(), Shot::Float, at, -dir, 1.0, Owner::Player(0));
        for _ in 0..90 {
            g.update_shots(STEP);
        }
        assert_eq!(g.realm.shots.list[0].vel, Vec3::ZERO, "the float settled");
    }

    /// Wait for the first bite on the settled float.
    fn wait_for_bite(g: &mut Game) {
        let mut steps = 0;
        while g.float_bite(&g.realm.shots.list[0]).is_none() {
            g.update_shots(STEP);
            steps += 1;
            assert!(steps < 60 * 40, "no bite came");
        }
    }

    #[test]
    fn reeling_in_during_a_bite_lands_a_catch_and_between_bites_nothing() {
        let (mut g, t) = water_game();
        settle(&mut g, t);
        assert!(g.float_bite(&g.realm.shots.list[0]).is_none(), "no bite at once");
        assert!(g.reel(Owner::Player(0)));
        assert!(g.realm.shots.list.is_empty() && g.realm.drops.list.is_empty(), "nothing between bites");
        assert!(!g.reel(Owner::Player(0)), "no line out");
        settle(&mut g, t);
        wait_for_bite(&mut g);
        assert!(g.realm.shots.list.len() == 1, "the float waits through a bite");
        assert!(g.reel(Owner::Player(0)));
        let got = g.realm.drops.list.pop().expect("a catch").state.stack.item;
        assert!(catch::CATCHES.iter().any(|r| r.item == got) || got == world::biomes::MIRE_FEN.def().fish);
        assert_eq!(g.realm.motes.snapshots(false).count(), 1, "a catch gives experience");
    }

    #[test]
    fn water_poured_in_the_core_holds_no_fish() {
        let (mut g, t) = water_game();
        g.realm.world.set_biome(t, world::biomes::EMBER_FLATS);
        settle(&mut g, t);
        wait_for_bite(&mut g);
        assert!(g.reel(Owner::Player(0)));
        assert!(g.realm.drops.list.is_empty());
    }

    #[test]
    fn a_float_in_open_water_counts_as_open() {
        let (mut g, t) = water_game();
        settle(&mut g, t);
        let spot = g.float_spot(&g.realm.shots.list[0]).unwrap();
        assert!(spot.open && !spot.rain);
        g.realm.shots.list.clear();
        // a puddle one cell wide is not open water
        let (mut p, t2) = water_game();
        for n in p.realm.world.grid.ring(t2, 3).into_iter().skip(1) {
            for k in 97..=101 {
                p.realm.world.set_edit(n, k, world::DIRT);
            }
        }
        settle(&mut p, t2);
        assert!(!p.float_spot(&p.realm.shots.list[0]).unwrap().open);
    }

    #[test]
    fn a_click_reels_in_and_holding_on_does_not_cast_again() {
        let (mut g, t) = water_game();
        g.inv.add(craft::LINE, 1);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::LINE).unwrap();
        settle(&mut g, t);
        g.mouse_right = true;
        assert!(g.reel_click());
        assert!(g.realm.shots.list.is_empty());
        for _ in 0..60 {
            assert!(g.reel_click(), "holding on after reeling in draws nothing");
        }
        g.mouse_right = false;
        assert!(g.reel_click());
        assert!(!g.reel_click(), "the next click casts again");
    }
}
