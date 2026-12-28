//! Offscreen smoke gallery for building and storage features (`build_*.png`).
use super::*;

impl Game {
    pub(super) fn build_gallery(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.inv = Inventory::new();
        self.hotbar = 0;
        self.apply_mode(false);
        self.message.1 = 0.;
        self.help = false;
        self.debug = false;
        self.orbit = false;
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let t = self.realm.world.grid.locate(dir);
        let east = planet::tangent_frame(dir).0;
        let north = dir.cross(east);
        let stand = self.tiles_toward(t, east, 4);
        let k = y as i32;
        for tile in self.realm.world.grid.ring(t, 6) {
            self.realm.world.set_edit(tile, k - 1, world::GRASS);
            for h in k..k + 7 {
                self.realm.world.set_edit(tile, h, AIR);
            }
        }
        self.time = noon_at(dir);
        self.build_storage_shots(r, t, stand, north, k);
        self.build_ladders_shots(r, t, stand, north, k);
        self.build_steps_shots(r, t, stand, north, k);
        self.build_raft_shots(r, t, stand, north, k);
        self.build_hatch_shots(r, t, stand, north, k);
        self.build_marker_shots(r, t, stand, north, k);
        self.build_decor_shots(r, t, stand, north, k);
        self.build_rig_shots(r, t, stand, north, k);
        let input = Input { forward: 1., sprint: true, ..Input::none() };
        for _ in 0..30 { self.update_camera_motion(&input, STEP); }
        assert!(self.fov_boost > 0.95);
        self.render_shot(r, "smoke_sprint.png", true, true);
        self.realm.world.set_edit(t, k, world::BED);
        self.fov_boost = 0.;
        self.stand_looking(stand, y, self.cell_point(t, y + 0.5));
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.time = noon_at(dir);
        self.use_bed((t, k));
        assert_eq!(self.message.0, "Not night yet");
        self.render_shot(r, "smoke_bed_day.png", true, true);
        self.time = dusk_at(self.player.up());
        let i = self.realm.mobs.spawn(&self.realm.world, crate::defs::creatures::JOBS[0], self.realm.world.grid.center(t), y + 1.);
        self.realm.mobs.list[i].state.charge = 1.;
        self.target_mob = Some(i);
        self.pending_place = true;
        self.place_block();
        assert!(!self.realm.mobs.list[i].asleep());
        assert!(self.sleeping);
        self.render_shot(r, "smoke_bed_dusk.png", true, false);
    }

    pub(super) fn library_shot(&mut self, r: &mut Renderer) {
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let t = self.realm.world.grid.locate(dir);
        let (along, front) = planet::tangent_frame(dir);
        let k = y as i32;
        let stand = self.tiles_toward(t, along, 1);
        let camera = self.tiles_toward(t, front, 3);
        for tile in self.realm.world.grid.ring(t, 5) {
            self.realm.world.set_edit(tile, k - 1, world::PLANKS);
            for h in k..k + 5 { self.realm.world.set_edit(tile, h, AIR); }
        }
        let shelf = self.tiles_toward(t, -along, 1);
        self.realm.world.set_edit(shelf, k, world::SHELF);
        self.realm.world.set_edit(shelf, k + 1, world::SHELF);
        self.realm.world.set_edit(stand, k, world::READING_STAND);
        self.realm.storage.ensure((stand, k), 1).slots[0] = self.inv.slot(0);
        self.stand_looking(camera, y, self.cell_point(t, y + 0.8));
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.time = noon_at(dir);
        self.outline_buf.clear();
        self.render_shot(r, "build_library.png", false, false);
        self.open_storage((stand, k));
        assert!(self.inv_ui.reader.is_some());
    }

    /// Display blocks with what they show, and two compost bins
    /// (`build_display.png`).
    pub(super) fn display_shot(&mut self, r: &mut Renderer) {
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let t = self.realm.world.grid.locate(dir);
        let (along, front) = planet::tangent_frame(dir);
        let k = y as i32;
        for tile in self.realm.world.grid.ring(t, 5) {
            self.realm.world.set_edit(tile, k - 1, world::PLANKS);
            for h in k..k + 5 { self.realm.world.set_edit(tile, h, AIR); }
        }
        let wall = self.tiles_toward(t, -front, 1);
        for tile in [wall, self.tiles_toward(wall, along, 1), self.tiles_toward(wall, -along, 1)] {
            for h in k..k + 3 { self.realm.world.set_edit(tile, h, world::BRICK); }
        }
        let state = self.realm.world.frame_state_at((t, k + 1), (wall, k + 1)).expect("a frame hangs on the wall");
        self.realm.world.set_edit(t, k + 1, world::Voxel::new(world::HEX_FRAME, state));
        self.realm.storage.ensure((t, k + 1), 1).slots[0] = craft::Stack::new(craft::IRON_SWORD, 1);
        let camera = self.tiles_toward(t, front, 3);
        let (dressed, bare) = (self.tiles_toward(t, along, 1), self.tiles_toward(t, -along, 1));
        for (tile, worn) in [(dressed, world::DRESSED), (bare, 0)] {
            let facing = self.realm.world.facing_edge(tile, self.realm.world.grid.tile(camera).center);
            self.realm.world.set_edit(tile, k, world::Voxel::new(world::GEAR_STAND, facing | worn));
        }
        let gear = [craft::IRON_HELM, craft::IRON_CUIRASS, craft::IRON_GREAVES, craft::IRON_BOOTS, craft::IRON_PICK];
        let stand = self.realm.storage.ensure((dressed, k), world::STAND_SLOTS);
        for (slot, item) in stand.slots.iter_mut().zip(gear) { *slot = craft::Stack::new(item, 1); }
        for (tile, plant) in [(dressed, craft::SUNPETAL), (bare, craft::PINE_SAPLING)] {
            let state = world::pot_state(plant).expect("a pot takes it");
            self.realm.world.set_edit(self.tiles_toward(tile, front, 1), k, world::Voxel::new(world::BLOOM_POT, state));
        }
        for (tile, fill) in [(self.tiles_toward(dressed, along, 1), world::BIN_FULL / 2), (self.tiles_toward(bare, -along, 1), world::BIN_READY)] {
            self.realm.world.set_edit(tile, k, world::Voxel::new(world::COMPOST_BIN, fill));
        }
        self.shown.stale();
        self.stand_looking(camera, y, self.cell_point(t, y + 1.0));
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.time = noon_at(dir);
        self.outline_buf.clear();
        self.render_shot(r, "build_display.png", false, false);
    }

    /// A haul crate between two kinchests with the same three marks, and
    /// one with a single mark (`build_kinchests.png`).
    pub(super) fn kinchest_shot(&mut self, r: &mut Renderer) {
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let t = self.realm.world.grid.locate(dir);
        let (along, front) = planet::tangent_frame(dir);
        let k = y as i32;
        for tile in self.realm.world.grid.ring(t, 5) {
            self.realm.world.set_edit(tile, k - 1, world::PLANKS);
            for h in k..k + 5 { self.realm.world.set_edit(tile, h, AIR); }
        }
        self.realm.world.set_edit(t, k, world::HAUL_CRATE);
        let left = self.tiles_toward(t, -along, 1);
        let right = self.tiles_toward(t, along, 1);
        let far = self.tiles_toward(right, along, 1);
        for (tile, marks) in [(left, [1, 3, 6]), (right, [1, 3, 6]), (far, [0, 0, 4])] {
            let (b, state) = crate::defs::blocks::kin_block(marks);
            self.realm.world.set_edit(tile, k, world::Voxel::new(b, state));
        }
        let camera = self.tiles_toward(t, front, 3);
        self.stand_looking(camera, y + 1.0, self.cell_point(t, y + 0.6));
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.time = noon_at(dir);
        self.outline_buf.clear();
        self.render_shot(r, "build_kinchests.png", false, false);
    }

    fn build_storage_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let coffer_t = self.tiles_toward(t, north, 2);
        self.realm.world.set_edit(t, k, world::CRATE);
        self.realm.world.set_edit(coffer_t, k, world::COFFER);
        self.inv.add(craft::PLANKS, 24);
        self.inv.add(craft::IRON_BAR, 8);
        self.inv.add(craft::LOAF, 6);
        self.inv.add(craft::IRON_PICK, 1);
        let crate_box = self.realm.storage.ensure((t, k), world::CRATE.def().storage as usize);
        crate_box.slots[0] = craft::Stack::new(craft::STONE, 32);
        crate_box.slots[1] = craft::Stack::new(craft::GLIMMER, 5);
        crate_box.slots[4] = craft::Stack::new(craft::WOOD_SWORD, 1);
        let cof_box = self.realm.storage.ensure((coffer_t, k), world::COFFER.def().storage as usize);
        cof_box.slots[0] = craft::Stack::new(craft::CORESTONE, 4);
        cof_box.slots[9] = craft::Stack::new(craft::BRICK, 48);
        cof_box.slots[27] = craft::Stack::new(craft::LANTERN, 6);
        let y = k as f32;
        self.stand_looking(stand, y + 0.4, self.cell_point(t, y + 0.5));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "build_storage_world.png", false, false);
        self.open_storage((t, k));
        assert!(self.inv_ui.store.is_some());
        self.render_shot_sized(r, "build_storage_crate.png", 800, 600, true, false);
        self.close_craft();
        self.open_storage((coffer_t, k));
        assert!(self.inv_ui.store.is_some());
        self.render_shot_sized(r, "build_storage_coffer.png", 800, 600, true, false);
        self.close_craft();
        println!("Build storage gallery passed");
    }

    fn build_ladders_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let tower = self.tiles_toward(t, -north, 2);
        let ladder_t = self.realm.world.grid.neighbors(tower).into_iter()
            .min_by(|&a, &b| {
                let da = self.realm.world.grid.center(a).distance_squared(self.realm.world.grid.center(stand));
                let db = self.realm.world.grid.center(b).distance_squared(self.realm.world.grid.center(stand));
                da.total_cmp(&db)
            })
            .unwrap();
        let side = self.realm.world.grid.neighbors(ladder_t).iter().position(|&n| n == tower).unwrap() as u8 + 1;
        for h in k..k + 5 {
            self.realm.world.set_edit(tower, h, world::PLANKS);
            self.realm.world.set_edit(ladder_t, h, world::Voxel::new(world::LADDER, side));
        }
        let overhang = self.tiles_toward(tower, north, 1);
        self.realm.world.set_edit(overhang, k + 4, world::PLANKS);
        for h in (k + 1..k + 4).rev() {
            self.realm.world.set_edit(overhang, h, world::Voxel::new(world::ROPE, 0));
        }
        let y = k as f32;
        self.stand_looking(stand, y + 1.0, self.cell_point(tower, y + 2.5));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "build_ladders.png", false, false);
        // Verify survival climbing works on the built ladder.
        self.player = Player::new(&self.realm.world, self.realm.world.grid.center(ladder_t), y + 0.05);
        for _ in 0..60 {
            self.player.update(&self.realm.world, &Input { jump: true, ..Input::none() }, STEP);
        }
        assert!(self.player.body.y > y + 2.5, "smoke ladder climb failed: y={}", self.player.body.y);
        println!("Build ladders and rope gallery passed");
    }

    fn build_steps_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let east = planet::tangent_frame(self.realm.world.grid.center(t)).0;
        let base = self.tiles_toward(t, -east, 1);
        for (row, (slab, step, full)) in [
            (world::PLANK_SLAB, world::PLANK_STEP, world::PLANKS),
            (world::STONE_SLAB, world::STONE_STEP, world::STONE),
            (world::BRICK_SLAB, world::BRICK_STEP, world::BRICK),
        ]
        .into_iter()
        .enumerate()
        {
            let origin = self.tiles_toward(base, north, row * 2);
            let s0 = origin;
            let s1 = self.tiles_toward(s0, -east, 1);
            let s2 = self.tiles_toward(s1, -east, 1);
            let s3 = self.tiles_toward(s2, -east, 1);
            let f1 = self.realm.world.facing_edge(s1, self.realm.world.grid.center(s0));
            let f2 = self.realm.world.facing_edge(s2, self.realm.world.grid.center(s1));
            self.realm.world.set_edit(s0, k, world::Voxel::new(slab, 0));
            self.realm.world.set_edit(s1, k, world::Voxel::new(step, f1));
            self.realm.world.set_edit(s2, k, full);
            self.realm.world.set_edit(s2, k + 1, world::Voxel::new(step, f2));
            self.realm.world.set_edit(s3, k, full);
            self.realm.world.set_edit(s3, k + 1, world::Voxel::new(slab, 1));
        }
        let y = k as f32;
        self.stand_looking(stand, y + 1.4, self.cell_point(base, y + 1.0));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "build_steps.png", false, false);
        println!("Build slabs and steps gallery passed");
    }

    fn build_raft_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let east = planet::tangent_frame(self.realm.world.grid.center(t)).0;
        let pool_c = self.tiles_toward(t, -north, 5);
        for tile in self.realm.world.grid.ring(pool_c, 3) {
            self.realm.world.set_edit(tile, k - 2, world::SAND);
            self.realm.world.set_edit(tile, k - 1, world::WATER);
            for h in k..k + 5 {
                self.realm.world.set_edit(tile, h, AIR);
            }
        }
        let raft_dir = self.realm.world.grid.center(pool_c);
        let id = self.realm.rafts.spawn(&self.realm.world, raft_dir, (k - 1) as f32 + 0.85, east);
        let view_t = self.tiles_toward(pool_c, east, 4);
        let y = k as f32;
        self.stand_looking(view_t, y + 1.2, self.cell_point(pool_c, y));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "build_raft.png", false, false);
        // Quick sanity check that the raft breaks back into an item.
        self.break_raft(id);
        assert!(self.realm.rafts.list.is_empty());
        assert!(self.realm.drops.list.iter().any(|d| d.state.stack.item == craft::RAFT));
        self.realm.drops.list.clear();
        let _ = stand;
        println!("Build raft gallery passed");
    }

    fn build_hatch_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let east = planet::tangent_frame(self.realm.world.grid.center(t)).0;
        let deck = self.tiles_toward(t, north, 3);
        let closed_t = deck;
        let open_t = self.tiles_toward(deck, east, 1);
        for tile in [closed_t, open_t] {
            self.realm.world.set_edit(tile, k - 2, world::AIR);
            self.realm.world.set_edit(tile, k - 1, world::AIR);
        }
        self.realm.world.set_edit(closed_t, k - 1, world::Voxel::new(world::HATCH, 0));
        self.realm.world.set_edit(open_t, k - 1, world::Voxel::new(world::HATCH, 1));
        let y = k as f32;
        self.stand_looking(stand, y + 1.4, self.cell_point(deck, y));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "build_hatch.png", false, false);
        println!("Build hatch gallery passed");
    }

    fn build_marker_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let east = planet::tangent_frame(self.realm.world.grid.center(t)).0;
        let row_start = self.tiles_toward(t, -east, 2);
        for (i, color) in [0u8, 1, 2, 3, 4, 5].into_iter().enumerate() {
            let mt = self.tiles_toward(row_start, north, i);
            self.realm.world.set_edit(mt, k - 1, world::STONE);
            self.realm.world.set_edit(mt, k, world::Voxel::new(world::MARKER, color));
        }
        self.inv = Inventory::new();
        self.inv.add(craft::WAYGLASS, 1);
        self.hotbar = 0;
        let y = k as f32;
        self.stand_looking(stand, y + 0.8, self.cell_point(self.tiles_toward(row_start, north, 2), y + 0.8));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.render_shot(r, "build_markers.png", true, false);
        println!("Build marker posts gallery passed");
    }

    /// Sheerpanes, tintglass, floorweaves, combwicks, a dyed bed, setstone
    /// and a lantern on a hangchain under a roof, by day and by night.
    fn build_decor_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let east = planet::tangent_frame(self.realm.world.grid.center(t)).0;
        let site = self.tiles_toward(t, -north, 2);
        let w = &mut self.realm.world;
        for tile in w.grid.ring(site, 2) {
            w.set_edit(tile, k + 3, world::PLANKS);
        }
        w.set_edit(site, k + 2, world::HANGCHAIN);
        w.set_edit(site, k + 1, world::Voxel::new(world::LANTERN, world::HANG));
        let eye = w.grid.center(stand);
        for (i, pane) in [world::SHEERPANE, world::ROSE_SHEERPANE, world::SKY_SHEERPANE].into_iter().enumerate() {
            let p = self.tiles_toward(site, north, i + 1);
            let w = &mut self.realm.world;
            let edge = w.pane_edge(p, eye);
            w.set_edit(p, k, world::Voxel::new(pane, edge));
            w.set_edit(p, k + 1, world::Voxel::new(pane, edge));
        }
        let back = self.tiles_toward(site, -east, 1);
        let rug = self.tiles_toward(site, east, 1);
        let candle = self.tiles_toward(rug, -north, 1);
        let bed = self.tiles_toward(site, -north, 1);
        let stone = self.tiles_toward(bed, -north, 1);
        let w = &mut self.realm.world;
        w.set_edit(back, k, world::GOLD_TINTGLASS);
        w.set_edit(back, k + 1, world::MINT_TINTGLASS);
        w.set_edit(site, k, world::MINT_FLOORWEAVE);
        w.set_edit(rug, k, world::MINT_FLOORWEAVE);
        w.set_edit(candle, k, world::Voxel::new(world::COMBWICK_LIT, 3));
        w.set_edit(bed, k, world::EMBER_BED);
        w.set_edit(stone, k, world::BLACK_SETSTONE);
        w.set_edit(stone, k + 1, world::SKY_SILTMIX);
        w.settle_light();
        let y = k as f32;
        self.stand_looking(stand, y + 1.4, self.cell_point(site, y + 0.8));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        let noon = noon_at(self.player.up());
        self.time = noon;
        self.render_shot(r, "build_decor.png", false, false);
        self.time = noon + DAY_LENGTH * 0.5;
        self.render_shot(r, "build_decor_night.png", false, false);
        self.time = noon;
        println!("Build decor gallery passed");
    }

    /// A rig of rigpoles and rigplanks, hexcanvases on a stone wall, a
    /// firering with food on it and a firering on a sheaf bale sending up
    /// a tall column of smoke, by day, by night and from far away.
    fn build_rig_shots(&mut self, r: &mut Renderer, t: u32, stand: u32, north: Vec3, k: i32) {
        let east = planet::tangent_frame(self.realm.world.grid.center(t)).0;
        let w = &mut self.realm.world;
        for tile in w.grid.ring(t, 6) {
            for h in k..k + 7 {
                w.set_edit(tile, h, AIR);
            }
        }
        // rigpoles three high with rigplanks reaching out from the top
        let pole = self.tiles_toward(t, north, 2);
        let planks: Vec<u32> = (1..=3).map(|i| self.tiles_toward(pole, -east, i)).collect();
        let w = &mut self.realm.world;
        for h in k..k + 3 {
            w.set_edit(pole, h, world::RIGPOLE);
        }
        for (i, &p) in planks.iter().enumerate() {
            w.set_edit(p, k + 2, world::Voxel::new(world::RIGPLANK, i as u8 + 1));
        }
        // a stone wall two high with a canvas of each size on it
        let walls = [self.tiles_toward(t, -east, 2), self.tiles_toward(self.tiles_toward(t, -east, 2), -north, 1)];
        for (i, &wall) in walls.iter().enumerate() {
            let w = &mut self.realm.world;
            for h in k..k + 2 {
                w.set_edit(wall, h, world::STONE);
            }
            let front = self.tiles_toward(wall, east, 1);
            let w = &mut self.realm.world;
            let want = if i == 0 { world::TALL_HEXCANVAS } else { world::HEXCANVAS };
            if let Some(v) = (0..8).filter_map(|roll| w.canvas_for((front, k), (wall, k), roll)).find(|v| v.block() == want) {
                w.set_edit(front, k, v);
            }
        }
        // a firering with food on it, and one on a sheaf bale
        let cook = self.tiles_toward(t, -north, 1);
        let signal = self.tiles_toward(t, -north, 3);
        let w = &mut self.realm.world;
        w.set_edit(cook, k, world::FIRERING);
        w.set_edit(signal, k, world::SHEAF_BALE);
        w.set_edit(signal, k + 1, world::FIRERING);
        let food = self.realm.storage.ensure((cook, k), 4);
        food.slots[0] = craft::Stack::new(craft::RAW_MEAT, 1);
        food.slots[2] = craft::Stack::new(craft::FIN, 1);
        self.shown.stale();
        self.realm.world.settle_light();
        let y = k as f32;
        let back = self.tiles_toward(stand, east, 2);
        self.stand_looking(back, y + 3.0, self.cell_point(t, y + 1.0));
        self.sync_viewpoint_chunks(r, self.player.up(), y, true);
        self.particles.clear();
        for _ in 0..900 {
            self.sim_steps += 1;
            self.fire_smoke();
            self.particles.update(&self.realm.world, STEP, self.settings.particles);
        }
        self.particles.build_instances(&self.realm.world);
        let noon = noon_at(self.player.up());
        self.time = noon;
        self.render_shot(r, "build_rig.png", false, false);
        self.time = noon + DAY_LENGTH * 0.5;
        self.render_shot(r, "build_rig_night.png", false, false);
        self.time = noon;
        let near = self.tiles_toward(walls[0], east, 3);
        self.stand_looking(near, y + 0.6, self.cell_point(self.tiles_toward(walls[0], east, 1), y + 1.0));
        self.render_shot(r, "build_canvas.png", false, false);
        let far = self.tiles_toward(t, -north, 16);
        self.stand_looking(far, y + 14.0, self.cell_point(signal, y + 8.0));
        self.sync_viewpoint_chunks(r, self.player.up(), y + 14.0, true);
        self.particles.build_instances(&self.realm.world);
        self.render_shot(r, "build_signal.png", false, false);
        self.particles.clear();
        println!("Build rig gallery passed");
    }
}
