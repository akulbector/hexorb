use super::*;

impl Game {
    /// Play a creature's call, quieter with distance from the camera.
    pub(super) fn hear_mob_call(&mut self, kind: Kind, pos: Vec3) {
        let d = (pos - self.player.eye_world()).length();
        let g = (1.0 - d / 30.0).max(0.0);
        if g > 0.0 {
            self.audio.play((kind.def().call)(g));
        }
    }

    pub(super) fn damage(&mut self, amount: f32, from: Option<Vec3>) {
        if self.player.flying && !self.smoke || self.safe_hidden() {
            return;
        }
        // the world does not pause while crafting, so a hit closes the screen
        self.help=false;
        self.close_craft();
        self.player.health -= amount;
        self.player.hurt_timer = 0.45;
        self.regen = 0.0;
        self.audio.play(Sfx::Hurt);
        if let Some(f) = from {
            let away = -mobs::toward(self.player.up(), f);
            self.player.body.vel += away * 7.0;
            self.player.body.vy = 5.0;
        }
    }

    pub(super) fn respawn(&mut self) {
        self.deaths += 1;
        self.player = Player::new(&self.world, self.spawn.0, self.spawn.1);
        self.player.health = MAX_HEALTH;
        self.dig = None;
        self.mouse_left = false;
        self.close_craft();
        // stalkers near the spawn point are removed (on a guest the host does
        // it), and for a few seconds no stalker targets or hurts the player
        self.mobs.clear_stalkers_near(self.player.body.dir);
        self.safe = mobs::SAFE_TIME;
        self.say("You died. Back at the spawn point; your items are kept.");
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
        let vy_before = self.player.body.vy;
        let was_in_water = self.player.body.in_water;
        self.player.update(&self.world, &input, dt);
        let p = &self.player.body;
        if p.on_ground && !self.player.flying && vy_before < -17.0 {
            self.damage((-vy_before - 17.0) * 0.6, None);
        }
        if self.player.body.in_water && !was_in_water && vy_before < -4.0 {
            self.audio.play(Sfx::Splash);
        }
        self.lava_cd = (self.lava_cd - dt).max(0.0);
        if self.player.body.in_lava && self.lava_cd <= 0.0 {
            self.lava_cd = 0.5;
            self.damage(2.0, None);
        }
        // only the host (or a single player) runs time, fluids and mobs
        let speed = if self.keys.contains(&KeyCode::KeyT) && !guest && !self.help { 40.0 } else { 1.0 };
        self.time += dt * speed;
        if !guest {
            let tf = Instant::now();
            self.world.tick_fluids(dt);
            self.fluid_times.push(tf.elapsed().as_secs_f32() * 1000.0);
        }

        self.update_mobs(dt, guest);
        self.update_drops(dt);
        self.update_targets();
        self.attack(dt);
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
            if self.smoke {
                self.smoke_log.push("player died and respawned".into());
            }
            self.respawn();
        }
        self.regen += dt;
        if self.regen > 5.0 && self.player.health < MAX_HEALTH {
            self.player.health = (self.player.health + 1.0).min(MAX_HEALTH);
            self.regen = 4.0;
        }

        self.update_ambience(dt);
        self.message.1 -= dt;
    }

    fn update_mobs(&mut self, dt: f32, guest: bool) {
        let sun = self.sun_dir();
        let events = if guest {
            Vec::new()
        } else {
            let (others, ids, others_safe) = self.guest_bodies();
            let mut bodies: Vec<&player::Body> = Vec::with_capacity(1 + others.len());
            bodies.push(&self.player.body);
            bodies.extend(others.iter());
            let mut safe = vec![self.safe];
            safe.extend(others_safe);
            let ev = self.mobs.update_safe(&self.world, &bodies, &safe, sun, !self.smoke, dt);
            // map player indices to guest ids for hits on guests
            ev.into_iter()
                .filter_map(|e| match e {
                    MobEvent::HitPlayer { target, damage, from } if target > 0 => {
                        self.hurt_guest(ids[target - 1], damage, from);
                        None
                    }
                    e => Some(e),
                })
                .collect()
        };
        for e in events {
            match e {
                MobEvent::HitPlayer { damage, from, .. } => {
                    self.damage(damage, Some(from));
                    if self.smoke {
                        self.smoke_log.push(format!("gloomstalker hit the player: health {:.0}", self.player.health));
                    }
                }
                MobEvent::Call { kind, pos } => {
                    self.broadcast_mob_sound(kind, pos);
                    self.hear_mob_call(kind, pos);
                }
                MobEvent::Died { kind, pos } => {
                    for stack in self.mobs.loot(kind) {
                        self.drops.spawn(&self.world, pos, stack);
                    }
                    self.kills += 1;
                    self.audio.play(Sfx::MobHurt);
                    if self.smoke {
                        self.smoke_log.push(format!("{} died", kind.name()));
                    }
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
