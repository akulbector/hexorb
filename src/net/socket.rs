use super::*;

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
            let len = u32::from_le_bytes([self.rbuf[o], self.rbuf[o + 1], self.rbuf[o + 2], self.rbuf[o + 3]]) as usize;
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

#[cfg(test)]
mod tests {
    use super::*;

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
