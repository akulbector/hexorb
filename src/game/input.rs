use super::*;

impl Game {
    pub(super) fn input(&self) -> Input {
        if let Some(sn) = &self.smoke_net {
            let mut i = Input::none();
            // at the end of the run the guest climbs out of the well and
            // walks about in the core
            if self.role.is_guest() && sn.arrived.is_some() {
                i.forward = 1.0;
                i.jump = true;
            }
            return i;
        }
        if self.smoke_state.size.on {
            return self.size_smoke_input();
        }
        if self.smoke_state.realm.on {
            return self.realm_smoke_input();
        }
        if self.smoke {
            let n = self.frame_no;
            let mut i = Input::none();
            if (60..140).contains(&n) || (536..560).contains(&n) {
                i.forward = 1.0;
            }
            if (100..106).contains(&n) || (476..536).contains(&n) {
                i.jump = true;
            }
            return i;
        }
        if !self.grabbed || self.craft_open || self.help || self.settings_open || self.pause_open {
            return Input::none();
        }
        let k = |c: KeyCode| self.keys.contains(&c);
        Input {
            forward: (k(KeyCode::KeyW) as i32 - k(KeyCode::KeyS) as i32) as f32,
            strafe: (k(KeyCode::KeyD) as i32 - k(KeyCode::KeyA) as i32) as f32,
            jump: k(KeyCode::Space),
            down: k(KeyCode::ShiftLeft) || k(KeyCode::ShiftRight),
            sprint: k(KeyCode::ControlLeft) || k(KeyCode::KeyR),
        }
    }
}

#[derive(Default)]
pub(super) struct Sprint {
    remaining: f32,
    pub latched: bool,
    pub active: bool,
}

impl Sprint {
    pub fn tap(&mut self) {
        self.latched = self.remaining > 0.;
        self.remaining = if self.latched { 0. } else { 0.28 };
    }
}

impl Game {
    pub(super) fn sprint_input(&mut self, mut input: Input, dt: f32) -> Input {
        self.sprint.remaining -= dt;
        let held = self.held().def();
        let slow = self.needs.bite > 0. || self.drawn > 0. || self.mouse_right &&
            (held.draw > 0. || (!self.creative && held.nutrition > 0 && self.needs.vitals.food < 99.5));
        let allowed = input.forward > 0. && !input.down && !self.player.body.blocked
            && !slow && !self.riding_raft() && !self.orbit
            && (self.creative || self.needs.vitals.food > combat::REGEN_FOOD);
        self.sprint.latched &= allowed;
        input.sprint = allowed && (input.sprint || self.sprint.latched);
        self.sprint.active = input.sprint;
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprint_starts_on_a_quick_second_tap_or_ctrl_and_stops_on_interruptions() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: false });
        g.grabbed = true;
        g.creative = false;
        g.keys.insert(KeyCode::KeyW);
        let tick = |g: &mut Game| g.sprint_input(g.input(), STEP).sprint;
        g.sprint.tap();
        assert!(!tick(&mut g));
        g.sprint_input(Input::none(), 0.3);
        g.sprint.tap();
        assert!(!tick(&mut g));
        g.sprint.tap();
        assert!(tick(&mut g));
        g.player.body.blocked = true;
        assert!(!tick(&mut g));
        g.player.body.blocked = false;
        assert!(!tick(&mut g));
        g.keys.insert(KeyCode::ControlLeft);
        assert!(tick(&mut g));
        g.keys.remove(&KeyCode::KeyW);
        assert!(!tick(&mut g));
        g.keys.insert(KeyCode::KeyW);
        g.keys.insert(KeyCode::ShiftLeft);
        assert!(!tick(&mut g));
        g.keys.remove(&KeyCode::ShiftLeft);
        g.needs.bite = 0.1;
        assert!(!tick(&mut g));
        g.needs.bite = 0.;
        g.drawn = 0.1;
        assert!(!tick(&mut g));
        g.drawn = 0.;
        g.needs.vitals.food = 70.;
        assert!(!tick(&mut g));
        g.needs.vitals.food = 71.;
        assert!(tick(&mut g));
        g.survive(1.);
        assert!(g.needs.vitals.food < 70.8);
        g.needs.vitals.food = 0.;
        g.creative = true;
        assert!(tick(&mut g));
    }
}
