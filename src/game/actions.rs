use super::*;

/// Maximum distance in blocks to target a block or attack a creature/player.
const BLOCK_REACH: f32 = 6.0;
const ATTACK_REACH: f32 = 4.0;

/// Dig progress after `dt` more seconds of digging `cell`, which takes
/// `need` seconds. Progress starts over when the target changes.
fn dig_progress(prev: Option<(Cell, f32)>, cell: Cell, dt: f32, need: f32) -> f32 {
    match prev {
        Some((c, p)) if c == cell => p + dt / need,
        _ => dt / need,
    }
}

/// March along a world-space ray through the block cells.
pub(super) fn raycast(world: &World, origin: Vec3, dir: Vec3, max: f32, hint: u32) -> Option<(Cell, Option<Cell>)> {
    trace(world, origin, dir, max, hint, false).map(|(hit, before, _)| (hit, before))
}

/// The first block along the ray, the cell before it, and how far along
/// the ray the block starts.
pub(super) fn trace(world:&World,origin:Vec3,dir:Vec3,max:f32,hint:u32,sources:bool)->Option<(Cell,Option<Cell>,f32)>{
    trace_until(world, origin, dir, max, hint, |b, cell| b != AIR && (!is_fluid(b) || (sources && world::is_source(world.voxel(cell.0, cell.1)))))
}

/// How far along the ray the first solid block is. Thin blocks such as
/// rails, plates, wire and plants do not hide what stands on them.
pub(super) fn solid_distance(world: &World, origin: Vec3, dir: Vec3, max: f32, hint: u32) -> Option<f32> {
    trace_until(world, origin, dir, max, hint, |b, _| b.def().solid).map(|(_, _, d)| d)
}

/// The first cell along the ray whose block `stop` accepts, the cell before
/// it, and the distance.
fn trace_until(world: &World, origin: Vec3, dir: Vec3, max: f32, hint: u32, stop: impl Fn(world::Block, Cell) -> bool) -> Option<(Cell, Option<Cell>, f32)> {
    let mut prev: Option<Cell> = None;
    let mut tile = hint;
    let mut t = 0.0;
    while t < max {
        let p = origin + dir * t;
        tile = world.grid.locate_from(p.normalize(), tile);
        let k = world.spec().layer_of_radius(p.length()).floor() as i32;
        let cell = (tile, k);
        if Some(cell) != prev {
            if stop(world.get(tile, k), cell) {
                return Some((cell, prev, t));
            }
            prev = Some(cell);
        }
        t += 0.02;
    }
    None
}

impl Game {
    pub(super) fn craft(&mut self, r: usize) -> bool {
        let world = &self.realm.world;
        let (tile, y) = (self.player.body.tile, self.player.body.y);
        if RECIPES[r].station == Some(world::STEEPER) {
            if self.needs.steep.start(r, &self.inv, world, &self.player.body) {
                self.send_inv_action(crate::net::InvAction::Craft { recipe: r as u16 });
                return true;
            }
            return false;
        }
        match self.inv.craft_with(&RECIPES[r], |b| craft::has_station_near(world, tile, y, b)) {
            Ok(()) => {
                self.send_inv_action(crate::net::InvAction::Craft { recipe: r as u16 });
                if !self.role.is_guest() { self.realm.motes.craft(&self.realm.world,&self.player.body,&RECIPES[r]); }
                self.audio.play(Sfx::Craft);
                true
            }
            Err(err) => {
                self.say_failed(err.notice());
                false
            }
        }
    }

    pub(super) fn update_targets(&mut self) {
        let eye = self.player.eye_world(self.realm.world.spec());
        let look = self.player.look_dir();
        let scale = self.realm.world.spec().radius(self.player.body.y + 1.0) - self.realm.world.spec().radius(self.player.body.y);
        let reach = BLOCK_REACH * scale;
        let hit_reach = ATTACK_REACH * scale;
        let hit = if self.orbit { None } else { trace(&self.realm.world, eye, look, reach, self.player.body.tile, false) };
        self.target = hit.map(|(cell, before, _)| (cell, before));
        // a creature, player or vehicle is targeted only in front of the
        // first solid block, so none is reached through a window or a wall,
        // but one standing on a rail or plate is
        let solid = if self.orbit { None } else { solid_distance(&self.realm.world, eye, look, reach.max(hit_reach + scale), self.player.body.tile) };
        let in_front = |d: f32| solid.is_none_or(|bd| d < bd);
        // the nearest of them, which wins the click over a block behind it
        let mut nearest = f32::INFINITY;
        self.target_mob = if self.orbit {
            None
        } else {
            self.realm.mobs
                .ray_hit(&self.realm.world, self.time, eye, look, hit_reach)
                .filter(|(_, d)| in_front(*d))
                .map(|(i, d)| {
                    nearest = nearest.min(d);
                    i
                })
        };
        let keeper = self.keeper_ball().filter(|_| !self.orbit && self.target_mob.is_none() && self.realm.boss.k.awake());
        self.target_keeper = keeper.is_some_and(|(c, r)| {
            let t = (c - eye).dot(look);
            (0.0..=hit_reach + r).contains(&t) && (eye + look * t - c).length() < r && in_front(t)
        });
        self.target_raft = if self.orbit || self.target_mob.is_some() {
            None
        } else {
            self.realm.rafts
                .ray_hit(self.realm.world.spec(), eye, look, hit_reach + 1.0 * scale)
                .filter(|(_, d)| in_front(*d))
                .map(|(id, d)| {
                    nearest = nearest.min(d);
                    id
                })
        };
        self.target_cart = if self.orbit || self.target_mob.is_some() || self.target_raft.is_some() {
            None
        } else {
            self.realm.carts
                .ray_hit(self.realm.world.spec(), eye, look, hit_reach + 0.8 * scale)
                .filter(|(_, d)| in_front(*d))
                .map(|(id, d)| {
                    nearest = nearest.min(d);
                    id
                })
        };
        self.target_player = None;
        if self.pvp && !self.orbit && self.target_mob.is_none() {
            let mut best: Option<(u16, f32)> = None;
            for r in &self.remotes {
                if let Some(d) = mobs::ray_hits_figure(self.realm.world.spec(), eye, look, hit_reach, r.feet, r.up)
                    && in_front(d)
                    && best.is_none_or(|b| d < b.1)
                {
                    best = Some((r.id, d));
                }
            }
            if let Some((_, d)) = best {
                nearest = nearest.min(d);
            }
            self.target_player = best.map(|b| b.0);
        }
        // one of them under the crosshair wins the click over any block,
        // such as the rail it stands on
        if nearest < f32::INFINITY {
            self.target = None;
        }
    }

    pub(super) fn attack(&mut self, dt: f32) {
        self.attack_cd = (self.attack_cd - dt).max(0.0);
        let want = (self.pending_attack || self.mouse_left) && !self.craft_open && !self.pause_open && !self.settings_open && !self.help && self.lost_reason().is_none();
        if self.pending_attack && want && self.target_mob.is_none() && self.target_player.is_none()
            && let Some(rid) = self.target_raft
        {
            self.pending_attack = false;
            self.hand_swing = 0.01;
            self.break_raft(rid);
            return;
        }
        if self.pending_attack && want && self.target_mob.is_none() && self.target_player.is_none()
            && let Some(cid) = self.target_cart
        {
            self.pending_attack = false;
            self.hand_swing = 0.01;
            self.break_cart(cid);
            return;
        }
        if self.pending_attack && want && self.target_mob.is_none() && self.target_player.is_none() && !self.target_keeper
            && let Some((cell, _)) = self.target && self.hit_display(cell)
        {
            // the next press digs; holding on does not break the emptied block
            self.pending_attack = false;
            self.mouse_left = false;
            self.hand_swing = 0.01;
            return;
        }
        if self.creative && self.pending_attack && want && self.target_mob.is_none() && self.target_player.is_none() && !self.target_keeper
            && let Some((cell, _)) = self.target
        {
            self.break_cell(cell);
        }
        self.pending_attack = false;
        if !want || self.attack_cd > 0.0 {
            return;
        }
        let falling = combat::falling(self.player.body.on_ground, self.player.body.vy);
        let mut blow = combat::armed(&self.inv, self.hotbar, falling, self.player.up());
        blow.damage *= self.needs.vitals.effects.attack();
        if self.target_mob.is_none() && self.target_player.is_none() && !self.target_keeper {
            if self.dig.is_none() && self.hand_swing == 0.0 {
                self.hand_swing = 0.01;
            }
            return;
        }
        self.hand_swing = 0.01;
        self.attack_cd = self.inv.cooldown(self.hotbar);
        self.recovery.fought();
        self.wear_held_tool(1);
        self.audio.play(Sfx::MobHurt);
        if self.target_keeper {
            self.swing_at_keeper(blow);
        } else if let (None, Some(pid)) = (self.target_mob, self.target_player) {
            if let Some(r) = self.remotes.iter().find(|r| r.id == pid) {
                let pos = r.feet + r.up * 1.0;
                self.particles.emit(crate::particles::ParticleKind::MobHit, pos, None, self.settings.particles, r.tile);
            }
            self.hit_player(pid, blow);
        } else if let Some(i) = self.target_mob {
            let kind = self.realm.mobs.list[i].state.kind;
            let was = self.realm.mobs.list[i].state.health;
            let pos = self.realm.mobs.list[i].body.world_at(self.realm.world.spec(), 0.8);
            let tile = self.realm.mobs.list[i].body.tile;
            self.particles.emit(crate::particles::ParticleKind::MobHit, pos, None, self.settings.particles, tile);
            self.strike_mob(i, blow);
            self.smoke_note(|| format!("player hit {} for {}: health {:.0}", kind.name(), blow.damage, (was - blow.damage).max(0.0)));
        }
    }

    pub(super) fn wear_held_tool(&mut self, amount: u16) {
        if !self.creative && let Some(broken) = self.inv.damage_slot(self.hotbar, amount) {
            self.audio.play(Sfx::ToolBreak);
            self.say(format!("{} broke", broken.name()));
        }
    }

    pub(super) fn break_cell(&mut self, cell @ (t, k): Cell) {
        if !self.realm.world.is_loaded(t) || !(0..self.realm.world.spec().layers).contains(&k) { return; }
        let old = self.realm.world.voxel(t, k);
        let b = old.block();
        if !self.role.is_guest() {
            self.realm.courts.broken(&self.realm.world, cell, b, "");
        }
        let fill = if b.def().submerged && self.realm.world.touches_water(t, k) { world::WATER } else { AIR };
        self.change_block(t, k, fill);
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

    pub(super) fn dig_block(&mut self, dt: f32) {
        if self.creative { return; }
        let digging = self.mouse_left && self.target_mob.is_none() && self.target_player.is_none() && !self.target_keeper && !self.craft_open && !self.pause_open && !self.settings_open && !self.help && self.lost_reason().is_none();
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
                        let old_voxel = self.realm.world.voxel(cell.0, cell.1);
                        let roll = crate::noise::hash01(cell.0 as i64, cell.1 as i64, self.sim_steps as i64, self.realm.world.seed ^ 0x5EED);
                        let extra = self.inv.extra_ore(self.hotbar,b);
                        let drop = craft::block_drop_rolled(b, held, roll);
                        if !self.role.is_guest() {
                            self.realm.drops.bonus(&self.realm.world,cell,roll,self.player.up());
                        }
                        self.break_cell(cell);
                        self.action_worked();
                        self.wear_held_tool(1);
                        if let Some(item) = drop {
                            if !self.role.is_guest() {
                                self.realm.motes.mine(&self.realm.world,cell,b);
                                for _ in 0..=extra { self.realm.drops.mined(&self.realm.world, cell, item, self.player.up()); }
                                // A double slab drops both slabs and a tile of combwicks each one.
                                for _ in 1..world::drop_count(b, old_voxel.state()) {
                                    self.realm.drops.mined(&self.realm.world, cell, item, self.player.up());
                                }
                            }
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

    pub(super) fn place_block(&mut self) {
        if self.pending_place {
            self.pending_place = false;
            let failures = self.failures;
            if self.use_held() && self.failures == failures {
                self.action_worked();
            }
        }
    }

    /// The right button: use what is held on the target. True when the
    /// click did something, which may still have failed with a message.
    fn use_held(&mut self) -> bool {
        if let Some(bed) = self.resident_bed() {
            self.use_bed(bed);
            return true;
        }
        if !self.creative && self.held().def().creative_only { return false; }
        let shift = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
        self.fly_shift.placing |= shift;
        if self.use_display_block(shift) { return true; }
        if self.open_saddlebags() || self.use_callstone() || self.open_deal() || self.ring_bell() || self.use_raft() || self.use_cart() || self.board_mount() || self.use_firering() || self.use_kinchest() || self.use_field() { return true; }
        if let Some((hit, _)) = self.target {
            let v = self.realm.world.voxel(hit.0, hit.1);
            let b = v.block();
            if !shift && b == world::COMPOST_BIN && v.state() >= crate::defs::blocks::BIN_FULL {
                return true;
            }
            let bench = b == world::FACET_BENCH || b == world::MENDING_BENCH || b == world::HEARTSPIRE || craft::is_station(b);
            if !shift && bench && !craft::station_in_reach(&self.realm.world, self.player.body.tile, self.player.body.y, hit) {
                self.say_failed("Too far");
                return true;
            }
            if !shift && b == world::FACET_BENCH {
                self.open_bench(hit);
                return true;
            }
            if !shift && b == world::MENDING_BENCH {
                self.open_mending(hit);
                return true;
            }
            if !shift && b == world::HEARTSPIRE {
                self.open_beacon(hit);
                return true;
            }
            if !shift && b == world::SIGN {
                self.edit_sign(hit);
                return true;
            }
            if !shift && b.def().bed {
                self.use_bed(hit);
                return true;
            }
            if !shift && b.def().storage > 0 && !b.def().cooks {
                self.open_storage(hit);
                return true;
            }
            if !shift && craft::is_station(b) {
                self.open_inventory(inv_ui::InvFocus::Craft);
                self.inv_ui.station = Some(b);
                self.ungrab = true;
                return true;
            }
        }
        let item = self.held();
        if item == craft::BOOK { self.open_book(); return true; }
        if self.open_sack() { return true; }
        // food is eaten, a launcher drawn, a sword raised and a farglass looked through by holding the button
        if item.def().nutrition > 0 || item.def().draw > 0.0 || item.is_sword() || item == craft::FARGLASS {
            return false;
        }
        // and armour is put on
        if item.def().wear.is_some() {
            if let Some(to) = self.inv.equip(self.hotbar) {
                self.send_inv_action(crate::net::InvAction::Swap { a: self.hotbar as u8, b: to as u8 });
                self.audio.play(Sfx::Place);
                return true;
            }
            return false;
        }
        let Some((hit, maybe_cell)) = self.target else {
            self.smoke_note(|| "place: no target".into());
            return false;
        };
        let Some(block) = item.def().places else {
            if item != NOTHING {
                self.say_failed("Cannot place here");
            }
            return item != NOTHING;
        };
        // Right-clicking a hanging rope while holding rope extends it straight downward.
        if block.def().climb == Some(world::Climb::Hang)
            && self.realm.world.get(hit.0, hit.1).def().climb == Some(world::Climb::Hang)
        {
            let state = self.realm.world.voxel(hit.0, hit.1).state();
            let mut down = hit.1 - 1;
            while down >= 1 && self.realm.world.get(hit.0, down).def().climb == Some(world::Climb::Hang) {
                down -= 1;
            }
            if down >= 1 && self.realm.world.get(hit.0, down) == AIR {
                self.place_at((hit.0, down), world::Voxel::new(block, state), item);
                return true;
            }
        }
        // Clicking a rigpole with another puts it on top of the column.
        if let Some(top) = self.realm.world.pole_top(hit, block) {
            self.place_at(top, world::Voxel::new(block, 0), item);
            return true;
        }
        // Another combwick on a tile of fewer than four joins them.
        if let Some(more) = world::candle_added(self.realm.world.voxel(hit.0, hit.1), block) {
            self.place_at(hit, more, item);
            return true;
        }
        // Clicking the inner face of a matching half-slab merges it into a double slab.
        if block.def().shape == world::Shape::Half {
            let hv = self.realm.world.voxel(hit.0, hit.1);
            let inner = (hv.state() == 0 && maybe_cell == Some((hit.0, hit.1 + 1)))
                || (hv.state() == 1 && maybe_cell == Some((hit.0, hit.1 - 1)));
            if hv.block() == block && inner {
                self.place_at(hit, world::Voxel::new(block, 2), item);
                return true;
            }
        }
        let Some(cell) = maybe_cell else {
            self.smoke_note(|| "place: no target".into());
            return false;
        };
        if block.def().canvas > 0 {
            let roll = (self.sim_steps as u32).wrapping_mul(0x9e37_79b9) ^ self.realm.world.cell_index(cell.0, cell.1) as u32;
            match self.realm.world.canvas_for(cell, hit, roll) {
                Some(v) => self.place_at(cell, v, item),
                None => self.say_failed("Cannot place here"),
            }
            return true;
        }
        let state = if let Some(f) = block.def().fixture {
            self.realm.world.fixture_state(cell, hit, f.hangs).map(|s| {
                if block == world::SIGN && s == 0 { 7 + self.realm.world.facing_edge(cell.0, self.player.body.dir) } else { s }
            })
        } else if block.def().display == Some(world::Display::Frame) {
            self.realm.world.frame_state_at(cell, hit)
        } else if let Some(kind) = block.def().climb {
            self.realm.world.climb_state(cell, hit, kind)
        } else if block.def().shape == world::Shape::Half {
            // Aiming at an underside places an upper slab; side faces use the upper/lower half.
            let upper = hit == (cell.0, cell.1 + 1) || (hit.1 == cell.1 && {
                let eye = self.player.eye_world(self.realm.world.spec());
                let look = self.player.look_dir();
                let scale = self.realm.world.spec().radius(self.player.body.y + 1.0) - self.realm.world.spec().radius(self.player.body.y);
                trace(&self.realm.world, eye, look, BLOCK_REACH * scale, self.player.body.tile, false)
                    .is_some_and(|(_, _, d)| self.realm.world.spec().layer_of_radius((eye + look * d).length()).fract() >= 0.5)
            });
            Some(u8::from(upper))
        } else if block.def().shape == world::Shape::Step || block.def().display == Some(world::Display::Stand) {
            Some(self.realm.world.facing_edge(cell.0, self.player.body.dir))
        } else if block.def().walkway {
            self.realm.world.walk_reach(cell.0, cell.1)
        } else if block.def().marker || block.def().decor.is_some() {
            self.realm.world.can_place(cell.0, cell.1, world::Voxel::new(block, 0)).then_some(0)
        } else if block.def().shape == world::Shape::Pane {
            Some(self.realm.world.pane_edge(cell.0, self.player.body.dir))
        } else if block.def().signal.is_some() {
            let s = signal::place_state(&self.realm.world, block, cell, self.player.body.dir, self.player.look_dir());
            self.realm.world.can_place(cell.0, cell.1, world::Voxel::new(block, s)).then_some(s)
        } else {
            Some(0)
        };
        let Some(state) = state else {
            self.say_failed("Cannot place here");
            return true;
        };
        self.place_at(cell, world::Voxel::new(block, state), item);
        true
    }

    /// Place `block` from held `item` in cell `cell`, unless something is in the way.
    pub(super) fn place_at(&mut self, cell: (u32, i32), block: world::Voxel, item: craft::Item) {
        // thin blocks such as rails, wire and plates go under anyone standing there
        let solid = block.block().def().solid;
        let held = self.inv.slot(self.hotbar);
        let w = &self.realm.world;
        if solid && self.player.body.intersects_cell(w, cell.0, cell.1) {
            self.say_failed("Cannot place here");
            self.smoke_note(|| "place: cell overlaps player".into());
        } else if solid && self.realm.mobs.list.iter().any(|m| m.body.intersects_cell(w, cell.0, cell.1)) {
            self.say_failed("Creature blocking");
        } else if solid && self.remotes.iter().any(|r| r.body(w).intersects_cell(w, cell.0, cell.1)) {
            self.say_failed("Player blocking");
        } else if solid && self.realm.carts.list.iter().any(|c| c.body.intersects_cell(w, cell.0, cell.1)) {
            self.say_failed("Cart blocking");
        } else if self.lost_reason().is_some() {
            self.say("Disconnected");
        } else if self.creative || self.inv.take_from_slot(self.hotbar, 1).is_some() {
            self.full_notice_shown = false;
            self.change_block(cell.0, cell.1, block);
            if !self.role.is_guest() {
                self.realm.unpack_crate(cell, held);
            }
            if world::rail::is_rail(block.block()) && !self.role.is_guest() {
                world::rail::join_neighbors(&mut self.realm.world, cell.0, cell.1);
            }
            if block.block() == world::SIGN { self.edit_sign(cell); }
            self.hand_swing = 0.01;
            self.audio.play(Sfx::Place);
            let got = self.realm.world.get(cell.0, cell.1);
            self.smoke_note(|| format!("placed {} at {cell:?}, world now has block {got}", item.name()));
        }
    }

    /// A burst of small chips flying out of cell `c` when block `b` breaks.
    pub(super) fn burst(&mut self, c: Cell, b: world::Block) {
        let up = self.realm.world.grid.center(c.0);
        let pos = up * self.realm.world.spec().radius(c.1 as f32 + 0.5);
        self.particles.emit(
            crate::particles::ParticleKind::BlockBreak,
            pos,
            Some(b.def().colour),
            self.settings.particles,
            c.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creative_protects_the_player_and_mines_without_loot_or_wear() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.creative = true;
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g.inv.add(craft::IRON_PICK, 1);
        let before = (g.inv.clone(), g.player.health, g.needs.vitals);
        g.hurt(100., None);
        g.survive(100.);
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 50, world::STONE);
        g.target = Some(((t, 50), None));
        g.pending_attack = true;
        g.mouse_left = true;
        g.attack(STEP);
        g.target = Some(((t, 49), None));
        g.attack(STEP);
        g.dig_block(STEP);
        assert_ne!(g.realm.world.get(t, 49), AIR);
        assert_eq!(g.realm.world.get(t, 50), AIR);
        assert!(g.realm.drops.list.is_empty());
        let near = g.ahead(1.5, 0.);
        g.realm.mobs.spawn(&g.realm.world, Kind::Gloomstalker, near, 51.);
        for _ in 0..120 { g.update_mobs(STEP, false); }
        assert_eq!(g.realm.mobs.list.len(), 1);
        assert_eq!((g.inv, g.player.health, g.needs.vitals), before);
    }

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
    fn crack_overlay_covers_the_visible_faces_just_outside_the_block() {
        let mut world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = world.grid.locate(Vec3::new(0.3, 0.8, 0.5).normalize());
        let mut v = Vec::new();
        // only the top is open: a hexagon top is two quads
        mesh::cell_crack_into(&world, t, 50, 3, &mut v);
        assert_eq!(v.len(), 8);
        let top = world.spec().radius(51.0);
        assert!(v.iter().all(|q| Vec3::from(q.pos).length() > top));
        assert!(v.iter().all(|q| crate::defs::looks::unpack_material(q.data) == mesh::CRACK_ID + 3));
        // open one neighbour and its side face appears too
        world.set_raw(world.grid.neighbors(t)[0], 50, AIR);
        mesh::cell_crack_into(&world, t, 50, 3, &mut v);
        assert_eq!(v.len(), 12);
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
    fn sword_damage_cooldown_knockback_and_durability() {
        // table damage scales across all four sword tiers and exceeds bare hand
        assert!(craft::WOOD_SWORD.def().damage > NOTHING.def().damage);
        assert!(craft::STONE_SWORD.def().damage > craft::WOOD_SWORD.def().damage);
        assert!(craft::IRON_SWORD.def().damage > craft::STONE_SWORD.def().damage);
        assert!(craft::GLIMMER_SWORD.def().damage > craft::IRON_SWORD.def().damage);

        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let mut g = Game::new(world, GameOpts { smoke: true });
        let near = g.ahead(2.0, 0.0);
        let mi = g.realm.mobs.spawn(&g.realm.world, Kind::Gloomstalker, near, 51.01);
        g.realm.mobs.list[mi].state.health = 100.0;
        g.target_mob = Some(mi);

        // one step of the weapon and of the creature's invulnerable time
        fn tick(g: &mut Game) {
            g.attack(STEP);
            let night = -g.player.up();
            g.realm.mobs.update_safe(&g.realm.world, &[&g.player.body], &[], night, &mobs::Spawning::OFF, STEP);
        }

        // bare hand uses table damage
        g.pending_attack = true;
        g.attack(STEP);
        assert_eq!(g.realm.mobs.list[mi].state.health, 100.0 - NOTHING.def().damage);
        let hand_kb = g.realm.mobs.list[mi].body.vel.length();
        // a second blow inside the invulnerable time does nothing
        g.attack_cd = 0.0;
        g.pending_attack = true;
        g.attack(STEP);
        assert_eq!(g.realm.mobs.list[mi].state.health, 100.0 - NOTHING.def().damage);
        for _ in 0..20 {
            tick(&mut g);
        }

        // equip a 2-durability iron sword and hold left mouse for 15 frames (0.25 s < 0.45 s cooldown)
        g.realm.mobs.list[mi].body.vel = Vec3::ZERO;
        g.attack_cd = 0.0;
        let sword = craft::Stack::with_durability(craft::IRON_SWORD, 1, 2).unwrap();
        assert!(g.inv.add_stack(sword).is_none());
        g.hotbar = 0;
        g.mouse_left = true;
        let hp_before = g.realm.mobs.list[mi].state.health;
        let mut sword_kb = 0.0;
        for _ in 0..15 {
            tick(&mut g);
            if sword_kb == 0.0 && g.realm.mobs.list[mi].state.health < hp_before {
                sword_kb = g.realm.mobs.list[mi].body.vel.length();
            }
        }
        // holding the button must hit only once within the cooldown window
        assert_eq!(g.realm.mobs.list[mi].state.health, hp_before - craft::IRON_SWORD.def().damage);
        assert_eq!(g.inv.slot(0).unwrap().durability, 1);
        assert!(sword_kb > hand_kb, "sword knockback ({sword_kb}) should exceed bare hand ({hand_kb})");

        // after the cooldown elapses, holding lands a second hit and breaks the sword
        for _ in 0..20 {
            tick(&mut g);
        }
        assert_eq!(g.realm.mobs.list[mi].state.health, hp_before - 2.0 * craft::IRON_SWORD.def().damage);
        assert_eq!(g.inv.slot(0), None, "sword broke at 0 durability");
        assert!(g.message.0.contains("Iron sword broke"), "got: {}", g.message.0);
    }

    #[test]
    fn a_failure_message_goes_when_the_next_click_works() {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g.inv.add(craft::BRICK, 5);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::BRICK).unwrap();
        let mine = g.player.body.tile;
        let click = |g: &mut Game, at: (u32, i32)| {
            g.target = Some(((at.0, at.1 - 1), Some(at)));
            g.pending_place = true;
            g.place_block();
        };
        click(&mut g, (mine, 51));
        assert_eq!(g.message.0, "Cannot place here");
        assert!(g.message.1 > 0.0);
        g.target = None;
        g.pending_place = true;
        g.place_block();
        assert!(g.message.1 > 0.0, "a click on nothing keeps the failure");
        let t = g.realm.world.grid.locate(g.ahead(2.5, 0.));
        click(&mut g, (t, 51));
        assert_eq!(g.realm.world.get(t, 51), world::BRICK);
        assert!(g.message.1 <= 0.0, "a click that works clears the failure");
        g.say("Saved");
        click(&mut g, (t, 52));
        assert!(g.message.1 > 0.0, "news that is not a failure stays");
    }
}
