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
}
