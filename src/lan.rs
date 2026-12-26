//! LAN play on top of `net`: what the host and the guests do with messages.
//!
//! The host owns the world: blocks, fluid flow, mobs and the time of day.
//! Each player owns their own position, health and inventory and tells the
//! host about them. Guests change blocks locally at once and send the change
//! to the host, which checks it, applies it and sends the result to everyone
//! (a refused change is corrected the same way).
//!
//! The game simulates at a fixed 60 steps per second. Every third step
//! (20 Hz) the host sends a snapshot of players, mobs and time, plus every
//! block that changed, and each guest sends its own player state.

use crate::craft;
use crate::mobs::{self, Kind, Mob};
use crate::net::{self, Conn, Msg, NetMob, NetPlayer, Welcome};
use crate::planet;
use crate::player::{Body, PLAYER_HALF_W, PLAYER_HEIGHT};
use crate::world::{self, SaveState, World};
use crate::{Game, MAX_HEALTH};
use glam::Vec3;
use std::collections::{HashMap, VecDeque};
use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

/// Remote entities are drawn this far in the past so there are always two
/// snapshots to blend between.
const RENDER_DELAY: f64 = 0.1;
/// Steps between network sends (60 / 3 = 20 Hz).
pub const SEND_EVERY: u64 = 3;

// ------------------------------------------------------------ smoothing

/// Maps a remote clock to ours. Keeps the smallest observed offset (the
/// least delayed packet), creeping up slowly so it follows clock drift.
#[derive(Default)]
pub struct Clock {
    offset: Option<f64>,
}

impl Clock {
    pub fn observe(&mut self, remote_t: f64, now: f64) {
        let off = now - remote_t;
        self.offset = Some(match self.offset {
            None => off,
            Some(o) if off < o => off,
            Some(o) => o + (off - o).min(0.002),
        });
    }
    pub fn remote_now(&self, now: f64) -> Option<f64> {
        self.offset.map(|o| now - o)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pos: Vec3,
    pub heading: Vec3,
    pub pitch: f32,
    pub health: f32,
    pub hurt: f32,
    pub speed: f32,
    pub flags: u8,
}

impl Pose {
    fn lerp(&self, b: &Pose, f: f32) -> Pose {
        Pose {
            pos: self.pos.lerp(b.pos, f),
            heading: self.heading.lerp(b.heading, f).normalize_or(b.heading),
            pitch: self.pitch + (b.pitch - self.pitch) * f,
            health: b.health,
            hurt: self.hurt + (b.hurt - self.hurt) * f,
            speed: self.speed + (b.speed - self.speed) * f,
            flags: b.flags,
        }
    }
    fn of_player(p: &NetPlayer) -> Pose {
        Pose { pos: Vec3::from(p.pos), heading: Vec3::from(p.heading), pitch: p.pitch, health: p.health, hurt: if p.flags & 4 != 0 { 0.3 } else { 0.0 }, speed: 0.0, flags: p.flags }
    }
}

/// Recent timed poses of one remote entity.
#[derive(Default)]
pub struct Track {
    buf: VecDeque<(f64, Pose)>,
}

impl Track {
    pub fn push(&mut self, t: f64, p: Pose) {
        if self.buf.back().is_some_and(|b| t <= b.0) {
            return;
        }
        self.buf.push_back((t, p));
        while self.buf.len() > 40 {
            self.buf.pop_front();
        }
    }
    pub fn at(&self, t: f64) -> Option<Pose> {
        let first = self.buf.front()?;
        if t <= first.0 {
            return Some(first.1);
        }
        for w in self.buf.iter().zip(self.buf.iter().skip(1)) {
            let (a, b) = w;
            if t >= a.0 && t < b.0 {
                let f = ((t - a.0) / (b.0 - a.0)) as f32;
                return Some(a.1.lerp(&b.1, f));
            }
        }
        self.buf.back().map(|b| b.1)
    }
}

/// Another player, as drawn this frame.
#[derive(Clone, Debug)]
pub struct RemoteView {
    pub id: u16,
    pub name: String,
    pub feet: Vec3,
    pub up: Vec3,
    pub y: f32,
    pub heading: Vec3,
    pub pitch: f32,
    pub walk: f32,
    pub hurt: bool,
    pub tile: u32,
    pub health: f32,
}

impl RemoteView {
    fn update(&mut self, world: &World, p: &Pose) {
        let moved = (p.pos - self.feet).length();
        if moved < 3.0 {
            self.walk += moved * 2.2;
        }
        self.feet = p.pos;
        self.up = p.pos.normalize_or(Vec3::Y);
        self.y = planet::layer_of_radius(p.pos.length());
        self.heading = p.heading;
        self.pitch = p.pitch;
        self.hurt = p.hurt > 0.05;
        self.health = p.health;
        self.tile = world.grid.locate_from(self.up, if self.tile == planet::NONE { world.grid.locate(self.up) } else { self.tile });
    }
    fn new(id: u16, name: &str) -> RemoteView {
        RemoteView { id, name: name.to_string(), feet: Vec3::ZERO, up: Vec3::Y, y: 0.0, heading: Vec3::X, pitch: 0.0, walk: 0.0, hurt: false, tile: planet::NONE, health: MAX_HEALTH }
    }
    pub fn body(&self, world: &World) -> Body {
        Body::new_at(world, self.up, self.y, PLAYER_HALF_W, PLAYER_HEIGHT, self.tile)
    }
}

// ------------------------------------------------------------ roles

pub enum Role {
    Single,
    Host(Box<HostNet>),
    Guest(Box<GuestNet>),
}

/// Respawn safety a guest reports in its player flags, in the units of
/// `Game::safe`: bit 3 = mobs ignore them, bit 4 = no stalkers spawn near them.
fn guest_safe(flags: u8) -> f32 {
    if flags & 8 != 0 {
        mobs::SAFE_TIME
    } else if flags & 16 != 0 {
        mobs::SAFE_TIME - mobs::SAFE_HIDDEN
    } else {
        0.0
    }
}

pub struct Client {
    pub id: u16,
    pub name: String,
    pub conn: Conn,
    clock: Clock,
    track: Track,
    pub view: Option<RemoteView>,
    pub body: Option<Body>,
    pub last: Option<NetPlayer>,
    pub inventory: Vec<(u8, u32)>,
    pub hotbar: [u8; 9],
    pub joined: Instant,
    /// time from the Hello to the client's first player state
    pub join_ms: Option<f64>,
}

pub struct HostNet {
    listener: TcpListener,
    pub port: u16,
    pub address: String,
    announcer: Option<net::Announcer>,
    pending: Vec<(Conn, Instant)>,
    pub clients: Vec<Client>,
    next_id: u16,
    gen_hashes: Vec<u64>,
    pub pvp: bool,
    start: Instant,
    /// where new guests appear; None means the host's spawn point
    pub spawn_override: Option<[f32; 4]>,
    pub sent_closed: u64,
    pub recv_closed: u64,
}

pub struct RemotePlayer {
    pub name: String,
    track: Track,
    pub view: RemoteView,
}

pub struct MobTrack {
    kind: Kind,
    track: Track,
    tile: u32,
}

pub struct GuestNet {
    pub conn: Conn,
    pub id: u16,
    pub host_name: String,
    clock: Clock,
    pub players: HashMap<u16, RemotePlayer>,
    mobs: HashMap<u32, MobTrack>,
    /// ids in the newest snapshot; mobs not in it are gone
    mob_ids: Vec<u32>,
    pub world_check: String,
    pub chunks_wanted: usize,
    pub join_started: Instant,
    pub join_ms: Option<f64>,
    pub in_world_at: Option<Instant>,
    pub lost: Option<String>,
    start: Instant,
    last_inv: (Vec<(u8, u32)>, [u8; 9]),
    pub mismatched_chunks: usize,
}

impl Role {
    pub fn is_guest(&self) -> bool {
        matches!(self, Role::Guest(_))
    }
}

pub fn clean_name(s: &str) -> String {
    let n: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.').take(16).collect();
    if n.is_empty() { "Player".into() } else { n }
}

pub fn default_name() -> String {
    clean_name(&std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "Player".into()))
}

fn save_of(p: &NetPlayer, inventory: &[(u8, u32)], hotbar: [u8; 9]) -> SaveState {
    SaveState { player: [p.pos[0], p.pos[1], p.pos[2], p.heading[0], p.heading[1], p.heading[2], 0.0, p.health], inventory: inventory.to_vec(), hotbar }
}

impl Game {
    pub fn net_player(&self, id: u16) -> NetPlayer {
        let p = self.player.feet_world();
        let flags = self.player.flying as u8
            | (self.player.body.in_water as u8) << 1
            | ((self.player.hurt_timer > 0.15) as u8) << 2
            | (self.safe_hidden() as u8) << 3
            | ((self.safe > 0.0) as u8) << 4;
        NetPlayer { id, pos: p.into(), heading: self.player.heading.into(), pitch: self.player.pitch, health: self.player.health, flags }
    }

    /// Start hosting on a bound listener. `beacon_targets` None sends no
    /// beacon; an empty list sends it to the LAN broadcast address and the
    /// multicast group.
    pub fn start_hosting(&mut self, listener: TcpListener, beacon_targets: Option<Vec<SocketAddr>>, pvp: bool, gen_hashes: Vec<u64>) {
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
            Some(t) => net::Announcer::new(if bind.ip().is_loopback() { bind.ip() } else { "0.0.0.0".parse().unwrap() }, t).ok(),
            None => None,
        };
        self.world.net_dirty = Some(Vec::new());
        self.role = Role::Host(Box::new(HostNet {
            listener,
            port,
            address,
            announcer,
            pending: Vec::new(),
            clients: Vec::new(),
            next_id: 1,
            gen_hashes,
            pvp,
            start: Instant::now(),
            spawn_override: None,
            sent_closed: 0,
            recv_closed: 0,
        }));
        self.pvp = pvp;
    }

    pub fn players_online(&self) -> Vec<String> {
        let mut v = vec![self.name.clone()];
        match &self.role {
            Role::Host(h) => v.extend(h.clients.iter().map(|c| c.name.clone())),
            Role::Guest(g) => {
                let mut o: Vec<(u16, String)> = g.players.iter().map(|(id, p)| (*id, p.name.clone())).collect();
                o.sort();
                v.extend(o.into_iter().map(|x| x.1));
            }
            Role::Single => {}
        }
        v
    }

    /// Change a block because this player dug or placed it.
    pub fn change_block(&mut self, t: u32, k: i32, b: world::Block) {
        if let Role::Guest(g) = &mut self.role {
            if !(0..planet::LAYERS).contains(&k) {
                return;
            }
            let i = world::cell_index(t, k) as u32;
            let old = self.world.get(t, k);
            self.world.set_synced(i, b);
            g.conn.send(&Msg::SetBlock { cell: i, expect: old, block: b });
        } else {
            self.world.set_edit(t, k, b);
        }
    }

    /// Damage a mob this player hit.
    pub fn hit_mob(&mut self, i: usize, dmg: f32) {
        let from = self.player.up();
        if let Role::Guest(g) = &mut self.role {
            let m = &mut self.mobs.list[i];
            m.hurt_flash = 0.3;
            g.conn.send(&Msg::HitMob { id: m.id, damage: dmg, from: from.into() });
        } else {
            self.mobs.hit(i, dmg, from);
        }
    }

    /// Hit another player (only when the host allows it).
    pub fn hit_player(&mut self, id: u16, dmg: f32) {
        if !self.pvp {
            return;
        }
        let from = self.player.up();
        match &mut self.role {
            Role::Guest(g) => g.conn.send(&Msg::HitPlayer { id, damage: dmg, from: from.into() }),
            Role::Host(h) => {
                if let Some(c) = h.clients.iter_mut().find(|c| c.id == id) {
                    c.conn.send(&Msg::Hurt { damage: dmg, from: Some(from.into()) });
                }
            }
            Role::Single => {}
        }
    }

    /// Bodies of the guests, for mobs to chase, their client ids, and the
    /// respawn safety each one reports (seconds, as `Game::safe`).
    pub fn guest_bodies(&self) -> (Vec<Body>, Vec<u16>, Vec<f32>) {
        let mut b = Vec::new();
        let mut ids = Vec::new();
        let mut safe = Vec::new();
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                if let Some(body) = &c.body {
                    let mut nb = Body::new_at(&self.world, body.dir, body.y, body.half_w, body.height, body.tile);
                    nb.on_ground = true;
                    b.push(nb);
                    ids.push(c.id);
                    safe.push(guest_safe(c.last.as_ref().map_or(0, |p| p.flags)));
                }
            }
        }
        (b, ids, safe)
    }

    pub fn hurt_guest(&mut self, id: u16, damage: f32, from: Vec3) {
        if let Role::Host(h) = &mut self.role {
            if let Some(c) = h.clients.iter_mut().find(|c| c.id == id) {
                if c.last.as_ref().is_some_and(|p| p.flags & 8 != 0) {
                    return;
                }
                c.conn.send(&Msg::Hurt { damage, from: Some(from.into()) });
            }
        }
    }

    pub fn broadcast_mob_sound(&mut self, kind: Kind, pos: Vec3) {
        if let Role::Host(h) = &mut self.role {
            let m = Msg::MobSound { kind: kind as u8, pos: pos.into() };
            for c in &mut h.clients {
                c.conn.send(&m);
            }
        }
    }

    /// State of every guest (online now or seen before), for saving.
    pub fn all_player_saves(&self) -> Vec<(String, SaveState)> {
        let mut m = self.saved_players.clone();
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                if let Some(p) = &c.last {
                    m.insert(c.name.to_lowercase(), (c.name.clone(), save_of(p, &c.inventory, c.hotbar)));
                }
            }
        }
        let mut v: Vec<(String, SaveState)> = m.into_values().collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Network work done once per frame, before the simulation steps.
    pub fn net_frame_begin(&mut self) {
        match &mut self.role {
            Role::Single => {}
            Role::Host(_) => self.host_poll(),
            Role::Guest(_) => self.guest_poll(),
        }
    }

    /// Network work done once per simulation step.
    pub fn net_step(&mut self) {
        self.sim_steps += 1;
        if self.sim_steps % SEND_EVERY != 0 {
            return;
        }
        let me = self.net_player(0);
        let t = self.net_clock();
        match &mut self.role {
            Role::Single => {}
            Role::Host(_) => self.host_send(),
            Role::Guest(g) => {
                if g.lost.is_none() && g.in_world_at.is_some() {
                    g.conn.send(&Msg::PlayerState { t: t as f32, p: NetPlayer { id: g.id, ..me } });
                    let inv = (self.inv.items(), self.inv.hotbar);
                    if inv != g.last_inv {
                        g.conn.send(&Msg::Inventory { items: inv.0.clone(), hotbar: inv.1 });
                        g.last_inv = inv;
                    }
                }
            }
        }
    }

    pub fn net_clock(&self) -> f64 {
        match &self.role {
            Role::Host(h) => h.start.elapsed().as_secs_f64(),
            Role::Guest(g) => g.start.elapsed().as_secs_f64(),
            Role::Single => 0.0,
        }
    }

    /// Network work done once per frame, after the steps: update what is
    /// drawn for other players and (on guests) the mobs, then send.
    pub fn net_frame_end(&mut self) {
        let now = self.net_clock();
        match &mut self.role {
            Role::Single => {}
            Role::Host(h) => {
                let mut views = Vec::new();
                for c in &mut h.clients {
                    let Some(rt) = c.clock.remote_now(now) else { continue };
                    if let Some(p) = c.track.at(rt - RENDER_DELAY) {
                        let v = c.view.get_or_insert_with(|| RemoteView::new(c.id, &c.name));
                        v.update(&self.world, &p);
                        views.push(v.clone());
                    }
                }
                self.remotes = views;
                for c in &mut h.clients {
                    c.conn.flush();
                }
                for (c, _) in &mut h.pending {
                    c.flush();
                }
            }
            Role::Guest(g) => {
                let rt = g.clock.remote_now(now);
                let mut views = Vec::new();
                for p in g.players.values_mut() {
                    if let Some(rt) = rt {
                        if let Some(pose) = p.track.at(rt - RENDER_DELAY) {
                            p.view.update(&self.world, &pose);
                            views.push(p.view.clone());
                        }
                    }
                }
                views.sort_by_key(|v| v.id);
                self.remotes = views;
                if let Some(rt) = rt {
                    let mut list: Vec<Mob> = Vec::with_capacity(g.mob_ids.len());
                    for id in &g.mob_ids {
                        let Some(mt) = g.mobs.get_mut(id) else { continue };
                        let Some(p) = mt.track.at(rt - RENDER_DELAY) else { continue };
                        let dir = p.pos.normalize_or(Vec3::Y);
                        let y = planet::layer_of_radius(p.pos.length());
                        let m = mobs::Mobs::from_net(&self.world, *id, mt.kind, dir, y, p.heading, p.health, p.hurt, p.speed, mt.tile);
                        mt.tile = m.body.tile;
                        list.push(m);
                    }
                    // keep a hit flash shown locally until the host confirms it
                    for m in &mut list {
                        if let Some(old) = self.mobs.list.iter().find(|o| o.id == m.id) {
                            m.hurt_flash = m.hurt_flash.max(old.hurt_flash - 1.0 / 60.0);
                        }
                    }
                    self.mobs.list = list;
                }
                g.conn.flush();
            }
        }
    }

    // -------------------------------------------------------- host side

    fn host_poll(&mut self) {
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

    fn host_accept(&mut self, mut c: Conn, _t: Instant, hello: Msg) {
        let Msg::Hello { protocol, version, name, grid_hash } = hello else { return };
        let refuse = |c: &mut Conn, reason: String| {
            c.send(&Msg::Refuse { reason });
            c.flush();
            c.close();
        };
        if protocol != net::PROTOCOL || version != net::GAME_VERSION {
            let r = format!(
                "Version mismatch: the host runs Hexorb {} (protocol {}), you run {} (protocol {}). Build the same version on both computers.",
                net::GAME_VERSION,
                net::PROTOCOL,
                version,
                protocol
            );
            refuse(&mut c, r);
            return;
        }
        let my_grid = self.grid_hash;
        let name = clean_name(&name);
        let Role::Host(h) = &mut self.role else { return };
        if grid_hash != my_grid {
            refuse(&mut c, "This computer builds a different planet grid than the host, so the worlds cannot match. Build the same code on both computers.".into());
            return;
        }
        let taken = name.eq_ignore_ascii_case(&self.name) || h.clients.iter().any(|o| o.name.eq_ignore_ascii_case(&name));
        if taken {
            refuse(&mut c, format!("A player named {name} is already in this game. Pick another name."));
            return;
        }
        if h.clients.len() + 1 >= net::MAX_PLAYERS {
            refuse(&mut c, format!("The game is full ({} players).", net::MAX_PLAYERS));
            return;
        }
        let id = h.next_id;
        h.next_id += 1;
        let spawn = h.spawn_override.unwrap_or([self.spawn.0.x, self.spawn.0.y, self.spawn.0.z, self.spawn.1]);
        let saved = self.saved_players.get(&name.to_lowercase()).map(|s| s.1.clone());
        let mut players = vec![(0u16, self.name.clone())];
        players.extend(h.clients.iter().map(|o| (o.id, o.name.clone())));
        c.send(&Msg::Welcome(Box::new(Welcome {
            id,
            seed: self.world.seed,
            time: self.time,
            spawn,
            saved: saved.clone(),
            gen_hashes: h.gen_hashes.clone(),
            host_name: self.name.clone(),
            pvp: h.pvp,
            players,
        })));
        // every change since the world was generated, sorted by cell
        let mut edits: Vec<(u32, u8)> = self.world.edits.iter().map(|(&i, _)| (i, self.world.blocks[i as usize])).collect();
        edits.sort_unstable_by_key(|e| e.0);
        for part in edits.chunks(100_000) {
            c.send(&Msg::Blocks { cells: part.to_vec() });
        }
        c.send(&Msg::InitDone);
        c.flush();
        for o in &mut h.clients {
            o.conn.send(&Msg::PlayerJoined { id, name: name.clone() });
        }
        let (inventory, hotbar) = saved.map(|s| (s.inventory, s.hotbar)).unwrap_or((Vec::new(), [0; 9]));
        h.clients.push(Client {
            id,
            name: name.clone(),
            conn: c,
            clock: Clock::default(),
            track: Track::default(),
            view: None,
            body: None,
            last: None,
            inventory,
            hotbar,
            joined: Instant::now(),
            join_ms: None,
        });
        self.say(format!("{name} joined"));
        self.net_log(format!("{name} joined as player {id} ({} edits sent)", edits.len()));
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
            self.saved_players.insert(c.name.to_lowercase(), (c.name.clone(), save_of(p, &c.inventory, c.hotbar)));
        }
        self.remotes.retain(|r| r.id != id);
        self.say(format!("{} left ({why})", c.name));
        self.net_log(format!("{} left: {why}", c.name));
        // keep their position and items on disk straight away
        self.save_quiet();
    }

    fn host_handle(&mut self, id: u16, m: Msg) {
        let now = self.net_clock();
        match m {
            Msg::PlayerState { t, p } => {
                let world = &self.world;
                let Role::Host(h) = &mut self.role else { return };
                let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
                if c.join_ms.is_none() {
                    c.join_ms = Some(c.joined.elapsed().as_secs_f64() * 1000.0);
                }
                c.clock.observe(t as f64, now);
                c.track.push(t as f64, Pose::of_player(&p));
                let pos = Vec3::from(p.pos);
                if pos.is_finite() && pos.length() > 1.0 {
                    let dir = pos.normalize();
                    let y = planet::layer_of_radius(pos.length());
                    let hint = c.body.as_ref().map(|b| b.tile).unwrap_or(planet::NONE);
                    c.body = Some(Body::new_at(world, dir, y, PLAYER_HALF_W, PLAYER_HEIGHT, hint));
                }
                c.last = Some(NetPlayer { id, ..p });
            }
            Msg::Inventory { items, hotbar } => {
                let Role::Host(h) = &mut self.role else { return };
                if let Some(c) = h.clients.iter_mut().find(|c| c.id == id) {
                    c.inventory = items;
                    c.hotbar = hotbar;
                }
            }
            Msg::SetBlock { cell, expect, block } => {
                if cell as usize >= self.world.blocks.len() {
                    return;
                }
                let t = cell / planet::LAYERS as u32;
                let k = (cell % planet::LAYERS as u32) as i32;
                let cur = self.world.get(t, k);
                let same = cur == expect || (world::is_fluid(cur) && world::is_fluid(expect)) || (cur == world::AIR && world::is_fluid(expect));
                let legal = cur != world::BEDROCK && (block == world::AIR || craft::is_block_item(block));
                if same && legal {
                    if cur != block {
                        self.world.set_edit(t, k, block);
                    }
                } else if let Some(d) = &mut self.world.net_dirty {
                    // tell the guest what is really there
                    d.push(cell);
                }
            }
            Msg::HitMob { id: mid, damage, from } => {
                if let Some(i) = self.mobs.index_of(mid) {
                    self.mobs.hit(i, damage.clamp(0.0, 10.0), Vec3::from(from));
                    if self.smoke {
                        self.net_log(format!("guest hit mob {mid} for {damage}: health {:.0}", self.mobs.list[i].health.max(0.0)));
                    }
                }
            }
            Msg::HitPlayer { id: target, damage, from } => {
                if !self.pvp {
                    return;
                }
                let damage = damage.clamp(0.0, 10.0);
                if target == 0 {
                    self.damage(damage, Some(Vec3::from(from)));
                } else {
                    self.hurt_guest(target, damage, Vec3::from(from));
                }
            }
            Msg::RequestChunks { ids } => {
                let count = crate::mesh::chunk_count(&self.world);
                let mut out = Vec::new();
                for cid in ids.into_iter().take(count) {
                    if (cid as usize) < count {
                        let data: Vec<u8> = self.world.chunk_cells(cid as usize).map(|i| self.world.blocks[i]).collect();
                        out.push(Msg::ChunkData { id: cid, data: net::rle_encode(&data) });
                    }
                }
                let Role::Host(h) = &mut self.role else { return };
                if let Some(c) = h.clients.iter_mut().find(|c| c.id == id) {
                    for m in &out {
                        c.conn.send(m);
                    }
                }
            }
            Msg::Notice { text } => {
                // "check <hash> <tile>": the guest's hash of the blocks around a tile
                let parts: Vec<&str> = text.split_whitespace().collect();
                if let ["check", hash, tile] = parts[..] {
                    if let Ok(t) = tile.parse::<u32>() {
                        if (t as usize) < planet::TILE_COUNT {
                            let mine = format!("{:016x}", region_hash(&self.world, t));
                            self.net_log(format!("blocks around tile {t}: guest hash {hash}, host hash {mine}: {}", if hash == mine { "match" } else { "MISMATCH" }));
                        }
                    }
                }
            }
            Msg::Bye => self.host_remove(id, "left the game"),
            _ => {}
        }
    }

    fn host_send(&mut self) {
        let mut cells = Vec::new();
        if let Some(d) = &mut self.world.net_dirty {
            if !d.is_empty() {
                d.sort_unstable();
                d.dedup();
                cells = d.iter().map(|&i| (i, self.world.blocks[i as usize])).collect();
                d.clear();
            }
        }
        let me = self.net_player(0);
        let mobs: Vec<NetMob> = self
            .mobs
            .list
            .iter()
            .map(|m| NetMob {
                id: m.id,
                kind: m.kind as u8,
                pos: m.body.feet_world().into(),
                heading: m.heading.into(),
                health: m.health,
                hurt: m.hurt_flash,
                speed: m.body.vel.length(),
            })
            .collect();
        let time = self.time;
        let name = self.name.clone();
        let Role::Host(h) = &mut self.role else { return };
        let mut players = vec![me];
        players.extend(h.clients.iter().filter_map(|c| c.last.clone()));
        let snap = Msg::Snapshot { host_t: h.start.elapsed().as_secs_f32(), time, players, mobs };
        let mut snap_bytes = Vec::new();
        snap.encode_into(&mut snap_bytes);
        let blocks = if cells.is_empty() { None } else { Some(Msg::Blocks { cells }) };
        for c in &mut h.clients {
            if let Some(b) = &blocks {
                c.conn.send(b);
            }
            c.conn.send(&snap);
            c.conn.flush();
        }
        if let Some(a) = &mut h.announcer {
            a.tick(&net::Beacon { protocol: net::PROTOCOL, port: h.port, players: (h.clients.len() + 1) as u8, name, version: net::GAME_VERSION.into() });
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

    pub fn guest_leave(&mut self) {
        if let Role::Guest(g) = &mut self.role {
            if g.lost.is_none() {
                g.conn.send(&Msg::Bye);
                g.conn.flush_blocking(Duration::from_millis(300));
                g.conn.close();
            }
        }
    }

    /// Bytes sent and received so far over all connections.
    pub fn net_bytes(&self) -> (u64, u64) {
        match &self.role {
            Role::Host(h) => {
                let s = h.clients.iter().map(|c| c.conn.bytes_sent).sum::<u64>() + h.sent_closed;
                let r = h.clients.iter().map(|c| c.conn.bytes_recv).sum::<u64>() + h.recv_closed;
                (s, r)
            }
            Role::Guest(g) => (g.conn.bytes_sent, g.conn.bytes_recv),
            Role::Single => (0, 0),
        }
    }

    // -------------------------------------------------------- guest side

    /// Build a guest game from a finished join. `world` must be freshly
    /// generated (no edits) with the host's seed.
    pub fn new_guest(world: World, j: Joining, opts: crate::GameOpts) -> Game {
        let Joining { conn, welcome, early, started, name, .. } = j;
        let mut conn = conn.expect("joined");
        let wl = welcome.expect("joined");
        // compare the freshly generated world with the host's, chunk by chunk
        let mine = world.chunk_hashes(crate::THREADS);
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
            last_inv: (Vec::new(), [0; 9]),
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

    fn guest_poll(&mut self) {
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
                            self.world.set_synced(i as u32, b);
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

    pub fn net_log(&mut self, s: String) {
        if self.smoke {
            let who = if self.role.is_guest() { "guest" } else { "host" };
            println!("[{who}] {s}");
        }
    }
}


/// Hash of the blocks near a point (rings of 12 tiles, layers 70..128), to
/// check that two machines see the same world there.
pub fn region_hash(world: &World, t: u32) -> u64 {
    let mut tiles = world.grid.ring(t, 12);
    tiles.sort_unstable();
    let mut h = net::Hasher64::new();
    for t in tiles {
        let base = t as usize * planet::LAYERS as usize;
        h.bytes(&world.blocks[base + 70..base + planet::LAYERS as usize]);
    }
    h.finish()
}

// ------------------------------------------------------------ joining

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

// ------------------------------------------------------------ net smoke test

/// The scripted two-process test run by `--smoke-test-net`.
pub struct SmokeNet {
    pub host: bool,
    /// step at which the other side became active (guest joined / in world)
    pub began: Option<u64>,
    pub started: Instant,
    pub mob_id: Option<u32>,
    pub finished: bool,
    pub shot: Option<&'static str>,
    pub joined_at: Option<Instant>,
    pub bytes_at_join: (u64, u64),
    pub frame_times: Vec<f32>,
}

impl SmokeNet {
    pub fn new(host: bool) -> SmokeNet {
        SmokeNet { host, began: None, started: Instant::now(), mob_id: None, finished: false, shot: None, joined_at: None, bytes_at_join: (0, 0), frame_times: Vec::new() }
    }
}

impl Game {
    /// Positions `blocks` ahead and `side` to the right of the player.
    fn tile_beside(&self, ahead: f32, side: f32) -> u32 {
        self.world.grid.locate(self.ahead(ahead, side))
    }

    fn remote_head(&self) -> Option<Vec3> {
        self.remotes.first().map(|r| r.up * planet::radius(r.y + 1.5))
    }

    /// One step of the network smoke script.
    pub fn smoke_net_step(&mut self) {
        let Some(mut sn) = self.smoke_net.take() else { return };
        let s = self.sim_steps;
        if sn.began.is_none() {
            let ready = match &self.role {
                Role::Host(h) => h.clients.iter().any(|c| c.last.is_some()),
                Role::Guest(g) => g.in_world_at.is_some() && !self.remotes.is_empty(),
                Role::Single => false,
            };
            if ready {
                sn.began = Some(s);
                sn.joined_at = Some(Instant::now());
                sn.bytes_at_join = self.net_bytes();
                match &self.role {
                    Role::Host(h) => {
                        let ms = h.clients.first().and_then(|c| c.join_ms).unwrap_or(0.0);
                        self.net_log(format!("guest is in the world {ms:.0} ms after its Hello"));
                    }
                    Role::Guest(g) => {
                        let ms = g.join_ms.unwrap_or(0.0);
                        let wc = g.world_check.clone();
                        self.net_log(format!("join time {ms:.0} ms from connect to standing in the world; {wc}"));
                    }
                    Role::Single => {}
                }
            } else if sn.started.elapsed() > Duration::from_secs(40) {
                self.net_log("FAILED: the other side never joined".into());
                sn.finished = true;
            }
            self.smoke_net = Some(sn);
            return;
        }
        let j = s - sn.began.unwrap();
        let level = self.player.body.y.floor() as i32;
        if sn.host {
            match j {
                20..=200 => {
                    if let Some(p) = self.remote_head() {
                        if !(100..=130).contains(&j) {
                            self.look_at(p);
                        }
                    }
                }
                _ => {}
            }
            match j {
                30 => {
                    let t = self.tile_beside(0.0, 2.0);
                    for k in level..level + 4 {
                        self.change_block(t, k, world::BRICK);
                    }
                    let w = self.tile_beside(3.0, -2.5);
                    let h = self.world.surface_height(w);
                    self.change_block(w, h + 1, world::WATER);
                    self.net_log(format!("host built a brick pillar at tile {t} and poured water at tile {w}"));
                }
                60 => {
                    // a mossback between the two players
                    if let Some(r) = self.remotes.first() {
                        let mid = (self.player.up() + r.up).normalize();
                        let t = self.world.grid.locate(mid);
                        let y = self.world.surface_height(t) as f32 + 1.01;
                        let i = self.mobs.spawn(&self.world, Kind::Mossback, self.world.grid.centers[t as usize], y);
                        let id = self.mobs.list[i].id;
                        sn.mob_id = Some(id);
                        self.net_log(format!("host spawned mossback {id}"));
                    }
                }
                100..=130 => {
                    if let Some(i) = self.mobs.list.iter().position(|m| m.kind == Kind::Mossback) {
                        let p = self.mobs.list[i].body.world_at(0.5);
                        self.look_at(p);
                        if j == 125 && self.target_mob == Some(i) {
                            self.pending_attack = true;
                        } else if j == 126 && self.attack_cd <= 0.0 {
                            // the ray missed: hit it directly so the test goes on
                            self.hit_mob(i, 2.0);
                        }
                    }
                }
                190 => sn.shot = Some("smoke_net_host.png"),
                200 => {
                    let m: Vec<String> = self.mobs.list.iter().map(|m| format!("{} {} health {:.1}", m.kind.name(), m.id, m.health)).collect();
                    self.net_log(format!("host mobs: {}", m.join(", ")));
                }
                _ => {}
            }
            let guest_gone = matches!(&self.role, Role::Host(h) if h.clients.is_empty());
            if (j > 200 && guest_gone) || j > 1200 {
                sn.finished = true;
            }
        } else {
            match j {
                20..=200 => {
                    if !(80..=120).contains(&j) {
                        if let Some(p) = self.remote_head() {
                            self.look_at(p);
                        }
                    }
                }
                _ => {}
            }
            match j {
                40 => {
                    let t = self.tile_beside(0.0, 2.0);
                    for k in level..level + 4 {
                        self.change_block(t, k, world::LAMP);
                    }
                    let d = self.tile_beside(1.5, -1.5);
                    let h = self.world.surface_height(d);
                    self.change_block(d, h, world::AIR);
                    self.net_log(format!("guest built a lamp pillar at tile {t} and dug tile {d} layer {h}"));
                }
                80..=120 => {
                    if let Some(i) = self.mobs.list.iter().position(|m| m.kind == Kind::Mossback) {
                        let p = self.mobs.list[i].body.world_at(0.5);
                        self.look_at(p);
                        if j == 100 {
                            if self.target_mob == Some(i) {
                                self.pending_attack = true;
                            } else {
                                self.hit_mob(i, 2.0);
                            }
                            self.net_log(format!("guest hit mob {}", self.mobs.list[i].id));
                        }
                    }
                }
                190 => sn.shot = Some("smoke_net_guest.png"),
                205 => {
                    let m: Vec<String> = self.mobs.list.iter().map(|m| format!("{} {} health {:.1}", m.kind.name(), m.id, m.health)).collect();
                    self.net_log(format!("guest mobs: {}", m.join(", ")));
                    let t = self.player.body.tile;
                    let hash = format!("{:016x}", region_hash(&self.world, t));
                    if let Role::Guest(g) = &mut self.role {
                        g.conn.send(&Msg::Notice { text: format!("check {hash} {t}") });
                    }
                }
                215 => sn.finished = true,
                _ => {}
            }
        }
        self.smoke_net = Some(sn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Grid;
    use crate::{GameOpts, STEP};
    use std::sync::Mutex;

    /// The network tests each hold several worlds; run them one at a time.
    static NET_LOCK: Mutex<()> = Mutex::new(());

    fn flat_world() -> World {
        let mut w = World::flat(Grid::new(), 100);
        for t in 0..planet::TILE_COUNT as u32 {
            w.set_raw(t, 100, world::GRASS);
            w.set_raw(t, 0, world::BEDROCK);
        }
        w.compute_surface_floors();
        w
    }

    fn opts() -> GameOpts {
        GameOpts { smoke: false, load_save: false }
    }

    fn host() -> (Game, String) {
        let w = flat_world();
        let hashes = w.chunk_hashes(4);
        let gh = w.grid_hash();
        let mut g = Game::new(w, opts());
        g.grid_hash = gh;
        g.name = "Host".into();
        g.no_disk = true;
        g.start_hosting(net::listen("127.0.0.1:0".parse().unwrap()).unwrap(), None, false, hashes);
        let addr = match &g.role {
            Role::Host(h) => h.address.clone(),
            _ => unreachable!(),
        };
        (g, addr)
    }

    fn step_all(games: &mut [&mut Game], steps: usize) {
        for _ in 0..steps {
            for g in games.iter_mut() {
                g.net_frame_begin();
                g.update(STEP);
                g.net_step();
                g.net_frame_end();
            }
            std::thread::sleep(Duration::from_micros(300));
        }
    }

    /// Exchange messages without simulating, so nothing new changes and
    /// everything already changed reaches everyone.
    fn settle(games: &mut [&mut Game]) {
        for _ in 0..8 {
            for g in games.iter_mut() {
                g.net_frame_begin();
                g.net_step();
                g.net_frame_end();
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    fn join(hostg: &mut Game, addr: &str, name: &str, world: World) -> Game {
        let mut j = Joining::start(addr, name, world.grid_hash());
        let t = Instant::now();
        loop {
            hostg.net_frame_begin();
            hostg.net_frame_end();
            match j.poll() {
                JoinPoll::Ready => break,
                JoinPoll::Failed(e) => panic!("join failed: {e}"),
                JoinPoll::Waiting(_) => {}
            }
            assert!(t.elapsed() < Duration::from_secs(10), "join timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut g = Game::new_guest(world, j, opts());
        g.no_disk = true;
        g
    }

    fn mob_health(g: &Game, id: u32) -> Option<f32> {
        g.mobs.list.iter().find(|m| m.id == id).map(|m| m.health)
    }

    #[test]
    fn host_and_guests_reach_the_same_world() {
        let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut h, addr) = host();
        // edits before anyone joins
        let t0 = h.player.body.tile;
        let ring = h.world.grid.ring(t0, 6);
        for &t in &ring[20..30] {
            h.world.set_edit(t, 101, world::BRICK);
        }
        h.world.set_edit(ring[40], 100, world::AIR);
        // a guest whose generated world differs in one chunk gets it fixed
        let mut gw = flat_world();
        gw.blocks[world::cell_index(ring[50], 60)] = world::DIRT;
        let mut g1 = join(&mut h, &addr, "Alice", gw);
        match &g1.role {
            Role::Guest(g) => assert_eq!(g.mismatched_chunks, 1, "{}", g.world_check),
            _ => unreachable!(),
        }
        step_all(&mut [&mut h, &mut g1], 20);
        assert_eq!(h.world.blocks, g1.world.blocks, "guest has the edited world after joining");
        // edits from both sides
        g1.change_block(ring[60], 101, world::LAMP);
        g1.change_block(ring[61], 100, world::AIR);
        h.change_block(ring[62], 101, world::PLANKS);
        // fluid flow, simulated by the host only
        h.change_block(ring[70], 101, world::WATER);
        h.change_block(ring[80], 101, world::LAVA);
        // a mob, damaged from both sides
        let mdir = h.world.grid.centers[ring[90] as usize];
        let mi = h.mobs.spawn(&h.world, Kind::Mossback, mdir, 101.01);
        let mid = h.mobs.list[mi].id;
        step_all(&mut [&mut h, &mut g1], 30);
        let gi = g1.mobs.index_of(mid).expect("guest sees the mob");
        g1.hit_mob(gi, 4.0);
        let hi = h.mobs.index_of(mid).unwrap();
        h.hit_mob(hi, 3.0);
        // a second and a third guest join late
        let mut g2 = join(&mut h, &addr, "Bob", flat_world());
        let mut g3 = join(&mut h, &addr, "Cleo", flat_world());
        step_all(&mut [&mut h, &mut g1, &mut g2, &mut g3], 360);
        settle(&mut [&mut h, &mut g1, &mut g2, &mut g3]);
        assert!(h.world.stone_made > 0 || h.world.get(ring[70], 101) == world::WATER);
        let wet = ring.iter().filter(|&&t| world::is_water(h.world.get(t, 101))).count();
        assert!(wet > 5, "water flowed on the host ({wet} cells)");
        for g in [&g1, &g2, &g3] {
            assert_eq!(h.world.blocks, g.world.blocks, "{} sees the same blocks", g.name);
            assert_eq!(g.world.get(ring[60], 101), world::LAMP);
            assert!(!world::is_solid(g.world.get(ring[61], 100)), "the dug cell is open (water may have run in)");
            let hh = mob_health(&h, mid);
            let gh = mob_health(g, mid);
            assert!(hh.is_some() && gh.is_some(), "mob alive on both");
            assert!((hh.unwrap() - gh.unwrap()).abs() < 0.5, "mob health {hh:?} vs {gh:?}");
            assert!(hh.unwrap() < 8.0 - 6.9, "both hits landed: {hh:?}");
            assert!((g.time - h.time).abs() < 0.5, "time of day {} vs {}", g.time, h.time);
            assert_eq!(g.remotes.len(), 3, "{} sees the other three players", g.name);
        }
        assert_eq!(h.remotes.len(), 3);
        assert_eq!(h.players_online().len(), 4);
        // the guests see the host where the host is
        let hp = h.player.feet_world();
        let seen = g2.remotes.iter().find(|r| r.id == 0).unwrap().feet;
        assert!((seen - hp).length() < 0.5);
        // a refused change is corrected
        let bed = world::cell_index(ring[5], 0) as u32;
        g1.world.set_synced(bed, world::AIR);
        if let Role::Guest(g) = &mut g1.role {
            g.conn.send(&Msg::SetBlock { cell: bed, expect: world::BEDROCK, block: world::AIR });
        }
        step_all(&mut [&mut h, &mut g1, &mut g2, &mut g3], 10);
        assert_eq!(g1.world.blocks[bed as usize], world::BEDROCK);
        // the host leaving is reported to every guest
        h.host_shutdown();
        drop(h);
        step_all(&mut [&mut g1, &mut g2, &mut g3], 5);
        for g in [&g1, &g2, &g3] {
            assert!(g.lost_reason().is_some_and(|r| r.contains("host closed")), "{:?}", g.lost_reason());
        }
    }

    #[test]
    fn rejoin_restores_player_state() {
        let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut h, addr) = host();
        let mut g = join(&mut h, &addr, "Dana", flat_world());
        let target = h.world.grid.centers[h.world.grid.ring(h.player.body.tile, 9)[200] as usize];
        g.player = crate::player::Player::new(&g.world, target, 101.01);
        g.player.health = 13.0;
        g.inv.add(world::BRICK, 7);
        g.inv.add(craft::STONE_PICK, 1);
        step_all(&mut [&mut h, &mut g], 30);
        let pos = g.player.feet_world();
        // a clean quit
        g.guest_leave();
        drop(g);
        step_all(&mut [&mut h], 5);
        assert!(matches!(&h.role, Role::Host(x) if x.clients.is_empty()));
        let g = join(&mut h, &addr, "dana", flat_world());
        assert!((g.player.feet_world() - pos).length() < 0.05, "position restored");
        assert_eq!(g.player.health, 13.0);
        assert_eq!(g.inv.count(world::BRICK), 7);
        assert_eq!(g.inv.count(craft::STONE_PICK), 1);
        // losing the network (socket dropped without a goodbye)
        let mut g = g;
        g.inv.add(world::SAND, 3);
        step_all(&mut [&mut h, &mut g], 10);
        drop(g);
        let t = Instant::now();
        while matches!(&h.role, Role::Host(x) if !x.clients.is_empty()) && t.elapsed() < Duration::from_secs(5) {
            step_all(&mut [&mut h], 1);
        }
        let g = join(&mut h, &addr, "Dana", flat_world());
        assert_eq!(g.inv.count(world::SAND), 3);
        assert_eq!(g.inv.count(world::BRICK), 7);
        // the host's save holds the guest
        let saves = h.all_player_saves();
        assert!(saves.iter().any(|(n, s)| n.eq_ignore_ascii_case("dana") && s.inventory.contains(&(world::SAND, 3))), "{saves:?}");
    }

    /// Stalkers next to a body, for the respawn tests.
    fn stalkers_near(g: &Game, dir: Vec3) -> usize {
        g.mobs
            .list
            .iter()
            .filter(|m| m.kind == Kind::Gloomstalker && (m.body.dir - dir).length() * planet::R_SEA < 32.0)
            .count()
    }

    fn put_stalker_by(g: &mut Game, dir: Vec3, y: f32) {
        let ring = g.world.grid.ring(g.world.grid.locate(dir), 2);
        let near = g.world.grid.centers[*ring.last().unwrap() as usize];
        g.mobs.spawn(&g.world, Kind::Gloomstalker, near, y + 0.01);
    }

    #[test]
    fn respawn_is_safe_and_closes_crafting() {
        let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut h, addr) = host();
        let mut g = join(&mut h, &addr, "Dana", flat_world());
        h.time = crate::noon_at(h.spawn.0) + crate::DAY_LENGTH * 0.5;
        step_all(&mut [&mut h, &mut g], 10);
        assert!(h.is_night() && g.is_night(), "night on both sides");

        // a hit while crafting closes the crafting screen
        h.craft_open = true;
        h.damage(1.0, None);
        assert!(!h.craft_open && h.regrab, "a hit closes crafting");

        // the host dies with the crafting screen open and stalkers at the spawn point
        let (sd, sy) = (h.player.body.dir, h.player.body.y);
        for _ in 0..3 {
            put_stalker_by(&mut h, sd, sy);
        }
        h.craft_open = true;
        h.player.health = 0.0;
        step_all(&mut [&mut h, &mut g], 1);
        assert_eq!(h.deaths, 1);
        assert!(!h.craft_open, "death closes crafting");
        assert_eq!(stalkers_near(&h, h.player.body.dir), 0, "stalkers at the spawn point removed");
        // one that arrives during the first seconds is removed too and does no harm
        let (md, my) = (h.player.body.dir, h.player.body.y);
        put_stalker_by(&mut h, md, my);
        step_all(&mut [&mut h, &mut g], 4 * 60);
        assert_eq!(h.player.health, MAX_HEALTH, "no damage just after respawning");
        assert_eq!(h.deaths, 1);

        // the guest dies the same way; the host's mobs leave them alone too
        g.craft_open = true;
        g.player.health = 0.0;
        step_all(&mut [&mut h, &mut g], 1);
        assert!(!g.craft_open, "guest's crafting closes on death");
        step_all(&mut [&mut h, &mut g], 20);
        let (gd, gy) = match &h.role {
            Role::Host(x) => x.clients[0].body.as_ref().map(|b| (b.dir, b.y)).expect("guest body on host"),
            _ => unreachable!(),
        };
        for _ in 0..3 {
            put_stalker_by(&mut h, gd, gy);
        }
        step_all(&mut [&mut h, &mut g], 3 * 60);
        assert_eq!(stalkers_near(&h, gd), 0, "stalkers by the guest removed");
        assert_eq!(g.player.health, MAX_HEALTH, "guest unhurt just after respawning");
        assert_eq!(g.deaths, 1);
    }

    #[test]
    fn mismatches_are_refused_clearly() {
        let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut h, addr) = host();
        // a different protocol version
        let mut raw = Conn::new(std::net::TcpStream::connect(&addr).unwrap()).unwrap();
        raw.send(&Msg::Hello { protocol: net::PROTOCOL + 1, version: "9.9.9".into(), name: "Old".into(), grid_hash: 0 });
        raw.flush();
        let mut got = Vec::new();
        let t = Instant::now();
        while got.is_empty() && t.elapsed() < Duration::from_secs(5) {
            h.net_frame_begin();
            h.net_frame_end();
            raw.recv(&mut got);
            std::thread::sleep(Duration::from_millis(2));
        }
        match &got[..] {
            [Msg::Refuse { reason }] => assert!(reason.contains("Version mismatch") && reason.contains("9.9.9"), "{reason}"),
            other => panic!("{other:?}"),
        }
        // a different grid
        let mut j = Joining::start(&addr, "Eve", 12345);
        let t = Instant::now();
        let msg = loop {
            h.net_frame_begin();
            h.net_frame_end();
            match j.poll() {
                JoinPoll::Failed(e) => break e,
                JoinPoll::Ready => panic!("joined with a wrong grid"),
                JoinPoll::Waiting(_) => {}
            }
            assert!(t.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(msg.contains("different planet grid"), "{msg}");
        // a name already in use
        let mut j = Joining::start(&addr, "host", h.grid_hash);
        let t = Instant::now();
        let msg = loop {
            h.net_frame_begin();
            h.net_frame_end();
            match j.poll() {
                JoinPoll::Failed(e) => break e,
                JoinPoll::Ready => panic!("joined with a taken name"),
                JoinPoll::Waiting(_) => {}
            }
            assert!(t.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(msg.contains("already in this game"), "{msg}");
        // the port is in use
        let port = match &h.role {
            Role::Host(x) => x.port,
            _ => unreachable!(),
        };
        let e = net::listen(format!("127.0.0.1:{port}").parse().unwrap()).unwrap_err();
        assert!(e.contains("in use"), "{e}");
        // a wrong address
        let mut j = Joining::start("127.0.0.1:1", "Finn", 0);
        let t = Instant::now();
        let msg = loop {
            match j.poll() {
                JoinPoll::Failed(e) => break e,
                JoinPoll::Ready => panic!(),
                JoinPoll::Waiting(_) => {}
            }
            assert!(t.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(msg.contains("cannot connect"), "{msg}");
    }
}
