use super::*;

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
    /// the host has seen the guest's cuirass on its figure
    pub armour_seen: bool,
    /// step at which the guest arrived in the core through a well, and
    /// where this player was then
    pub arrived: Option<(u64, Vec3)>,
}

impl SmokeNet {
    pub fn new(host: bool) -> SmokeNet {
        SmokeNet {
            host,
            began: None,
            started: Instant::now(),
            mob_id: None,
            finished: false,
            shot: None,
            joined_at: None,
            bytes_at_join: (0, 0),
            frame_times: Vec::new(),
            armour_seen: false,
            arrived: None,
        }
    }
}

impl Game {
    /// Positions `blocks` ahead and `side` to the right of the player.
    fn tile_beside(&self, ahead: f32, side: f32) -> u32 {
        self.realm.world.grid.locate(self.ahead(ahead, side))
    }

    fn remote_head(&self) -> Option<Vec3> {
        self.remotes.first().map(|r| r.up * self.realm.world.spec().radius(r.y + 1.5))
    }

    /// One step of the network smoke script.
    pub fn smoke_net_step(&mut self) {
        let Some(mut sn) = self.smoke_net.take() else { return };
        if sn.began.is_none() {
            self.smoke_net_wait_join(&mut sn);
            self.smoke_net = Some(sn);
            return;
        }
        let j = self.sim_steps - sn.began.unwrap();
        let level = self.player.body.y.floor() as i32;
        if sn.host {
            self.smoke_net_host_step(&mut sn, j, level);
        } else {
            self.smoke_net_guest_step(&mut sn, j, level);
        }
        self.smoke_net = Some(sn);
    }

    fn smoke_net_wait_join(&mut self, sn: &mut SmokeNet) {
        let ready = match &self.role {
            Role::Host(h) => h.clients.iter().any(|c| c.last.is_some()),
            Role::Guest(g) => g.in_world_at.is_some() && !self.remotes.is_empty(),
            Role::Single => false,
        };
        if ready {
            sn.began = Some(self.sim_steps);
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
    }

    fn smoke_net_host_step(&mut self, sn: &mut SmokeNet, j: u64, level: i32) {
        if (20..=200).contains(&j)
            && !(100..=130).contains(&j)
            && let Some(p) = self.remote_head()
        {
            self.look_at(p);
        }
        match j {
            5 => {
                if let Role::Host(h) = &self.role
                    && let Some(cid) = h.clients.first().map(|c| c.id)
                {
                    self.give_guest_item(cid, craft::LAMP, 4);
                }
            }
            30 => {
                let t = self.tile_beside(0.0, 2.0);
                for k in level..level + 4 {
                    self.change_block(t, k, world::BRICK);
                }
                let w = self.tile_beside(3.0, -2.5);
                let h = self.realm.world.surface_height(w);
                self.change_block(w, h + 1, world::WATER);
                self.net_log(format!("host built a brick pillar at tile {t} and poured water at tile {w}"));
            }
            60 => {
                // a mossback between the two players
                if let Some(r) = self.remotes.first() {
                    let mid = (self.player.up() + r.up).normalize();
                    let t = self.realm.world.grid.locate(mid);
                    let y = self.realm.world.surface_height(t) as f32 + 1.01;
                    let i = self.realm.mobs.spawn(&self.realm.world, Kind::Mossback, self.realm.world.grid.center(t), y);
                    let id = self.realm.mobs.list[i].id;
                    sn.mob_id = Some(id);
                    self.net_log(format!("host spawned mossback {id}"));
                }
            }
            100..=130 => {
                if let Some(i) = self.realm.mobs.list.iter().position(|m| m.state.kind == Kind::Mossback) {
                    let p = self.realm.mobs.list[i].body.world_at(self.realm.world.spec(), 0.5);
                    self.look_at(p);
                    if j == 125 && self.target_mob == Some(i) {
                        self.pending_attack = true;
                    } else if j == 126 && self.attack_cd <= 0.0 {
                        // the ray missed: hit it directly so the test goes on
                        self.strike_mob(i, crate::combat::swing(craft::NOTHING, false, self.player.up()));
                    }
                }
            }
            190 => sn.shot = Some("smoke_net_host.png"),
            196 => {
                self.inv.add(craft::SHIELD, 1);
                let slot = self.inv.slots().iter().position(|s| s.is_some_and(|s| s.item == craft::SHIELD)).unwrap();
                self.inv.swap(slot, craft::OFF_HAND);
                self.hotbar = 0;
                self.mouse_right = true;
            }
            275 => self.mouse_right = false,
            200 => {
                let m: Vec<String> = self.realm.mobs.list.iter().map(|m| format!("{} {} health {:.1}", m.state.kind.name(), m.id, m.state.health)).collect();
                self.net_log(format!("host mobs: {}", m.join(", ")));
            }
            224 => {
                let r = self.remotes.first().expect("guest view");
                let dir = (r.up - r.heading.cross(r.up) * 2.75 / self.realm.world.spec().r_sea).normalize();
                let tile = self.realm.world.grid.locate(dir);
                let pos = dir * self.realm.world.spec().radius(self.realm.world.surface_height(tile) as f32 + 1.4);
                self.realm.drops.spawn(&self.realm.world, pos, craft::Stack::new(craft::FEATHER, 3).unwrap()).state.delay = 1.;
            }
            458 => {
                if let Role::Host(h)=&mut self.role && let Some(c)=h.clients.first_mut() {
                    c.needs.vitals.food=40.;
                    c.inv.add(craft::LOAF,1);
                    c.sync_inventory();
                }
            }
            700 => {
                // a lit well round the guest's feet, for it to go to the core
                let at = match &self.role {
                    Role::Host(h) => h.clients.first().and_then(|c| c.body.as_ref()).map(|b| (b.tile, b.y.floor() as i32)),
                    _ => None,
                };
                if let Some(c) = at {
                    self.build_well(c);
                    self.wells.record((crate::defs::realms::RealmId::SURFACE, c.0, c.1));
                    self.net_log(format!("host lit a well at the guest's feet, tile {} layer {}", c.0, c.1));
                }
            }
            226 => {
                // kit for the guest's armour and sling check
                let gid = self.remotes.first().expect("guest view").id;
                for (item, n) in [(craft::IRON_CUIRASS, 1), (craft::SLING, 1), (craft::SLING_STONE, 4)] {
                    self.give_guest_item(gid, item, n);
                }
            }
            _ => {}
        }
        if !sn.armour_seen && self.remotes.first().is_some_and(|r| r.armour[1] == craft::IRON_CUIRASS) {
            sn.armour_seen = true;
            self.net_log("host sees the guest's iron cuirass".into());
        }
        let guest_gone = matches!(&self.role, Role::Host(h) if h.clients.is_empty());
        if self.guest_realms() == [crate::defs::realms::RealmId::CORE] && sn.arrived.is_none() {
            sn.arrived = Some((j, self.player.body.dir));
            self.net_log("host on the surface with the guest in Cinderdeep".into());
        }
        if (j > 200 && guest_gone) || j > 1800 {
            sn.finished = true;
        }
    }

    fn smoke_net_guest_step(&mut self, sn: &mut SmokeNet, j: u64, level: i32) {
        if (20..=200).contains(&j)
            && !(80..=120).contains(&j)
            && let Some(p) = self.remote_head()
        {
            self.look_at(p);
        }
        match j {
            40 => {
                if let Some(slot) = self.inv.find_in_hotbar(craft::LAMP) {
                    self.hotbar = slot;
                }
                let t = self.tile_beside(0.0, 2.0);
                for k in level..level + 4 {
                    self.inv.take_from_slot(self.hotbar, 1);
                    self.change_block(t, k, world::LAMP);
                }
                let d = self.tile_beside(1.5, -1.5);
                let h = self.realm.world.surface_height(d);
                self.change_block(d, h, world::AIR);
                self.net_log(format!("guest built a lamp pillar at tile {t} and dug tile {d} layer {h}"));
            }
            80..=120 => {
                if let Some(i) = self.realm.mobs.list.iter().position(|m| m.state.kind == Kind::Mossback) {
                    let p = self.realm.mobs.list[i].body.world_at(self.realm.world.spec(), 0.5);
                    self.look_at(p);
                    if j == 100 {
                        if self.target_mob == Some(i) {
                            self.pending_attack = true;
                        } else {
                            self.strike_mob(i, crate::combat::swing(craft::NOTHING, false, self.player.up()));
                        }
                        self.net_log(format!("guest hit mob {}", self.realm.mobs.list[i].id));
                    }
                }
            }
            190 => sn.shot = Some("smoke_net_guest.png"),
            205 => {
                let m: Vec<String> = self.realm.mobs.list.iter().map(|m| format!("{} {} health {:.1}", m.state.kind.name(), m.id, m.state.health)).collect();
                self.net_log(format!("guest mobs: {}", m.join(", ")));
                let t = self.player.body.tile;
                let hash = format!("{:016x}", region_hash(&self.realm.world, t));
                if let Role::Guest(g) = &mut self.role {
                    g.conn.send(&Msg::Notice { text: format!("check {hash} {t}") });
                }
            }
            206..=244 => {
                if let Some(head) = self.remote_head() { self.look_at(head); }
                if j == 235 && self.remotes.iter().any(|r| r.guarding && r.off_hand == craft::SHIELD) {
                    sn.shot = Some("smoke_net_shield.png");
                }
            }
            245..=270 => {
                if let Some(d) = self.realm.drops.list.iter().find(|d| d.state.stack.item == craft::FEATHER) {
                    self.look_at(d.body.world_at(self.realm.world.spec(), 0.2));
                    if j == 265 {
                        sn.shot = Some("smoke_net_drop.png");
                    }
                }
            }
            275 => {
                let d = self.realm.drops.list.iter().find(|d| d.state.stack.item == craft::FEATHER).expect("guest sees dropped feathers");
                self.player = crate::player::Player::new(&self.realm.world, d.body.dir, d.body.y + 0.1);
            }
            330 => {
                assert_eq!(self.inv.count(craft::FEATHER), 3);
                assert!(!self.realm.drops.list.iter().any(|d| d.state.stack.item == craft::FEATHER));
                self.net_log("guest received all three feathers and the stack disappeared".into());
                self.hotbar = self.inv.find_in_hotbar(craft::IRON_CUIRASS).expect("cuirass from the host");
                self.pending_place = true;
            }
            340 => {
                self.hotbar = self.inv.find_in_hotbar(craft::SLING).expect("sling from the host");
                self.player.pitch = 0.3;
                self.mouse_right = true;
            }
            // the sling takes 0.8 s to draw fully
            400 => self.mouse_right = false,
            450 => {
                assert_eq!(self.inv.worn()[1], craft::IRON_CUIRASS);
                assert_eq!(self.inv.count(craft::SLING_STONE), 3, "the host took one stone");
                self.net_log("guest wears the cuirass and the host took one sling stone".into());
            }
            518 => {
                self.hotbar=self.inv.find_in_hotbar(craft::LOAF).expect("loaf from host");
                assert!(self.needs.vitals.food<41.);
                self.mouse_right=true;
            }
            620 => {
                self.mouse_right=false;
                assert_eq!(self.inv.count(craft::LOAF),0);
                assert!((59. ..62.).contains(&self.needs.vitals.food));
                self.net_log("host consumed the loaf and synchronized hunger".into());
            }
            _ => {}
        }
        if j > 620 {
            self.smoke_net_guest_well(sn, j);
        }
    }

    /// After the other checks: the guest goes through the well the host
    /// lit, walks about in the core and ends the run.
    fn smoke_net_guest_well(&mut self, sn: &mut SmokeNet, j: u64) {
        let core = crate::defs::realms::RealmId::CORE;
        if sn.finished {
            return;
        }
        match sn.arrived {
            None if self.realm.id == core && self.travel.is_none() => {
                sn.arrived = Some((j, self.player.body.dir));
                let checks = match &self.role {
                    Role::Guest(g) => g.checks_wanted,
                    _ => 0,
                };
                self.net_log(format!("guest arrived in Cinderdeep through the host's well; {checks} region checks pending"));
            }
            None if j > 1500 => {
                self.net_log("FAILED: the guest never arrived in Cinderdeep".into());
                sn.finished = true;
            }
            Some((a, _)) if j < a + 120 => {}
            Some((_, from)) => {
                let w = &self.realm.world;
                let below = w.get(self.player.body.tile, self.player.body.y.floor() as i32 - 1);
                let moved = w.spec().blocks_between(from, self.player.body.dir);
                self.net_log(format!("guest walked {moved:.1} blocks in Cinderdeep and stands on {}", below.def().name));
                sn.finished = true;
            }
            None => {}
        }
    }
}
