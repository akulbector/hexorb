use super::*;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
