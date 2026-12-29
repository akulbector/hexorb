use super::*;

pub enum JoinPoll {
    Waiting(String),
    Failed(String),
    Ready,
}

/// A join in progress: connecting, then waiting for the host's world.
pub struct Joining {
    rx: Option<std::sync::mpsc::Receiver<Result<(std::net::TcpStream, SocketAddr), String>>>,
    pub conn: Option<Conn>,
    pub welcome: Option<Box<Welcome>>,
    pub early: Vec<Msg>,
    pub started: Instant,
    pub addr: String,
    pub name: String,
    grid_hash: u64,
    done: bool,
}

impl Joining {
    pub fn start(addr: &str, name: &str, grid_hash: u64) -> Joining {
        Joining {
            rx: Some(net::connect_async(addr.to_string())),
            conn: None,
            welcome: None,
            early: Vec::new(),
            started: Instant::now(),
            addr: addr.to_string(),
            name: clean_name(name),
            grid_hash,
            done: false,
        }
    }

    pub fn poll(&mut self) -> JoinPoll {
        if self.done {
            return JoinPoll::Ready;
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok((stream, _))) => {
                    self.rx = None;
                    match Conn::new(stream) {
                        Ok(mut c) => {
                            c.send(&Msg::Hello { protocol: net::PROTOCOL, version: net::GAME_VERSION.into(), name: self.name.clone(), grid_hash: self.grid_hash });
                            c.flush();
                            self.conn = Some(c);
                        }
                        Err(e) => return JoinPoll::Failed(e.to_string()),
                    }
                }
                Ok(Err(e)) => return JoinPoll::Failed(e),
                Err(std::sync::mpsc::TryRecvError::Empty) => return JoinPoll::Waiting("Connecting".into()),
                Err(_) => return JoinPoll::Failed("connect failed".into()),
            }
        }
        let Some(c) = &mut self.conn else { return JoinPoll::Failed("no connection".into()) };
        let mut msgs = Vec::new();
        c.recv(&mut msgs);
        c.flush();
        for m in msgs {
            match m {
                Msg::Refuse { reason } => return JoinPoll::Failed(format!("The host refused: {reason}")),
                Msg::Welcome(w) => self.welcome = Some(w),
                Msg::InitDone => {
                    if self.welcome.is_none() {
                        return JoinPoll::Failed("the host sent no welcome".into());
                    }
                    self.done = true;
                }
                m if self.welcome.is_some() => self.early.push(m),
                _ => {}
            }
        }
        if self.done {
            return JoinPoll::Ready;
        }
        if let Some(e) = &c.error {
            return JoinPoll::Failed(format!("The connection to {} failed while joining: {e}", self.addr));
        }
        if self.started.elapsed() > Duration::from_secs(30) {
            return JoinPoll::Failed(format!("{} did not answer like a Hexorb host within 30 s", self.addr));
        }
        if self.welcome.is_some() {
            JoinPoll::Waiting("Loading world".into())
        } else {
            JoinPoll::Waiting("Waiting".into())
        }
    }
}

impl Game {
    pub fn guest_leave(&mut self) {
        if let Role::Guest(g) = &mut self.role
            && g.lost.is_none()
        {
            g.conn.send(&Msg::Bye);
            g.conn.flush_blocking(Duration::from_millis(300));
            g.conn.close();
        }
    }

    /// Build a guest game from a finished join. `world` must be freshly
    /// generated (no edits) from the host's seed and size, with the regions
    /// around `welcome_dir` loaded.
    pub fn new_guest(world: World, j: Joining, opts: crate::game::GameOpts) -> Game {
        let Joining { conn, welcome, early, started, name, .. } = j;
        let conn = conn.expect("joined");
        let wl = welcome.expect("joined");
        let mut game = Game::new(world, opts);
        game.name = name;
        // where to stand
        let s = wl.spawn;
        let sdir = Vec3::new(s[0], s[1], s[2]).normalize_or(Vec3::Y);
        game.spawn = (sdir, s[3]);
        game.player = crate::player::Player::new(&game.realm.world, sdir, s[3]);
        if let Some(st) = &wl.saved {
            game.apply_save_state(st, false);
        }
        game.player.health = game.player.health.clamp(1.0, MAX_HEALTH);
        // a guest that joins standing in a lit well stays until it steps
        // out of the light and back in
        game.well_lock = true;
        game.time = wl.time;
        game.pvp = wl.pvp;
        game.creative = wl.creative;
        let mut players = HashMap::new();
        for (id, n) in &wl.players {
            if *id != wl.id {
                players.insert(*id, RemotePlayer { name: n.clone(), track: Track::default(), view: RemoteView::new(*id, n), visible: false });
            }
        }
        game.role = Role::Guest(Box::new(GuestNet {
            conn,
            id: wl.id,
            host_name: wl.host_name.clone(),
            sleepers: (0, 1),
            clock: Clock::default(),
            players,
            mobs: HashMap::new(),
            mob_ids: Vec::new(),
            mob_seen: std::collections::HashSet::new(),
            carts: HashMap::new(),
            cart_ids: Vec::new(),
            cart_seen: std::collections::HashSet::new(),
            world_check: String::new(),
            checks_wanted: 0,
            checks_at_join: 0,
            join_started: started,
            join_ms: None,
            in_world_at: None,
            lost: None,
            start: Instant::now(),
            regions_differed: 0,
        }));
        if let Some(realm) = crate::defs::realms::RealmId::known(wl.realm).filter(|r| *r != game.realm.id) {
            let (dir, y) = (game.player.body.dir, game.player.body.y);
            game.enter_realm(realm, dir, y);
            game.load_land_round_player();
        }
        // ask the host about every region held; it sends each one's edits
        game.guest_check_held_regions();
        if let Role::Guest(g) = &mut game.role {
            g.checks_at_join = g.checks_wanted;
            g.world_check = format!("World check: waiting for {} regions", g.checks_wanted);
            g.conn.flush();
        }
        for m in early {
            game.guest_handle(m);
        }
        game.realm.world.changed.clear();
        game.check_guest_ready();
        game
    }

    fn check_guest_ready(&mut self) {
        if let Role::Guest(g) = &mut self.role
            && g.checks_wanted == 0
            && g.in_world_at.is_none()
        {
            g.world_check = match g.regions_differed {
                0 => format!("World check: all {} regions match the host", g.checks_at_join),
                n => format!("World check: {n} of {} regions differed and were copied from the host", g.checks_at_join),
            };
            println!("{}", g.world_check);
            g.in_world_at = Some(Instant::now());
            g.join_ms = Some(g.join_started.elapsed().as_secs_f64() * 1000.0);
        }
    }

    pub(super) fn guest_poll(&mut self) {
        let Role::Guest(g) = &mut self.role else { return };
        if g.lost.is_some() {
            return;
        }
        let mut msgs = Vec::new();
        g.conn.recv(&mut msgs);
        for m in msgs {
            self.guest_handle(m);
        }
        let Role::Guest(g) = &mut self.role else { return };
        if g.lost.is_none()
            && let Some(e) = &g.conn.error
        {
            g.lost = Some(format!("Lost the connection to the host: {e}."));
        }
        if let Some(l) = g.lost.clone() {
            self.net_log(l);
        }
    }

    fn guest_handle(&mut self, m: Msg) {
        match m {
            Msg::Cells { cells } => {
                for (i, b) in cells {
                    if self.realm.world.set_synced(i, b) && b.block() == world::CHIME {
                        self.hear_chime(i, b.state() & 7);
                    }
                }
            }
            Msg::RegionData { region, cells } => self.guest_region_data(region, &cells),
            Msg::RegionDone { .. } => {
                if let Role::Guest(g) = &mut self.role {
                    g.checks_wanted = g.checks_wanted.saturating_sub(1);
                }
                self.check_guest_ready();
            }
            Msg::BedReply { cell, result } => self.bed_reply(cell, result),
            Msg::Mode(creative) => self.apply_mode(creative),
            Msg::Rules(bits) => self.set_rules(bits),
            Msg::Stats(v) => { self.stats.rows.insert(String::new(),v); }
            Msg::Burst(pos,code) => self.launch(pos.into(),code),
            Msg::Snapshot { host_t, time, players, entities } => self.guest_snapshot(host_t, time, &players, &entities),
            Msg::PlayerJoined { id, name } => {
                if let Role::Guest(g) = &mut self.role {
                    let rp = g.players.entry(id).or_insert_with(|| RemotePlayer { name: name.clone(), track: Track::default(), view: RemoteView::new(id, &name), visible: false });
                    rp.name = name.clone();
                    rp.view.name = name.clone();
                }
                self.chat.push(format!("{name} joined"));
            }
            Msg::PlayerLeft { id, .. } => {
                let who = match &mut self.role {
                    Role::Guest(g) => g.players.remove(&id).map(|p| p.name),
                    _ => None,
                };
                self.remotes.retain(|r| r.id != id);
                if let Some(n) = who {
                    self.chat.push(format!("{n} left"));
                }
            }
            Msg::Inventory { slots } => {
                self.inv.set_slots(*slots);
                self.reconcile_grid();
            }
            Msg::Hurt { damage, from, knockback } => {
                if damage.is_finite() && knockback.is_finite() {
                    let push = from.map(Vec3::from).filter(|v| v.is_finite()).map(|v| (v, knockback));
                    self.hurt(damage, push);
                }
            }
            Msg::EntitySound { kind, pos, cry } => {
                if let (Some(kind), Some(cry)) = (Kind::from_net_kind(kind), mobs::Cry::from_u8(cry)) {
                    self.hear_mob(kind, Vec3::from(pos), cry);
                }
            }
            Msg::Roster(rows) => self.chat.roster = Some(rows),
            Msg::Sign(cell, line) => self.realm.world.set_sign(cell, line),
            Msg::Chat(line) => self.chat.push(line),
            Msg::Notice { text } => self.say(text),
            Msg::Ending => self.ending = Some(0.0),
            Msg::Goals { bits } => {
                let initial = match &self.role {
                    Role::Guest(g) => g.in_world_at.is_none(),
                    _ => false,
                };
                self.apply_guest_goals(bits, initial);
            }
            Msg::Beacons(bytes) => self.apply_guest_beacons(&bytes),
            Msg::Guide { steps, hints, pages, unread, flags } => self.apply_guest_guide(crate::game::tutorial::Record::from_message(steps, hints, pages, unread, flags)),
            Msg::Pedlar(bytes) => {
                let _ = self.realm.pedlar.read_stall(&mut crate::net::R::new(&bytes));
            }
            Msg::Courts(bytes)=>{let _=self.realm.courts.decode(&self.realm.world,&bytes);}
            Msg::KnownCourts { courts } => {
                self.known_courts = courts.into_iter().filter(|&t| self.realm.world.grid.is_tile(t)).collect();
            }
            Msg::MapData { data } => {
                if let Ok(chart) = crate::world::maps::Chart::read(&mut crate::net::R::new(&data)) {
                    let _ = self.in_realm(crate::defs::realms::RealmId::SURFACE, |g| {
                        g.realm.world.maps.insert(chart);
                    });
                }
            }
            Msg::MapPatch { id, pixels } => {
                let _ = self.in_realm(crate::defs::realms::RealmId::SURFACE, |g| {
                    if let Some(chart) = g.realm.world.maps.get_mut(id) {
                        for (idx, col) in pixels {
                            chart.set_pixel(idx as usize, col);
                        }
                    }
                });
            }
            Msg::Weather { wet, target, storm, storm_target, drift, forced, forced_storm } => {
                self.realm.weather.apply_net(world::weather::NetWeather {
                    wet,
                    target,
                    storm,
                    storm_target,
                    drift,
                    forced,
                    forced_storm,
                });
            }
            Msg::Lightning { pos, top, rod } => {
                self.receive_lightning(Vec3::from(pos), Vec3::from(top), rod);
            }
            Msg::Moved { realm, dir, y } => self.guest_moved(realm, dir, y),
            Msg::StoreContents { cell, slots } => if !self.guest_shown(cell, &slots) { self.guest_store_contents(cell, slots) },
            Msg::Refuse { reason } => {
                if let Role::Guest(g) = &mut self.role {
                    g.lost = Some(reason);
                    g.conn.close();
                }
            }
            _ => {}
        }
    }

    /// The host generated region `r` differently: take its cells.
    fn guest_region_data(&mut self, r: u32, cells: &[world::Voxel]) {
        let per = host_sync::region_cell_count(&self.realm.world);
        if cells.len() as world::Cell != per || self.realm.world.region(r as usize).is_none() {
            return;
        }
        let start = r as world::Cell * per;
        for (i, &v) in (start..).zip(cells) {
            self.realm.world.set_synced(i, v);
        }
        if let Role::Guest(g) = &mut self.role {
            g.regions_differed += 1;
        }
    }

    /// This guest loaded region `r` while playing: ask the host about it.
    pub(in crate::game) fn guest_region_loaded(&mut self, r: usize, gen_hash: u64) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RegionCheck { region: r as u32, hash: gen_hash });
            g.checks_wanted += 1;
        }
    }

    /// This guest dropped region `r`: the host stops sending its changes.
    pub(in crate::game) fn guest_region_dropped(&mut self, r: usize) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::RegionGone { region: r as u32 });
        }
    }

    fn guest_snapshot(&mut self, host_t: f32, time: f32, players: &[NetPlayer], entities: &[crate::net::NetEntity]) {
        let now = self.net_clock();
        let Role::Guest(g) = &mut self.role else { return };
        g.sleepers = (players.iter().filter(|p| flag_set(p.flags, SLEEP_BIT)).count(), players.len());
        g.clock.observe(host_t as f64, now);
        let t = host_t as f64;
        for rp in g.players.values_mut() {
            rp.visible = false;
        }
        for p in players {
            if p.id == g.id {
                self.needs.vitals=p.vitals;
                continue;
            }
            let rp = g.players.entry(p.id).or_insert_with(|| RemotePlayer { name: format!("Player {}", p.id), track: Track::default(), view: RemoteView::new(p.id, ""), visible: false });
            if rp.view.name.is_empty() {
                rp.view.name = rp.name.clone();
            }
            rp.visible = true;
            rp.track.push(t, Pose::of_player(p));
        }
        for rp in g.players.values_mut() {
            if !rp.visible {
                rp.track.clear();
            }
        }
        self.realm.motes.receive(entities);
        self.realm.drops.list = entities.iter().filter_map(|e| read_drop(&self.realm.world, e)).collect();
        self.realm.shots.list = entities.iter().filter_map(|e| crate::game::shots::read_shot(self.realm.world.spec(), e)).collect();
        self.realm.rafts.list = entities.iter().filter_map(|e| crate::game::raft::read_raft(&self.realm.world, e)).collect();
        g.cart_ids.clear();
        g.cart_seen.clear();
        for e in entities {
            let Some(pose) = crate::game::cart::read_cart_pose(e) else { continue };
            g.cart_ids.push(e.id);
            g.cart_seen.insert(e.id);
            g.carts.entry(e.id).or_default().push(t, pose);
        }
        g.carts.retain(|id, _| g.cart_seen.contains(id));
        g.mob_ids.clear();
        g.mob_seen.clear();
        for e in entities {
            let Some((kind, pose)) = mob_pose(e, false) else { continue };
            g.mob_ids.push(e.id);
            g.mob_seen.insert(e.id);
            let mt = g.mobs.entry(e.id).or_insert_with(|| MobTrack { kind, track: Track::default(), tile: planet::NONE });
            mt.track.push(t, pose);
        }
        g.mobs.retain(|id, _| g.mob_seen.contains(id));
        self.receive_keeper(entities);
        self.receive_quake(entities);
        // the host's time of day; small corrections only, so the sky does not jump
        if time.is_finite() {
            let d = time - self.time;
            self.time += if d.abs() > 5.0 { d } else { d * 0.2 };
        }
    }

    pub fn lost_reason(&self) -> Option<&str> {
        match &self.role {
            Role::Guest(g) => g.lost.as_deref(),
            _ => None,
        }
    }
}
