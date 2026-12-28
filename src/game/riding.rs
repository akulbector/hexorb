//! Riding a mount: boarding it, steering it with the look and the forward
//! keys, a jump charged by holding Space, getting off with the crouch key,
//! and its health in place of the food row. A host simulates every mount;
//! a guest sends its steer with the raft seat messages and sits on the
//! mount as the snapshots show it.
use super::*;
use crate::net::{Msg, RaftAction};
use super::raft::RAFT_ID_BIT;

/// Seconds after getting off during which a guest does not sit back on
/// the mount the older snapshots still show it on.
const GUEST_LEAVE_LOCK: f32 = 0.6;

impl Game {
    /// Right-click on a mount with nothing it takes as a fitting: get on.
    /// Shift and the right button on a horse with saddlebags open them,
    /// whatever is held. With an empty hand and empty bags the click takes
    /// the bags off instead (`board_mount` lets it through).
    pub(super) fn open_saddlebags(&mut self) -> bool {
        let Some(m) = self.target_mob.and_then(|i| self.realm.mobs.list.get(i)) else { return false };
        let sneak = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
        if !sneak || m.state.kind.def().mount.is_none() || !m.state.bond.pack {
            return false;
        }
        if self.held() == craft::NOTHING && !self.realm.storage.loaded_pack(m.id) {
            return false;
        }
        self.open_storage(crate::net::StoreKey::Creature(m.id));
        true
    }

    pub(super) fn board_mount(&mut self) -> bool {
        let Some(m) = self.target_mob.and_then(|i| self.realm.mobs.list.get(i)) else { return false };
        if m.state.kind.def().mount.is_none() { return false; }
        let bond = m.state.bond;
        let sneak = self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
        if self.held().def().fitting.is_some() || self.held() == craft::GRAIN
            || (sneak && (bond.saddle || bond.pack) && self.held() == craft::NOTHING) {
            return false;
        }
        let id = m.id;
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RaftAction { action: RaftAction::Board { id } });
        } else if self.realm.mobs.board(&self.realm.world, &self.player.body, (0, mobs::owner_key("")), id) {
            self.player.flying = false;
            self.audio.play(Sfx::Place);
        }
        true
    }

    pub(super) fn leave_mount(&mut self) {
        let pid = self.local_player_id();
        let Some((dir, y)) = self.realm.mobs.unseat(pid) else { return };
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RaftAction { action: RaftAction::Leave });
            self.mount_lock = GUEST_LEAVE_LOCK;
        }
        let b = &mut self.player.body;
        let w = &self.realm.world;
        let side = self.player.heading.cross(dir).normalize_or_zero();
        let tile = w.grid.locate(dir);
        let landing = w.grid.neighbors(tile).iter().copied().filter_map(|t| {
            let at = w.grid.center(t);
            let delta = at - dir;
            if w.spec().blocks_between(dir, at) < 0.85 { return None; }
            let level = [y, y + 1., y - 1.].into_iter().find(|&h| {
                !b.overlaps(w, at, t, h) && b.overlaps(w, at, t, h - 0.1)
            })?;
            Some((at, level, delta.dot(side).abs()))
        }).max_by(|a, b| a.2.total_cmp(&b.2));
        let (at, level, _) = landing.unwrap_or((dir, y + 1.65, 0.));
        *b = player::Body::new(w, at, level, b.half_w, b.height);
        self.player.fix_heading();
    }

    /// Each step while riding: steer the mount and sit on it. False when
    /// the player rides nothing.
    pub(super) fn step_riding_mount(&mut self, input: &Input, dt: f32) -> bool {
        self.mount_lock = (self.mount_lock - dt).max(0.);
        let pid = self.local_player_id();
        let Some(i) = self.realm.mobs.mount_of(pid).filter(|_| self.mount_lock <= 0.) else {
            self.leap_charge = 0.;
            return false;
        };
        if input.down {
            self.leave_mount();
            return true;
        }
        let forward = if input.forward > 0.1 { 1i8 } else if input.forward < -0.1 { -1 } else { 0 };
        let mut leap = 0.;
        if input.jump {
            self.leap_charge = (self.leap_charge + dt).min(1.);
        } else if self.leap_charge > 0. {
            leap = std::mem::take(&mut self.leap_charge);
        }
        let id = self.realm.mobs.list[i].id;
        if let Role::Guest(g) = &mut self.role {
            if self.sim_steps.is_multiple_of(lan::SEND_EVERY) {
                g.conn.send(&Msg::RaftAction { action: RaftAction::Steer { id, forward, turn: 0 } });
            }
            if leap > 0. {
                g.conn.send(&Msg::RaftAction { action: RaftAction::Leap { id, power: (leap * 255.) as u8 } });
            }
        } else {
            let ride = &mut self.realm.mobs.list[i].state.ride;
            ride.forward = forward;
            ride.toward = self.player.heading;
            ride.leap = ride.leap.max(leap);
        }
        let m = &self.realm.mobs.list[i];
        let seat = m.state.kind.def().mount.as_ref().map_or(1., |d| d.seat);
        let b = &mut self.player.body;
        b.dir = m.body.dir;
        b.tile = m.body.tile;
        b.y = m.body.y + seat;
        b.vel = m.body.vel;
        b.vy = 0.;
        b.on_ground = true;
        b.in_water = false;
        b.fluid_depth = 0.;
        self.player.fix_heading();
        self.player.hurt_timer = (self.player.hurt_timer - dt).max(0.);
        self.player.guard.tick(dt);
        true
    }

    /// The health of the mount the player rides and its most, to show in
    /// place of the food row.
    pub(super) fn mount_health(&self) -> Option<(f32, f32)> {
        let m = &self.realm.mobs.list[self.realm.mobs.mount_of(self.local_player_id())?];
        Some((m.state.health, m.state.kind.def().health))
    }

    /// Host: guest `pid`'s action on a mount. False when the action is
    /// about a raft, which `host_raft_action` handles.
    pub(super) fn host_mount_action(&mut self, pid: u16, action: RaftAction) -> bool {
        let id = match action {
            RaftAction::Board { id } | RaftAction::Steer { id, .. } | RaftAction::Leap { id, .. } => id,
            RaftAction::Leave => {
                self.realm.mobs.unseat(pid);
                return false;
            }
            _ => return false,
        };
        if id & RAFT_ID_BIT != 0 {
            return false;
        }
        let Role::Host(h) = &self.role else { return true };
        let Some(c) = h.clients.iter().find(|c| c.id == pid) else { return true };
        let mobs = &mut self.realm.mobs;
        if let RaftAction::Board { id } = action {
            if let Some(body) = &c.body {
                mobs.board(&self.realm.world, body, (pid, mobs::owner_key(&c.name)), id);
            }
            return true;
        }
        let Some(i) = mobs.mount_of(pid).filter(|&i| mobs.list[i].id == id) else { return true };
        let ride = &mut mobs.list[i].state.ride;
        match action {
            RaftAction::Steer { forward, .. } => {
                ride.forward = forward;
                if let Some(p) = &c.last {
                    ride.toward = Vec3::from(p.heading);
                }
            }
            RaftAction::Leap { power, .. } => ride.leap = f32::from(power) / 255.,
            _ => {}
        }
        true
    }

    /// The mount's health as a row of hoof marks where the food row is.
    pub(super) fn draw_mount_health(&self, hud: &mut Hud, (health, most): (f32, f32)) {
        let s = hud.scale;
        let per = most / 10.;
        for i in 0..10 {
            let x = (187. + 16. * i as f32) * s;
            let y = 13. * s;
            let f = (health / per - i as f32).clamp(0., 1.);
            hud.rect(x, y, x + 12. * s, y + 12. * s, [0.16, 0.1, 0.06, 0.9]);
            hud.rect(x + 3. * s, y + 9. * s, x + 9. * s, y + 12. * s, [0.16, 0.1, 0.06, 0.9]);
            if f > 0. {
                hud.rect(x + s, y + s, x + (1. + 10. * f) * s, y + 11. * s, [0.86, 0.6, 0.32, 1.]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ride(g: &mut Game, input: &Input, steps: usize) {
        for _ in 0..steps {
            assert!(g.step_riding_mount(input, STEP), "still riding");
            g.update_mobs(STEP, false);
        }
    }

    #[test]
    fn the_player_boards_steers_jumps_and_leaves_a_mount() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let dir = g.player.body.dir;
        g.player = Player::new(&g.realm.world, dir, 51.01);
        let i = g.realm.mobs.spawn(&g.realm.world, mobs::Kind::Horse, dir, 51.01);
        g.realm.mobs.list[i].state.bond = mobs::Bond { owner: Some(mobs::owner_key("")), saddle: true, ..Default::default() };
        g.target_mob = Some(i);
        assert!(g.board_mount());
        assert_eq!(g.mount_health(), Some((24., 24.)), "its health shows in place of food");
        let start = g.player.body.dir;
        ride(&mut g, &Input { forward: 1., ..Input::none() }, 90);
        let spec = g.realm.world.spec();
        let run = spec.blocks_between(start, g.player.body.dir);
        assert!(run > player::SPRINT_SPEED * 1.5, "the rider went {run} blocks in 1.5 s");
        let ahead = (g.player.body.dir - start).normalize().dot(g.player.heading);
        assert!(ahead > 0.9, "it went the way the rider looks");
        let horse = &g.realm.mobs.list[0];
        assert!((g.player.body.y - horse.body.y - 0.55).abs() < 0.01, "the rider sits on its back");
        ride(&mut g, &Input::none(), 30);
        ride(&mut g, &Input { jump: true, ..Input::none() }, 60);
        assert!(g.realm.mobs.list[0].body.y < 51.1, "it waits for Space to be let go");
        let mut top: f32 = 0.;
        for _ in 0..60 {
            ride(&mut g, &Input::none(), 1);
            top = top.max(g.realm.mobs.list[0].body.y - 51.);
        }
        assert!(top > 2.2, "a full charge jumps {top} blocks");
        assert!(g.step_riding_mount(&Input { down: true, ..Input::none() }, STEP));
        assert!(g.realm.mobs.mount_of(0).is_none() && g.mount_health().is_none());
        assert!(g.realm.world.spec().blocks_between(g.player.body.dir, g.realm.mobs.list[0].body.dir) >= 0.85);
        assert!(!g.step_riding_mount(&Input::none(), STEP));
    }
}

#[test]
fn removing_tack_healing_and_dropping_a_pack() {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.up(), 51.);
    g.inv = Inventory::new();
    let i = g.realm.mobs.spawn(&g.realm.world, Kind::Horse, g.player.up(), 51.);
    let m = &mut g.realm.mobs.list[i];
    let id = m.id;
    let key = mobs::owner_key("");
    m.state.bond.owner = Some(key);
    m.state.health = 15.;
    let tend = |g: &mut Game| g.realm.tend(&mut g.inv, 0, &g.player.body, id, key);
    for item in [craft::GRAIN, craft::SADDLE, craft::BAGS] {
        g.inv.add(item, 1);
        assert!(tend(&mut g));
    }
    assert_eq!(g.realm.mobs.list[i].state.health, 20.);
    for item in [craft::BAGS, craft::SADDLE] {
        assert!(tend(&mut g));
        assert_eq!(g.inv.hotbar_item(0), item);
        g.inv.take_from_slot(0, 1);
    }
    g.inv.add(craft::BAGS, 1);
    assert!(tend(&mut g));
    let store = crate::net::StoreKey::Creature(id);
    let loot = craft::Stack::new(craft::LOAF, 3);
    g.realm.storage.ensure(store, 9).slots[8] = loot;
    assert!(!tend(&mut g));
    g.target_mob = Some(i);
    g.keys.insert(KeyCode::ShiftLeft);
    assert!(g.open_saddlebags());
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots[8], loot);
    // a callstone in hand does not take the click meant for the bags
    g.close_store(store);
    g.creative = true;
    let stone = (0..crate::defs::items::ITEMS.len() as u16).filter_map(craft::Item::known).find(|i| i.def().summons == Some(Kind::Cow)).unwrap();
    g.inv.add(stone, 1);
    g.hotbar = (0..9).find(|&s| g.inv.hotbar_item(s) == stone).unwrap();
    g.pending_place = true;
    g.place_block();
    assert!(g.inv_ui.store.is_some(), "the bags did not open with a callstone held");
    g.creative = false;
    g.realm.mobs.list[i].state.health = 0.;
    g.update_mobs(STEP, false);
    assert!(!g.realm.storage.boxes.contains_key(&store));
    assert!(g.realm.drops.list.iter().any(|d| Some(d.state.stack) == loot));
}
