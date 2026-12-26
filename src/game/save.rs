use super::*;

impl Game {
    /// Put the player where a save says (position, heading, health, items).
    pub(super) fn apply_save_state(&mut self, st: &world::SaveState, with_time: bool) {
        let p = st.player;
        let pos = Vec3::new(p[0], p[1], p[2]);
        if pos.is_finite() && pos.length() > 1.0 {
            self.player = Player::new(&self.world, pos.normalize(), planet::layer_of_radius(pos.length()));
            self.player.heading = Vec3::new(p[3], p[4], p[5]);
            if !self.player.heading.is_finite() {
                self.player.heading = Vec3::X;
            }
            self.player.fix_heading();
            if st.pitch.is_finite() {
                self.player.pitch = st.pitch.clamp(-1.55, 1.55);
            }
            if (st.hotbar as usize) < craft::HOTBAR_SLOTS {
                self.hotbar = st.hotbar as usize;
            }
            if with_time && p[6].is_finite() {
                self.time = p[6];
            }
            if p[7] > 0.0 && p[7] <= MAX_HEALTH {
                self.player.health = p[7];
            }
            self.inv.set_slots(st.slots);
            if let Some(s) = st.spawn {
                let dir = Vec3::new(s[0], s[1], s[2]);
                if dir.length() > 0.5 {
                    self.spawn = (dir.normalize(), s[3]);
                }
            }
            // A save made in mid-air (fly mode) must not drop the player to their death.
            let ground = self.world.surface_height(self.player.body.tile) as f32;
            if self.player.body.y > ground + 3.0 {
                self.player.flying = true;
            }
        }
    }

    pub(super) fn save_state(&self) -> world::SaveState {
        let p = self.player.feet_world();
        let h = self.player.heading;
        world::SaveState {
            player: [p.x, p.y, p.z, h.x, h.y, h.z, self.time, self.player.health],
            slots: *self.inv.slots(),
            spawn: Some([self.spawn.0.x, self.spawn.0.y, self.spawn.0.z, self.spawn.1]),
            pitch: self.player.pitch,
            hotbar: self.hotbar as u8,
        }
    }

    pub(super) fn save(&mut self) {
        if self.role.is_guest() {
            self.say("Host saves");
            return;
        }
        if self.smoke || self.no_disk {
            return;
        }
        let players = self.all_player_saves();
        match self.world.save(SAVE_PATH, &self.save_state(), &players, &self.entities(true)) {
            Ok(()) => {
                let m = format!("Saved {} edited blocks to {SAVE_PATH}", self.world.edits.len());
                println!("{m}");
                self.say("Saved");
            }
            Err(e) => {
                eprintln!("Save failed: {e}");
                self.say("Save failed");
            }
        }
    }

    /// Save without a message on screen (the host does this when a guest leaves).
    pub(super) fn save_quiet(&mut self) {
        if self.smoke || self.no_disk || self.role.is_guest() {
            return;
        }
        let players = self.all_player_saves();
        if let Err(e) = self.world.save(SAVE_PATH, &self.save_state(), &players, &self.entities(true)) {
            eprintln!("Save failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_restores_view_direction_and_selected_hotbar_slot() {
        let mut g = Game::new(World::flat(Grid::new(), 40), GameOpts { smoke: true, load_save: false });
        g.player.flying = true;
        g.player.body.y = 75.0;
        g.player.turn(1.1, 0.85);
        g.hotbar = 7;
        let want_look = g.player.look_dir();
        let want_pitch = g.player.pitch;
        let saved = g.save_state();
        let mut g2 = Game::new(World::flat(Grid::new(), 40), GameOpts { smoke: true, load_save: false });
        g2.apply_save_state(&saved, true);
        assert!((g2.player.pitch - want_pitch).abs() < 1e-5);
        assert!(g2.player.look_dir().dot(want_look) > 0.9999);
        assert_eq!(g2.hotbar, 7);
        assert!(g2.player.flying);
    }
}
