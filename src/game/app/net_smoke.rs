use super::*;

/// Kills the guest process of `--smoke-test-net` if the host exits first.
pub(super) struct ChildGuard(pub(super) Option<std::process::Child>);

impl ChildGuard {
    pub(super) fn wait(&mut self, max: Duration) -> Option<std::process::ExitStatus> {
        let t = Instant::now();
        while let Some(c) = &mut self.0 {
            if let Ok(Some(st)) = c.try_wait() {
                self.0 = None;
                return Some(st);
            }
            if t.elapsed() > max {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl App {
    pub(super) fn spawn_smoke_guest(&mut self) {
        let Some(Role::Host(h)) = self.game.as_ref().map(|g| &g.role) else { return };
        let addr = h.address.clone();
        let exe = std::env::current_exe().expect("current exe");
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--smoke-test-net-guest", "--join", &addr, "--name", "Guest"]);
        if self.cli.window {
            cmd.arg("--window");
        }
        match cmd.spawn() {
            Ok(c) => {
                println!("[host] started the guest process (pid {}) joining {addr}", c.id());
                self.child = ChildGuard(Some(c));
            }
            Err(e) => {
                println!("[host] FAILED to start the guest process: {e}");
                self.done = true;
            }
        }
    }
}

/// Numbers printed at the end of each side of `--smoke-test-net`.
pub(super) fn net_smoke_results(game: &mut Game, startup_ms: f64) {
    let who = if game.role.is_guest() { "guest" } else { "host" };
    let Some(sn) = &game.smoke_net else { return };
    let (sent, recv) = game.net_bytes();
    let secs = sn.joined_at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0).max(0.001);
    let (s0, r0) = sn.bytes_at_join;
    let mut ft = sn.frame_times.clone();
    let skip = ft.len().min(10);
    ft.drain(..skip);
    ft.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = if ft.is_empty() { 0.0 } else { ft.iter().sum::<f32>() / ft.len() as f32 };
    let p95 = ft.get((ft.len() as f32 * 0.95) as usize).copied().unwrap_or(0.0);
    let max = ft.last().copied().unwrap_or(0.0);
    println!("[{who}] --- net smoke results ---");
    println!("[{who}] startup {startup_ms:.0} ms (world, meshing and, for the guest, joining)");
    match &game.role {
        Role::Guest(g) => println!("[{who}] join time {:.0} ms from connect to standing in the edited world; {}", g.join_ms.unwrap_or(-1.0), g.world_check),
        Role::Host(h) => {
            for c in &h.clients {
                println!("[{who}] guest {} was in the world {:.0} ms after its Hello", c.name, c.join_ms.unwrap_or(-1.0));
            }
        }
        Role::Single => {}
    }
    println!("[{who}] bytes: sent {sent}, received {recv} in total; while playing {:.0} B/s sent, {:.0} B/s received over {secs:.1} s", (sent - s0.min(sent)) as f64 / secs, (recv - r0.min(recv)) as f64 / secs);
    println!("[{who}] frame time avg {avg:.2} ms, p95 {p95:.2} ms, max {max:.2} ms over {} frames ({} simulation steps)", ft.len(), game.sim_steps);
    let mb = rss_mb().unwrap_or(0.0);
    let (cur, peak) = footprint_mb();
    println!("[{who}] resident memory {mb:.0} MB, phys_footprint {cur:.0} MB (peak {peak:.0} MB)");
    println!("[{who}] mobs {}, players seen {}, edits {}", game.realm.mobs.list.len(), game.remotes.len(), game.realm.world.edits.len());
}
