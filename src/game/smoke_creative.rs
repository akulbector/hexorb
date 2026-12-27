//! Exercise the small palette after the last standard gallery frame.
use super::*;

impl Game {
    pub(super) fn creative_gallery(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.inv = Inventory::new();
        self.hotbar = 0;
        self.apply_mode(true);
        self.message.1 = 0.;
        self.help = false;
        self.debug = false;
        self.orbit = false;
        self.screen = (800., 600.);
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let t = self.realm.world.grid.locate(dir);
        let east = planet::tangent_frame(dir).0;
        let stand = self.tiles_toward(t, east, 4);
        let side = self.tiles_toward(t, -dir.cross(east), 2);
        let k = y as i32;
        for tile in self.realm.world.grid.ring(t, 5) {
            self.realm.world.set_edit(tile, k-1, world::GRASS);
            for h in k..k+6 { self.realm.world.set_edit(tile, h, AIR); }
        }
        self.stand_looking(stand, y+0.4, self.cell_point(t, y+0.6));
        self.creative_key(KeyCode::KeyK);
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.cursor = (110., 153.);
        self.inv_click(self.cursor.0, self.cursor.1, false);
        assert_eq!(self.held(), craft::STONE);
        self.render_shot_sized(r, "creative_blocks.png", 800, 600, true, false);
        self.close_craft();
        let before = self.inv.slot(0);
        self.target_mob = None;
        self.target = Some(((t,k-1), Some((t,k))));
        self.pending_place = true;
        self.place_block();
        assert_eq!(self.realm.world.get(t,k), world::STONE);
        assert_eq!(self.inv.slot(0), before);
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.inv_key(KeyCode::Digit2);
        self.inv_click(477., 70., false);
        self.cursor = (110., 153.);
        self.inv_click(self.cursor.0, self.cursor.1, false);
        assert_eq!(self.held(), craft::CALL_MOSSBACK);
        self.render_shot_sized(r, "creative_calls.png", 800, 600, true, false);
        self.close_craft();
        self.target = Some(((side,k-1), Some((side,k))));
        self.pending_place = true;
        self.place_block();
        assert_eq!(self.realm.mobs.list[0].state.kind, Kind::Mossback);
        self.sync_viewpoint_chunks(r, dir, y, true);
        self.update_targets();
        self.render_shot(r, "creative_build.png", true, false);
        self.help = true;
        self.render_shot_sized(r, "creative_help.png", 800, 600, true, false);
        println!("Creative palette, unlimited stone and Mossback callstone passed");
    }
}
