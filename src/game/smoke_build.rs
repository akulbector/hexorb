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
}
