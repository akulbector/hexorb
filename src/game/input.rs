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
        if !self.grabbed || self.craft_open || self.help || self.goals_open || self.settings_open || self.pause_open {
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
        let blocking = self.guarding() && self.inv.off_hand().def().shield;
        if blocking {
            let factor = 0.45 / input.forward.hypot(input.strafe).max(1.);
            input.forward *= factor;
            input.strafe *= factor;
        }
        let slow = blocking || self.needs.bite > 0. || self.drawn > 0. || self.mouse_right &&
            (held.draw > 0. || (!self.creative && held.nutrition > 0 && self.needs.vitals.food < 99.5));
        let allowed = input.forward > 0. && !input.down && !self.player.body.blocked
            && !slow && !self.riding_raft() && !self.riding_cart() && !self.orbit
            && (self.creative || self.needs.vitals.food > combat::REGEN_FOOD);
        self.sprint.latched &= allowed;
        input.sprint = allowed && (input.sprint || self.sprint.latched);
        self.sprint.active = input.sprint;
        input
    }
}

/// Seconds Shift must be held alone before it lowers a flying player.
const FLY_SHIFT_DELAY: f32 = 0.2;

/// Shift both lowers a flying player and, with a right-click, places
/// against a block that a right-click would open. `held` is how long Shift
/// has been down; `placing` is set by a right-click made with Shift down.
#[derive(Default)]
pub(super) struct FlyShift {
    held: f32,
    pub placing: bool,
}

impl Game {
    /// In flight, Shift lowers the player only once it has been held for a
    /// moment with no right-click. A right-click with Shift down stops the
    /// lowering until Shift is let go, so placing against a usable block
    /// keeps the player's height.
    pub(super) fn flight_input(&mut self, mut input: Input, dt: f32) -> Input {
        if !input.down {
            self.fly_shift = FlyShift::default();
            return input;
        }
        self.fly_shift.held += dt;
        self.fly_shift.placing |= self.mouse_right;
        if self.player.flying && (self.fly_shift.placing || self.fly_shift.held < FLY_SHIFT_DELAY) {
            input.down = false;
        }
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

    #[test]
    fn shift_lowers_a_flyer_after_a_moment_unless_it_places() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: false });
        g.grabbed = true;
        g.player.flying = true;
        g.keys.insert(KeyCode::ShiftLeft);
        let down = |g: &mut Game| g.flight_input(g.input(), STEP).down;
        assert!(!down(&mut g), "a fresh Shift press does not lower the flyer");
        let steps = (FLY_SHIFT_DELAY / STEP).ceil() as usize;
        assert!((0..steps).any(|_| down(&mut g)), "a held Shift lowers the flyer");
        // a Shift right-click stops the lowering until Shift is let go
        g.mouse_right = true;
        assert!(!down(&mut g));
        g.mouse_right = false;
        assert!((0..steps * 3).all(|_| !down(&mut g)));
        g.keys.remove(&KeyCode::ShiftLeft);
        down(&mut g);
        g.keys.insert(KeyCode::ShiftLeft);
        assert!((0..steps).any(|_| down(&mut g)));
        // the placement itself counts as a right-click with Shift down
        g.fly_shift.placing = true;
        assert!(!down(&mut g));
        // walking and climbing are not delayed
        g.player.flying = false;
        g.keys.remove(&KeyCode::ShiftLeft);
        down(&mut g);
        g.keys.insert(KeyCode::ShiftLeft);
        assert!(down(&mut g));
    }
}

#[test]
fn raised_shield_slows_blocks_and_wears() {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.inv = Inventory::new();
    g.inv.add(craft::SHIELD, 1);
    assert!(g.inv.swap(0, craft::OFF_HAND));
    g.hotbar = 0;
    g.mouse_right = true;
    let input = g.sprint_input(Input { sprint: true, forward: 1., ..Input::none() }, STEP);
    assert!(!input.sprint && input.forward == 0.45);
    let hit = |side: f32| combat::Blow { from: (Vec3::Y + Vec3::X * side).normalize(), damage: 10., knockback: 3. };
    let block = |inv: &mut Inventory, side, arrow| combat::defend(inv, hit(side), true, Vec3::Y, Vec3::X, arrow).0;
    assert_eq!(block(&mut g.inv, -0.1, true).damage, 10.);
    assert_eq!(block(&mut g.inv, 0.1, false).damage, 1.5);
    assert_eq!(block(&mut g.inv, 0.1, true).damage, 0.);
    assert_eq!(g.inv.slot(craft::OFF_HAND).unwrap().durability, 312);
    let brace = craft::boon::offers(42, craft::SHIELD).find(|m| m.boon == craft::boon::Boon::Brace).unwrap();
    let mut slots = *g.inv.slots();
    slots[craft::OFF_HAND].as_mut().unwrap().mark = Some(brace);
    g.inv.set_slots(slots);
    block(&mut g.inv, 0.1, true);
    assert_eq!(g.inv.slot(craft::OFF_HAND).unwrap().durability, 308 + u16::from(brace.rank));
}
