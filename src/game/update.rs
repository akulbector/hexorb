use super::*;

impl Game {
    /// Play a creature's sound, quieter with distance from the camera, and
    /// show the shards of a burst. Host and guests both call this.
    pub(super) fn hear_mob(&mut self, kind: Kind, pos: Vec3, cry: mobs::Cry) {
        let d = (pos - self.player.eye_world()).length();
        let g = (1.0 - d / 30.0).max(0.0);
        if let Some(s) = cry.sound(kind, g).filter(|_| g > 0.0) {
            self.audio.play(s);
        }
        if cry == mobs::Cry::Release && kind.def().behaviour == crate::defs::creatures::Behaviour::Ambush {
            self.scatter(pos, crate::defs::looks::SHARD_GLOW, 24, 2.2);
        }
    }

    /// Holding the right button with a sword raises it to guard.
    pub(super) fn guarding(&self) -> bool {
        self.held().is_sword() && self.mouse_right && !self.craft_open
    }

    fn can_be_hurt(&self) -> bool {
        !(self.player.flying && !self.smoke || self.safe_hidden())
    }

    /// Lose health from any cause, pushed away from `push` (a direction
    /// and a knockback). On a guest the host has already checked the hit.
    pub(super) fn hurt(&mut self, amount: f32, push: Option<(Vec3, f32)>) {
        if !self.can_be_hurt() {
            return;
        }
        // the world does not pause while crafting, so a hit closes the screen
        self.help = false;
        self.close_craft();
        self.sleeping = false;
        self.player.health -= amount;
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
        if !self.can_be_hurt() || !self.player.guard.admit(combat::RULES.player_invulnerable) {
            return false;
        }
        let blow = combat::guard(blow, self.guarding(), self.player.up(), self.player.heading);
        let (damage, broken) = combat::absorb(&mut self.inv, blow.damage);
        self.hurt(damage, Some((blow.from, blow.knockback)));
        for b in broken {
            self.audio.play(Sfx::ToolBreak);
            self.say(format!("{} broke", b.name()));
        }
        true
    }

    pub(super) fn respawn(&mut self) {
        self.deaths += 1;
        self.needs=Default::default();
        self.player = Player::new(&self.world, self.spawn.0, self.spawn.1);
        self.player.health = MAX_HEALTH;
        self.dig = None;
        self.mouse_left = false;
        self.mouse_right = false;
        self.drawn = 0.0;
        self.sleeping = false;
        self.close_craft();
        // stalkers near the spawn point are removed (on a guest the host does
        // it), and for a few seconds no stalker targets or hurts the player
        self.mobs.clear_stalkers_near(self.player.body.dir);
        self.safe = mobs::SAFE_TIME;
        self.say("You died");
    }

    /// One simulation step of `dt` seconds (always STEP outside tests).
    pub(super) fn update(&mut self, dt: f32) {
        if self.smoke && self.smoke_net.is_none() {
            self.smoke_script();
        }
        if self.smoke_net.is_some() {
            self.smoke_net_step();
        }
        let guest = self.role.is_guest();
        let input = self.input();
        let input = self.update_sleep(input, dt);
        let vy_before = self.player.body.vy;
        let was_in_water = self.player.body.in_water;
        self.player.update(&self.world, &input, dt);
        let p = &self.player.body;
        if !guest && p.on_ground && !p.in_water && !was_in_water && !self.player.flying && vy_before < -11.0 {
            self.world.trample(p.tile,p.y.floor() as i32 - 1);
        }
        if p.on_ground && !p.in_water && !was_in_water && !self.player.flying && vy_before < -17.0 {
            self.hurt((-vy_before - 17.0) * 0.6, None);
        }
        if self.player.body.in_water && !was_in_water && vy_before < -4.0 {
            self.audio.play(Sfx::Splash);
        }
        self.lava_cd = (self.lava_cd - dt).max(0.0);
        if self.player.body.in_lava && self.lava_cd <= 0.0 {
            self.lava_cd = 0.5;
            self.hurt(2.0, None);
        }
        // only the host (or a single player) runs time, fluids and mobs
        let speed = if self.keys.contains(&KeyCode::KeyT) && !guest && !self.help { 40.0 } else { 1.0 };
        self.time += dt * speed;
        if !guest {
            let tf = self.smoke.then(Instant::now);
            let mut near = [Vec3::ZERO; crate::net::MAX_PLAYERS];
            near[0] = self.player.up();
            if let Role::Host(host) = &self.role {
                for (dir, body) in near[1..].iter_mut().zip(host.clients.iter().filter_map(|c| c.body.as_ref())) {
                    *dir = body.dir;
                }
            }
            self.world.tick_blocks(&near);
            self.world.tick_fluids(dt);
            if let Some(tf) = tf {
                self.smoke_state.fluid_times.push(tf.elapsed().as_secs_f32() * 1000.0);
            }
        }

        self.update_mobs(dt, guest);
        self.update_drops(dt);
        self.update_shots(dt);
        self.update_targets();
        self.attack(dt);
        self.aim(dt);
        self.dig_block(dt);
        self.place_block();

        // bits of broken blocks fall and fade
        for q in &mut self.particles {
            let up = q.pos.normalize();
            q.vel -= up * 20.0 * dt;
            q.pos += q.vel * dt;
            q.life -= dt;
        }
        self.particles.retain(|q| q.life > 0.0);

        // health
        self.safe = (self.safe - dt).max(0.0);
        if self.player.health <= 0.0 {
            self.smoke_note(|| "player died and respawned".into());
            self.respawn();
        }
        self.survive(dt);
        self.player.health += self.recovery.step(dt, self.player.health, MAX_HEALTH,self.needs.vitals.food);

        self.update_ambience(dt);
        self.message.1 -= dt;
    }

    fn update_mobs(&mut self, dt: f32, guest: bool) {
        if guest {
            return;
        }
        self.mobs.held[0]=self.held();
        if let Role::Host(h)=&self.role {
            for (slot,c) in self.mobs.held[1..].iter_mut().zip(h.clients.iter().filter(|c|c.body.is_some())){
                *slot=c.last.as_ref().map_or(NOTHING,|p|c.inv.hotbar_item(p.slot as usize));
            }
        }
        let sun = self.sun_dir();
        let hostile = self.time >= self.first_day_end;
        let events = if matches!(self.role, Role::Single) {
            let bodies = [&self.player.body];
            let safe = [self.safe];
            let homes = [self.spawn.0];
            let spawning = mobs::Spawning { on: !self.smoke, hostile, homes: &homes };
            self.mobs.update_safe(&self.world, &bodies, &safe, sun, &spawning, dt)
        } else {
            let (others, ids, others_safe) = self.guest_bodies();
            let mut bodies: Vec<&player::Body> = Vec::with_capacity(1 + others.len());
            bodies.push(&self.player.body);
            bodies.extend(others.iter());
            let mut safe = vec![self.safe];
            safe.extend(others_safe);
            let homes = self.homes();
            let spawning = mobs::Spawning { on: !self.smoke, hostile, homes: &homes };
            let ev = self.mobs.update_safe(&self.world, &bodies, &safe, sun, &spawning, dt);
            // map player indices to guest ids for hits on guests
            ev.into_iter()
                .filter_map(|e| match e {
                    MobEvent::HitPlayer { target, blow } if target > 0 => {
                        self.hurt_guest(ids[target - 1], blow);
                        None
                    }
                    e => Some(e),
                })
                .collect()
        };
        for e in events {
            match e {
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
                MobEvent::Burst { pos, radius, damage, knockback } => self.blast(pos, radius, damage, knockback),
                MobEvent::Shoot { owner, shot, from, aim } => {
                    self.shots.fire(shot, from, aim, 1.0, shots::Owner::Creature(owner));
                }
                MobEvent::Died { kind, pos } => {
                    for stack in self.mobs.loot(kind) {
                        self.drops.spawn(&self.world, pos, stack);
                    }
                    self.kills += 1;
                    self.audio.play(Sfx::MobHurt);
                    self.smoke_note(|| format!("{} died", kind.name()));
                }
            }
        }
    }

    fn update_ambience(&mut self, dt: f32) {
        if self.player.stride > 1.7 {
            self.player.stride = 0.0;
            let below = self.world.get(self.player.body.tile, self.player.body.y.floor() as i32 - 1);
            self.audio.play(Sfx::Step(below.def().sound.brightness()));
        }
        self.ambience_timer -= dt;
        if self.ambience_timer <= 0.0 {
            self.ambience_timer = 0.5;
            let (mut w, mut l) = (0, 0);
            let y = self.player.body.y as i32;
            for t in self.world.grid.ring(self.player.body.tile, 4) {
                for k in y - 4..y + 4 {
                    let b = self.world.get(t, k);
                    w += is_water(b) as u32;
                    l += is_lava(b) as u32;
                }
            }
            self.audio.set_ambience(w as f32 / 40.0, l as f32 / 12.0);
        }
    }
}
