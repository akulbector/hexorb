//! LAN protocol and transport.
//!
//! Every message is a frame: a little-endian u32 length, then a one-byte tag,
//! then the fields. All numbers are little-endian, floats are sent as their
//! IEEE-754 bits, and strings are a u16 length plus UTF-8 bytes, so nothing
//! depends on byte order, pointer size or the platform's float formatting.
//!
//! The first two messages (Hello, tag 1, and Refuse, tag 2) keep the same
//! layout in every version, so two different versions can always tell each
//! other that they do not match.
//!
//! Sockets are non-blocking and polled once per frame from the game thread,
//! so the network never needs threads of its own and the game never waits
//! on it. Only the first TCP connect runs on a short-lived thread.

use crate::world::SaveState;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

pub const MAGIC: [u8; 4] = *b"HXRB";
/// Bump when any message layout or game rule that both sides must share changes.
pub const PROTOCOL: u32 = 1;
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PORT: u16 = 47800;
pub const DISCOVERY_PORT: u16 = 47801;
pub const DISCOVERY_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 71, 80);
pub const MAX_FRAME: usize = 32 << 20;
pub const MAX_PLAYERS: usize = 8;
/// A connection that has sent nothing for this long is treated as gone.
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// Drop a client whose unsent data grows past this (it stopped reading).
pub const MAX_BACKLOG: usize = 48 << 20;
const BEACON_TAG: &[u8; 8] = b"HXRB-LAN";

#[derive(Clone, Debug, PartialEq)]
pub struct NetPlayer {
    pub id: u16,
    /// feet position in world space
    pub pos: [f32; 3],
    pub heading: [f32; 3],
    pub pitch: f32,
    pub health: f32,
    /// bit 0 flying, bit 1 in water, bit 2 just hurt
    pub flags: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetMob {
    pub id: u32,
    pub kind: u8,
    pub pos: [f32; 3],
    pub heading: [f32; 3],
    pub health: f32,
    pub hurt: f32,
    pub speed: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Welcome {
    pub id: u16,
    pub seed: u64,
    pub time: f32,
    /// spawn direction xyz and feet layer
    pub spawn: [f32; 4],
    /// this player's state from an earlier visit
    pub saved: Option<SaveState>,
    /// hash of every chunk of the freshly generated world, by chunk id
    pub gen_hashes: Vec<u64>,
    pub host_name: String,
    pub pvp: bool,
    pub players: Vec<(u16, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Hello { protocol: u32, version: String, name: String, grid_hash: u64 },
    Refuse { reason: String },
    Welcome(Box<Welcome>),
    Blocks { cells: Vec<(u32, u8)> },
    InitDone,
    RequestChunks { ids: Vec<u32> },
    ChunkData { id: u32, data: Vec<u8> },
    Snapshot { host_t: f32, time: f32, players: Vec<NetPlayer>, mobs: Vec<NetMob> },
    PlayerJoined { id: u16, name: String },
    PlayerLeft { id: u16, reason: String },
    PlayerState { t: f32, p: NetPlayer },
    Inventory { items: Vec<(u8, u32)>, hotbar: [u8; 9] },
    SetBlock { cell: u32, expect: u8, block: u8 },
    HitMob { id: u32, damage: f32, from: [f32; 3] },
    HitPlayer { id: u16, damage: f32, from: [f32; 3] },
    Hurt { damage: f32, from: Option<[f32; 3]> },
    MobSound { kind: u8, pos: [f32; 3] },
    Notice { text: String },
    Bye,
}

// ------------------------------------------------------------ encoding

#[derive(Default)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    pub fn v3(&mut self, v: [f32; 3]) {
        for x in v {
            self.f32(x);
        }
    }
    pub fn str(&mut self, s: &str) {
        let b = s.as_bytes();
        let n = b.len().min(u16::MAX as usize);
        self.u16(n as u16);
        self.0.extend_from_slice(&b[..n]);
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
}

pub struct R<'a> {
    b: &'a [u8],
    o: usize,
}

impl<'a> R<'a> {
    pub fn new(b: &'a [u8]) -> R<'a> {
        R { b, o: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.o + n > self.b.len() {
            return Err("message too short".into());
        }
        self.o += n;
        Ok(&self.b[self.o - n..self.o])
    }
    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    pub fn v3(&mut self) -> Result<[f32; 3], String> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }
    pub fn str(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    /// Element count for a list, checked against the bytes left.
    fn count(&mut self, min_size: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_size) > self.b.len() - self.o {
            return Err("list longer than message".into());
        }
        Ok(n)
    }
    pub fn done(&self) -> bool {
        self.o == self.b.len()
    }
}

fn put_player(w: &mut W, p: &NetPlayer) {
    w.u16(p.id);
    w.v3(p.pos);
    w.v3(p.heading);
    w.f32(p.pitch);
    w.f32(p.health);
    w.u8(p.flags);
}

fn get_player(r: &mut R) -> Result<NetPlayer, String> {
    Ok(NetPlayer { id: r.u16()?, pos: r.v3()?, heading: r.v3()?, pitch: r.f32()?, health: r.f32()?, flags: r.u8()? })
}

pub fn put_save(w: &mut W, s: &SaveState) {
    for v in s.player {
        w.f32(v);
    }
    w.0.extend_from_slice(&s.hotbar);
    w.u32(s.inventory.len() as u32);
    for &(i, n) in &s.inventory {
        w.u8(i);
        w.u32(n);
    }
}

pub fn get_save(r: &mut R) -> Result<SaveState, String> {
    let mut player = [0f32; 8];
    for p in player.iter_mut() {
        *p = r.f32()?;
    }
    let hotbar: [u8; 9] = r.take(9)?.try_into().unwrap();
    let n = r.count(5)?;
    let mut inventory = Vec::with_capacity(n);
    for _ in 0..n {
        inventory.push((r.u8()?, r.u32()?));
    }
    Ok(SaveState { player, inventory, hotbar })
}

impl Msg {
    pub fn tag(&self) -> u8 {
        match self {
            Msg::Hello { .. } => 1,
            Msg::Refuse { .. } => 2,
            Msg::Welcome(_) => 3,
            Msg::Blocks { .. } => 4,
            Msg::InitDone => 5,
            Msg::RequestChunks { .. } => 6,
            Msg::ChunkData { .. } => 7,
            Msg::Snapshot { .. } => 8,
            Msg::PlayerJoined { .. } => 9,
            Msg::PlayerLeft { .. } => 10,
            Msg::PlayerState { .. } => 11,
            Msg::Inventory { .. } => 12,
            Msg::SetBlock { .. } => 13,
            Msg::HitMob { .. } => 14,
            Msg::HitPlayer { .. } => 15,
            Msg::Hurt { .. } => 16,
            Msg::MobSound { .. } => 17,
            Msg::Notice { .. } => 18,
            Msg::Bye => 19,
        }
    }

    /// Append this message as one frame to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend_from_slice(&[0; 4]);
        let mut w = W(std::mem::take(out));
        w.u8(self.tag());
        match self {
            Msg::Hello { protocol, version, name, grid_hash } => {
                w.0.extend_from_slice(&MAGIC);
                w.u32(*protocol);
                w.str(version);
                w.str(name);
                w.u64(*grid_hash);
            }
            Msg::Refuse { reason } | Msg::Notice { text: reason } => w.str(reason),
            Msg::Welcome(wl) => {
                w.u16(wl.id);
                w.u64(wl.seed);
                w.f32(wl.time);
                for v in wl.spawn {
                    w.f32(v);
                }
                match &wl.saved {
                    Some(s) => {
                        w.u8(1);
                        put_save(&mut w, s);
                    }
                    None => w.u8(0),
                }
                w.u32(wl.gen_hashes.len() as u32);
                for &h in &wl.gen_hashes {
                    w.u64(h);
                }
                w.str(&wl.host_name);
                w.u8(wl.pvp as u8);
                w.u32(wl.players.len() as u32);
                for (id, name) in &wl.players {
                    w.u16(*id);
                    w.str(name);
                }
            }
            Msg::Blocks { cells } => {
                w.u32(cells.len() as u32);
                for &(c, b) in cells {
                    w.u32(c);
                    w.u8(b);
                }
            }
            Msg::InitDone | Msg::Bye => {}
            Msg::RequestChunks { ids } => {
                w.u32(ids.len() as u32);
                for &i in ids {
                    w.u32(i);
                }
            }
            Msg::ChunkData { id, data } => {
                w.u32(*id);
                w.bytes(data);
            }
            Msg::Snapshot { host_t, time, players, mobs } => {
                w.f32(*host_t);
                w.f32(*time);
                w.u32(players.len() as u32);
                for p in players {
                    put_player(&mut w, p);
                }
                w.u32(mobs.len() as u32);
                for m in mobs {
                    w.u32(m.id);
                    w.u8(m.kind);
                    w.v3(m.pos);
                    w.v3(m.heading);
                    w.f32(m.health);
                    w.f32(m.hurt);
                    w.f32(m.speed);
                }
            }
            Msg::PlayerJoined { id, name } => {
                w.u16(*id);
                w.str(name);
            }
            Msg::PlayerLeft { id, reason } => {
                w.u16(*id);
                w.str(reason);
            }
            Msg::PlayerState { t, p } => {
                w.f32(*t);
                put_player(&mut w, p);
            }
            Msg::Inventory { items, hotbar } => {
                w.u32(items.len() as u32);
                for &(i, n) in items {
                    w.u8(i);
                    w.u32(n);
                }
                w.0.extend_from_slice(hotbar);
            }
            Msg::SetBlock { cell, expect, block } => {
                w.u32(*cell);
                w.u8(*expect);
                w.u8(*block);
            }
            Msg::HitMob { id, damage, from } => {
                w.u32(*id);
                w.f32(*damage);
                w.v3(*from);
            }
            Msg::HitPlayer { id, damage, from } => {
                w.u16(*id);
                w.f32(*damage);
                w.v3(*from);
            }
            Msg::Hurt { damage, from } => {
                w.f32(*damage);
                match from {
                    Some(f) => {
                        w.u8(1);
                        w.v3(*f);
                    }
                    None => w.u8(0),
                }
            }
            Msg::MobSound { kind, pos } => {
                w.u8(*kind);
                w.v3(*pos);
            }
        }
        *out = w.0;
        let len = (out.len() - start - 4) as u32;
        out[start..start + 4].copy_from_slice(&len.to_le_bytes());
    }

    #[cfg(test)]
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::new();
        self.encode_into(&mut v);
        v
    }

    /// Decode one frame body (tag and fields, without the length).
    pub fn decode(body: &[u8]) -> Result<Msg, String> {
        let mut r = R::new(body);
        let tag = r.u8()?;
        let m = match tag {
            1 => {
                if r.take(4)? != MAGIC {
                    return Err("not a Hexorb client".into());
                }
                let protocol = r.u32()?;
                let version = r.str()?;
                // later fields may differ between protocol versions; the
                // host refuses on `protocol` before looking at them
                let name = r.str().unwrap_or_default();
                let grid_hash = r.u64().unwrap_or(0);
                return Ok(Msg::Hello { protocol, version, name, grid_hash });
            }
            2 => Msg::Refuse { reason: r.str()? },
            3 => {
                let id = r.u16()?;
                let seed = r.u64()?;
                let time = r.f32()?;
                let spawn = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
                let saved = if r.u8()? == 1 { Some(get_save(&mut r)?) } else { None };
                let n = r.count(8)?;
                let mut gen_hashes = Vec::with_capacity(n);
                for _ in 0..n {
                    gen_hashes.push(r.u64()?);
                }
                let host_name = r.str()?;
                let pvp = r.u8()? != 0;
                let n = r.count(4)?;
                let mut players = Vec::with_capacity(n);
                for _ in 0..n {
                    players.push((r.u16()?, r.str()?));
                }
                Msg::Welcome(Box::new(Welcome { id, seed, time, spawn, saved, gen_hashes, host_name, pvp, players }))
            }
            4 => {
                let n = r.count(5)?;
                let mut cells = Vec::with_capacity(n);
                for _ in 0..n {
                    cells.push((r.u32()?, r.u8()?));
                }
                Msg::Blocks { cells }
            }
            5 => Msg::InitDone,
            6 => {
                let n = r.count(4)?;
                let mut ids = Vec::with_capacity(n);
                for _ in 0..n {
                    ids.push(r.u32()?);
                }
                Msg::RequestChunks { ids }
            }
            7 => Msg::ChunkData { id: r.u32()?, data: r.bytes()? },
            8 => {
                let host_t = r.f32()?;
                let time = r.f32()?;
                let n = r.count(35)?;
                let mut players = Vec::with_capacity(n);
                for _ in 0..n {
                    players.push(get_player(&mut r)?);
                }
                let n = r.count(41)?;
                let mut mobs = Vec::with_capacity(n);
                for _ in 0..n {
                    mobs.push(NetMob {
                        id: r.u32()?,
                        kind: r.u8()?,
                        pos: r.v3()?,
                        heading: r.v3()?,
                        health: r.f32()?,
                        hurt: r.f32()?,
                        speed: r.f32()?,
                    });
                }
                Msg::Snapshot { host_t, time, players, mobs }
            }
            9 => Msg::PlayerJoined { id: r.u16()?, name: r.str()? },
            10 => Msg::PlayerLeft { id: r.u16()?, reason: r.str()? },
            11 => Msg::PlayerState { t: r.f32()?, p: get_player(&mut r)? },
            12 => {
                let n = r.count(5)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push((r.u8()?, r.u32()?));
                }
                let hotbar: [u8; 9] = r.take(9)?.try_into().unwrap();
                Msg::Inventory { items, hotbar }
            }
            13 => Msg::SetBlock { cell: r.u32()?, expect: r.u8()?, block: r.u8()? },
            14 => Msg::HitMob { id: r.u32()?, damage: r.f32()?, from: r.v3()? },
            15 => Msg::HitPlayer { id: r.u16()?, damage: r.f32()?, from: r.v3()? },
            16 => {
                let damage = r.f32()?;
                let from = if r.u8()? == 1 { Some(r.v3()?) } else { None };
                Msg::Hurt { damage, from }
            }
            17 => Msg::MobSound { kind: r.u8()?, pos: r.v3()? },
            18 => Msg::Notice { text: r.str()? },
            19 => Msg::Bye,
            t => return Err(format!("unknown message type {t}")),
        };
        if !r.done() {
            return Err(format!("message type {tag} has {} extra bytes", body.len() - r.o));
        }
        Ok(m)
    }
}

// ------------------------------------------------------------ connection

/// One TCP connection, non-blocking, with its own send and receive buffers.
pub struct Conn {
    stream: TcpStream,
    rbuf: Vec<u8>,
    wbuf: Vec<u8>,
    wpos: usize,
    pub bytes_sent: u64,
    pub bytes_recv: u64,
    pub last_recv: Instant,
    pub error: Option<String>,
}

impl Conn {
    pub fn new(stream: TcpStream) -> std::io::Result<Conn> {
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);
        Ok(Conn {
            stream,
            rbuf: Vec::with_capacity(64 * 1024),
            wbuf: Vec::with_capacity(64 * 1024),
            wpos: 0,
            bytes_sent: 0,
            bytes_recv: 0,
            last_recv: Instant::now(),
            error: None,
        })
    }

    pub fn send(&mut self, m: &Msg) {
        if self.error.is_some() {
            return;
        }
        m.encode_into(&mut self.wbuf);
        if self.backlog() > MAX_BACKLOG {
            self.fail("the other side stopped reading");
        }
    }

    pub fn backlog(&self) -> usize {
        self.wbuf.len() - self.wpos
    }

    fn fail(&mut self, e: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(e.into());
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
        }
    }

    /// Write as much queued data as the socket takes now.
    pub fn flush(&mut self) {
        while self.error.is_none() && self.wpos < self.wbuf.len() {
            match self.stream.write(&self.wbuf[self.wpos..]) {
                Ok(0) => self.fail("connection closed"),
                Ok(n) => {
                    self.wpos += n;
                    self.bytes_sent += n as u64;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => self.fail(describe_io(&e)),
            }
        }
        if self.wpos == self.wbuf.len() {
            self.wbuf.clear();
            self.wpos = 0;
        } else if self.wpos > (1 << 20) && self.wpos * 2 > self.wbuf.len() {
            self.wbuf.drain(..self.wpos);
            self.wpos = 0;
        }
    }

    /// Read everything available and append complete messages to `out`.
    pub fn recv(&mut self, out: &mut Vec<Msg>) {
        let mut buf = [0u8; 64 * 1024];
        loop {
            if self.error.is_some() {
                break;
            }
            match self.stream.read(&mut buf) {
                Ok(0) => {
                    self.fail("the other side closed the connection");
                    break;
                }
                Ok(n) => {
                    self.bytes_recv += n as u64;
                    self.last_recv = Instant::now();
                    self.rbuf.extend_from_slice(&buf[..n]);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    self.fail(describe_io(&e));
                    break;
                }
            }
        }
        let mut o = 0usize;
        while self.rbuf.len() - o >= 4 {
            let len = u32::from_le_bytes(self.rbuf[o..o + 4].try_into().unwrap()) as usize;
            if len == 0 || len > MAX_FRAME {
                self.fail(format!("bad message length {len}"));
                break;
            }
            if self.rbuf.len() - o - 4 < len {
                break;
            }
            match Msg::decode(&self.rbuf[o + 4..o + 4 + len]) {
                Ok(m) => out.push(m),
                Err(e) => {
                    self.fail(format!("bad message: {e}"));
                    break;
                }
            }
            o += 4 + len;
        }
        self.rbuf.drain(..o);
        if self.error.is_none() && self.last_recv.elapsed() > TIMEOUT {
            self.fail(format!("nothing received for {} s", TIMEOUT.as_secs()));
        }
    }

    /// Send what is queued, waiting at most `max` (used just before closing).
    pub fn flush_blocking(&mut self, max: Duration) {
        let t = Instant::now();
        while self.error.is_none() && self.backlog() > 0 && t.elapsed() < max {
            self.flush();
            if self.backlog() > 0 {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    pub fn close(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        if self.error.is_none() {
            self.error = Some("closed".into());
        }
    }
}

pub fn describe_io(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::ConnectionRefused => "connection refused (no game is hosted at that address, or a firewall blocks it)".into(),
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe => "the connection was dropped".into(),
        ErrorKind::TimedOut => "timed out".into(),
        ErrorKind::AddrInUse => "the port is already in use (is another Hexorb host running?)".into(),
        ErrorKind::AddrNotAvailable => "that address does not belong to this computer".into(),
        ErrorKind::PermissionDenied => "permission denied".into(),
        _ => e.to_string(),
    }
}

/// Parse "ip", "ip:port", "name" or "name:port". Resolving a name may block
/// briefly, so call this off the game thread.
pub fn resolve(addr: &str) -> Result<SocketAddr, String> {
    let a = addr.trim();
    if a.is_empty() {
        return Err("no address given".into());
    }
    if let Ok(sa) = a.parse::<SocketAddr>() {
        return Ok(sa);
    }
    if let Ok(ip) = a.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, DEFAULT_PORT));
    }
    let with_port = if a.contains(':') { a.to_string() } else { format!("{a}:{DEFAULT_PORT}") };
    match with_port.to_socket_addrs() {
        Ok(mut it) => it.find(|s| s.is_ipv4()).ok_or_else(|| format!("cannot find {a} on the network")),
        Err(_) => Err(format!("'{a}' is not an address (use something like 192.168.1.20 or 192.168.1.20:{DEFAULT_PORT})")),
    }
}

/// Start connecting on a short-lived thread; the result arrives on the channel.
pub fn connect_async(addr: String) -> std::sync::mpsc::Receiver<Result<(TcpStream, SocketAddr), String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = resolve(&addr).and_then(|sa| {
            TcpStream::connect_timeout(&sa, Duration::from_secs(4)).map(|s| (s, sa)).map_err(|e| format!("cannot connect to {sa}: {}", describe_io(&e)))
        });
        let _ = tx.send(r);
    });
    rx
}

pub fn listen(addr: SocketAddr) -> Result<TcpListener, String> {
    let l = TcpListener::bind(addr).map_err(|e| format!("cannot host on port {}: {}", addr.port(), describe_io(&e)))?;
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    Ok(l)
}

/// The address other machines on the LAN would use to reach this one. A UDP
/// socket "connected" to a reserved documentation address picks the outgoing
/// interface without sending anything.
pub fn lan_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    if ip.is_unspecified() { None } else { Some(ip) }
}

// ------------------------------------------------------------ discovery

#[derive(Clone, Debug, PartialEq)]
pub struct Beacon {
    pub protocol: u32,
    pub port: u16,
    pub players: u8,
    pub name: String,
    pub version: String,
}

impl Beacon {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W(BEACON_TAG.to_vec());
        w.u32(self.protocol);
        w.u16(self.port);
        w.u8(self.players);
        w.str(&self.name);
        w.str(&self.version);
        w.0
    }
    pub fn decode(b: &[u8]) -> Option<Beacon> {
        if b.len() < 8 || &b[..8] != BEACON_TAG {
            return None;
        }
        let mut r = R::new(&b[8..]);
        Some(Beacon { protocol: r.u32().ok()?, port: r.u16().ok()?, players: r.u8().ok()?, name: r.str().ok()?, version: r.str().ok()? })
    }
}

/// Sends the host's beacon once a second.
pub struct Announcer {
    sock: UdpSocket,
    targets: Vec<SocketAddr>,
    last: Option<Instant>,
}

impl Announcer {
    /// `targets` empty means the LAN broadcast address and the multicast group.
    pub fn new(bind_ip: IpAddr, targets: Vec<SocketAddr>) -> Result<Announcer, String> {
        let sock = UdpSocket::bind(SocketAddr::new(bind_ip, 0)).map_err(|e| e.to_string())?;
        sock.set_nonblocking(true).map_err(|e| e.to_string())?;
        let targets = if targets.is_empty() {
            let _ = sock.set_broadcast(true);
            let _ = sock.set_multicast_ttl_v4(1);
            vec![
                SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), DISCOVERY_PORT),
                SocketAddr::new(IpAddr::V4(DISCOVERY_GROUP), DISCOVERY_PORT),
            ]
        } else {
            targets
        };
        Ok(Announcer { sock, targets, last: None })
    }

    pub fn tick(&mut self, b: &Beacon) {
        if self.last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.last = Some(Instant::now());
        let data = b.encode();
        for t in &self.targets {
            let _ = self.sock.send_to(&data, t);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Found {
    pub addr: SocketAddr,
    pub beacon: Beacon,
    pub seen: Instant,
}

/// Listens for beacons and keeps a list of games seen in the last 4 seconds.
pub struct Finder {
    sock: UdpSocket,
    pub found: Vec<Found>,
}

impl Finder {
    pub fn new(bind: SocketAddr) -> Result<Finder, String> {
        let sock = UdpSocket::bind(bind).map_err(|e| format!("cannot listen for games on UDP port {}: {}", bind.port(), describe_io(&e)))?;
        sock.set_nonblocking(true).map_err(|e| e.to_string())?;
        if bind.ip().is_unspecified() {
            let _ = sock.join_multicast_v4(&DISCOVERY_GROUP, &Ipv4Addr::UNSPECIFIED);
        }
        Ok(Finder { sock, found: Vec::new() })
    }

    #[cfg(test)]
    pub fn local_port(&self) -> u16 {
        self.sock.local_addr().map(|a| a.port()).unwrap_or(0)
    }

    pub fn poll(&mut self) {
        let mut buf = [0u8; 600];
        while let Ok((n, from)) = self.sock.recv_from(&mut buf) {
            if let Some(b) = Beacon::decode(&buf[..n]) {
                let addr = SocketAddr::new(from.ip(), b.port);
                match self.found.iter_mut().find(|f| f.addr == addr) {
                    Some(f) => {
                        f.beacon = b;
                        f.seen = Instant::now();
                    }
                    None => self.found.push(Found { addr, beacon: b, seen: Instant::now() }),
                }
            }
        }
        self.found.retain(|f| f.seen.elapsed() < Duration::from_secs(4));
        self.found.sort_by(|a, b| a.addr.cmp(&b.addr));
    }
}

// ------------------------------------------------------------ hashing

/// A simple 64-bit hash that reads input as little-endian words, so it gives
/// the same value on every platform.
pub struct Hasher64(u64);

impl Hasher64 {
    pub fn new() -> Self {
        Hasher64(0x9E37_79B9_7F4A_7C15)
    }
    #[inline]
    pub fn word(&mut self, w: u64) {
        self.0 = (self.0 ^ w).wrapping_mul(0x0000_0100_0000_01B3 ^ 0xFF51_AFD7_ED55_8CCD).rotate_left(29);
    }
    pub fn bytes(&mut self, b: &[u8]) {
        let mut it = b.chunks_exact(8);
        for c in &mut it {
            self.word(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let rem = it.remainder();
        if !rem.is_empty() {
            let mut last = [0u8; 8];
            last[..rem.len()].copy_from_slice(rem);
            self.word(u64::from_le_bytes(last) ^ ((rem.len() as u64) << 56));
        }
    }
    pub fn finish(&self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        x ^ (x >> 29)
    }
}

/// Run-length encoding for chunk data: pairs of (run length 1..=255, byte).
pub fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        let mut n = 1;
        while i + n < data.len() && data[i + n] == b && n < 255 {
            n += 1;
        }
        out.push(n as u8);
        out.push(b);
        i += n;
    }
    out
}

pub fn rle_decode(data: &[u8], max: usize) -> Option<Vec<u8>> {
    if data.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(max);
    for p in data.chunks_exact(2) {
        if p[0] == 0 || out.len() + p[0] as usize > max {
            return None;
        }
        out.extend(std::iter::repeat_n(p[1], p[0] as usize));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_message() -> Vec<Msg> {
        let p = NetPlayer { id: 3, pos: [1.5, -2.25, 133.0], heading: [0.0, 1.0, 0.0], pitch: -0.4, health: 17.5, flags: 5 };
        let save = SaveState { player: [1.0, 2.0, 3.0, 0.0, 0.0, 1.0, 99.5, 20.0], inventory: vec![(2, 7), (101, 1)], hotbar: [2, 101, 0, 0, 0, 0, 0, 0, 9] };
        vec![
            Msg::Hello { protocol: PROTOCOL, version: GAME_VERSION.into(), name: "Ada".into(), grid_hash: 0xDEAD_BEEF_1234_5678 },
            Msg::Refuse { reason: "Version mismatch".into() },
            Msg::Welcome(Box::new(Welcome {
                id: 2,
                seed: 20261225,
                time: 123.25,
                spawn: [0.0, 0.6, 0.8, 101.01],
                saved: Some(save.clone()),
                gen_hashes: vec![1, 2, u64::MAX],
                host_name: "Host".into(),
                pvp: true,
                players: vec![(0, "Host".into()), (1, "Other".into())],
            })),
            Msg::Welcome(Box::new(Welcome {
                id: 1,
                seed: 7,
                time: 0.0,
                spawn: [1.0, 0.0, 0.0, 99.0],
                saved: None,
                gen_hashes: vec![],
                host_name: String::new(),
                pvp: false,
                players: vec![],
            })),
            Msg::Blocks { cells: vec![(0, 0), (12345678, 14), (u32::MAX, 255)] },
            Msg::InitDone,
            Msg::RequestChunks { ids: vec![0, 6743] },
            Msg::ChunkData { id: 42, data: rle_encode(&[1, 1, 1, 0, 0, 5]) },
            Msg::Snapshot {
                host_t: 12.5,
                time: 240.0,
                players: vec![p.clone(), NetPlayer { id: 0, ..p.clone() }],
                mobs: vec![NetMob { id: 9, kind: 1, pos: [3.0, 4.0, 5.0], heading: [1.0, 0.0, 0.0], health: 7.0, hurt: 0.2, speed: 1.4 }],
            },
            Msg::PlayerJoined { id: 4, name: "Guest".into() },
            Msg::PlayerLeft { id: 4, reason: "quit".into() },
            Msg::PlayerState { t: 3.25, p },
            Msg::Inventory { items: vec![(3, 64)], hotbar: [3, 0, 0, 0, 0, 0, 0, 0, 0] },
            Msg::SetBlock { cell: 77, expect: 3, block: 0 },
            Msg::HitMob { id: 9, damage: 4.0, from: [0.0, 1.0, 0.0] },
            Msg::HitPlayer { id: 1, damage: 2.0, from: [0.0, 0.0, 1.0] },
            Msg::Hurt { damage: 3.0, from: Some([1.0, 0.0, 0.0]) },
            Msg::Hurt { damage: 1.0, from: None },
            Msg::MobSound { kind: 0, pos: [0.5, 0.5, 0.5] },
            Msg::Notice { text: "Guest joined".into() },
            Msg::Bye,
        ]
    }

    #[test]
    fn every_message_round_trips() {
        let all = every_message();
        let mut tags: Vec<u8> = all.iter().map(|m| m.tag()).collect();
        tags.dedup();
        assert_eq!(tags.len(), 19, "a message type is missing from the test");
        let mut stream = Vec::new();
        for m in &all {
            let one = m.encode();
            let len = u32::from_le_bytes(one[..4].try_into().unwrap()) as usize;
            assert_eq!(len + 4, one.len());
            assert_eq!(&Msg::decode(&one[4..]).unwrap(), m);
            stream.extend_from_slice(&one);
        }
        // truncated frames are errors, not panics
        for m in &all {
            let one = m.encode();
            for cut in 5..one.len() {
                let _ = Msg::decode(&one[4..cut]);
            }
        }
        // known bytes: the layout must not depend on the platform
        let hello = Msg::Hello { protocol: 1, version: "v".into(), name: "n".into(), grid_hash: 2 }.encode();
        assert_eq!(hello, [23, 0, 0, 0, 1, b'H', b'X', b'R', b'B', 1, 0, 0, 0, 1, 0, b'v', 1, 0, b'n', 2, 0, 0, 0, 0, 0, 0, 0]);
        let blocks = Msg::Blocks { cells: vec![(0x01020304, 9)] }.encode();
        assert_eq!(blocks, [10, 0, 0, 0, 4, 1, 0, 0, 0, 4, 3, 2, 1, 9]);
        let f = Msg::HitMob { id: 1, damage: 1.0, from: [0.0, -2.0, 0.5] }.encode();
        assert_eq!(&f[9..13], &[0, 0, 0x80, 0x3f]);
    }

    #[test]
    fn hello_from_a_future_version_still_decodes_its_version() {
        let mut body = vec![1u8];
        body.extend_from_slice(&MAGIC);
        body.extend_from_slice(&99u32.to_le_bytes());
        body.extend_from_slice(&[3, 0, b'9', b'.', b'9']);
        body.extend_from_slice(&[0xFF; 3]); // fields this version does not know
        match Msg::decode(&body).unwrap() {
            Msg::Hello { protocol, version, .. } => {
                assert_eq!(protocol, 99);
                assert_eq!(version, "9.9");
            }
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn rle_and_hash() {
        let data: Vec<u8> = (0..6400).map(|i| if i % 128 < 90 { 1 } else { 0 }).collect();
        let enc = rle_encode(&data);
        assert!(enc.len() < 400);
        assert_eq!(rle_decode(&enc, 6400).unwrap(), data);
        assert!(rle_decode(&enc, 100).is_none());
        let mut a = Hasher64::new();
        a.bytes(&data);
        let mut b = Hasher64::new();
        b.bytes(&data);
        assert_eq!(a.finish(), b.finish());
        let mut c = Hasher64::new();
        let mut d2 = data.clone();
        d2[3000] ^= 1;
        c.bytes(&d2);
        assert_ne!(a.finish(), c.finish());
        // fixed value: the hash must be the same on every machine
        let mut h = Hasher64::new();
        h.bytes(b"hexorb");
        assert_eq!(h.finish(), Hasher64::known_hexorb());
    }

    #[test]
    fn discovery_finds_a_host_on_loopback() {
        let mut finder = Finder::new("127.0.0.1:0".parse().unwrap()).unwrap();
        let port = finder.local_port();
        let mut ann = Announcer::new(IpAddr::V4(Ipv4Addr::LOCALHOST), vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)]).unwrap();
        let b = Beacon { protocol: PROTOCOL, port: 47999, players: 2, name: "Host".into(), version: GAME_VERSION.into() };
        let t = Instant::now();
        while finder.found.is_empty() && t.elapsed() < Duration::from_secs(3) {
            ann.tick(&b);
            finder.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(finder.found.len(), 1);
        assert_eq!(finder.found[0].addr, "127.0.0.1:47999".parse().unwrap());
        assert_eq!(finder.found[0].beacon, b);
        assert!(Beacon::decode(b"not a beacon").is_none());
    }

    #[test]
    fn connection_errors_are_reported() {
        // port in use
        let l = listen("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = l.local_addr().unwrap();
        let e = listen(addr).err().unwrap();
        assert!(e.contains("in use"), "{e}");
        // nothing listening at the address
        drop(l);
        let rx = connect_async(addr.to_string());
        let r = rx.recv_timeout(Duration::from_secs(6)).unwrap();
        assert!(r.is_err());
        assert!(resolve("not an address at all").is_err());
        assert_eq!(resolve("10.0.0.5").unwrap(), "10.0.0.5:47800".parse().unwrap());
        assert_eq!(resolve("10.0.0.5:1234").unwrap(), "10.0.0.5:1234".parse().unwrap());
    }
}

#[cfg(test)]
impl Hasher64 {
    /// The value for b"hexorb", computed once by hand from the definition.
    fn known_hexorb() -> u64 {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let w = u64::from_le_bytes([b'h', b'e', b'x', b'o', b'r', b'b', 0, 0]) ^ (6u64 << 56);
        x = (x ^ w).wrapping_mul(0x0000_0100_0000_01B3 ^ 0xFF51_AFD7_ED55_8CCD).rotate_left(29);
        x ^= x >> 33;
        x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        x ^ (x >> 29)
    }
}
