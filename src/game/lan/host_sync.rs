//! The host sends guests the regions they ask about and the changes in them.

use super::*;

impl Game {
    /// A guest generated `region` with cells hashing to `hash`. Answer now
    /// if the region is loaded here; otherwise once it loads.
    pub(super) fn host_region_check(&mut self, id: u16, region: u32, hash: u64) {
        if region as usize >= self.realm.world.grid.region_count() {
            return;
        }
        let loaded = self.realm.world.region(region as usize).is_some();
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        if loaded {
            send_region(&self.realm, c, region, hash);
        } else {
            c.waiting.retain(|w| w.0 != region);
            c.waiting.push((region, hash));
        }
    }

    /// Answer the region checks waiting on regions that have loaded since.
    fn host_answer_waiting(&mut self) {
        let realm = &self.realm;
        let world = &realm.world;
        let Role::Host(h) = &mut self.role else { return };
        for c in h.clients.iter_mut().filter(|c| c.realm == world.realm) {
            let mut i = 0;
            while i < c.waiting.len() {
                let (r, hash) = c.waiting[i];
                if world.region(r as usize).is_some() {
                    c.waiting.swap_remove(i);
                    send_region(realm, c, r, hash);
                } else {
                    i += 1;
                }
            }
        }
    }

    pub(super) fn host_check_notice(&mut self, text: &str) {
        // "check <hash> <tile>": the guest's hash of the blocks around a tile
        let parts: Vec<&str> = text.split_whitespace().collect();
        if let ["check", hash, tile] = parts[..]
            && let Ok(t) = tile.parse::<u32>()
            && (t as usize) < self.realm.world.spec().tile_count()
        {
            let mine = format!("{:016x}", region_hash(&self.realm.world, t));
            self.net_log(format!("blocks around tile {t}: guest hash {hash}, host hash {mine}: {}", if hash == mine { "match" } else { "MISMATCH" }));
        }
    }

    /// Send each guest the news of the realm they are in.
    pub(super) fn host_send(&mut self) {
        let mut mask = 1u64 << self.realm.id.0;
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                mask |= 1u64 << c.realm.0;
            }
        }
        for i in 0..crate::defs::realms::REALMS.len() {
            if (mask & (1u64 << i)) != 0 {
                self.in_realm(crate::defs::realms::RealmId(i as u8), |g| g.host_send_realm());
            }
        }
        let name = self.name.clone();
        let Role::Host(h) = &mut self.role else { return };
        if self.sim_steps.is_multiple_of(15) {
            // Pose snapshots cover only one realm. Tab also needs health
            // across the well, without sending positions or inventory.
            let mut rows = [(0,0); net::MAX_PLAYERS];
            rows[0] = (0,self.player.health.ceil() as u8);
            for (row,c) in rows.iter_mut().skip(1).zip(&h.clients) {
                *row = (c.id,c.last.as_ref().map_or(MAX_HEALTH,|p| p.health).ceil() as u8);
            }
            for c in &mut h.clients { c.conn.send(&Msg::Roster(rows)); }
        }
        if let Some(a) = &mut h.announcer {
            a.tick(&net::Beacon { protocol: net::PROTOCOL, port: h.port, players: (h.clients.len() + 1) as u8, name, version: net::GAME_VERSION.into() });
        }
    }

    fn host_send_realm(&mut self) {
        self.host_answer_waiting();
        let mut cells = Vec::new();
        if let Some(d) = &mut self.realm.world.net_dirty
            && !d.is_empty()
        {
            d.sort_unstable();
            d.dedup();
            let dirty = std::mem::take(d);
            cells = dirty.iter().map(|&i| (i, self.realm.world.voxel_at(i))).collect();
        }
        let per = region_cell_count(&self.realm.world);
        let me = self.net_player(0);
        let entities = self.realm.entities(false);
        let time = self.time;
        let weather_msg = (self.sim_steps.is_multiple_of(180) && self.realm.id.def().weather).then_some(self.realm.weather.message());
        let pedlar_msg = (self.sim_steps.is_multiple_of(30) && self.realm.id == crate::defs::realms::RealmId::SURFACE).then(|| self.realm.pedlar.message());
        let (here, realm) = (self.here(), self.realm.id);
        let Role::Host(h) = &mut self.role else { return };
        let mut players = Vec::new();
        if here && !self.spectator {
            players.push(me);
        }
        players.extend(h.clients.iter().filter(|c| c.realm == realm).filter_map(|c| {
            let mut p = c.last.clone()?;
            p.vitals = c.needs.vitals;
            p.held = c.inv.hotbar_item(p.slot as usize).0;
            p.off_hand = c.inv.off_hand().0;
            Some(p)
        }));
        let snap = Msg::Snapshot { host_t: h.start.elapsed().as_secs_f32(), time, players, entities };
        for c in h.clients.iter_mut().filter(|c| c.realm == realm) {
            // only the changes in regions this guest holds
            if self.sim_steps.is_multiple_of(60) { c.conn.send(&Msg::Stats(self.stats.for_name(&c.name))); }
            if !cells.is_empty() {
                let mine: Vec<(world::Cell, world::Voxel)> = cells.iter().copied().filter(|&(i, _)| c.regions.contains(&((i / per) as u32))).collect();
                if !mine.is_empty() {
                    let changes = Msg::Cells { cells: mine };
                    c.conn.send(&changes);
                    if let Msg::Cells { cells } = changes {
                        for (i,v) in cells {
                            if v.block() == world::SIGN {
                                c.conn.send(&Msg::Sign(i, self.realm.world.signs.get(&i).cloned().unwrap_or_default()));
                            } else if let Some(m) = crate::game::display::contents_message(&self.realm, i) {
                                c.conn.send(&m);
                            }
                        }
                    }
                }
            }
            if let Some(ref wm) = weather_msg {
                c.conn.send(wm);
            }
            if let Some(ref m) = pedlar_msg {
                c.conn.send(m);
            }
            if self.sim_steps.is_multiple_of(30) && let Some(body)=&c.body && !self.realm.courts.records.is_empty(){
                c.conn.send(&Msg::Courts(self.realm.courts.encode(Some((&c.name.to_lowercase(),body,&self.realm.world)))));
            }
            let rested=!self.creative && self.nights.get(&c.name).is_none_or(|&(n,dark)| n<3 || !dark);
            if rested && let Msg::Snapshot{entities,..}=&snap && entities.iter().any(|e| e.kind==Kind::Veilhook.net_kind()) {
                let mut filtered=snap.clone();
                if let Msg::Snapshot{entities,..}=&mut filtered { entities.retain(|e| e.kind!=Kind::Veilhook.net_kind()); }
                c.conn.send(&filtered);
            } else { c.conn.send(&snap); }
            c.conn.flush();
        }
    }
}

/// Cells in one region of `world`.
pub(super) fn region_cell_count(world: &World) -> world::Cell {
    planet::SLOTS as world::Cell * world.spec().layers as world::Cell
}

/// Send guest `c` region `r`: all its cells if the guest generated it
/// differently (`hash`), then every edit in it, its signs and what its
/// display blocks hold, then that it is done. From now on the guest gets
/// the region's changes.
fn send_region(realm: &crate::game::realm::Realm, c: &mut Client, r: u32, hash: u64) {
    let world = &realm.world;
    let Some(region) = world.region(r as usize) else { return };
    if region.gen_hash != hash {
        c.conn.send(&Msg::RegionData { region: r, cells: region.cells.to_flat() });
    }
    let per = region_cell_count(world);
    let start = r as world::Cell * per;
    let edits: Vec<(world::Cell, world::Voxel)> = world.edits.range(start..start + per).map(|(&i, _)| (i, world.voxel_at(i))).collect();
    for part in edits.chunks(50_000) {
        c.conn.send(&Msg::Cells { cells: part.to_vec() });
    }
    for (&cell, line) in world.signs.range(start..start + per) {
        c.conn.send(&Msg::Sign(cell, line.clone()));
    }
    for m in crate::game::display::region_contents(realm, r) {
        c.conn.send(&m);
    }
    c.conn.send(&Msg::RegionDone { region: r });
    c.regions.insert(r);
}
