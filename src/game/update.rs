use super::*;

impl Game {
    /// Play a creature's sound, quieter with distance from the camera, and
    /// show the shards of a burst. Host and guests both call this.
    pub(super) fn hear_mob(&mut self, kind: Kind, pos: Vec3, cry: mobs::Cry) {
        let d = (pos - self.player.eye_world(self.realm.world.spec())).length();
        let g = (1.0 - d / 30.0).max(0.0);
        if let Some(s) = cry.sound(kind, g).filter(|_| g > 0.0) {
            self.audio.play(s);
        }
        if cry == mobs::Cry::Release && kind.def().behaviour == crate::defs::creatures::Behaviour::Ambush {
            self.particles.emit(
                crate::particles::ParticleKind::ShardBurst,
                pos,
                None,
                self.settings.particles,
                self.player.body.tile,
            );
        }
    }

    /// Holding the right button with a sword raises it to guard.
    pub(super) fn guarding(&self) -> bool {
        let held = self.held().def();
        let shield = self.inv.off_hand().def().shield && held.draw == 0. && held.nutrition == 0;
        (self.held().is_sword() || shield) && self.mouse_right && !self.craft_open && !self.pause_open && !self.settings_open && !self.help
    }

    fn can_be_hurt(&self) -> bool {
        let flying = self.player.flying && !self.smoke;
        let immune = self.spectator || self.creative || flying || self.safe_hidden();
        self.here() && !immune
    }

    /// Lose health from any cause, pushed away from `push` (a direction
    /// and a knockback). On a guest the host has already checked the hit.
    pub(super) fn hurt(&mut self, amount: f32, push: Option<(Vec3, f32)>) {
        if !self.can_be_hurt() {
            return;
        }
        // the world does not pause while crafting or on LAN, so a hit closes the screen
        self.help = false;
        self.close_craft();
        self.close_pause();
        self.wake();
        self.player.health -= amount * self.rules.damage();
        self.player.hurt_timer = 0.45;
        self.player.guard = combat::Guard(combat::RULES.player_invulnerable);
        self.recovery.fought();
        self.audio.play(Sfx::Hurt);
        if let Some((from, knockback)) = push {
            combat::knock(&mut self.player.body, from, knockback);
        }
    }

    /// A hit from a creature or another player, ignored while the player
    /// is still invulnerable from the last one. Returns whether it landed.
    pub(super) fn strike(&mut self, blow: combat::Blow) -> bool {
        self.receive_hit(blow, false)
    }

    pub(super) fn receive_hit(&mut self, blow: combat::Blow, arrow: bool) -> bool {
        if !self.can_be_hurt() || !self.player.guard.admit(combat::RULES.player_invulnerable) {
            return false;
        }
        let guarding = self.guarding();
        let (blow, blocked) = combat::defend(&mut self.inv, blow, guarding, self.player.up(), self.player.heading, arrow);
        if blocked && self.inv.off_hand() == craft::NOTHING { self.audio.play(Sfx::ToolBreak); }
        if blow.damage == 0. { return false; }
        let (damage, broken) = combat::absorb(&mut self.inv, blow.damage * self.needs.vitals.effects.damage());
        self.hurt(damage, Some((blow.from, blow.knockback)));
        for b in broken {
            self.audio.play(Sfx::ToolBreak);
            self.say(format!("{} broke", b.name()));
        }
        true
    }

    /// The player died: back to their bed or the world's spawn point,
    /// which are always on the surface.
    pub(super) fn respawn(&mut self) {
        self.leave_raft();
        self.leave_cart();
        self.deaths += 1;
        if !self.role.is_guest() { self.stats.add("",5,1); }
        if !self.role.is_guest() {
            self.realm.motes.death(&self.realm.world, &self.player.body, &mut self.needs.vitals);
            if !self.rules.on(0) { self.realm.drops.spill(&self.realm.world,&self.player.body,&mut self.inv); }
        }
        self.needs = Default::default();
        let home = crate::defs::realms::RealmId::SURFACE;
        let moved = self.realm.id != home;
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&crate::net::Msg::Respawned);
        }
        if moved {
            self.enter_realm(home, self.spawn.0, self.spawn.1);
            // on a planet that streams, the land at home is loaded now so
            // the player does not wake over nothing
            self.load_land_round_player();
        }
        self.player = Player::new(&self.realm.world, self.spawn.0, self.spawn.1);
        self.player.health = MAX_HEALTH;
        self.dig = None;
        self.mouse_left = false;
        self.mouse_right = false;
        self.drawn = 0.0;
        self.wake();
        self.particles.clear();
        self.close_craft();
        self.close_pause();
        // stalkers near the spawn point are removed (on a guest the host does
        // it), and for a few seconds no stalker targets or hurts the player
        self.realm.mobs.clear_stalkers_near(self.realm.world.spec(), self.player.body.dir);
        self.safe = mobs::SAFE_TIME;
        // a well built on the spawn point must not take the player straight
        // back down; they have to step out of its light and in again
        self.well_lock = true;
        if moved {
            self.guest_check_held_regions();
        }
        self.message.1 = 0.;
        self.chat.entry = None;
        if !self.role.is_guest() { self.announce(format!("{} died", self.name)); }
    }

    /// One simulation step of `dt` seconds (always STEP outside tests).
    pub(super) fn update(&mut self, dt: f32) {
        if self.is_paused() {
            return;
        }
        if self.smoke && self.smoke_net.is_none() {
            self.smoke_script();
        }
        if self.smoke_net.is_some() {
            self.smoke_net_step();
        }
        let guest = self.role.is_guest();
        let input = if self.travel.is_some() || self.ending.is_some() { Input::none() } else { self.input() };
        let input = self.update_sleep(input, dt);
        let input = self.sprint_input(input, dt);
        let input = self.flight_input(input, dt);
        self.step_glide(dt);
        if self.spectator { self.observe(input,dt); } else {
            let old=self.player.up();
            self.move_player(&input, dt, guest);
            if !guest {
                let ridden=self.riding_raft() || self.riding_cart() || self.realm.mobs.mount_of(0).is_some();
                self.stats.travel("",self.realm.world.spec().blocks_between(old,self.player.up()),ridden,self.player.flying || self.player.gliding);
            }
            self.check_well();
        }
        self.step_travel(dt);
        self.advance_world(guest, dt);
        self.step_storm(guest, dt);

        self.update_mobs(dt, guest);
        self.update_drops(dt);
        self.fireworks.retain_mut(|f| { f.age+=dt; f.age<2.4 });
        self.update_shots(dt);
        self.update_rafts(dt);
        self.update_carts(dt);
        if guest { self.coast_keeper(dt) } else { self.step_keeper(dt) }
        if guest { self.coast_quake(dt) } else { self.step_quake(dt) }
        if !self.spectator { self.clear_quake_body(); }
        self.step_ending(dt);
        self.update_targets();
        if !self.spectator {
            self.attack(dt);
            self.aim(dt);
            self.dig_block(dt);
            self.place_block();
        }
        self.step_steepers(dt);
        self.step_beacons(dt);
        self.step_goals(dt);
        self.step_tutorial(dt);
        if !guest && self.sim_steps.is_multiple_of(60) { self.count_time(); }
        if self.sim_steps.is_multiple_of(4) && !guest {
            self.step_held_maps();
        }
        if self.sim_steps.is_multiple_of(15) {
            self.check_open_stores();
            if !guest {
                self.update_known_courts();
            }
        }
        if self.dig.is_some() {
            self.hand_swing = (self.hand_swing + dt * 3.8).fract();
        } else if self.hand_swing > 0.0 {
            self.hand_swing = (self.hand_swing + dt * 4.2).min(1.0);
            if self.hand_swing >= 1.0 {
                self.hand_swing = 0.0;
            }
        }

        if !self.orbit {
            let eye = self.player.eye_world(self.realm.world.spec());
            let tile = self.player.body.tile;
            let lw = self.local_weather();
            if lw.precip != world::weather::Precip::None && lw.wet > 0.05 {
                self.particles.emit_weather_local(
                    &self.realm.world,
                    eye,
                    tile,
                    &lw,
                    self.settings.particles,
                );
            } else if self.settings.atmosphere == crate::settings::AtmosphereQuality::Full
                && self.realm.world.biome(tile) == crate::defs::biomes::SUN_DUNES
                && lw.wind_strength > 0.25
            {
                self.particles.emit_sand_haze(
                    &self.realm.world,
                    eye,
                    tile,
                    lw.wind_dir * lw.wind_strength,
                    self.settings.particles,
                );
            }
            self.particles.emit_ambient_embers(&self.realm.world, eye, tile, self.settings.particles);
            self.fire_smoke();
            if self.eye_fluid == Some(false) && self.sim_steps.is_multiple_of(18) {
                let mouth = eye + self.player.look_dir() * 0.45 - self.player.up() * 0.15;
                self.particles.emit(
                    crate::particles::ParticleKind::Bubble,
                    mouth,
                    None,
                    self.settings.particles,
                    tile,
                );
            }
            if self.under_vault() {
                self.particles.emit_ash_motes(&self.realm.world, eye, tile, self.settings.particles);
            }
        }

        self.particles.update(&self.realm.world, dt, self.settings.particles);
        self.safe = (self.safe - dt).max(0.0);
        if self.player.health <= 0.0 {
            self.smoke_note(|| "player died and respawned".into());
            self.respawn();
        }
        if self.spectator { self.guest_needs(dt); } else { self.survive(dt); }
        if self.rules.on(6) { self.player.health += self.recovery.step(dt, self.player.health, MAX_HEALTH, self.needs.vitals.food); }
        self.update_ambience(dt);
        self.message.1 -= dt;
        self.step_deal(dt);
        // last, so light from this step's edits is ready for this frame's meshes;
        // streaming worlds cap per-step light spread so region border joins never hitch
        let light_budget = if self.realm.stream.is_some() { 2_500 } else { world::light::STEP_BUDGET };
        self.realm.world.update_light(light_budget);
        if !guest {
            self.step_guest_journeys();
            self.step_away(dt);
        }
    }

    pub(super) fn move_player(&mut self, input: &Input, dt: f32, guest: bool) {
        if self.step_riding_player(input, dt) || self.step_riding_cart(input, dt) || self.step_riding_mount(input, dt) {
            return;
        }
        let vy_before = self.player.body.vy;
        let was_in_water = self.player.body.in_water;
        self.player.unstuck(&self.realm.world);
        self.player.update_with_effects(&self.realm.world, input, dt, &self.needs.vitals.effects);
        self.player.unstuck(&self.realm.world);
        self.update_camera_motion(input, dt);
        let p = &self.player.body;
        if !guest && p.on_ground && !p.in_water && !was_in_water && !self.player.flying && vy_before < -11.0 {
            self.realm.world.trample(p.tile, p.y.floor() as i32 - 1);
        }
        if p.on_ground && !p.in_water && !was_in_water && !self.player.flying {
            let spike = self.realm.world.get(p.tile, p.y.floor() as i32) == world::FLOOR_FANG;
            let threshold = if spike { 6. } else { 17. };
            if vy_before < -threshold { self.hurt((-vy_before - threshold) * 0.6, None); }
        }
        if self.player.body.in_water && !was_in_water && vy_before < -3.0 {
            self.audio.play(Sfx::Splash);
            let pos = self.player.body.world_at(self.realm.world.spec(), 0.4);
            self.particles.emit(
                crate::particles::ParticleKind::Splash,
                pos,
                None,
                self.settings.particles,
                self.player.body.tile,
            );
        }
        self.burn(dt);
    }

    /// Lava and scald vents hurt the player every half second.
    pub(super) fn burn(&mut self, dt: f32) {
        let heat = 1. - 0.5 * self.needs.vitals.effects.level(crate::effects::Effect::Cool);
        if heat == 0. { return; }
        self.lava_cd = (self.lava_cd - dt).max(0.0);
        if self.player.body.in_lava && self.lava_cd <= 0.0 {
            self.lava_cd = 0.5;
            self.hurt(2.0 * heat, None);
        }
        let p = &self.player.body;
        let scalds = self.realm.world.get(p.tile, p.y.floor() as i32 - 1).def().scalds;
        if p.on_ground && scalds > 0.0 && self.lava_cd <= 0.0 && !self.player.flying {
            self.lava_cd = 0.5;
            self.hurt(scalds * 0.5 * heat, None);
        }
    }

    fn advance_world(&mut self, guest: bool, dt: f32) {
        let speed = if self.keys.contains(&KeyCode::KeyB) && !guest && !self.help {
            40.0
        } else {
            1.0
        };
        if self.rules.on(3) { self.time += dt * speed; }
        self.realm_weather(guest, dt * speed.min(6.0));
        if guest {
            // the host runs the signals and sends the cells they change
            self.realm.world.signal_dirty.clear();
        } else {
            let tf = self.smoke.then(Instant::now);
            self.tick_realm(dt);
            if let Some(tf) = tf {
                self.smoke_state.fluid_times.push(tf.elapsed().as_secs_f32() * 1000.0);
            }
        }
    }

    /// Move the weather of the realm in place on by `dt`, if it has weather.
    pub(super) fn realm_weather(&mut self, guest: bool, dt: f32) {
        if !self.realm.id.def().weather {
            return;
        }
        if guest || !self.rules.on(4) {
            self.realm.weather.ramp(dt);
        } else if self.realm.weather.update_authority(dt) {
            self.broadcast_weather();
        }
    }

    /// Block ticks and moving fluid near the players in the realm in place.
    pub(super) fn tick_realm(&mut self, dt: f32) {
        let mut near = [Vec3::ZERO; crate::net::MAX_PLAYERS];
        let mut bodies: Vec<&player::Body> = Vec::with_capacity(crate::net::MAX_PLAYERS);
        let mut n = 0;
        if self.here() {
            near[0] = self.player.up();
            bodies.push(&self.player.body);
            n = 1;
        }
        if let Role::Host(host) = &self.role {
            let id = self.realm.id;
            for body in host.clients.iter().filter(|c| c.realm == id).filter_map(|c| c.body.as_ref()) {
                if n < near.len() {
                    near[n] = body.dir;
                    bodies.push(body);
                    n += 1;
                }
            }
        }
        let changed_before = self.realm.world.changed.len();
        if self.sim_steps.is_multiple_of(30) {
            for body in &bodies {
                if body.y > self.realm.world.surface_height(body.tile) as f32 - 2. { continue; }
                let w = &mut self.realm.world;
                let ring = (self.sim_steps / 30 % 7) as usize;
                for t in w.grid.ring(body.tile, ring) {
                    if w.is_loaded(t) && let Some(pos) = w.wake_cavern(t, body.y as i32) {
                        self.particles.emit(crate::particles::ParticleKind::Rain, pos, None, self.settings.particles, t);
                    }
                }
            }
        }
        let mobs = &self.realm.mobs.list;
        self.realm.world.tick_blocks_checked(&near[..n], self.rules.on(2), |w, t, k| {
            !bodies.iter().any(|b| w.sapling_blocks_body(t, k, b))
                && !mobs.iter().any(|m| w.sapling_blocks_body(t, k, &m.body))
        });
        if self.realm.world.changed.len() > changed_before && !self.orbit && self.here() {
            self.grow_sparkles(changed_before);
        }
        self.realm.world.tick_fluids(dt);
        self.step_hearth();
        self.step_gates();
        self.step_signals();
        if self.sim_steps.is_multiple_of(firering::COOK_TICK) {
            self.realm.step_firerings();
        }
        self.flush_detached();
    }

    /// Sparkles on the crops near the player that grew this step.
    fn grow_sparkles(&mut self, changed_before: usize) {
        let p_eye = self.player.eye_world(self.realm.world.spec());
        let world = &self.realm.world;
        for &(t, k) in &world.changed[changed_before..] {
            if !matches!(world.get(t, k).def().tick, Some((_, _, crate::defs::Tick::Grow { .. }))) {
                continue;
            }
            let pos = world.grid.center(t) * world.spec().radius(k as f32 + 0.6);
            if pos.distance_squared(p_eye) < 28.0 * 28.0 {
                self.particles.emit(crate::particles::ParticleKind::CropGrow, pos, None, self.settings.particles, t);
            }
        }
    }

    pub(super) fn update_mobs(&mut self, dt: f32, guest: bool) {
        if guest {
            return;
        }
        const N: usize = crate::net::MAX_PLAYERS;
        self.check_nights();
        let mut bodies = [&self.player.body; N];
        let mut homes = [self.spawn.0; N + hearth::WARDS];
        let mut safe = [self.safe; N];
        let mut ids = [0; N];
        let (mut count, mut home_count) = (0, 0);
        // beds and the spawn point are on the surface
        let homes_here = self.realm.id == crate::defs::realms::RealmId::SURFACE;
        if self.here() && (!self.spectator || self.remotes.is_empty()) {
            self.realm.mobs.held[0] = self.held();
            self.realm.mobs.keys[0] = mobs::owner_key("");
            self.realm.mobs.ids[0] = 0;
            (count, home_count) = (1, homes_here as usize);
        }
        if let Role::Host(h) = &self.role {
            let here = self.realm.id;
            for c in h.clients.iter().filter(|c| c.realm == here) {
                if let Some([x, y, z, _]) = c.bed.filter(|_| homes_here) {
                    homes[home_count] = Vec3::new(x, y, z);
                    home_count += 1;
                }
                if let (Some(body), Some(p)) = (&c.body, &c.last) {
                    bodies[count] = body;
                    safe[count] = lan::guest_safe(p.flags);
                    ids[count] = c.id;
                    self.realm.mobs.held[count] = c.inv.hotbar_item(p.slot as usize);
                    self.realm.mobs.keys[count] = mobs::owner_key(&c.name);
                    self.realm.mobs.ids[count] = c.id;
                    count += 1;
                }
            }
        }
        if count == 0 {
            return;
        }
        for w in self.wards() {
            homes[home_count] = w;
            home_count += 1;
        }
        let spawning = mobs::Spawning {
            on: !self.smoke,
            hostile: self.rules.hostiles() && self.time >= self.first_day_end,
            homes: &homes[..home_count],
        };
        let daylight=self.sun_dir();
        self.realm.step_hives(&bodies[..count], daylight, dt);
        if !self.smoke {
            self.realm.courts.step(&mut self.realm.world,&mut self.realm.mobs,&mut self.realm.storage,&bodies[..count],(daylight,self.realm.weather.wet),dt);
        }
        self.realm.mobs.ignore_players = self.creative || (self.spectator && ids[0]==0);
        self.realm.mobs.spawn_rate = self.rules.rate();
        if !self.rules.hostiles() { self.realm.mobs.list.retain(|m| !m.state.kind.hostile()); }
        self.realm.mobs.vibrations.clear();
        self.realm.mobs.vibrations.extend(self.realm.drops.list.iter()
            .filter(|d| d.state.age < 2.5).map(|d| (d.body.dir, d.body.y)));
        self.realm.mobs.rafts.clear();
        self.realm.mobs.rafts.extend(self.realm.rafts.list.iter().map(|r| r.body.dir));
        if self.creative { safe.fill(0.0); }
        let events = self
            .realm.mobs
            .update_safe(&self.realm.world, &bodies[..count], &safe[..count], self.sun_dir(), &spawning, dt);
        for e in events {
            match e {
                MobEvent::HitPlayer { target, blow } if ids[target] > 0 => self.hurt_guest(ids[target], blow),
                MobEvent::HitPlayer { blow, .. } => {
                    if self.strike(blow) {
                        let hp = self.player.health;
                        self.smoke_note(|| format!("creature hit the player: health {hp:.0}"));
                    }
                }
                MobEvent::Call { kind, pos, cry } => {
                    self.broadcast_mob_sound(kind, pos, cry);
                    self.hear_mob(kind, pos, cry);
                }
                MobEvent::Burst {
                    pos,
                    radius,
                    damage,
                    knockback,
                } => self.blast(pos, radius, damage, knockback),
                MobEvent::Shoot { owner, shot, from, aim, tonic } => {
                    self.realm.shots.fire(self.realm.world.spec(), shot, from, aim, 1.0, shots::Owner::Creature(owner)).tonic = tonic;
                }
                MobEvent::InkCloud { pos } => {
                    let tile = self.realm.world.grid.locate(pos.normalize());
                    self.particles.emit(
                        crate::particles::ParticleKind::InkCloud,
                        pos,
                        None,
                        self.settings.particles,
                        tile,
                    );
                }
                MobEvent::LayEgg { tile, layer } => {
                    if self.realm.world.is_loaded(tile)
                        && self.realm.world.get(tile, layer) == AIR
                        && self.realm.world.get(tile, layer - 1) == world::SAND
                    {
                        self.realm.world.set_edit(tile, layer, world::TURTLE_EGG);
                    }
                }
                MobEvent::Pollinate { tile, layer } => self.realm.world.pollinate(tile, layer),
                MobEvent::Home { hive, pollen } => self.realm.bee_home(hive, pollen),
                MobEvent::Trail { tile, layer, block } => {
                    if self.realm.world.is_loaded(tile)
                        && self.realm.world.get(tile, layer) == AIR
                        && self.realm.world.get(tile, layer - 1).is_opaque()
                    {
                        self.realm.world.set_edit(tile, layer, block);
                    }
                }
                MobEvent::Died { kind, pos, id, saddle, pack } => {
                    if pack || saddle { self.drop_tack(id, pos, saddle, pack); }
                    if kind.def().behaviour == crate::defs::creatures::Behaviour::Resident {
                        self.realm.courts.resident_died(id);
                    }
                    if kind == Kind::Wayfarer {
                        self.realm.pedlar.killed(id, self.realm.world.seed, self.time);
                    }
                    if kind.hostile() { self.realm.motes.give(pos, experience::Source::Hunt); }
                    for stack in self.death_loot(kind, id) {
                        self.realm.drops.spawn(&self.realm.world, pos, stack);
                    }
                    self.kills += 1;
                    self.audio.play(Sfx::MobHurt);
                    self.smoke_note(|| format!("{} died", kind.name()));
                }
            }
        }
        if !self.smoke {
            self.step_raids(dt);
            self.step_pedlar();
        }
    }

    fn update_ambience(&mut self, dt: f32) {
        if self.player.stride > 1.7 {
            self.player.stride = 0.0;
            let below = self.realm.world.get(self.player.body.tile, self.player.body.y.floor() as i32 - 1);
            match below {
                world::CHOIR_CRYSTAL => self.audio.play(Sfx::Chime(0.7, (self.player.body.tile % 8) as u8)),
                world::HUSH_FELT => {}
                _ => self.audio.play(Sfx::Step(below.def().sound.brightness())),
            }
            if !self.orbit && below != AIR && !is_fluid(below) {
                let pos = self.player.body.world_at(self.realm.world.spec(), 0.08);
                self.particles.emit(
                    crate::particles::ParticleKind::Footstep,
                    pos,
                    Some(below.def().colour),
                    self.settings.particles,
                    self.player.body.tile,
                );
            }
        }
        self.ambience_timer -= dt;
        if self.ambience_timer <= 0.0 {
            self.ambience_timer = 0.5;
            let (mut w, mut l, mut vents) = (0, 0, 0);
            let y = self.player.body.y as i32;
            let tile = self.player.body.tile;
            for t in self.realm.world.grid.ring(tile, 4) {
                for k in y - 4..y + 4 {
                    let b = self.realm.world.get(t, k);
                    w += is_water(b) as u32;
                    l += is_lava(b) as u32;
                    vents += (b == crate::defs::SCALD_VENT) as u32;
                }
            }
            self.well_ambience();
            let scene = self.scene_audio(w, l, vents);
            self.audio.set_scene(scene);
            if vents > 0 && crate::noise::hash01(self.sim_steps as i64, 0, 0, 7) < 0.3 {
                self.audio.play(Sfx::VentHiss((vents as f32 / 3.0).min(1.0)));
            }
        }
    }

    /// Compute the active musical mood and place-aware ambience weights for the player's location.
    pub(super) fn scene_audio(&self, near_water: u32, near_lava: u32, near_vents: u32) -> sound::SceneAudio {
        let tile = self.player.body.tile;
        let y = self.player.body.y as i32;
        let spec = self.realm.world.spec();
        let vault = self.under_vault();
        let sky = self.realm.world.sky_light(tile, y + 1);
        let underground = !vault && sky <= 2 && y < spec.sea_level + 24;
        let sun_dot = self.player.up().dot(self.sun_dir());
        let is_day = sun_dot > -0.05;
        let biome = self.realm.world.biome(tile);
        let lw = self.local_weather();
        let wet = if vault { 0.0 } else { lw.wet };
        let precip = lw.precip;

        let near_court = !vault && self.near_any_court();
        let hollow = self.realm.id == crate::defs::realms::RealmId::HOLLOW;
        let quake = self.realm.quake.as_ref().is_some_and(|q| q.k.fighting() && spec.blocks_between(self.player.body.dir, q.at) < 64.0);
        let mood = if (hollow && self.realm.boss.k.awake() && self.keep_altar().is_some()) || quake {
            sound::Mood::KeeperFight
        } else if hollow {
            sound::Mood::Hollowheart
        } else if vault {
            sound::Mood::Cinderdeep
        } else if underground {
            sound::Mood::Underground
        } else if near_court {
            sound::Mood::Court
        } else if is_day {
            sound::Mood::SurfaceDay
        } else {
            sound::Mood::SurfaceNight
        };

        let outdoor = if vault || underground { 0.0 } else { (sky as f32 / 12.0).clamp(0.0, 1.0) };
        let polar = biome == crate::defs::biomes::POLAR_CAP || biome.def().temp.1 <= 0.25;
        let high_wind = ((y - (spec.sea_level + 14)) as f32 / 18.0).clamp(0.0, 1.0);
        let wind = outdoor * (if polar { high_wind.max(0.7) } else { high_wind });
        let shore = if !vault && !underground && (y - spec.sea_level).abs() <= 6 && near_water >= 8 {
            ((near_water as f32 - 6.0) / 28.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let wooded = !biome.def().trees.is_empty();
        let birds = if outdoor > 0.4 && is_day && wooded && wet < 0.45 {
            outdoor * (1.0 - wet * 1.4).clamp(0.0, 1.0) * 0.85
        } else {
            0.0
        };
        let insects = if outdoor > 0.4 && !is_day && !polar && wet < 0.35 {
            outdoor * (1.0 - wet * 2.0).clamp(0.0, 1.0) * 0.78
        } else {
            0.0
        };
        let cave = if underground { 0.88 } else { 0.0 };
        let deep = if vault { 1.0 } else { 0.0 };
        let cinder = if vault { (0.75 + near_vents as f32 * 0.1 + near_lava as f32 * 0.02).min(1.0) } else { 0.0 };
        let rain = if outdoor > 0.2 && precip == world::weather::Precip::Rain { wet * outdoor } else { 0.0 };
        let snow = if outdoor > 0.2 && precip == world::weather::Precip::Snow { wet * outdoor } else { 0.0 };

        let ambience = sound::AmbienceLevels {
            water: (near_water as f32 / 40.0).min(1.0),
            lava: (near_lava as f32 / 12.0).min(1.0),
            deep,
            wind,
            waves: shore,
            birds,
            insects,
            cave,
            cinder,
            rain,
            snow,
        };
        let (box_piece, box_gain) = self.nearest_music_box();
        sound::SceneAudio { mood, ambience, box_piece, box_gain }
    }

    /// Nearest playing Tune box or Reel box within hearing radius (32 blocks), returning `(piece_index, attenuation)`.
    pub(super) fn nearest_music_box(&self) -> (Option<u8>, f32) {
        const REACH: f32 = 32.0;
        let w = &self.realm.world;
        if w.music_boxes.is_empty() {
            return (None, 0.0);
        }
        let spec = w.spec();
        let pdir = self.player.body.dir;
        let py = self.player.body.y;
        let mut best: Option<(u8, f32)> = None;
        for (&(t, k), &state) in &w.music_boxes {
            if !w.is_loaded(t) || state & 24 == 0 {
                continue;
            }
            let piece = if state & 16 != 0 {
                state & 7
            } else {
                1 + ((state & 7) % crate::sound::music::BOX_PIECE_COUNT)
            };
            let dist = spec.blocks_between(w.grid.center(t), pdir) + (k as f32 - py).abs();
            let gain = (1.0 - dist / REACH).clamp(0.0, 1.0);
            if gain > 0.0 && best.is_none_or(|(_, g)| gain > g) {
                best = Some((piece, gain));
            }
        }
        match best {
            Some((p, g)) => (Some(p), g),
            None => (None, 0.0),
        }
    }

    fn near_any_court(&self) -> bool {
        let w = &self.realm.world;
        let spec = w.spec();
        let pdir = self.player.body.dir;
        let Some(reg) = w.region(Grid::region_of(self.player.body.tile)) else { return false };
        reg.sites.iter().any(|s| {
            let c = w.grid.center(s.tile(&w.grid.lat, (0, 0)));
            spec.blocks_between(pdir, c) <= 36.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_deep_pool_breaks_a_fall() {
        let mut g = Game::new(
            World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50),
            GameOpts {
                smoke: true,
            },
        );
        g.safe = 0.;
        let dir = g.player.up();
        for water in [false, true] {
            g.player = Player::new(&g.realm.world, dir, 60.);
            let t = g.player.body.tile;
            if water {
                for k in 51..=55 {
                    g.realm.world.set_edit(t, k, world::WATER);
                }
            }
            g.player.body.vy = -28.;
            for _ in 0..50 {
                g.move_player(&Input::none(), STEP, false);
            }
            assert_eq!(g.player.health == MAX_HEALTH, water);
        }
    }
}
