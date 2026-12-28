//! Digging: progress on the block under the crosshair, breaking it with
//! its drops, and what falls when its support goes.

use super::*;

/// Dig progress after `dt` more seconds of digging `cell`, which takes
/// `need` seconds. Progress starts over when the target changes.
fn dig_progress(prev: Option<(Cell, f32)>, cell: Cell, dt: f32, need: f32) -> f32 {
    match prev {
        Some((c, p)) if c == cell => p + dt / need,
        _ => dt / need,
    }
}

impl Game {
    pub(super) fn break_cell(&mut self, cell @ (t, k): Cell) {
        if !self.realm.world.is_loaded(t) || !(0..self.realm.world.spec().layers).contains(&k) { return; }
        let old = self.realm.world.voxel(t, k);
        let b = old.block();
        if !self.role.is_guest() {
            self.realm.courts.broken(&self.realm.world, cell, b, "");
            if b != AIR {
                self.stats.add("", 0, 1);
            }
        }
        let fill = if b.def().submerged && self.realm.world.touches_water(t, k) { world::WATER } else { AIR };
        self.change_block(t, k, fill);
        if !self.role.is_guest() { self.release_swarm(b,t,k); }
        if b == crate::defs::blocks::WELLSTONE && !self.role.is_guest() {
            self.well_stone_broken(cell);
        }
        if !self.role.is_guest() {
            if b.def().storage > 0 || matches!(b, world::FURNACE | world::STEEPER) {
                self.drop_storage(cell, b, self.player.up());
            }
            self.realm.drop_block_contents(cell, old, self.player.up());
        }
        self.audio.play(Sfx::Break(b.def().sound.brightness()));
        self.burst(cell, b);
    }

    /// Spawn drops and spill contents for any blocks detached when their
    /// support was removed. Guests clear the list and wait for host drops.
    pub(super) fn flush_detached(&mut self) {
        if self.role.is_guest() {
            self.realm.world.detached.clear();
            return;
        }
        let detached = std::mem::take(&mut self.realm.world.detached);
        for (u, j, old) in detached {
            let up = self.realm.world.grid.center(u);
            if old.block().def().storage > 0 {
                self.drop_storage((u, j), old.block(), up);
            }
            self.realm.drop_block_contents((u, j), old, up);
            if let Some(item) = old.block().def().drop {
                for _ in 0..world::drop_count(old.block(), old.state()) {
                    self.realm.drops.mined(&self.realm.world, (u, j), item, up);
                }
            }
            if old.block().def().display.is_some() {
                self.shown.stale();
            }
        }
    }

    /// Break the dug block at `cell` with the held tool and drop what it
    /// gives; the item it gives, if any.
    fn mine_cell(&mut self, cell: Cell) -> Option<craft::Item> {
        let old_voxel = self.realm.world.voxel(cell.0, cell.1);
        let b = old_voxel.block();
        let roll = crate::noise::hash01(cell.0 as i64, cell.1 as i64, self.sim_steps as i64, self.realm.world.seed ^ 0x5EED);
        let extra = self.inv.extra_ore(self.hotbar, b);
        let drop = craft::block_drop_rolled(b, self.held(), roll);
        if !self.role.is_guest() {
            self.realm.drops.bonus(&self.realm.world, cell, roll, self.player.up());
        }
        self.break_cell(cell);
        if let Some(item) = drop
            && !self.role.is_guest()
        {
            self.realm.motes.mine(&self.realm.world, cell, b);
            for _ in 0..=extra {
                self.realm.drops.mined(&self.realm.world, cell, item, self.player.up());
            }
            // A double slab drops both slabs and a tile of combwicks each one.
            for _ in 1..world::drop_count(b, old_voxel.state()) {
                self.realm.drops.mined(&self.realm.world, cell, item, self.player.up());
            }
        }
        drop
    }

    /// Whether the held cleaving tool takes the block at `cell` along with
    /// the one it dug: a block it digs faster, holding nothing and not
    /// guarded.
    fn cleavable(&self, cell @ (t, k): Cell) -> bool {
        let w = &self.realm.world;
        if !w.is_loaded(t) || !(0..w.spec().layers).contains(&k) {
            return false;
        }
        let d = w.get(t, k).def();
        d.solid && d.breakable() && d.storage == 0 && d.display.is_none() && self.held().dig_speed(d.tool) > 1.0 && !self.keep_guarded(cell) && !self.shows(cell)
    }

    pub(super) fn dig_block(&mut self, dt: f32) {
        if self.creative { return; }
        let digging = self.mouse_left && self.target_mob.is_none() && self.target_player.is_none() && self.target_boss.is_none() && !self.craft_open && !self.pause_open && !self.settings_open && !self.help && self.lost_reason().is_none();
        match (digging, self.target) {
            (true, Some((cell, _))) => {
                let b = self.realm.world.get(cell.0, cell.1);
                if !b.def().breakable() || self.keep_guarded(cell) || self.shows(cell) {
                    self.dig = None;
                } else {
                    let held = self.held();
                    let need = self.inv.dig_seconds(self.hotbar,b);
                    let prog = dig_progress(self.dig, cell, dt, need);
                    if prog >= 1.0 {
                        let drop = self.mine_cell(cell);
                        if held.def().cleaves {
                            for c in [(cell.0, cell.1 + 1), (cell.0, cell.1 - 1)] {
                                if self.cleavable(c) {
                                    self.mine_cell(c);
                                }
                            }
                        }
                        self.action_worked();
                        self.wear_held_tool(1);
                        if let Some(item) = drop {
                            if !self.inv.can_add(item, 1) {
                                if !self.full_notice_shown {
                                    self.say("Inventory full");
                                    self.full_notice_shown = true;
                                }
                            } else {
                                self.full_notice_shown = false;
                            }
                        }
                        self.dig = None;
                        let count = drop.map(|i| self.inv.count(i)).unwrap_or(0);
                        self.smoke_note(|| {
                            format!(
                                "dug {} at {cell:?} in {need:.2} s, inventory now has {} x{count}",
                                b.name(),
                                drop.map(craft::Item::name).unwrap_or("-"),
                            )
                        });
                    } else {
                        self.dig = Some((cell, prog));
                        self.dig_chip_cd -= dt;
                        if self.dig_chip_cd <= 0.0 {
                            self.dig_chip_cd = 0.09;
                            let pos = self.realm.world.grid.center(cell.0) * self.realm.world.spec().radius(cell.1 as f32 + 0.55);
                            let toward = (self.player.eye_world(self.realm.world.spec()) - pos).normalize_or_zero();
                            self.particles.emit(
                                crate::particles::ParticleKind::DigChip,
                                pos + toward * 0.45,
                                Some(b.def().colour),
                                self.settings.particles,
                                cell.0,
                            );
                        }
                    }
                }
            }
            _ => {
                self.dig = None;
                self.dig_chip_cd = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dig_damage_grows_in_stages_and_resets() {
        use mesh::{dig_stage, DIG_STAGES};
        let a: Cell = (10, 50);
        let b: Cell = (11, 50);
        let need = 1.0;
        let dt = 1.0 / 60.0;
        let mut dig: Option<(Cell, f32)> = None;
        let mut stages = Vec::new();
        for _ in 0..59 {
            let p = dig_progress(dig, a, dt, need);
            dig = Some((a, p));
            stages.push(dig_stage(p));
        }
        assert!(stages.windows(2).all(|w| w[0] <= w[1]), "stages went backwards");
        assert_eq!(stages[0], 0);
        assert_eq!(*stages.last().unwrap(), DIG_STAGES - 1);
        let distinct: std::collections::BTreeSet<_> = stages.iter().collect();
        assert_eq!(distinct.len(), DIG_STAGES as usize);
        assert_eq!(dig_stage(0.5), 5);
        // a different block starts over
        let p = dig_progress(dig, b, dt, need);
        assert!(p < 0.02 && dig_stage(p) == 0);
        // releasing the button clears `dig`, and the next press starts over
        assert!(dig_progress(None, a, dt, need) < 0.02);
    }

    #[test]
    fn digging_respects_min_tier_durability_and_full_inventory() {
        let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        world.set_raw(t, 50, world::STONE);
        let mut g = Game::new(world, GameOpts { smoke: true });
        g.target = Some(((t, 50), None));
        g.mouse_left = true;
        // bare hand breaks stone but drops nothing; the screen shows the pick it needs
        g.dig = Some(((t, 50), 0.5));
        assert_eq!(g.tool_needed(), Some(craft::WOOD_PICK));
        g.dig_block(5.0);
        assert_eq!(g.realm.world.get(t, 50), AIR);
        assert_eq!(g.inv.count(craft::STONE), 0);
        assert!(g.message.0.is_empty(), "no words for a weak tool, got: {}", g.message.0);
        // with a 1-durability wood pick, stone drops and the pick breaks
        g.realm.world.set_edit(t, 50, world::STONE);
        let worn = craft::Stack::with_durability(craft::WOOD_PICK, 1, 1).unwrap();
        assert!(g.inv.add_stack(worn).is_none());
        g.hotbar = 0;
        g.dig = Some(((t, 50), 0.5));
        assert_eq!(g.tool_needed(), None);
        g.dig_block(5.0);
        assert_eq!(g.realm.world.get(t, 50), AIR);
        assert_eq!(g.realm.drops.list[0].state.stack, craft::Stack::new(craft::STONE, 1).unwrap());
        assert_eq!(g.inv.slot(0), None, "pick broke at 0 durability");
        assert!(g.message.0.contains("Wood pick broke"), "got: {}", g.message.0);
        // Full slots leave loot on the ground and show the notice once.
        g.inv = Inventory::new();
        for _ in 0..craft::INV_SLOTS {
            assert_eq!(g.inv.add(craft::SAND, 64), 0);
        }
        g.message = (String::new(), 0.0);
        g.realm.world.set_edit(t, 50, world::DIRT);
        g.dig_block(5.0);
        assert_eq!(g.realm.world.get(t, 50), AIR);
        assert_eq!(g.realm.drops.list[1].state.stack.item, craft::DIRT);
        assert_eq!(g.message.0, "Inventory full");
        assert!(g.message.1 > 0.0 && g.message.1 <= 2.0);
        // Digging another block while still full does not spam the notice.
        g.message = (String::new(), 0.0);
        g.realm.world.set_edit(t, 50, world::DIRT);
        g.dig_block(5.0);
        assert_eq!(g.message.0, "");
        assert_eq!(g.message.1, 0.0);
        // Freeing a slot re-arms the notice for the next time it fills up.
        g.inv.take_from_slot(0, 64);
        g.realm.world.set_edit(t, 50, world::DIRT);
        g.dig_block(5.0);
        assert!(!g.full_notice_shown);
        assert_eq!(g.message.0, "");
    }

    #[test]
    fn digging_counts_in_both_survival_and_creative() {
        let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        world.set_raw(t, 50, world::DIRT);
        let mut g = Game::new(world, GameOpts { smoke: true });
        g.target = Some(((t, 50), None));
        g.mouse_left = true;
        g.dig_block(5.0);
        assert_eq!(g.stats.rows.get("").map_or(0, |r| r[0]), 1, "survival dig counts once");
        g.apply_mode(true);
        g.realm.world.set_edit(t, 50, world::STONE);
        g.target = Some(((t, 50), None));
        g.pending_attack = true;
        g.mouse_left = true;
        g.attack(STEP);
        assert_eq!(g.realm.world.get(t, 50), AIR);
        assert_eq!(g.stats.rows.get("").map_or(0, |r| r[0]), 2, "creative break counts too");
    }
}
