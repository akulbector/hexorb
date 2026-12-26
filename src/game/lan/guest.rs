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
                Err(std::sync::mpsc::TryRecvError::Empty) => return JoinPoll::Waiting(format!("Connecting to {} ...", self.addr)),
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
            JoinPoll::Waiting(format!("Receiving the world from {} ...", self.addr))
        } else {
            JoinPoll::Waiting(format!("Waiting for {} to answer ...", self.addr))
        }
    }

    pub fn seed(&self) -> Option<u64> {
        self.welcome.as_ref().map(|w| w.seed)
    }
}

impl Game {
    pub fn guest_leave(&mut self) {
        if let Role::Guest(g) = &mut self.role {
            if g.lost.is_none() {
                g.conn.send(&Msg::Bye);
                g.conn.flush_blocking(Duration::from_millis(300));
                g.conn.close();
            }
        }
    }

    /// Build a guest game from a finished join. `world` must be freshly
    /// generated (no edits) with the host's seed.
    pub fn new_guest(world: World, j: Joining, opts: crate::game::GameOpts) -> Game {
        let Joining { conn, welcome, early, started, name, .. } = j;
        let mut conn = conn.expect("joined");
        let wl = welcome.expect("joined");
        // compare the freshly generated world with the host's, chunk by chunk
        let mine = world.chunk_hashes(crate::game::THREADS);
        let grid_hash = world.grid_hash();
        let mut game = Game::new(world, opts);
        game.grid_hash = grid_hash;
        game.name = name;
        let wanted: Vec<u32> = if mine.len() == wl.gen_hashes.len() {
            mine.iter().zip(&wl.gen_hashes).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i as u32).collect()
        } else {
            (0..mine.len() as u32).collect()
        };
        let world_check = if wanted.is_empty() {
            format!("World check: all {} chunks match the host", mine.len())
        } else {
            format!("World check: {} of {} chunks differ from the host; copying them from the host", wanted.len(), mine.len())
        };
        println!("{world_check}");
        if !wanted.is_empty() {
            conn.send(&Msg::RequestChunks { ids: wanted.clone() });
            conn.flush();
        }
        // where to stand
        let s = wl.spawn;
        let sdir = Vec3::new(s[0], s[1], s[2]).normalize_or(Vec3::Y);
        game.spawn = (sdir, s[3]);
        game.player = crate::player::Player::new(&game.world, sdir, s[3]);
        if let Some(st) = &wl.saved {
            game.apply_save_state(st, false);
        }
        game.player.health = game.player.health.clamp(1.0, MAX_HEALTH);
        game.time = wl.time;
        game.pvp = wl.pvp;
        let mut players = HashMap::new();
        for (id, n) in &wl.players {
            if *id != wl.id {
                players.insert(*id, RemotePlayer { name: n.clone(), track: Track::default(), view: RemoteView::new(*id, n) });
            }
        }
        let chunks_wanted = wanted.len();
        game.mismatch_note = if wanted.is_empty() { None } else { Some(world_check.clone()) };
        game.role = Role::Guest(Box::new(GuestNet {
            conn,
            id: wl.id,
            host_name: wl.host_name.clone(),
            clock: Clock::default(),
            players,
            mobs: HashMap::new(),
            mob_ids: Vec::new(),
            world_check,
            chunks_wanted,
            join_started: started,
            join_ms: None,
            in_world_at: None,
            lost: None,
            start: Instant::now(),
            last_inv: (Vec::new(), [craft::NOTHING; 9]),
            mismatched_chunks: chunks_wanted,
        }));
        for m in early {
            game.guest_handle(m);
        }
        game.world.changed.clear();
        game.check_guest_ready();
        game.message = (format!("Joined {}'s world. Click to play. Press C to craft.", wl.host_name), 5.0);
        game
    }

    fn check_guest_ready(&mut self) {
        if let Role::Guest(g) = &mut self.role {
            if g.chunks_wanted == 0 && g.in_world_at.is_none() {
                g.in_world_at = Some(Instant::now());
                g.join_ms = Some(g.join_started.elapsed().as_secs_f64() * 1000.0);
            }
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
        if g.lost.is_none() {
            if let Some(e) = &g.conn.error {
                g.lost = Some(format!("Lost the connection to the host: {e}."));
            }
        }
        if let Some(l) = g.lost.clone() {
            self.net_log(l);
        }
    }

    fn guest_handle(&mut self, m: Msg) {
        let now = self.net_clock();
        match m {
            Msg::Blocks { cells } => {
                for (i, b) in cells {
                    self.world.set_synced(i, b);
                }
            }
            Msg::ChunkData { id, data } => {
                let n = self.world.chunk_cells(id as usize).count();
                if let Some(cells) = net::rle_decode(&data, n) {
                    if cells.len() == n {
                        let idx: Vec<usize> = self.world.chunk_cells(id as usize).collect();
                        for (i, b) in idx.into_iter().zip(cells) {
                            self.world.set_synced(i as u32, world::voxel_from_legacy(b));
                        }
                    }
                }
                if let Role::Guest(g) = &mut self.role {
                    g.chunks_wanted = g.chunks_wanted.saturating_sub(1);
                    if g.chunks_wanted == 0 {
                        g.world_check = format!("World check: {} chunks differed and were copied from the host", g.mismatched_chunks);
                    }
                }
                self.check_guest_ready();
            }
            Msg::Snapshot { host_t, time, players, mobs } => {
                let Role::Guest(g) = &mut self.role else { return };
                g.clock.observe(host_t as f64, now);
                let t = host_t as f64;
                for p in &players {
                    if p.id == g.id {
                        continue;
                    }
                    let rp = g.players.entry(p.id).or_insert_with(|| RemotePlayer { name: format!("Player {}", p.id), track: Track::default(), view: RemoteView::new(p.id, "") });
                    if rp.view.name.is_empty() {
                        rp.view.name = rp.name.clone();
                    }
                    rp.track.push(t, Pose::of_player(p));
                }
                g.mob_ids.clear();
                for m in &mobs {
                    g.mob_ids.push(m.id);
                    let kind = if m.kind == 1 { Kind::Gloomstalker } else { Kind::Mossback };
                    let mt = g.mobs.entry(m.id).or_insert_with(|| MobTrack { kind, track: Track::default(), tile: planet::NONE });
                    mt.track.push(t, Pose { pos: Vec3::from(m.pos), heading: Vec3::from(m.heading), pitch: 0.0, health: m.health, hurt: m.hurt, speed: m.speed, flags: 0 });
                }
                let ids = g.mob_ids.clone();
                g.mobs.retain(|id, _| ids.contains(id));
                // the host's time of day; small corrections only, so the sky does not jump
                let d = time - self.time;
                self.time += if d.abs() > 5.0 { d } else { d * 0.2 };
            }
            Msg::PlayerJoined { id, name } => {
                if let Role::Guest(g) = &mut self.role {
                    let rp = g.players.entry(id).or_insert_with(|| RemotePlayer { name: name.clone(), track: Track::default(), view: RemoteView::new(id, &name) });
                    rp.name = name.clone();
                    rp.view.name = name.clone();
                }
                self.say(format!("{name} joined"));
            }
            Msg::PlayerLeft { id, reason } => {
                let mut who = None;
                if let Role::Guest(g) = &mut self.role {
                    who = g.players.remove(&id).map(|p| p.name);
                }
                self.remotes.retain(|r| r.id != id);
                if let Some(n) = who {
                    self.say(format!("{n} left ({reason})"));
                }
            }
            Msg::Hurt { damage, from } => self.damage(damage, from.map(Vec3::from)),
            Msg::MobSound { kind, pos } => {
                let d = (Vec3::from(pos) - self.player.eye_world()).length();
                let g = (1.0 - d / 30.0).max(0.0);
                if g > 0.0 {
                    self.audio.play(if kind == 1 { crate::sound::Sfx::StalkerGrowl(g) } else { crate::sound::Sfx::MossbackCall(g) });
                }
            }
            Msg::Notice { text } => self.say(text),
            Msg::Refuse { reason } => {
                if let Role::Guest(g) = &mut self.role {
                    g.lost = Some(reason);
                    g.conn.close();
                }
            }
            Msg::InitDone | Msg::Welcome(_) => {}
            _ => {}
        }
    }

    pub fn lost_reason(&self) -> Option<&str> {
        match &self.role {
            Role::Guest(g) => g.lost.as_deref(),
            _ => None,
        }
    }
}
