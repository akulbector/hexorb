use super::*;

impl Game {
    /// Load a parsed save file into this game. If the save was written by an
    /// older terrain generator, keep player inventory and state, move the
    /// player to a safe spawn, drop the mismatched edits and notify the player.
    pub(super) fn load_save_file(&mut self, f: world::SaveFile) {
        if f.seed != self.world.seed {
            return;
        }
        self.world.kept_sections = f.kept;
        if f.gen_version < world::OLDEST_KEPT_GENERATOR {
            println!("Loaded older save (generator {} < {}): kept player state, dropped {} edits", f.gen_version, world::OLDEST_KEPT_GENERATOR, f.edits.len());
            for (n, mut st) in f.players {
                st.player[0..3].copy_from_slice(&[0.0; 3]);
                st.spawn = None;
                self.saved_players.insert(n.to_lowercase(), (n, st));
            }
            self.apply_old_gen_state(&f.state);
            self.say("World rebuilt");
            return;
        }
        self.world.apply_edits(&f.edits);
        println!("Loaded save: {} edited blocks", f.edits.len());
        for (n, st) in f.players {
            self.saved_players.insert(n.to_lowercase(), (n, st));
        }
        self.restore_entities(&f.entities);
        self.apply_save_state(&f.state, true);
    }

    fn apply_old_gen_state(&mut self, st: &world::SaveState) {
        self.needs.vitals=st.vitals;
        let p = st.player;
        self.player = Player::new(&self.world, self.spawn.0, self.spawn.1);
        if p[6].is_finite() {
            self.time = p[6];
        }
        if p[7] > 0.0 && p[7] <= MAX_HEALTH {
            self.player.health = p[7];
        }
        if st.pitch.is_finite() {
            self.player.pitch = st.pitch.clamp(-1.55, 1.55);
        }
        if (st.hotbar as usize) < craft::HOTBAR_SLOTS {
            self.hotbar = st.hotbar as usize;
        }
        self.inv.set_slots(st.slots);
    }

    /// Put the player where a save says (position, heading, health, items).
    pub(super) fn apply_save_state(&mut self, st: &world::SaveState, with_time: bool) {
        self.needs.vitals=st.vitals;
        let p = st.player;
        let pos = Vec3::new(p[0], p[1], p[2]);
        if pos.is_finite() && pos.length() > 1.0 {
            self.player = Player::new(&self.world, pos.normalize(), self.world.spec().layer_of_radius(pos.length()));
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
        let p = self.player.feet_world(self.world.spec());
        let h = self.player.heading;
        world::SaveState {
            vitals:self.needs.vitals,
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
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true, load_save: false });
        g.player.flying = true;
        g.player.body.y = 75.0;
        g.player.turn(1.1, 0.85);
        g.hotbar = 7;
        let want_look = g.player.look_dir();
        let want_pitch = g.player.pitch;
        let saved = g.save_state();
        let mut g2 = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true, load_save: false });
        g2.apply_save_state(&saved, true);
        assert!((g2.player.pitch - want_pitch).abs() < 1e-5);
        assert!(g2.player.look_dir().dot(want_look) > 0.9999);
        assert_eq!(g2.hotbar, 7);
        assert!(g2.player.flying);
    }

    #[test]
    fn old_generator_save_keeps_inventory_drops_edits_and_moves_to_safe_spawn() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true, load_save: false });
        let mut slots = [None; craft::SLOTS];
        slots[0] = craft::Stack::new(craft::IRON_PICK, 1);
        slots[5] = craft::Stack::new(craft::PLANKS, 24);
        let old_pos = g.world.grid.center(50) * g.world.spec().radius(10.0); // buried underground
        let st = world::SaveState {
            vitals:Default::default(),
            player: [old_pos.x, old_pos.y, old_pos.z, 0.0, 1.0, 0.0, 123.0, 14.0],
            slots,
            spawn: Some([1.0, 0.0, 0.0, 12.0]),
            pitch: -0.25,
            hotbar: 5,
        };
        let old_save = world::SaveFile {
            seed: g.world.seed,
            gen_version: 1,
            entities: Vec::new(),
            state: st,
            edits: vec![(g.world.cell_index(5, 41) as u32, world::BRICK.into())],
            players: Vec::new(),
            kept: Vec::new(),
        };
        let safe_spawn = g.spawn;
        g.load_save_file(old_save);
        assert!(g.world.edits.is_empty(), "old edits must be dropped");
        assert_eq!(g.world.get(5, 41), AIR);
        assert_eq!(g.inv.slot(0), craft::Stack::new(craft::IRON_PICK, 1));
        assert_eq!(g.inv.slot(5), craft::Stack::new(craft::PLANKS, 24));
        assert_eq!(g.player.health, 14.0);
        assert_eq!(g.time, 123.0);
        assert_eq!(g.hotbar, 5);
        assert!((g.player.body.y - safe_spawn.1).abs() < 0.01, "player must move to safe spawn");
        assert_eq!(g.message.0, "World rebuilt");
        assert!(g.message.1 > 0.0 && g.message.1 <= 2.0);
    }

    #[test]
    fn generator_two_save_keeps_its_edits() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true, load_save: false });
        let save = world::SaveFile {
            seed: g.world.seed,
            gen_version: 2,
            entities: Vec::new(),
            state: g.save_state(),
            edits: vec![(g.world.legacy_cell(g.world.cell_index(5, 41)).unwrap(), world::BRICK.into())],
            players: Vec::new(),
            kept: Vec::new(),
        };
        g.load_save_file(save);
        assert_eq!(g.world.get(5, 41), world::BRICK);
    }
}
