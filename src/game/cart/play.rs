//! Player and host interactions for carts: placing, riding, stoking, breaking,
//! creature boarding, and unit tests.

use super::*;
use crate::net::{Msg, RaftAction, StoreKey};

impl Game {
    pub(in crate::game) fn riding_cart(&self) -> bool {
        let pid = self.local_player_id();
        self.realm.carts.rider_cart(pid).is_some()
    }

    pub(in crate::game) fn leave_cart(&mut self) {
        self.cart_view_ref = None;
        let pid = self.local_player_id();
        let Some((dir, y)) = self.realm.carts.unseat_player(pid) else { return };
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RaftAction { action: RaftAction::Leave });
            self.mount_lock = GUEST_CART_LEAVE_LOCK;
        }
        let b = &mut self.player.body;
        let w = &self.realm.world;
        let side = self.player.heading.cross(dir).normalize_or_zero();
        let tile = w.grid.locate(dir);
        let landing = w.grid.neighbors(tile).iter().copied().filter_map(|t| {
            let at = w.grid.center(t);
            let delta = at - dir;
            if w.spec().blocks_between(dir, at) < 0.7 {
                return None;
            }
            let level = [y, y + 1.0, y - 1.0]
                .into_iter()
                .find(|&h| !b.overlaps(w, at, t, h) && b.overlaps(w, at, t, h - 0.1))?;
            Some((at, level, delta.dot(side).abs()))
        }).max_by(|a, b| a.2.total_cmp(&b.2));
        let (at, level, _) = landing.unwrap_or((dir, y + 0.9, 0.0));
        *b = Body::new(w, at, level, b.half_w, b.height);
        self.player.fix_heading();
    }

    pub(in crate::game) fn use_cart(&mut self) -> bool {
        let held = self.held();
        if let Some(kind) = CartKind::from_item(held) {
            let Some(((t, k), _)) = self.target else {
                self.say_failed("Place on a rail");
                return true;
            };
            if !rail::is_rail(self.realm.world.get(t, k)) {
                self.say_failed("Place on a rail");
                return true;
            }
            if let Role::Guest(g) = &mut self.role {
                let cell = self.realm.world.cell_index(t, k);
                g.conn.send(&Msg::RaftAction { action: RaftAction::Place { cell, slot: self.hotbar as u8 } });
                return true;
            }
            if self.creative || self.inv.take_from_slot(self.hotbar, 1).is_some() {
                let dir = self.realm.world.grid.center(t);
                self.realm.carts.spawn(&self.realm.world, kind, dir, k as f32 + 0.08, self.player.heading);
                self.audio.play(Sfx::Place);
                self.hand_swing = 0.01;
            }
            return true;
        }
        let Some(id) = self.target_cart else { return false };
        let Some(kind) = self.realm.carts.by_id(id).map(|c| c.kind) else { return false };
        match kind {
            CartKind::Crate => {
                self.open_storage(StoreKey::Creature(id));
                true
            }
            CartKind::Fuel => {
                if !is_cart_fuel(held) {
                    self.say("Hold fuel to stoke push cart");
                    return true;
                }
                if let Role::Guest(g) = &mut self.role {
                    g.conn.send(&Msg::RaftAction { action: RaftAction::Board { id } });
                    return true;
                }
                if self.creative || self.inv.take_from_slot(self.hotbar, 1).is_some() {
                    let push_dir = self.player.heading;
                    if let Some(c) = self.realm.carts.by_id_mut(id) {
                        c.fuel = (c.fuel + CART_FUEL_DURATION).min(300.0);
                        c.heading = push_dir;
                        c.fix_heading();
                        c.speed = c.speed.max(CART_FUEL_SPEED * 0.75);
                    }
                    self.audio.play(Sfx::Place);
                    self.hand_swing = 0.01;
                }
                true
            }
            CartKind::Ride => {
                if self.riding_cart() {
                    return true;
                }
                if let Role::Guest(g) = &mut self.role {
                    g.conn.send(&Msg::RaftAction { action: RaftAction::Board { id } });
                    return true;
                }
                let pid = self.local_player_id();
                if let Some(c) = self.realm.carts.by_id_mut(id) {
                    if c.rider_player.is_none() && c.rider_mob.is_none() {
                        c.rider_player = Some(pid);
                        self.player.flying = false;
                        self.audio.play(Sfx::Place);
                    } else if c.rider_mob.is_some() {
                        c.rider_mob = None;
                        self.audio.play(Sfx::Place);
                    }
                }
                true
            }
        }
    }

    pub(in crate::game) fn break_cart(&mut self, id: u32) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RaftAction { action: RaftAction::Break { id } });
            return;
        }
        let Some(pos) = self.realm.carts.list.iter().position(|c| c.id == id) else { return };
        let c = self.realm.carts.list.remove(pos);
        let at = c.body.world_at(self.realm.world.spec(), 0.5);
        if c.kind == CartKind::Crate {
            if let Some(box_c) = self.realm.storage.remove(StoreKey::Creature(c.id)) {
                let w = &self.realm.world;
                for st in box_c.slots.into_iter().flatten() {
                    let d = self.realm.drops.spawn(w, at, st);
                    d.body.vy = 4.0;
                }
            }
            self.close_store(StoreKey::Creature(c.id));
        }
        if !self.creative {
            let d = self.realm.drops.spawn(&self.realm.world, at, craft::Stack::new(c.kind.item(), 1).unwrap());
            d.body.vy = 4.0;
        }
        self.audio.play(Sfx::Break(world::Sound::Stone.brightness()));
    }

    pub(in crate::game) fn step_riding_cart(&mut self, input: &Input, dt: f32) -> bool {
        let pid = self.local_player_id();
        let Some(ci) = self.realm.carts.rider_cart(pid).filter(|_| self.mount_lock <= 0.0) else {
            self.cart_view_ref = None;
            return false;
        };
        if input.down || input.jump {
            let hop = input.jump;
            self.leave_cart();
            if hop {
                self.player.body.vy = player::JUMP_VY * 0.72;
            }
            return true;
        }
        // W rolls the cart along the rail the way the rider looks and S the
        // other way: steering against the cart's heading brakes it, then
        // turns it round once it is slow
        let key = if input.forward > 0.1 { 1.0 } else if input.forward < -0.1 { -1.0 } else { 0.0 };
        let along = self.player.heading.dot(self.realm.carts.list[ci].heading);
        let fwd = if key == 0.0 { 0i8 } else if along.abs() < 0.1 || key * along > 0.0 { 1 } else { -1 };
        let id = self.realm.carts.list[ci].id;
        if let Role::Guest(g) = &mut self.role {
            if self.sim_steps.is_multiple_of(lan::SEND_EVERY) {
                g.conn.send(&Msg::RaftAction { action: RaftAction::Steer { id, forward: fwd, turn: 0 } });
            }
        } else {
            self.realm.carts.list[ci].steer = fwd;
        }
        let c = &self.realm.carts.list[ci];
        let (cid, cdir, chead, cspd) = (c.id, c.body.dir, c.heading, c.speed);
        let b = &mut self.player.body;
        b.dir = c.body.dir;
        b.tile = c.body.tile;
        b.y = c.body.y + 0.22;
        b.vel = c.body.vel;
        b.vy = 0.0;
        b.on_ground = true;
        b.in_water = false;
        b.fluid_depth = 0.0;
        if let Some((prev_id, prev_dir, prev_head)) = self.cart_view_ref
            && prev_id == cid
        {
            let q_sphere = Quat::from_rotation_arc(prev_dir, cdir);
            self.player.heading = q_sphere * self.player.heading;
            let old_h = (q_sphere * prev_head).reject_from_normalized(cdir).normalize_or(chead);
            let new_h = chead.reject_from_normalized(cdir).normalize_or(old_h);
            // Turn the rider's view smoothly with curves while moving, without
            // snapping 180 degrees on an instant reversal.
            let cos_a = old_h.dot(new_h).clamp(-1.0, 1.0);
            if cspd > 0.15 && cos_a > 0.25 {
                let sin_a = old_h.cross(new_h).dot(cdir);
                let dyaw = sin_a.atan2(cos_a);
                if dyaw.abs() > 1e-5 {
                    self.player.heading = Quat::from_axis_angle(cdir, dyaw) * self.player.heading;
                }
            }
        }
        self.cart_view_ref = Some((cid, cdir, chead));
        self.player.fix_heading();
        self.player.hurt_timer = (self.player.hurt_timer - dt).max(0.0);
        self.player.guard.tick(dt);
        true
    }

    pub(in crate::game) fn update_carts(&mut self, dt: f32) {
        if self.role.is_guest() || self.realm.carts.list.is_empty() {
            return;
        }
        let mut detectors = [None; 16];
        let mut det_n = 0usize;
        for c in &mut self.realm.carts.list {
            if let Some(cell) = c.step(&self.realm.world, dt)
                && det_n < detectors.len()
            {
                detectors[det_n] = Some(cell);
                det_n += 1;
            }
        }
        for cell in detectors[..det_n].iter().flatten() {
            self.realm.signals.trigger_detector(&mut self.realm.world, *cell);
        }
        self.realm.carts.collide_pairs(self.realm.world.spec());
        self.sync_cart_mobs();
    }

    fn sync_cart_mobs(&mut self) {
        let spec = self.realm.world.spec();
        for c in &mut self.realm.carts.list {
            if let Some(mid) = c.rider_mob {
                if let Some(mi) = self.realm.mobs.index_of(mid) {
                    let m = &mut self.realm.mobs.list[mi];
                    m.body.dir = c.body.dir;
                    m.body.tile = c.body.tile;
                    m.body.y = c.body.y + 0.25;
                    m.body.vel = c.body.vel;
                    m.body.vy = 0.0;
                    m.body.on_ground = true;
                    m.state.heading = c.heading;
                } else {
                    c.rider_mob = None;
                }
            }
        }
        for ci in 0..self.realm.carts.list.len() {
            if self.realm.carts.list[ci].paused {
                continue;
            }
            let cdir = self.realm.carts.list[ci].body.dir;
            let cy = self.realm.carts.list[ci].body.y;
            let cspd = self.realm.carts.list[ci].speed;
            let chead = self.realm.carts.list[ci].heading;
            let can_board = self.realm.carts.list[ci].kind == CartKind::Ride
                && self.realm.carts.list[ci].rider_player.is_none()
                && self.realm.carts.list[ci].rider_mob.is_none();
            for m in &mut self.realm.mobs.list {
                if m.state.ride.rider.is_some() || (m.body.y - cy).abs() > 1.1 {
                    continue;
                }
                if self.realm.carts.list[ci].rider_mob == Some(m.id) {
                    continue;
                }
                if spec.blocks_between(m.body.dir, cdir) > 0.95 {
                    continue;
                }
                let def = m.state.kind.def();
                if can_board
                    && def.habitat != crate::defs::creatures::Habitat::Water
                    && def.mount.is_none()
                    && m.body.half_w <= 0.65
                    && !self.realm.carts.mob_in_cart(m.id)
                {
                    self.realm.carts.list[ci].rider_mob = Some(m.id);
                    break;
                } else if cspd > 0.4 {
                    let away = (m.body.dir - cdir)
                        .reject_from_normalized(cdir)
                        .normalize_or(chead);
                    m.body.vel += (away + chead * 0.5).normalize_or(chead) * 2.2;
                    self.realm.carts.list[ci].speed *= 0.92;
                }
            }
        }
    }

    pub(in crate::game) fn host_cart_action(&mut self, pid: u16, action: RaftAction) -> bool {
        match action {
            RaftAction::Place { cell, slot } => {
                let Role::Host(h) = &self.role else { return false };
                let Some(c) = h.clients.iter().find(|c| c.id == pid) else { return false };
                let Some(kind) = CartKind::from_item(c.inv.hotbar_item(slot as usize)) else {
                    return false;
                };
                if !self.realm.world.is_cell(cell) || slot as usize >= craft::HOTBAR_SLOTS {
                    return true;
                }
                let (t, k) = self.realm.world.cell_of(cell);
                if !rail::is_rail(self.realm.world.get(t, k)) {
                    return true;
                }
                let Role::Host(h) = &mut self.role else { return true };
                let Some(c) = h.clients.iter_mut().find(|c| c.id == pid) else { return true };
                let near = c.body.as_ref().is_some_and(|b| {
                    self.realm.world.spec().blocks_between(b.dir, self.realm.world.grid.center(t)) < 8.0
                });
                let heading = c.last.as_ref().map_or(Vec3::X, |p| Vec3::from(p.heading));
                if near && (self.creative || c.inv.take_from_slot(slot as usize, 1).is_some()) {
                    let dir = self.realm.world.grid.center(t);
                    self.realm.carts.spawn(&self.realm.world, kind, dir, k as f32 + 0.08, heading);
                    c.sync_inventory();
                }
                true
            }
            RaftAction::Leave => {
                self.realm.carts.unseat_player(pid);
                false
            }
            RaftAction::Board { id } | RaftAction::Steer { id, .. } | RaftAction::Break { id }
                if id & CART_ID_BIT != 0 =>
            {
                self.host_cart_target_action(pid, action);
                true
            }
            _ => false,
        }
    }

    fn host_cart_target_action(&mut self, pid: u16, action: RaftAction) {
        let world = &self.realm.world;
        match action {
            RaftAction::Board { id } => {
                let Role::Host(h) = &mut self.role else { return };
                let Some(cl) = h.clients.iter_mut().find(|c| c.id == pid) else { return };
                let Some(body) = cl.body.as_ref() else { return };
                let Some(cart) = self.realm.carts.by_id_mut(id) else { return };
                if world.spec().blocks_between(body.dir, cart.body.dir) > CART_REACH + 2.0 {
                    return;
                }
                match cart.kind {
                    CartKind::Ride => {
                        if self.realm.carts.rider_cart(pid).is_some() {
                            return;
                        }
                        if let Some(c) = self.realm.carts.by_id_mut(id) {
                            if c.rider_player.is_none() && c.rider_mob.is_none() {
                                c.rider_player = Some(pid);
                            } else if c.rider_mob.is_some() {
                                c.rider_mob = None;
                            }
                        }
                    }
                    CartKind::Fuel => {
                        let slot = cl.last.as_ref().map_or(0, |p| p.slot as usize);
                        let held = cl.inv.hotbar_item(slot);
                        if is_cart_fuel(held) && (self.creative || cl.inv.take_from_slot(slot, 1).is_some()) {
                            let heading = cl.last.as_ref().map_or(Vec3::X, |p| Vec3::from(p.heading));
                            cart.fuel = (cart.fuel + CART_FUEL_DURATION).min(300.0);
                            cart.heading = heading;
                            cart.fix_heading();
                            cart.speed = cart.speed.max(CART_FUEL_SPEED * 0.75);
                            cl.sync_inventory();
                        }
                    }
                    CartKind::Crate => {}
                }
            }
            RaftAction::Steer { id, forward, .. } => {
                if let Some(c) = self.realm.carts.by_id_mut(id)
                    && c.rider_player == Some(pid)
                {
                    c.steer = forward.clamp(-1, 1);
                }
            }
            RaftAction::Break { id } => {
                let Role::Host(h) = &self.role else { return };
                let Some(body) = h.clients.iter().find(|c| c.id == pid).and_then(|c| c.body.as_ref()) else {
                    return;
                };
                let Some(c) = self.realm.carts.by_id(id) else { return };
                if world.spec().blocks_between(body.dir, c.body.dir) > CART_REACH + 2.0 {
                    return;
                }
                self.break_cart(id);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rail_line_game(len: usize) -> (Game, Vec<u32>) {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::new(40)), 50);
        let start = w.grid.locate(Vec3::Y);
        let mut tiles = vec![start];
        let east = planet::tangent_frame(w.grid.center(start)).0;
        let mut cur = start;
        for _ in 1..len {
            let c = w.grid.center(cur);
            let next = w.grid.neighbors(cur).iter().copied().max_by(|&a, &b| {
                (w.grid.center(a) - c).dot(east).total_cmp(&(w.grid.center(b) - c).dot(east))
            }).unwrap();
            tiles.push(next);
            cur = next;
        }
        for &t in &tiles {
            let s = rail::place_state(&w, t, 51, w.grid.center(t) - east * 0.1);
            w.set_edit(t, 51, world::Voxel::new(world::TRACK_RAIL, s));
            rail::join_neighbors(&mut w, t, 51);
        }
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(start), 51.01);
        (g, tiles)
    }

    #[test]
    fn cart_rolls_with_momentum_boosts_brakes_and_triggers_detector() {
        let (mut g, tiles) = rail_line_game(12);
        let east = (g.realm.world.grid.center(tiles[1]) - g.realm.world.grid.center(tiles[0])).normalize();
        let s1 = g.realm.world.voxel(tiles[1], 51).state() & 31;
        g.realm.world.set_edit(tiles[1], 51, world::Voxel::new(world::POWERED_RAIL_LIT, s1));
        let s4 = g.realm.world.voxel(tiles[4], 51).state() & 31;
        g.realm.world.set_edit(tiles[4], 51, world::Voxel::new(world::DETECTOR_RAIL, s4));
        let s8 = g.realm.world.voxel(tiles[8], 51).state() & 31;
        g.realm.world.set_edit(tiles[8], 51, world::Voxel::new(world::POWERED_RAIL, s8));

        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(tiles[1]), 51.08, east);
        let mut saw_detector = false;
        for _ in 0..180 {
            g.update_carts(STEP);
            if g.realm.world.get(tiles[4], 51) == world::DETECTOR_RAIL_LIT {
                saw_detector = true;
            }
        }
        assert!(saw_detector, "cart passing detector rail must light it");
        let cart = g.realm.carts.by_id(id).unwrap();
        assert!(cart.speed < 0.25, "unlit powered rail must brake cart (speed={})", cart.speed);
        let pos_idx = tiles.iter().position(|&t| t == cart.body.tile).unwrap_or(0);
        assert!(pos_idx >= 7, "boosted cart should roll to the brake rail (at tile index {pos_idx})");
    }

    #[test]
    fn fuelled_push_cart_pushes_crate_cart_and_saves_cleanly() {
        let (mut g, tiles) = rail_line_game(10);
        let east = (g.realm.world.grid.center(tiles[1]) - g.realm.world.grid.center(tiles[0])).normalize();
        let fuel_id = g.realm.carts.spawn(&g.realm.world, CartKind::Fuel, g.realm.world.grid.center(tiles[1]), 51.08, east);
        let crate_id = g.realm.carts.spawn(&g.realm.world, CartKind::Crate, g.realm.world.grid.center(tiles[2]), 51.08, east);
        g.realm.carts.by_id_mut(fuel_id).unwrap().fuel = 30.0;
        let start_dir = g.realm.carts.by_id(crate_id).unwrap().body.dir;
        for _ in 0..90 {
            g.update_carts(STEP);
        }
        let moved = g.realm.world.spec().blocks_between(start_dir, g.realm.carts.by_id(crate_id).unwrap().body.dir);
        assert!(moved > 3.0, "fuelled push cart should push crate cart forward (moved {moved:.2})");
        let saved = g.realm.entities(true);
        let cart_ents: Vec<_> = saved.iter().filter(|e| e.kind == CART_KIND).cloned().collect();
        assert_eq!(cart_ents.len(), 2);
        let round = read_cart(&g.realm.world, &cart_ents[0]).unwrap();
        assert_eq!(round.kind, CartKind::Fuel);
        assert!(round.fuel > 25.0);
        for bad in [
            NetEntity { id: CART_ID_BIT | 1, kind: CART_KIND, pos: [f32::NAN; 3], heading: [1.0, 0.0, 0.0], body: cart_ents[0].body.clone() },
            NetEntity { id: 1, kind: CART_KIND, pos: cart_ents[0].pos, heading: cart_ents[0].heading, body: cart_ents[0].body.clone() },
            NetEntity { id: CART_ID_BIT | 1, kind: CART_KIND, pos: cart_ents[0].pos, heading: cart_ents[0].heading, body: vec![0; 4] },
        ] {
            assert!(read_cart(&g.realm.world, &bad).is_none());
        }
    }

    #[test]
    fn riderless_cart_pauses_at_unloaded_region_edge_and_resumes_when_loaded() {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::new(40)), 50);
        let mut edge_pair = None;
        for t in 0..w.spec().tile_count() as u32 {
            let rt = Grid::region_of(t);
            for &nt in w.grid.neighbors(t).iter() {
                if Grid::region_of(nt) != rt {
                    edge_pair = Some((t, nt, Grid::region_of(nt)));
                    break;
                }
            }
            if edge_pair.is_some() {
                break;
            }
        }
        let (t0, t1, reg1) = edge_pair.unwrap();
        let dir01 = (w.grid.center(t1) - w.grid.center(t0)).normalize();
        let e01 = rail::edge_to(&w, t0, t1).unwrap();
        let opp = rail::opposite_edge(&w, t0, e01);
        w.set_edit(t0, 51, world::Voxel::new(world::TRACK_RAIL, rail::flat_shape(opp, e01)));
        let e10 = rail::edge_to(&w, t1, t0).unwrap();
        let opp1 = rail::opposite_edge(&w, t1, e10);
        w.set_edit(t1, 51, world::Voxel::new(world::TRACK_RAIL, rail::flat_shape(e10, opp1)));

        let mut g = Game::new(w, GameOpts { smoke: true });
        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(t0), 51.08, dir01);
        g.realm.carts.by_id_mut(id).unwrap().speed = 6.0;

        g.realm.world.unload_region(reg1);
        for _ in 0..10 {
            g.update_carts(STEP);
        }
        let c = g.realm.carts.by_id(id).unwrap();
        assert!(c.paused, "cart must pause cleanly before unloaded region");
        assert!(c.speed > 5.0, "paused cart preserves its momentum (speed={})", c.speed);

        let mut fresh = World::flat(Grid::new(planet::PlanetSpec::new(40)), 50);
        fresh.set_edit(t1, 51, world::Voxel::new(world::TRACK_RAIL, rail::flat_shape(e10, opp1)));
        let reg = fresh.region(reg1).unwrap().clone();
        let geo = fresh.grid.region_geo(reg1).unwrap().clone();
        g.realm.world.install_region(reg1, reg, geo);
        for _ in 0..20 {
            g.update_carts(STEP);
        }
        let c = g.realm.carts.by_id(id).unwrap();
        assert!(!c.paused, "cart must resume once the next region loads");
        assert_eq!(Grid::region_of(c.body.tile), reg1, "resumed cart crossed into the newly loaded region");
    }

    #[test]
    fn creature_boards_empty_ride_cart_and_rides_along_rail() {
        let (mut g, tiles) = rail_line_game(8);
        let east = (g.realm.world.grid.center(tiles[2]) - g.realm.world.grid.center(tiles[1])).normalize();
        let cid = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(tiles[1]), 51.08, east);
        g.realm.carts.by_id_mut(cid).unwrap().speed = 5.0;
        let mi = g.realm.mobs.spawn(&g.realm.world, Kind::Pig, g.realm.world.grid.center(tiles[2]), 51.01);
        let mid = g.realm.mobs.list[mi].id;
        let mut min_dist = f32::MAX;
        for _ in 0..45 {
            g.update_carts(STEP);
            let cdir = g.realm.carts.by_id(cid).unwrap().body.dir;
            let mdir = g.realm.mobs.list[mi].body.dir;
            min_dist = min_dist.min(g.realm.world.spec().blocks_between(cdir, mdir));
        }
        let cart = g.realm.carts.by_id(cid).unwrap();
        assert_eq!(
            cart.rider_mob,
            Some(mid),
            "small land creature should board empty mine cart (min_dist={min_dist:.3}, cart_tile={}, pig_tile={}, tiles={tiles:?})",
            cart.body.tile,
            g.realm.mobs.list[mi].body.tile
        );
        let mob = &g.realm.mobs.list[g.realm.mobs.index_of(mid).unwrap()];
        assert!(g.realm.world.spec().blocks_between(cart.body.dir, mob.body.dir) < 0.05);
    }

    /// A rider on a straight run of plain track at the steps `step_riding_cart`
    /// and `update_carts` take in play.
    fn ride(g: &mut Game, forward: f32, steps: usize) {
        let input = Input { forward, ..Input::none() };
        for _ in 0..steps {
            g.step_riding_cart(&input, STEP);
            g.update_carts(STEP);
        }
    }

    #[test]
    fn a_rider_rolls_the_cart_the_way_they_look_on_plain_track() {
        let (mut g, tiles) = rail_line_game(12);
        let east = (g.realm.world.grid.center(tiles[6]) - g.realm.world.grid.center(tiles[5])).normalize();
        // the cart faces west, the rider looks east
        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(tiles[5]), 51.08, -east);
        g.realm.carts.by_id_mut(id).unwrap().rider_player = Some(g.local_player_id());
        g.player.heading = east;
        ride(&mut g, 1.0, 90);
        let at = |g: &Game| tiles.iter().position(|&t| t == g.realm.carts.by_id(id).unwrap().body.tile).unwrap();
        assert!(at(&g) > 5, "W rolled the cart east (at {})", at(&g));
        // coasting slows it, and S takes it back west
        ride(&mut g, -1.0, 240);
        assert!(at(&g) < 5, "S rolled the cart west (at {})", at(&g));
    }

    #[test]
    fn a_cart_on_a_rail_wins_the_click_and_keeps_its_space() {
        for kind in [CartKind::Ride, CartKind::Crate, CartKind::Fuel] {
            let (mut g, tiles) = rail_line_game(8);
            let east = (g.realm.world.grid.center(tiles[4]) - g.realm.world.grid.center(tiles[3])).normalize();
            let id = g.realm.carts.spawn(&g.realm.world, kind, g.realm.world.grid.center(tiles[4]), 51.08, east);
            for (from, aim) in [(2, 0.36), (2, 0.1), (3, 0.3)] {
                g.player = Player::new(&g.realm.world, g.realm.world.grid.center(tiles[from]), 51.01);
                let at = g.realm.carts.by_id(id).unwrap().body.world_at(g.realm.world.spec(), aim);
                g.look_at(at);
                g.update_targets();
                assert_eq!(g.target_cart, Some(id), "{kind:?} from tile {from} aimed {aim} up");
                assert!(g.target.is_none(), "the rail under the {kind:?} is not targeted");
            }
            // a solid block cannot go where the cart is; a rail can
            let before = g.realm.world.get(tiles[4], 52);
            g.inv.add(craft::PLANKS, 4);
            g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::PLANKS).unwrap();
            g.place_at((tiles[4], 51), world::Voxel::new(world::PLANKS, 0), craft::PLANKS);
            assert!(rail::is_rail(g.realm.world.get(tiles[4], 51)), "planks went into the {kind:?}");
            assert_eq!(g.realm.world.get(tiles[4], 52), before);
        }
    }

    #[test]
    fn a_rail_can_be_laid_under_a_seated_rider() {
        let (mut g, tiles) = rail_line_game(6);
        let east = (g.realm.world.grid.center(tiles[3]) - g.realm.world.grid.center(tiles[2])).normalize();
        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(tiles[3]), 51.08, east);
        g.realm.carts.by_id_mut(id).unwrap().rider_player = Some(g.local_player_id());
        ride(&mut g, 0.0, 1);
        g.realm.world.set_edit(tiles[3], 51, world::AIR);
        g.inv.add(craft::TRACK_RAIL, 4);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::TRACK_RAIL).unwrap();
        g.place_at((tiles[3], 51), world::Voxel::new(world::TRACK_RAIL, 0), craft::TRACK_RAIL);
        assert!(rail::is_rail(g.realm.world.get(tiles[3], 51)), "the rider blocked the rail");
    }

    /// A line of `steps` ascending rail layers starting at tile index 2, with a
    /// flat lead-in on tiles 0..2.
    fn slope_game(steps: usize, lit_base: bool) -> (Game, Vec<u32>) {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::new(40)), 50);
        let start = w.grid.locate(Vec3::Y);
        let mut tiles = vec![start];
        let east = planet::tangent_frame(w.grid.center(start)).0;
        let mut cur = start;
        for _ in 1..steps + 4 {
            let c = w.grid.center(cur);
            let next = w.grid.neighbors(cur).iter().copied().max_by(|&a, &b| {
                (w.grid.center(a) - c).dot(east).total_cmp(&(w.grid.center(b) - c).dot(east))
            }).unwrap();
            tiles.push(next);
            cur = next;
        }
        // Build stepped stone stairs from index 2 onward.
        for (i, &t) in tiles.iter().enumerate() {
            let rise = i.saturating_sub(2).min(steps) as i32;
            for k in 51..=50 + rise {
                w.set_edit(t, k, world::STONE);
            }
        }
        for (i, &t) in tiles.iter().enumerate() {
            let rise = i.saturating_sub(2).min(steps) as i32;
            let k = 51 + rise;
            let b = if lit_base && i == 1 { world::POWERED_RAIL_LIT } else { world::TRACK_RAIL };
            let s = rail::place_state(&w, t, k, w.grid.center(t) - east * 0.1);
            w.set_edit(t, k, world::Voxel::new(b, s));
            rail::join_neighbors(&mut w, t, k);
        }
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(start), 51.01);
        (g, tiles)
    }

    #[test]
    fn a_powered_rail_and_w_carry_a_cart_up_a_slope() {
        // 1) A single lit powered rail at the foot carries an unsteered cart up several layers.
        let (mut g, tiles) = slope_game(6, true);
        let east = (g.realm.world.grid.center(tiles[2]) - g.realm.world.grid.center(tiles[1])).normalize();
        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(tiles[1]), 51.08, east);
        for _ in 0..120 {
            g.update_carts(STEP);
        }
        let y = g.realm.carts.by_id(id).unwrap().body.y;
        assert!(y >= 54.5, "powered rail at bottom should climb several layers (reached y={y:.2})");

        // 2) Holding W from rest on a plain slope climbs steadily instead of crawling.
        let (mut g, tiles) = slope_game(5, false);
        let east = (g.realm.world.grid.center(tiles[3]) - g.realm.world.grid.center(tiles[2])).normalize();
        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(tiles[2]), 51.08, east);
        g.realm.carts.by_id_mut(id).unwrap().rider_player = Some(g.local_player_id());
        g.player.heading = east;
        ride(&mut g, 1.0, 150);
        let y = g.realm.carts.by_id(id).unwrap().body.y;
        assert!(y >= 54.0, "holding W on a slope should climb steadily (reached y={y:.2})");
    }

    #[test]
    fn a_moving_cart_turns_the_riders_view_around_bends_while_keeping_mouse_look_free() {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::new(40)), 50);
        let center = w.tiles().find(|&t| w.grid.sides(t) == 6).unwrap();
        let ring: Vec<u32> = w.grid.neighbors(center).into_iter().collect();
        for &t in &ring {
            let s = rail::place_state(&w, t, 51, w.grid.center(center));
            w.set_edit(t, 51, world::Voxel::new(world::POWERED_RAIL_LIT, s));
            rail::join_neighbors(&mut w, t, 51);
        }
        let mut g = Game::new(w, GameOpts { smoke: true });
        let dir0 = (g.realm.world.grid.center(ring[1]) - g.realm.world.grid.center(ring[0])).normalize();
        let id = g.realm.carts.spawn(&g.realm.world, CartKind::Ride, g.realm.world.grid.center(ring[0]), 51.08, dir0);
        g.realm.carts.by_id_mut(id).unwrap().rider_player = Some(g.local_player_id());
        g.player.heading = dir0;
        g.player.fix_heading();

        // Ride partway around the hex loop: view stays aligned with the cart heading.
        ride(&mut g, 0.0, 45);
        let c = g.realm.carts.by_id(id).unwrap();
        let aligned = g.player.heading.dot(c.heading);
        assert!(aligned > 0.85, "view should follow cart heading around bends (dot={aligned:.2})");

        // Mouse look sideways by ~90 deg stays free and tracks the curve with that offset.
        g.player.turn(std::f32::consts::FRAC_PI_2, 0.0);
        let side_dot_before = g.player.heading.dot(g.realm.carts.by_id(id).unwrap().heading);
        assert!(side_dot_before.abs() < 0.25, "mouse look turned sideways (dot={side_dot_before:.2})");
        ride(&mut g, 0.0, 45);
        let side_dot_after = g.player.heading.dot(g.realm.carts.by_id(id).unwrap().heading);
        assert!(side_dot_after.abs() < 0.35, "sideways mouse offset persists around bends (dot={side_dot_after:.2})");
    }
}
