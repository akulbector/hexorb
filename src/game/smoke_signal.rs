//! Offscreen smoke scene for signal circuits: two rows of parts shot
//! before and after their levers are flipped (`smoke_signal_*.png`).
use super::*;
use world::Voxel;

impl Game {
    pub(super) fn signal_gallery(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.message.1 = 0.;
        self.help = false;
        self.orbit = false;
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let t = self.realm.world.grid.locate(dir);
        let k = y as i32;
        for tile in self.realm.world.grid.ring(t, 9) {
            self.realm.world.set_edit(tile, k - 1, world::STONE);
            for h in k..k + 6 {
                self.realm.world.set_edit(tile, h, AIR);
            }
        }
        let east = planet::tangent_frame(dir).0;
        let north = dir.cross(east);
        let start = self.tiles_toward(t, -east, 4);
        let a = signal::line(&self.realm.world, start, self.tiles_toward(start, east, 1), 8);
        let b_start = self.tiles_toward(start, north, 4);
        let b = signal::line(&self.realm.world, b_start, self.tiles_toward(b_start, east, 1), 7);
        let (lamp_a, pusher) = self.signal_row_a(&a, north, k);
        self.signal_row_b(&b, k);
        let w = &self.realm.world;
        let mid = w.grid.locate((w.grid.center(a[3]) + w.grid.center(b[3])).normalize());
        let stand = self.tiles_toward(mid, -north, 9);
        self.time = dusk_at(dir);
        self.settle_signals(r);
        self.stand_looking(stand, y + 6.0, self.cell_point(mid, y));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "smoke_signal_before.png", false, false);
        for lever in [a[0], b[0]] {
            assert!(signal::click(&mut self.realm.world, (lever, k)));
        }
        self.settle_signals(r);
        let got = |c: (u32, i32)| self.realm.world.voxel(c.0, c.1);
        assert_eq!(got((a[6], k)), Voxel::new(world::SHUTTER, 1), "the door opens");
        assert_eq!(got(lamp_a).block(), world::SIGNAL_LAMP_LIT);
        assert_eq!(got((b[5], k)).block(), world::SIGNAL_LAMP, "the torch turns the lamp off");
        assert_eq!(got(pusher).block(), world::PUSH_ARM, "the pusher is out");
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "smoke_signal_after.png", false, false);
        let post = self.tiles_toward(t, -north, 3);
        let stand = self.tiles_toward(post, -north, 2);
        self.time = noon_at(dir);
        let w = &mut self.realm.world;
        for tile in w.grid.ring(post,3) {
            for layer in k..k+4 { w.set_edit(tile,layer,AIR); }
        }
        let facing = w.facing_edge(post, w.grid.center(stand));
        w.set_edit(post,k,Voxel::new(world::SIGN,7+facing));
        w.set_sign(w.cell_index(post,k), "West\nPier".into());
        self.stand_looking(stand, y, self.cell_point(post, y+0.68));
        self.settle_signals(r);
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "smoke_sign.png", false, false);
        for (i, block) in [world::BUTTON, world::BUTTON, world::PLATE, world::PLATE, world::REPEATER].into_iter().enumerate() {
            self.realm.world.set_edit(a[i + 1], k, Voxel::new(block, (i % 2) as u8));
        }
        self.stand_looking(self.tiles_toward(a[3], -north, 3), y + 2., self.cell_point(a[3], y));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "smoke_signal_inputs.png", false, false);
        let s = &self.realm.signals;
        println!("signal scene: {} jobs last tick, {} queued", s.work, s.queued());
    }

    /// Lever, wire climbing over a block, a fold door at the end, a lamp
    /// and a pusher beside the wire. Returns the lamp's and the pusher's front cell.
    fn signal_row_a(&mut self, a: &[u32], north: Vec3, k: i32) -> ((u32, i32), (u32, i32)) {
        let w = &mut self.realm.world;
        w.set_edit(a[0], k, world::LEVER);
        for &t in &a[1..6] {
            w.set_edit(t, k, world::WIRE);
        }
        w.set_edit(a[3], k, world::STONE);
        w.set_edit(a[3], k + 1, world::WIRE);
        w.set_edit(a[6], k, world::SHUTTER);
        let lamp = self.tiles_toward(a[1], north, 1);
        let w = &mut self.realm.world;
        w.set_edit(lamp, k, world::SIGNAL_LAMP);
        let pusher = self.tiles_toward(a[4], -north, 1);
        let push = signal::line(&self.realm.world, a[4], pusher, 5);
        let w = &mut self.realm.world;
        let facing = w.grid.neighbors(push[1]).iter().position(|&n| n == push[2]).unwrap_or(0) as u8;
        w.set_edit(push[1], k, Voxel::new(world::PUSHER, facing));
        w.set_edit(push[2], k, world::BRICK);
        w.set_edit(push[3], k, world::PLANKS);
        ((lamp, k), (push[2], k))
    }

    /// Lever, wire, a repeater, wire into a signal torch, and the lamp it lights.
    fn signal_row_b(&mut self, b: &[u32], k: i32) {
        let w = &mut self.realm.world;
        let side = |w: &World, t: u32, u: u32| w.grid.neighbors(t).iter().position(|&n| n == u).unwrap_or(0) as u8;
        w.set_edit(b[0], k, world::LEVER);
        w.set_edit(b[1], k, world::WIRE);
        let rep = side(w, b[2], b[3]);
        w.set_edit(b[2], k, Voxel::new(world::REPEATER, rep));
        w.set_edit(b[3], k, world::WIRE);
        let input = side(w, b[4], b[3]);
        w.set_edit(b[4], k, Voxel::new(world::SIGNAL_TORCH, input));
        w.set_edit(b[5], k, world::SIGNAL_LAMP);
        w.set_edit(b[6], k, world::CHIME);
    }

    /// Run the game long enough for every signal to settle and the lamps'
    /// light to spread.
    fn settle_signals(&mut self, r: &mut Renderer) {
        for _ in 0..40 {
            self.update(STEP);
            self.after_steps(r);
        }
    }

    /// Smoke shots of a hex rail line (curve, slope, powered, detector, switched junction)
    /// and a mine cart with a seated rider seen from outside (`smoke_rail_line.png`, `smoke_cart_rider.png`).
    pub(super) fn render_rail_and_cart_showcase(&mut self, r: &mut Renderer) {
        use crate::world::rail;
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.realm.carts.list.clear();
        self.remotes.clear();
        self.particles.clear();
        self.realm.weather.clear_storm();
        self.haze_density = 0.0;
        self.settings = crate::settings::GraphicsSettings::default();

        let (dir, _) = find_spawn(&self.realm.world, -first_spawn_dir());
        let center = self.realm.world.grid.locate(dir);
        let east = planet::tangent_frame(dir).0;
        let north = dir.cross(east);
        let stage = self.tiles_toward(center, east, 16);
        let k = self.realm.world.surface_height(stage);
        for tile in self.realm.world.grid.ring(stage, 10) {
            for h in (k - 1)..=(k + 6) {
                self.realm.world.set_edit(tile, h, if h < k { world::STONE } else if h == k { world::GRASS } else { AIR });
            }
        }
        // Build a main line with straight, powered booster, detector, junction, curve, and ascending slope.
        let p0 = self.tiles_toward(stage, -east, 4);
        let main = signal::line(&self.realm.world, p0, self.tiles_toward(p0, east, 1), 9);
        // Curve two tiles north-east from main[6], then ramp up onto a stone plinth at main[7..8].
        let junc = main[3];
        let branch1 = self.tiles_toward(junc, north, 1);
        let branch2 = self.tiles_toward(branch1, (north + east).normalize(), 1);
        let branch3 = self.tiles_toward(branch2, east, 1);
        let lever_t = self.tiles_toward(junc, -north, 1);
        // Raise a 1-block terrace at main[7] and main[8] so main[6] becomes an ascending slope!
        self.realm.world.set_edit(main[7], k + 1, world::STONE);
        self.realm.world.set_edit(main[8], k + 1, world::STONE);

        let lay = |w: &mut World, t: u32, layer: i32, blk: world::Block, from_t: u32| {
            let s = rail::place_state(w, t, layer, w.grid.center(from_t));
            w.set_edit(t, layer, Voxel::new(blk, s));
            rail::join_neighbors(w, t, layer);
        };
        let w = &mut self.realm.world;
        for i in 0..=6 {
            let blk = match i {
                1 => world::POWERED_RAIL_LIT,
                4 => world::DETECTOR_RAIL_LIT,
                _ => world::TRACK_RAIL,
            };
            let prev = if i == 0 { main[1] } else { main[i - 1] };
            lay(w, main[i], k + 1, blk, prev);
        }
        lay(w, main[7], k + 2, world::TRACK_RAIL, main[6]);
        lay(w, main[8], k + 2, world::TRACK_RAIL, main[7]);
        // Side branch curving off the junction + flipped lever switching it.
        lay(w, branch1, k + 1, world::TRACK_RAIL, junc);
        lay(w, branch2, k + 1, world::TRACK_RAIL, branch1);
        lay(w, branch3, k + 1, world::TRACK_RAIL, branch2);
        w.set_edit(lever_t, k + 1, Voxel::new(world::LEVER, 1));
        let jv = w.voxel(junc, k + 1);
        w.set_edit(junc, k + 1, Voxel::new(world::TRACK_RAIL, (jv.state() & 31) | rail::SWITCHED));
        w.settle_light();

        let cam_rail = self.tiles_toward(main[4], -north, 6);
        self.time = noon_at(self.realm.world.grid.center(stage)) - DAY_LENGTH * 0.06;
        self.sky_tint = Vec3::ONE;
        self.stand_looking(cam_rail, k as f32 + 5.2, self.cell_point(main[4], k as f32 + 1.2));
        self.sync_viewpoint_chunks(r, self.player.up(), k as f32 + 2.0, true);
        self.render_shot(r, "smoke_rail_line.png", false, false);

        // Shot 2: Ride cart with a seated rider seen from outside, followed by CrateCart and lit FuelCart.
        let h_dir = (self.realm.world.grid.center(main[5]) - self.realm.world.grid.center(main[4])).normalize();
        let ride_id = self.realm.carts.spawn(&self.realm.world, cart::CartKind::Ride, self.realm.world.grid.center(main[4]), k as f32 + 1.08, h_dir);
        let crate_id = self.realm.carts.spawn(&self.realm.world, cart::CartKind::Crate, self.realm.world.grid.center(main[2]), k as f32 + 1.08, h_dir);
        let fuel_id = self.realm.carts.spawn(&self.realm.world, cart::CartKind::Fuel, self.realm.world.grid.center(main[1]), k as f32 + 1.08, h_dir);
        let _ = crate_id;
        if let Some(rc) = self.realm.carts.by_id_mut(ride_id) {
            rc.rider_player = Some(99);
            rc.speed = 6.0;
        }
        if let Some(fc) = self.realm.carts.by_id_mut(fuel_id) {
            fc.fuel = 40.0;
            fc.speed = 6.0;
        }
        let rider_up = self.realm.world.grid.center(main[4]);
        let rider_feet = rider_up * self.realm.world.spec().radius(k as f32 + 1.3);
        self.remotes.push(lan::RemoteView {
            id: 99,
            name: "Rider".into(),
            feet: rider_feet,
            up: rider_up,
            y: k as f32 + 1.3,
            heading: h_dir,
            pitch: 0.0,
            walk: 0.0,
            hurt: false,
            tile: main[4],
            health: MAX_HEALTH,
            armour: [craft::IRON_HELM, craft::NOTHING, craft::NOTHING, craft::NOTHING],
            held: craft::NOTHING,
            look: 0,
            off_hand: craft::NOTHING,
            draw: 0.0,
            guarding: false,
            sleeping: false,
            swim: 0.0,
            glide: 0.0,
        });
        let cam_cart = self.tiles_toward(main[3], (-north * 0.8 + east * 0.6).normalize(), 4);
        self.stand_looking(cam_cart, k as f32 + 2.8, self.cell_point(main[3], k as f32 + 1.6));
        self.sync_viewpoint_chunks(r, self.player.up(), k as f32 + 1.8, true);
        self.render_shot(r, "smoke_cart_rider.png", false, false);

        self.remotes.clear();
        self.realm.carts.list.clear();
    }
}
