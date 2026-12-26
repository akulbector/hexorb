use super::*;

#[derive(Default)]
pub(super) struct SmokeState {
    pub shot: Option<&'static str>,
    pub dig_shot_done: bool,
    pub log: Vec<String>,
    pub combat_log: usize,
    pub ember_shot: bool,
    pub crowd_y: f32,
    pub fluid_test: Option<(u32, u32)>,
    pub frame_times: Vec<f32>,
    pub update_times: Vec<f32>,
    pub acquire_times: Vec<f32>,
    pub encode_times: Vec<f32>,
    pub drawn_quads_hist: Vec<f32>,
    pub fluid_times: Vec<f32>,
    pub remesh_times: Vec<f32>,
    /// the short run for sizes other than Standard
    pub size: super::smoke_size::SizeRun,
    /// the short run of the core realm
    pub realm: super::smoke_realm::RealmRun,
}

#[cfg(target_os = "macos")]
pub(super) fn footprint_mb() -> (f64, f64) {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut buf = [0u64; 40];
    let rc = unsafe { proc_pid_rusage(std::process::id() as i32, 4, buf.as_mut_ptr()) };
    if rc == 0 {
        (buf[9] as f64 / (1024.0 * 1024.0), buf[30] as f64 / (1024.0 * 1024.0))
    } else {
        (0.0, 0.0)
    }
}

/// Linux has no phys_footprint; report resident memory now and at its peak
/// (VmRSS and VmHWM from /proc/self/status) instead.
#[cfg(not(target_os = "macos"))]
pub(super) fn footprint_mb() -> (f64, f64) {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| -> f64 {
        s.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<f64>().ok())
            .map(|kb| kb / 1024.0)
            .unwrap_or(0.0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

pub(super) fn rss_mb() -> Option<f64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.trim().parse::<f64>().ok().map(|kb| kb / 1024.0)
}

impl Game {
    /// Point the camera at a world position.
    pub(super) fn look_at(&mut self, p: Vec3) {
        let v = (p - self.player.eye_world(self.realm.world.spec())).normalize();
        let up = self.player.up();
        self.player.heading = v - up * v.dot(up);
        self.player.fix_heading();
        self.player.pitch = v.dot(up).clamp(-0.99, 0.99).asin();
    }

    /// Direction `blocks` ahead of the player along the heading.
    pub(super) fn ahead(&self, blocks: f32, side: f32) -> Vec3 {
        let up = self.player.up();
        let m = self.player.heading * blocks + self.player.right() * side;
        let axis = up.cross(m.normalize()).normalize();
        glam::Quat::from_axis_angle(axis, m.length() / self.realm.world.spec().r_sea) * up
    }

    pub(super) fn smoke_script(&mut self) {
        if self.smoke_state.size.on {
            return self.size_script();
        }
        if self.smoke_state.realm.on {
            return self.realm_script();
        }
        let n = self.frame_no;
        if let Some((_, p)) = self.dig
            && p >= 0.5
            && !self.smoke_state.dig_shot_done
        {
            self.smoke_state.dig_shot_done = true;
            self.smoke_state.shot = Some("smoke_dig.png");
            self.smoke_state.log.push(format!("dig shot: progress {p:.2}, damage stage {} of {}", mesh::dig_stage(p) + 1, mesh::DIG_STAGES));
        }
        match n {
            145..=222 => self.smoke_dig_and_place(n),
            230 | 245 => self.smoke_craft_phase(n),
            248..=336 => self.smoke_mob_phase(n),
            340..=441 => self.smoke_fluid_phase(n),
            475..=575 => self.smoke_swim_and_pentagon(n),
            592 | 602 => self.smoke_inventory_phase(n),
            ROUTE_FRAMES => self.smoke_drops(),
            634 => self.smoke_state.shot = Some("smoke_drops.png"),
            640 => self.smoke_crowd(),
            700 => self.smoke_state.shot = Some("smoke_crowd.png"),
            n if n >= SMOKE_FRAMES => self.combat_script(n - SMOKE_FRAMES),
            _ => {}
        }
    }

    fn smoke_dig_and_place(&mut self, n: u32) {
        match n {
            145 => self.player.pitch = -0.7,
            150 => self.mouse_left = true,
            215 => self.mouse_left = false,
            220 => {
                if let Some(slot) = self.inv.find_in_hotbar(craft::DIRT) {
                    self.hotbar = slot;
                    let before = self.inv.count(craft::DIRT);
                    self.pending_place = true;
                    self.smoke_state.log.push(format!("place: holding Dirt x{before}"));
                } else {
                    panic!("mined dirt did not reach the hotbar before placement");
                }
            }
            222 => self.smoke_state.log.push(format!("after place: Dirt x{}", self.inv.count(craft::DIRT))),
            _ => {}
        }
    }

    fn smoke_craft_phase(&mut self, n: u32) {
        if n == 230 {
            for (i, c) in [(craft::LOG, 2), (craft::STONE, 6), (craft::GLIMMER, 5), (craft::SNOW, 4)] {
                self.inv.add(i, c);
            }
            self.craft_open = true;
            for r in [0usize, 0, 1, 1, 2, 4, 5, 7, 8] {
                let ok = self.craft(r);
                self.smoke_state.log.push(format!("craft '{}': {}", craft::recipe_text(&RECIPES[r]), if ok { "ok" } else { "FAILED" }));
            }
            self.choose_pattern(2);
            return;
        }
        self.close_craft();
        let inv: Vec<String> = self.inv.items().iter().map(|(i, c)| format!("{} x{c}", i.name())).collect();
        self.smoke_state.log.push(format!("inventory after crafting: {}", inv.join(", ")));
        self.smoke_state.log.push(format!(
            "dig time for stone: hand {:.2} s, wood pick {:.2} s, stone pick {:.2} s, glimmer pick {:.2} s",
            craft::dig_time(world::STONE, NOTHING),
            craft::dig_time(world::STONE, craft::WOOD_PICK),
            craft::dig_time(world::STONE, craft::STONE_PICK),
            craft::dig_time(world::STONE, craft::GLIMMER_PICK)
        ));
        if let Some(slot) = self.inv.find_in_hotbar(craft::GLIMMER_PICK) {
            self.hotbar = slot;
        }
    }

    fn smoke_mob_phase(&mut self, n: u32) {
        match n {
            248 => {
                // move to open, level grass so the creatures are in view
                let w = &self.realm.world;
                let open = |t: u32| {
                    let h = w.surface_height(t);
                    w.get(t, h) == world::GRASS
                        && w.grid.ring(t, 4).iter().all(|&n| (w.surface_height(n) - h).abs() <= 1 && w.get(n, w.surface_height(n)) == world::GRASS)
                };
                if let Some(t) = bfs(w, self.player.body.tile, 40_000, open) {
                    let h = self.realm.world.surface_height(t) as f32 + 1.01;
                    let heading = self.player.heading;
                    self.player = Player::new(&self.realm.world, self.realm.world.grid.center(t), h);
                    self.player.heading = heading;
                    self.player.fix_heading();
                    self.smoke_state.log.push(format!("moved to open grass at tile {t}"));
                }
            }
            250 => {
                self.time = noon_at(self.player.up());
                for (kind, dist, side) in [(Kind::Mossback, 3.5, -0.8), (Kind::Gloomstalker, 5.5, 1.3)] {
                    let d = self.ahead(dist, side);
                    let t = self.realm.world.grid.locate(d);
                    let y = self.realm.world.surface_height(t) as f32 + 1.5;
                    self.realm.mobs.spawn(&self.realm.world, kind, d, y);
                }
                self.smoke_state.log.push(format!("spawned {} mobs in front of the player", self.realm.mobs.list.len()));
            }
            251..=262 => {
                if let Some(m) = self.realm.mobs.list.first() {
                    let p = m.body.world_at(self.realm.world.spec(), 0.2);
                    let q = self.realm.mobs.list.last().map(|x| x.body.world_at(self.realm.world.spec(), 1.0)).unwrap_or(p);
                    self.look_at((p + q) * 0.5);
                }
            }
            290..=335 => {
                if let Some(m) = self.realm.mobs.list.iter().find(|m| m.state.kind == Kind::Gloomstalker) {
                    let p = m.body.world_at(self.realm.world.spec(), 1.2);
                    self.look_at(p);
                }
                if n.is_multiple_of(8) {
                    self.pending_attack = true;
                }
            }
            336 => {
                self.smoke_state.log.push(format!(
                    "after the fight: health {:.0}/{MAX_HEALTH}, mobs died {}, mobs left {}",
                    self.player.health,
                    self.kills,
                    self.realm.mobs.list.len()
                ));
            }
            _ => {}
        }
    }

    fn smoke_fluid_phase(&mut self, n: u32) {
        match n {
            340 => {
                // flatten a patch of ground, then put a lava pool and a
                // water source on it 5 blocks apart
                let level = self.player.body.y.floor() as i32 - 1;
                let center = self.realm.world.grid.locate(self.ahead(4.0, 0.0));
                for t in self.realm.world.grid.ring(center, 8) {
                    for k in level - 3..level + 8 {
                        let b = if k < level { world::DIRT } else if k == level { world::GRASS } else { AIR };
                        if self.realm.world.get(t, k) != b {
                            self.realm.world.set_edit(t, k, b);
                        }
                    }
                }
                self.player.body.y = level as f32 + 1.01;
                self.player.body.vy = 0.0;
                let la = self.realm.world.grid.locate(self.ahead(3.0, 0.0));
                let wa = self.realm.world.grid.locate(self.ahead(8.0, 0.0));
                let pool = self.realm.world.grid.ring(la, 1);
                for &t in &pool {
                    self.realm.world.set_edit(t, level + 1, world::LAVA);
                }
                self.realm.world.set_edit(wa, level + 1, world::WATER);
                self.smoke_state.fluid_test = Some((la, wa));
                self.smoke_state.log.push(format!(
                    "fluids: flattened ground at layer {level}, lava pool of {} sources and a water source 5 blocks apart on layer {}",
                    pool.len(),
                    level + 1
                ));
            }
            341..=440 => {
                if let Some((la, wa)) = self.smoke_state.fluid_test {
                    let a = self.realm.world.grid.center(la) * self.realm.world.spec().radius(self.player.body.y);
                    let b = self.realm.world.grid.center(wa) * self.realm.world.spec().radius(self.player.body.y);
                    self.look_at(a * 0.55 + b * 0.45);
                    self.player.pitch = self.player.pitch.min(-0.45);
                }
            }
            441 => {
                if let Some((la, _)) = self.smoke_state.fluid_test {
                    let area = self.realm.world.grid.ring(la, 9);
                    let (mut wc, mut lc) = (0, 0);
                    for &t in &area {
                        for k in self.realm.world.spec().sea_level - 10..self.realm.world.spec().layers {
                            let b = self.realm.world.get(t, k);
                            wc += is_water(b) as usize;
                            lc += is_lava(b) as usize;
                        }
                    }
                    self.smoke_state.log.push(format!(
                        "fluids after 1.7 s: {wc} water cells, {lc} lava cells nearby, {} lava cells turned to stone, active fluid cells {}",
                        self.realm.world.stone_made,
                        self.realm.world.active_fluid_cells()
                    ));
                }
            }
            _ => {}
        }
    }

    fn smoke_swim_and_pentagon(&mut self, n: u32) {
        match n {
            475 => {
                let start = self.player.body.tile;
                let w = &self.realm.world;
                if let Some(t) = bfs(w, start, 250_000, |t| w.surface_height(t) == self.realm.world.spec().sea_level && w.get(t, self.realm.world.spec().sea_level - 3) == world::WATER) {
                    self.player = Player::new(&self.realm.world, self.realm.world.grid.center(t), self.realm.world.spec().sea_level as f32 - 3.0);
                    self.player.health = MAX_HEALTH;
                    self.smoke_state.log.push(format!("swim test start: layer {:.2}", self.player.body.y));
                }
            }
            476 => self.smoke_state.log.push(format!("swim test: in water {}", self.player.body.in_water)),
            477 => self.smoke_state.shot = Some("smoke_underwater.png"),
            478 => self.smoke_state.log.push(format!(
                "underwater shot: feet {:.2} below the surface, eye under water {}",
                self.player.body.fluid_depth,
                self.eye_fluid == Some(false)
            )),
            533 => self.smoke_state.shot = Some("smoke_wading.png"),
            534 => self.smoke_state.log.push(format!(
                "chest-deep shot: feet {:.2} below the surface, in water {}, eye under water {}",
                self.player.body.fluid_depth,
                self.player.body.in_water,
                self.eye_fluid == Some(false)
            )),
            535 => {
                let p = &self.player.body;
                self.smoke_state.log.push(format!("swim test end: layer {:.2}, in water {}", p.y, p.in_water));
                let pent = (0..self.realm.world.spec().tile_count() as u32).find(|&t| self.realm.world.grid.is_pentagon(t) && is_dry_land(&self.realm.world, t)).unwrap_or(0);
                let h = self.realm.world.surface_height(pent) as f32 + 1.01;
                self.player = Player::new(&self.realm.world, self.realm.world.grid.center(pent), h);
                self.player.pitch = -0.3;
                self.smoke_state.fluid_test = Some((pent, pent));
                self.smoke_state.log.push(format!(
                    "pentagon test start: tile {pent} sides {} layer {h:.2} top block {}",
                    self.realm.world.grid.sides(pent),
                    self.realm.world.get(pent, h as i32 - 1)
                ));
            }
            560 => {
                let p = &self.player;
                let pent = self.smoke_state.fluid_test.map(|f| f.0).unwrap_or(0);
                let d = p.up().angle_between(self.realm.world.grid.center(pent)) * self.realm.world.spec().r_sea;
                self.smoke_state.log.push(format!(
                    "pentagon test end: walked {:.1} blocks, tile {} sides {} layer {:.2} on ground {}",
                    d,
                    p.body.tile,
                    self.realm.world.grid.sides(p.body.tile),
                    p.body.y,
                    p.body.on_ground
                ));
            }
            561 => {
                self.player.flying = true;
                self.player.body.y = self.realm.world.spec().sea_level as f32 + 45.0;
                self.player.pitch = -0.6;
                self.time = noon_at(self.player.up()) - DAY_LENGTH * 0.06;
            }
            575 => self.orbit = true,
            _ => {}
        }
    }

    fn smoke_inventory_phase(&mut self, n: u32) {
        if n == 602 {
            self.close_craft();
            return;
        }
        self.orbit = false;
        self.inv = Inventory::new();
        for stack in [
            craft::Stack::with_durability(craft::IRON_PICK, 1, 95).unwrap(),
            craft::Stack::with_durability(craft::IRON_SWORD, 1, 195).unwrap(),
            craft::Stack::with_durability(craft::GLIMMER_AXE, 1, 290).unwrap(),
            craft::Stack::with_durability(craft::STONE_SHOVEL, 1, 28).unwrap(),
        ] {
            self.inv.add_stack(stack);
        }
        for (item, count) in [
            (craft::STONE, 64),
            (craft::PLANKS, 42),
            (craft::STICK, 18),
            (craft::IRON_BAR, 11),
            (craft::GLIMMER, 7),
            (craft::RAW_IRON, 14),
            (craft::FURNACE, 1),
            (craft::DIRT, 35),
        ] {
            self.inv.add(item, count);
        }
        let split_ok = self.inv_split(4, 15);
        let swap_ok = self.inv_swap(5, 18);
        self.hotbar = 0;
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.inv_ui.slot_cursor = 0;
        self.smoke_state.log.push(format!(
            "inventory check: split={split_ok} swap={swap_ok} slot0={:?} slot4={:?} slot15={:?}",
            self.inv.slot(0),
            self.inv.slot(4),
            self.inv.slot(15)
        ));
    }

    pub(super) fn circumnavigation_test(world: &World) -> String {
        let start_dir = Vec3::new(0.1, 0.2, 1.0).normalize();
        let mut p = Player::new(world, start_dir, world.spec().layers as f32 - 1.0);
        p.flying = true;
        let start = p.up();
        let input = Input { forward: 1.0, ..Input::none() };
        let mut travelled = 0.0f32;
        let mut prev = start;
        let mut closest = f32::MAX;
        let mut tiles = HashSet::new();
        for _ in 0..200_000 {
            p.update(world, &input, 1.0 / 60.0);
            let up = p.up();
            travelled += prev.angle_between(up);
            prev = up;
            tiles.insert(p.body.tile);
            if travelled > std::f32::consts::PI * 1.5 {
                closest = closest.min(up.angle_between(start));
                if travelled > std::f32::consts::TAU + 0.3 {
                    break;
                }
            }
        }
        format!(
            "circumnavigation (flying): travelled {:.2} rad over {} tiles, closest return to start {:.3} blocks",
            travelled,
            tiles.len(),
            closest * world.spec().r_sea
        )
    }
}

/// Print the numbers and checks at the end of `--smoke-test`.
/// `t` is (startup, grid, worldgen, meshing) in ms.
pub(super) fn smoke_results(t: (f64, f64, f64, f64), game: &mut Game, renderer: &Renderer) {
    let stats = |v: &[f32]| {
        let v = &v[10..];
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        let mut s = v.to_vec();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (avg, s[(s.len() as f32 * 0.95) as usize], s[s.len() - 1])
    };
    let (avg, p95, _) = stats(&game.smoke_state.frame_times);
    let (uavg, up95, umax) = stats(&game.smoke_state.update_times);
    println!("--- smoke test results ---");
    for l in &game.smoke_state.log {
        println!("{l}");
    }
    println!("{}", Game::circumnavigation_test(&game.realm.world));
    let tmp = "smoke_save_test.bin";
    let state = game.save_state();
    let ok = game.realm.world.save(tmp, &state, &[], &game.realm.entities(true)).is_ok();
    let back = World::read_save(tmp);
    let _ = std::fs::remove_file(tmp);
    match back {
        Some(f) if ok => println!(
            "save/load: wrote {} edits, read back {} edits, seed match {}, player/inventory match {}",
            game.realm.world.edits.len(),
            f.edits.len(),
            f.seed == game.realm.world.seed,
            f.state == state
        ),
        _ => println!("save/load: FAILED"),
    }
    println!(
        "world: {} tiles ({} pentagons) x {} layers = {} blocks",
        game.realm.world.spec().tile_count(),
        (0..game.realm.world.spec().tile_count() as u32).filter(|&t| game.realm.world.grid.is_pentagon(t)).count(),
        game.realm.world.spec().layers,
        game.realm.world.spec().tile_count() * game.realm.world.spec().layers as usize
    );
    println!("surface radius {:.1} blocks, circumference {:.0} blocks", game.realm.world.spec().r_sea, game.realm.world.spec().circumference());
    println!(
        "startup {:.0} ms: grid {:.0} ms, worldgen {:.0} ms, initial meshing + upload {:.0} ms",
        t.0, t.1, t.2, t.3
    );
    let (oslabs, wslabs) = renderer.slab_counts();
    println!(
        "chunks with meshes {} / {}, quads {}, chunks drawn last frame {}, draw calls last frame {}, slabs {oslabs}+{wslabs}, shadow {:.1} MB, particles {:.0} KB",
        renderer.loaded_chunks(),
        mesh::chunk_keys(&game.realm.world).count(),
        renderer.total_quads,
        renderer.drawn_chunks,
        renderer.draw_calls,
        renderer.shadow_gpu_bytes() as f64 / (1024.0 * 1024.0),
        renderer.particle_gpu_bytes() as f64 / 1024.0
    );
    println!("frame time (incl. vsync wait) avg {avg:.2} ms, p95 {p95:.2} ms, frames {}", game.frame_no);
    println!("CPU update+HUD+mob mesh per frame avg {uavg:.2} ms, p95 {up95:.2} ms, max {umax:.2} ms");
    let (eavg, ep95, _) = stats(&game.smoke_state.encode_times);
    let (aavg, ap95, _) = stats(&game.smoke_state.acquire_times);
    let (qavg, qp95, qmax) = stats(&game.smoke_state.drawn_quads_hist);
    let (favg, _, fmax) = stats(&game.smoke_state.fluid_times);
    let (ravg, _, rmax) = stats(&game.smoke_state.remesh_times);
    println!("render: encode+submit avg {eavg:.2} ms (p95 {ep95:.2}), waiting for the next swapchain image avg {aavg:.2} ms (p95 {ap95:.2})");
    println!("drawn quads per frame: avg {:.0}, p95 {:.0}, max {:.0}, last {}", qavg, qp95, qmax, renderer.drawn_quads);
    println!("update breakdown: fluids avg {favg:.3} ms (max {fmax:.2}), remesh avg {ravg:.3} ms (max {rmax:.2})");
    let gpu_times = renderer.read_gpu_times_ms();
    if gpu_times.len() > 20 {
        let (gavg, gp95, gmax) = stats(&gpu_times);
        println!("GPU render pass time: avg {gavg:.2} ms, p95 {gp95:.2} ms, max {gmax:.2} ms (samples {})", gpu_times.len());
    } else {
        println!("GPU render pass time: unavailable (samples {})", gpu_times.len());
    }
    let lstats = renderer.layer_stats();
    for (cy, (cnt, oq, wq)) in lstats.iter().enumerate().take(game.realm.world.chunks_y()) {
        println!("  layer cy={cy} (k={}..{}): chunks={cnt}, opaque_quads={oq}, water_quads={wq}", cy * 16, (cy + 1) * 16);
    }
    println!("mobs alive {}, sound: {}", game.realm.mobs.list.len(), game.audio.status);
    print_light_figures(game);
    if let Some(mb) = rss_mb() {
        let (cur, peak) = footprint_mb();
        println!("resident memory {mb:.0} MB, phys_footprint {cur:.0} MB (peak {peak:.0} MB)");
    }
}

/// Light memory, cells still waiting, and what lighting one region costs
/// the worker that generates it.
pub(super) fn print_light_figures(game: &Game) {
    let regions = game.realm.world.loaded_count().max(1);
    let bytes = game.realm.world.light_bytes();
    println!("light: {:.1} MB for {regions} regions ({:.0} KB each), {} cells waiting", bytes as f64 / 1048576.0, bytes as f64 / 1024.0 / regions as f64, game.realm.world.light_pending());
    let first = game.realm.world.loaded_regions().next();
    if let Some((region, geo)) = first.and_then(|r| Some((game.realm.world.region(r)?.clone(), game.realm.world.grid.region_geo(r)?))) {
        // what the worker spends lighting a region it has just generated
        let mut region = region;
        let start = Instant::now();
        world::light::light_region(&mut region, geo, game.realm.world.spec().layers as usize);
        println!("light: one region lights in {:.1} ms", start.elapsed().as_secs_f64() * 1000.);
    }
}
