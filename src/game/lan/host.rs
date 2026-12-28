use super::*;
use crate::defs::realms::RealmId;

/// How far sideways from its last pose, in blocks, a guest may break or place.
const GUEST_EDIT_REACH: f32 = 10.0;

impl Game {
    /// Start hosting on a bound listener. `beacon_targets` None sends no
    /// beacon; an empty list sends it to the LAN broadcast address and the
    /// multicast group.
    pub fn start_hosting(&mut self, listener: TcpListener, beacon_targets: Option<Vec<SocketAddr>>, pvp: bool) {
        let bind = listener.local_addr().unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], net::DEFAULT_PORT)));
        let port = bind.port();
        let address = if bind.ip().is_loopback() {
            format!("127.0.0.1:{port}")
        } else {
            match net::lan_ip() {
                Some(ip) => format!("{ip}:{port}"),
                None => format!("port {port} (no network found)"),
            }
        };
        let announcer = match beacon_targets {
            Some(t) => net::Announcer::new(
                if bind.ip().is_loopback() { bind.ip() } else { std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED) },
                t,
            )
            .ok(),
            None => None,
        };
        self.realm.world.net_dirty = Some(Vec::new());
        self.role = Role::Host(Box::new(HostNet {
            listener,
            port,
            address,
            announcer,
            pending: Vec::new(),
            clients: Vec::new(),
            next_id: 1,
            pvp,
            start: Instant::now(),
            spawn_override: None,
            sent_closed: 0,
            recv_closed: 0,
        }));
        self.pvp = pvp;
    }

    pub(super) fn host_poll(&mut self) {
        let Role::Host(h) = &mut self.role else { return };
        // new connections wait for their Hello
        loop {
            match h.listener.accept() {
                Ok((s, _)) => {
                    if let Ok(c) = Conn::new(s) {
                        h.pending.push((c, Instant::now()));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        let mut hellos = Vec::new();
        let mut i = 0;
        while i < h.pending.len() {
            let mut msgs = Vec::new();
            h.pending[i].0.recv(&mut msgs);
            let hello = msgs.into_iter().find(|m| matches!(m, Msg::Hello { .. }));
            if let Some(m) = hello {
                let (c, t) = h.pending.swap_remove(i);
                hellos.push((c, t, m));
            } else if h.pending[i].0.error.is_some() || h.pending[i].1.elapsed() > Duration::from_secs(10) {
                h.pending.swap_remove(i);
            } else {
                i += 1;
            }
        }
        for (c, t, m) in hellos {
            self.host_accept(c, t, m);
        }
        // messages from guests
        let Role::Host(h) = &mut self.role else { return };
        let mut inbox: Vec<(u16, Msg)> = Vec::new();
        for c in &mut h.clients {
            let mut msgs = Vec::new();
            c.conn.recv(&mut msgs);
            inbox.extend(msgs.into_iter().map(|m| (c.id, m)));
        }
        for (id, m) in inbox {
            self.host_handle(id, m);
        }
        // drop guests whose connection failed
        let Role::Host(h) = &mut self.role else { return };
        let gone: Vec<(u16, String)> = h.clients.iter().filter_map(|c| c.conn.error.as_ref().map(|e| (c.id, e.clone()))).collect();
        for (id, why) in gone {
            self.host_remove(id, &format!("connection lost: {why}"));
        }
    }

    /// Why a guest saying Hello cannot join, if it cannot.
    fn refusal(&self, protocol: u32, version: &str, name: &str, grid_hash: u64) -> Option<String> {
        // host_accept ignores the Hello when this is not a host
        let Role::Host(h) = &self.role else { return None };
        if protocol != net::PROTOCOL || version != net::GAME_VERSION {
            return Some(format!(
                "Version mismatch: the host runs Hexorb {} (protocol {}), you run {} (protocol {}). Build the same version on both computers.",
                net::GAME_VERSION,
                net::PROTOCOL,
                version,
                protocol
            ));
        }
        if grid_hash != planet::layout_hash() {
            return Some("This computer builds a different planet grid than the host, so the worlds cannot match. Build the same code on both computers.".into());
        }
        if name.eq_ignore_ascii_case(&self.name) || h.clients.iter().any(|o| o.name.eq_ignore_ascii_case(name)) {
            return Some(format!("A player named {name} is already in this game. Pick another name."));
        }
        if h.clients.len() + 1 >= net::MAX_PLAYERS {
            return Some(format!("The game is full ({} players).", net::MAX_PLAYERS));
        }
        None
    }

    fn host_accept(&mut self, mut c: Conn, _t: Instant, hello: Msg) {
        let Msg::Hello { protocol, version, name, grid_hash } = hello else { return };
        let name = clean_name(&name);
        if let Some(reason) = self.refusal(protocol, &version, &name, grid_hash) {
            c.send(&Msg::Refuse { reason });
            c.flush();
            c.close();
            return;
        }
        let saved = self.saved_players.get(&name.to_lowercase()).map(|s| s.1.clone());
        // a guest seen before comes back in the realm they left from
        let realm = saved.as_ref().and_then(|_| self.saved_realms.get(&name.to_lowercase()).copied()).unwrap_or(RealmId::SURFACE);
        let bed = saved.as_ref().and_then(|s| s.spawn);
        let spawn = self.guest_spawn(bed);
        let surface_gen = self.in_realm(RealmId::SURFACE, |g| g.realm.world.gen_version).unwrap_or(world::GENERATOR_VERSION);
        let charts: Vec<Vec<u8>> = self
            .in_realm(RealmId::SURFACE, |g| {
                g.realm
                    .world
                    .maps
                    .charts
                    .values()
                    .map(|ch| {
                        let mut w = crate::net::W::default();
                        ch.write(&mut w);
                        w.0
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Role::Host(h) = &mut self.role else { return };
        let id = h.next_id;
        h.next_id += 1;
        let mut players = vec![(0u16, self.name.clone())];
        players.extend(h.clients.iter().map(|o| (o.id, o.name.clone())));
        let welcome = Welcome {
            id,
            seed: self.world_seed,
            time: self.time,
            spawn,
            saved: saved.clone(),
            freq: self.surface_freq as u32,
            host_name: self.name.clone(),
            pvp: h.pvp,
            creative: self.creative,
            players,
            realm: realm.0,
            gen_version: surface_gen,
        };
        let start_dir = welcome_dir(&welcome);
        // the guest generates the world itself and then asks about each region it holds
        c.send(&Msg::Welcome(Box::new(welcome)));
        c.send(&self.realm.weather.message());
        if !self.known_courts.is_empty() {
            c.send(&Msg::KnownCourts { courts: self.known_courts.iter().copied().collect() });
        }
        for data in charts {
            c.send(&Msg::MapData { data });
        }
        let guest_goals = self.goals.saved.get(&name.to_lowercase()).copied().unwrap_or(0);
        c.send(&Msg::Goals { bits: guest_goals });
        if !self.realm.beacons.list.is_empty() {
            c.send(&Msg::Beacons(self.realm.beacons.encode()));
        }
        c.send(&Msg::InitDone);
        c.flush();
        for o in &mut h.clients {
            o.conn.send(&Msg::PlayerJoined { id, name: name.clone() });
        }
        let vitals=saved.as_ref().map(|s|s.vitals).unwrap_or_default();
        let inv = saved.map(|s| craft::Inventory::from_slots(s.slots)).unwrap_or_default();
        h.clients.push(Client {
            movement: Default::default(),
            sleeping_at: None,
            needs:crate::game::survival::Needs::new(vitals),
            id,
            name: name.clone(),
            conn: c,
            clock: Clock::default(),
            track: Track::default(),
            view: None,
            body: None,
            last: None,
            inv,
            attack_cd: 0.0,
            glide_secs: 0.0,
            raid_omen: 0,
            goals: guest_goals,
            guard: Guard::default(),
            bed,
            last_chat: None,
            joined: Instant::now(),
            join_ms: None,
            start_dir,
            realm,
            regions: HashSet::new(),
            waiting: Vec::new(),
            journey: None,
            open_store: None,
        });
        self.ensure_realm(realm);
        self.chat.push(format!("{name} joined"));
        self.net_log(format!("{name} joined as player {id}"));
    }

    /// Where a guest with bed `bed` (if any) starts and comes back to.
    pub(super) fn guest_spawn(&self, bed: Option<[f32; 4]>) -> [f32; 4] {
        let over = match &self.role {
            Role::Host(h) => h.spawn_override,
            _ => None,
        };
        bed.or(over).unwrap_or([self.spawn.0.x, self.spawn.0.y, self.spawn.0.z, self.spawn.1])
    }

    fn host_remove(&mut self, id: u16, why: &str) {
        let Role::Host(h) = &mut self.role else { return };
        let Some(pos) = h.clients.iter().position(|c| c.id == id) else { return };
        let mut c = h.clients.remove(pos);
        h.sent_closed += c.conn.bytes_sent;
        h.recv_closed += c.conn.bytes_recv;
        c.conn.close();
        for o in &mut h.clients {
            o.conn.send(&Msg::PlayerLeft { id, reason: why.to_string() });
        }
        if let Some(p) = &c.last {
            self.saved_players.insert(c.name.to_lowercase(), (c.name.clone(), save_of(p, &c)));
            self.saved_realms.insert(c.name.to_lowercase(), c.realm);
        }
        self.goals.saved.insert(c.name.to_lowercase(), c.goals);
        self.remotes.retain(|r| r.id != id);
        let realm = c.realm;
        self.in_realm(realm, |g| {
            g.realm.rafts.unseat(id);
            g.realm.carts.unseat_player(id);
        });
        self.chat.push(format!("{} left", c.name));
        self.net_log(format!("{} left: {why}", c.name));
        // keep their position and items on disk straight away
        self.save_quiet();
    }

    /// A message from guest `id` acts on the realm they are in.
    fn host_handle(&mut self, id: u16, m: Msg) {
        if matches!(m, Msg::Bye) {
            return self.host_remove(id, "left the game");
        }
        let Role::Host(h) = &self.role else { return };
        let Some(realm) = h.clients.iter().find(|c| c.id == id).map(|c| c.realm) else { return };
        self.in_realm(realm, |g| g.host_handle_here(id, m));
    }

    fn host_handle_here(&mut self, id: u16, m: Msg) {
        match m {
            Msg::Sign(cell, line) => self.write_sign(Some(id), cell, line),
            Msg::Chat(line) => self.guest_chat(id, &line),
            Msg::PlayerState { t, p } => self.host_player_state(id, t, p),
            Msg::InvAction { action } => self.host_inv_action(id, action),
            Msg::Bed { cell } => self.guest_bed(id, cell),
            Msg::Wake => self.guest_woke(id),
            Msg::Shoot { slot, from, aim, power } => self.guest_shoot(id, slot as usize, Vec3::from(from), Vec3::from(aim), power),
            Msg::Reel => {
                self.reel(crate::game::shots::Owner::Player(id));
            }
            Msg::SetCell { cell, expect, to: block, slot } => self.host_set_cell(id, cell, expect, block, slot as usize),
            Msg::HitEntity { id: mid, slot, from } => self.host_hit_entity(id, mid, slot as usize, Vec3::from(from)),
            Msg::HitPlayer { id: target, slot, from } => self.host_hit_player(id, target, slot as usize, Vec3::from(from)),
            Msg::RegionCheck { region, hash } => self.host_region_check(id, region, hash),
            Msg::RegionGone { region } => {
                if let Role::Host(h) = &mut self.role
                    && let Some(c) = h.clients.iter_mut().find(|c| c.id == id)
                {
                    c.regions.remove(&region);
                    c.waiting.retain(|w| w.0 != region);
                }
            }
            Msg::Notice { text } => self.host_check_notice(&text),
            Msg::EnterWell { cell } => self.guest_enter_well(id, cell),
            Msg::Respawned => self.guest_respawned(id),
            Msg::RingBell { cell, slot } => self.guest_ring_bell(id, cell, slot as usize),
            Msg::OpenStore { cell } => self.host_open_store(id, cell),
            Msg::CloseStore => self.host_close_store(id),
            Msg::StoreAction { cell, op } => self.host_store_action(id, cell, op),
            Msg::RaftAction { action } => self.host_raft_action(id, action),
            _ => {}
        }
    }

    fn host_player_state(&mut self, id: u16, t: f32, mut p: NetPlayer) {
        let now = self.net_clock();
        let world = &self.realm.world;
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        if c.join_ms.is_none() {
            c.join_ms = Some(c.joined.elapsed().as_secs_f64() * 1000.0);
        }
        if !t.is_finite() || !p.health.is_finite() || !p.pitch.is_finite()
            || !Vec3::from(p.heading).is_finite() || !Vec3::from(p.pos).is_finite() {return;}
        let pos = Vec3::from(p.pos);
        let y = self.realm.world.spec().layer_of_radius(pos.length());
        if pos.is_finite() && (0.0..=self.realm.world.spec().fly_ceiling() + 4.0).contains(&y) {
            let dir = pos.normalize();
            let held = c.inv.hotbar_item(p.slot as usize);
            p.held = held.0;
            p.off_hand = c.inv.off_hand().0;
            if held.def().draw <= 0. { p.draw = 0; }
            if !held.is_sword() && (!c.inv.off_hand().def().shield || held.def().draw > 0. || held.def().nutrition > 0) {
                p.flags &= !(1 << GUARD_BIT);
            }
            let riding = self.realm.rafts.rider_seat(id).is_some()
                || self.realm.carts.rider_cart(id).is_some()
                || self.realm.mobs.mount_of(id).is_some();
            if !c.accept_movement(world, &mut p, dir, self.creative, riding) {
                return;
            }
            let hint = c.body.as_ref().map(|b| b.tile).unwrap_or(planet::NONE);
            let mut body = Body::new_at(world, dir, y, PLAYER_HALF_W, PLAYER_HEIGHT, hint);
            body.update_fluid(world);
            let ground = y.round() as i32 - 1;
            body.on_ground = (y-y.round()).abs() < 0.03 && world.get(body.tile,ground).is_solid();
            if let Some(prev) = &c.body {
                // The guest reports a pose every three steps. Keep the previous
                // descent speed for landings that occur between reports.
                body.vy = (y-prev.y) / (SEND_EVERY as f32 * crate::game::STEP);
                if body.on_ground && prev.vy < -11. && !flag_set(p.flags,FLY_BIT)
                    && !flag_set(p.flags,WATER_BIT) && prev.dir.dot(dir)>0.999 {
                    self.realm.world.trample(body.tile,ground);
                }
            }
            c.body = Some(body);
        } else {
            return;
        }
        p.flags &= !(1 << SLEEP_BIT);
        if c.sleeping_at.is_some() && let Some([x,y,z,k]) = c.bed {
            p.flags |= 1 << SLEEP_BIT;
            p.pos = (Vec3::new(x,y,z) * self.realm.world.spec().radius(k)).into();
        }
        c.clock.observe(t as f64, now);
        c.track.push(t as f64, Pose::of_player(&p));
        c.last = Some(NetPlayer { vitals:c.needs.vitals,id, ..p });
    }

    fn host_inv_action(&mut self, id: u16, action: net::InvAction) {
        let world = &self.realm.world;
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        let mut notice: Option<String> = None;
        let mut rung_bell: Option<(u32, i32)> = None;
        let mut beacon_updated = false;
        match action {
            net::InvAction::WriteBook { slot, book } => { c.inv.write_book(slot as usize, book); }
            net::InvAction::Imprint{cell,slot,offer} => {
                if let Some(body) = &c.body {
                    crate::game::bench::imprint(world, body, &mut c.inv, &mut c.needs.vitals, cell, slot as usize, offer as usize);
                }
            }
            net::InvAction::Mend { cell, a, b } => if let Some(body) = &c.body {
                crate::game::mending::work(world, body, &mut c.inv, &mut c.needs.vitals, cell, a as usize, b as usize);
            },
            net::InvAction::NameItem { cell, slot, name } => if let Some(body) = &c.body {
                crate::game::mending::rename(world, body, &mut c.inv, cell, slot as usize, name);
            },
            net::InvAction::Beacon { cell, effect, slot } => {
                if let Some(body) = &c.body
                    && self.realm.beacons.activate(world, body, &mut c.inv, cell, effect as usize, slot as usize)
                {
                    let bit = 1u64 << crate::defs::goals::BUILD_BEACON;
                    if c.goals & bit == 0 {
                        c.goals |= bit;
                        c.conn.send(&Msg::Goals { bits: c.goals });
                    }
                    beacon_updated = true;
                }
            }
            net::InvAction::Stock { slot, item } => {
                if self.creative && let Some(item) = craft::Item::known(item) {
                    c.inv.stock(slot as usize, item);
                }
            }
            net::InvAction::Barter{id,row,give}=>{
                if let Some(body)=&c.body {
                    if self.realm.trade(self.creative,body,&mut c.inv,crate::game::barter::Deal{id,row,give},&c.name.to_lowercase()) {
                        let bit = 1u64 << crate::defs::goals::COURT_TRADE;
                        if c.goals & bit == 0 {
                            c.goals |= bit;
                            c.conn.send(&Msg::Goals { bits: c.goals });
                        }
                    }
                    c.conn.send(&Msg::Courts(self.realm.courts.encode(Some((&c.name.to_lowercase(),body,&self.realm.world)))));
                }
            }
            net::InvAction::Name { slot, id, name } => {
                if let Some(body) = &c.body { self.realm.mobs.name(&self.realm.world, &mut c.inv, slot as usize, body, id, name); }
            }
            net::InvAction::Tend { slot, id: creature } => {
                // Guests only learn the contents when the host opens the bags.
                if c.inv.hotbar_item(slot as usize) == craft::NOTHING && self.realm.storage.loaded_pack(creature) {
                    self.host_open_store(id, net::StoreKey::Creature(creature));
                    return;
                }
                if let Some(body) = &c.body {
                    self.realm.tend(&mut c.inv, slot as usize, body, creature, mobs::owner_key(&c.name));
                }
            }
            net::InvAction::Use {slot,cell} => {
                if let Some(body)=&c.body {
                    if !self.realm.world.is_cell(cell) {
                        return;
                    }
                    let at = self.realm.world.cell_of(cell);
                    if self.realm.mobs.tie(&self.realm.world, body, mobs::owner_key(&c.name), at) { return; }
                    if let Some(kind) = c.inv.hotbar_item(slot as usize).def().summons {
                        if self.creative { self.realm.summon(kind, body, at); }
                    } else if !self.realm.use_display(self.creative, &mut c.inv, slot as usize, body, at)
                        && !self.realm.collect_hive(self.creative, &mut c.inv, slot as usize, body, at)
                        && !self.realm.use_bin(self.creative, &mut c.inv, slot as usize, body, at)
                    {
                        let blocked = c.inv.hotbar_item(slot as usize).def().compost
                            && matches!(self.realm.world.get(at.0, at.1).def().tick, Some((_, _, world::Tick::Tree(_))))
                            && ((!self.visiting && self.realm.world.sapling_blocks_body(at.0, at.1, &self.player.body))
                                || self.realm.mobs.list.iter().any(|m| self.realm.world.sapling_blocks_body(at.0, at.1, &m.body)));
                        if !blocked
                            && crate::game::farm::use_in_mode(self.creative, &mut self.realm.world, &mut c.inv, slot as usize, body, at)
                            && self.realm.world.get(at.0, at.1) == world::COURT_BELL
                        {
                            rung_bell = Some(at);
                        }
                    }
                }
            }
            net::InvAction::Dress { slot, cell } => {
                if let Some(body) = &c.body && self.realm.world.is_cell(cell) {
                    self.realm.dress_stand(&mut c.inv, slot as usize, body, self.realm.world.cell_of(cell));
                }
            }
            net::InvAction::Take { cell } => {
                if let Some(body) = &c.body && self.realm.world.is_cell(cell) {
                    self.realm.take_shown(&mut c.inv, body, self.realm.world.cell_of(cell));
                }
            }
            net::InvAction::Drop { slot, all } => {
                if let (Some(b), Some(last)) = (&c.body, &c.last) {
                    self.realm.drops.toss(world, b, Vec3::from(last.heading), &mut c.inv, slot as usize, all);
                }
            }
            net::InvAction::Swap { a, b } => {
                c.inv.swap(a as usize, b as usize);
            }
            net::InvAction::MoveOrSwap { from, to } => {
                c.inv.move_or_swap(from as usize, to as usize);
            }
            net::InvAction::Split { from, to } => {
                c.inv.split(from as usize, to as usize);
            }
            net::InvAction::Craft { recipe } => {
                if let Some(r) = craft::RECIPES.get(recipe as usize) {
                    if r.station == Some(world::STEEPER) {
                        if let Some(body) = &c.body {
                            c.needs.steep.start(recipe as usize, &c.inv, world, body);
                        }
                        return;
                    }
                    let pos = c.body.as_ref().map(|b| (b.tile, b.y));
                    let check = |st| pos.is_some_and(|(t, y)| craft::has_station_near(world, t, y, st));
                    match c.inv.craft_with(r, check) {
                        Ok(()) => if let Some(body) = &c.body { self.realm.motes.craft(world,body,r); },
                        Err(craft::CraftError::MissingMaterials) => {}
                        Err(err) => notice = Some(err.notice()),
                    }
                }
            }
        }
        if let Some(text) = notice {
            c.conn.send(&Msg::Notice { text });
        }
        c.sync_inventory();
        if let Some(bell) = rung_bell {
            self.ring_court_bell(bell);
        }
        if beacon_updated {
            self.broadcast_beacons();
        }
    }

    fn host_hit_entity(&mut self, id: u16, mid: u32, slot: usize, from: Vec3) {
        if !from.is_finite() {
            return;
        }
        let hit = {
            let Role::Host(h) = &mut self.role else { return };
            let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
            c.guest_swing(slot, from)
        };
        if mid == crate::game::boss::KEEPER_ID {
            self.guest_hit_keeper(id, hit, slot);
            return;
        }
        if let (Some(blow), Some(i)) = (hit, self.realm.mobs.index_of(mid)) {
            if self.realm.mobs.strike(self.realm.world.spec(), i, &blow){self.note_hit(i,id);}
            if self.smoke {
                self.net_log(format!("guest hit mob {mid} for {}: health {:.0}", blow.damage, self.realm.mobs.list[i].state.health.max(0.0)));
            }
            let Role::Host(h) = &mut self.role else { return };
            if let Some(c) = h.clients.iter_mut().find(|c| c.id == id) {
                if !self.creative { c.wear_tool(slot, 1); }
                c.sync_inventory();
            }
        }
    }

    fn host_hit_player(&mut self, id: u16, target: u16, slot: usize, from: Vec3) {
        if !self.pvp || !from.is_finite() {
            return;
        }
        let blow = {
            let Role::Host(h) = &mut self.role else { return };
            let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
            let Some(blow) = c.guest_swing(slot, from) else { return };
            if !self.creative { c.wear_tool(slot, 1); }
            c.sync_inventory();
            blow
        };
        if target == 0 {
            self.strike(blow);
        } else {
            self.hurt_guest(target, blow);
        }
    }

    /// A guest generated `region` with cells hashing to `hash`. Answer now
    /// if the region is loaded here; otherwise once it loads.
    fn host_region_check(&mut self, id: u16, region: u32, hash: u64) {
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

    fn host_check_notice(&mut self, text: &str) {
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
        let (here, realm) = (self.here(), self.realm.id);
        let Role::Host(h) = &mut self.role else { return };
        let mut players = Vec::new();
        if here {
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
            if self.sim_steps.is_multiple_of(30) && let Some(body)=&c.body && !self.realm.courts.records.is_empty(){
                c.conn.send(&Msg::Courts(self.realm.courts.encode(Some((&c.name.to_lowercase(),body,&self.realm.world)))));
            }
            c.conn.send(&snap);
            c.conn.flush();
        }
    }

    /// Validate and apply one guest block break or placement against the
    /// guest's authoritative slot inventory, then sync inventory back.
    fn host_set_cell(&mut self, id: u16, cell: world::Cell, expect: world::Voxel, block: world::Voxel, slot: usize) {
        if !self.realm.world.is_cell(cell) {
            return;
        }
        let (t, k) = self.realm.world.cell_of(cell);
        let cur = self.realm.world.voxel(t, k);
        let (cb, eb, bb) = (cur.block(), expect.block(), block.block());
        // fluid may have flowed in or out since the guest looked
        let same = cur == expect || (world::is_fluid(cb) && world::is_fluid(eb)) || (cb == world::AIR && world::is_fluid(eb));
        let mut apply = false;
        let guarded = !self.creative && bb == world::AIR && self.keep_guarded((t, k));
        {
            let Role::Host(h) = &mut self.role else { return };
            let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
            // the guest's own reach is 6 blocks; allow for movement since its last pose
            let near = c.body.as_ref().is_some_and(|b| self.realm.world.spec().blocks_between(b.dir, self.realm.world.grid.center(t)) < GUEST_EDIT_REACH);
            if same && near && !guarded && (self.creative || cb.def().breakable()) {
                if bb == world::AIR {
                    if cb != world::AIR {
                        let held = if slot < craft::HOTBAR_SLOTS { c.inv.hotbar_item(slot) } else { craft::NOTHING };
                        apply = true;
                        self.realm.courts.broken(&self.realm.world,(t,k),cb,&c.name.to_lowercase());
                        let roll = crate::noise::hash01(t as i64, k as i64, self.sim_steps as i64, self.realm.world.seed ^ 0x5EED);
                        if !self.creative && let Some(item) = craft::block_drop_rolled(cb, held, roll) {
                            self.realm.motes.mine(&self.realm.world,(t,k),cb);
                            let miner = c.body.as_ref().map_or(self.realm.world.grid.center(t), |b| b.dir);
                            for _ in 0..=c.inv.extra_ore(slot,cb) { self.realm.drops.mined(&self.realm.world, (t, k), item, miner); }
                            for _ in 1..world::drop_count(cb, cur.state()) {
                                self.realm.drops.mined(&self.realm.world, (t, k), item, miner);
                            }
                            self.realm.drops.bonus(&self.realm.world,(t,k),roll,miner);
                        }
                        if !self.creative { c.wear_tool(slot, 1); }
                    }
                } else if slot < craft::HOTBAR_SLOTS
                    && {
                        let held = c.inv.hotbar_item(slot).def();
                        let fresh = (cb == world::AIR || world::is_fluid(cb) || (cb == bb && bb.def().shape == world::Shape::Half && cur.state() < 2 && block.state() == 2))
                            && self.realm.world.can_place(t, k, block)
                            && held.places == Some(bb);
                        let joined = held.places.and_then(|p| world::candle_added(cur, p)) == Some(block);
                        (fresh || joined) && (self.creative || !held.creative_only)
                    }
                    && (self.creative || c.inv.take_from_slot(slot, 1).is_some())
                {
                    apply = true;
                }
            }
            c.sync_inventory();
        }
        if apply {
            if cur != block {
                self.realm.world.set_edit(t, k, block);
                self.flush_detached();
                self.on_beacon_block_changed((t, k), cb, bb);
                if world::rail::is_rail(bb) {
                    world::rail::join_neighbors(&mut self.realm.world, t, k);
                }
            }
            if bb == world::AIR {
                self.guest_broke((t, k), cur);
            }
        } else if let Some(d) = &mut self.realm.world.net_dirty {
            // tell the guest what is really there
            d.push(cell);
        }
    }

    /// Tell every guest the host is leaving, and send it before returning.
    pub fn host_shutdown(&mut self) {
        if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                c.conn.send(&Msg::Refuse { reason: "The host closed the game.".into() });
            }
            let t = Instant::now();
            for c in &mut h.clients {
                c.conn.flush_blocking(Duration::from_millis(300).saturating_sub(t.elapsed()));
                c.conn.close();
            }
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
