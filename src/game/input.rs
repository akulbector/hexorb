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
        if !self.grabbed || self.craft_open || self.help || self.settings_open {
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
