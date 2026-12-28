//! Only the authority can change the sky or the rules of a world.
use super::*;
use crate::net::Msg;
use world::weather::{Precip, Weather};

impl Weather {
    pub(super) fn message(&self) -> Msg {
        Msg::Weather {
            wet: self.wet,
            target: self.target,
            storm: self.storm,
            storm_target: self.storm_target,
            drift: self.drift,
            forced: self.forced,
            forced_storm: self.forced_storm,
        }
    }
}

impl Game {
    pub(super) fn apply_mode(&mut self, creative: bool) {
        self.spectator = false;
        self.follow = None;
        self.creative = creative;
        self.close_craft();
        self.drawn = 0.;
        self.dig = None;
        self.safe = 0.;
        self.mouse_left = false;
        self.mouse_right = false;
        self.needs.bite = 0.;
        if !creative { self.player.flying = false; }
        self.player.unstuck(&self.realm.world);
        self.say(if creative { "Creative" } else { "Survival" });
    }

    pub(super) fn creative_key(&mut self, key: KeyCode) -> bool {
        use KeyCode::*;
        if self.role.is_guest() { return false; }
        if key == KeyG {
            self.apply_mode(!self.creative);
            if let Role::Host(h) = &mut self.role {
                for c in &mut h.clients { c.conn.send(&Msg::Mode(self.creative)); }
            }
            return true;
        }
        if !self.creative || self.under_vault() { return false; }
        let up = self.player.up();
        let noon = noon_at(up);
        let at = match key {
            KeyJ => 2. * noon - dusk_at(up),
            KeyK => noon,
            KeyL => dusk_at(up),
            KeyN => noon + DAY_LENGTH * 0.5,
            KeyY | KeyU | KeyI => {
                self.realm.weather.set_forced(if key == KeyY { 0. } else { 1. });
                self.realm.weather.forced = Some(match key {
                    KeyY => Precip::None, KeyU => Precip::Rain, _ => Precip::Snow,
                });
                self.broadcast_weather();
                return true;
            }
            _ => return false,
        };
        self.time += (at - self.time).rem_euclid(DAY_LENGTH);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_solar_events_and_precipitation_override_the_biome() {
        use KeyCode::*;
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        assert!(!g.creative_key(KeyN));
        assert!(g.creative_key(KeyG));
        assert!(g.creative);
        let up = g.player.up();
        for key in [KeyJ, KeyK, KeyL, KeyN] {
            assert!(g.creative_key(key));
            let light = up.dot(g.sun_dir());
            match key {
                KeyK => assert!(light > 0.8),
                KeyN => assert!(light < -0.6),
                _ => assert!(light.abs() < 0.05),
            }
        }
        for (key, want) in [(KeyI, Precip::Snow), (KeyU, Precip::Rain), (KeyY, Precip::None)] {
            assert!(g.creative_key(key));
            assert_eq!(g.realm.weather.precipitation(world::biomes::SUN_DUNES, 50, 50), want);
        }
    }
}
