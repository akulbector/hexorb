//! Exercise the same drawing functions as the window, at both supported
//! smoke sizes. Count whitespace-separated tokens containing a letter,
//! excluding stack counts, durability values and punctuation.
use super::*;

const SIZES: [(u32, u32); 2] = [(1280, 720), (800, 600)];

fn checked_hud(w: u32, h: u32) -> Hud {
    let mut hud = Hud::from_buf(Vec::new(), w as f32, h as f32);
    hud.labels = Some(Vec::new());
    hud
}

fn check(hud: &Hud, name: &str) -> String {
    let labels = hud.labels.as_ref().unwrap();
    let words = labels.iter().flat_map(|(_, s)| s.split_whitespace()).filter(|w| w.chars().any(|c| c.is_ascii_alphabetic())).count();
    if matches!(name, "play" | "released" | "orbit" | "host" | "guest") {
        assert_eq!(words, 0, "unexpected text in {name}: {labels:?}");
    }
    if matches!(name, "inventory" | "craft" | "split" | "grid" | "furnace" | "full" | "ghost") {
        assert!(labels.iter().filter(|(_, label)| label.chars().any(|c| c.is_alphabetic())).count() <= 1);
    }
    for (i, ([l, t, r, b], label)) in labels.iter().enumerate() {
        assert!(*l >= 6. && *t >= 6. && *r <= hud.w - 6. && *b <= hud.h - 6., "{name}: {label} near edge");
        for ([x, y, u, v], other) in &labels[..i] {
            assert!(r <= x || u <= l || b <= y || v <= t, "{name}: {other} overlaps {label}");
        }
    }
    let path = format!("smoke_ui_{name}_{}x{}.png", hud.w, hud.h);
    println!("{path} {words} words");
    path
}

impl Game {
    fn ui_pair(&mut self, r: &mut Renderer, name: &str) {
        self.mesh_figures();
        for (w, h) in SIZES {
            let (uniforms, view_proj, cam) = self.frame_data(w as f32 / h as f32);
            let mut hud = checked_hud(w, h);
            self.paint_hud(&mut hud);
            let path = check(&hud, name);
            let draw_chunks = self.draw_full_chunks(cam);
            let frame = Frame { uniforms, view_proj, cam, outline: &self.outline_buf, crack: &self.crack_buf, mobs: &self.mob_buf, particles: &self.particles.gpu, hand: &self.hand_buf, hud: &hud.v, coarse: self.coarse_draws(), draw_chunks, shadow: self.shadow_view(w as f32 / h as f32) };
            r.screenshot(&frame, w, h, &path).unwrap();
        }
    }

    pub(super) fn archery_gallery(&mut self, r: &mut Renderer) {
        self.inv = Inventory::new();
        self.inv.add(craft::BOW, 1);
        self.inv.add(craft::ARROW, 12);
        self.inv.add(craft::GLIMMER_ARROW, 8);
        self.inv.add(craft::CINDER_ARROW, 4);
        self.inv.add(craft::BAGS, 1);
        self.inv.add(craft::SHIELD, 1);
        self.hotbar = 0;
        self.mouse_right = true;
        self.aim(1.2);
        assert_eq!(self.draw_fraction(), 1.);
        self.render_shot(r, "smoke_bow.png", true, true);
        self.mouse_right = false;
        self.aim(STEP);
        assert!(self.inv.swap(5, craft::OFF_HAND));
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.ui_pair(r, "off_hand");
    }

    pub(super) fn tonic_gallery(&mut self, r: &mut Renderer) {
        use crate::effects::Effect::*;
        self.close_craft();
        self.inv = Inventory::new();
        for item in [craft::WATER_FLASK, craft::ROOT, craft::FLASK_EMPTY, craft::STAR_GRIT,
                     craft::SEAM_CRYSTAL, craft::PITCHCOAL, craft::ASH] {
            self.inv.add(item, 1);
        }
        self.open_inventory(inv_ui::InvFocus::Craft);
        self.inv_ui.station = Some(world::STEEPER);
        let id = RECIPES.iter().position(|r| r.output.0 == craft::tonics::plain(Mend)).unwrap();
        self.choose_pattern(id);
        self.ui_pair(r, "steeper");
        self.close_craft();
        self.message.1 = 0.;
        self.needs.vitals.effects.apply(Pace, 2, false);
        self.needs.vitals.effects.apply(Mend, 1, false);
        self.needs.vitals.effects.apply(Drift, 1, true);
        self.needs.vitals.effects.tick(12.);
        self.ui_pair(r, "effects");
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.cursor = (21., 46.);
        self.ui_pair(r, "effect_hover");
        self.close_craft();
        let eye = self.player.eye_world(self.realm.world.spec());
        let at = eye + self.player.look_dir() * (eye.length() * (self.realm.world.spec().q - 1.) * 3.);
        self.burst_tonic(craft::tonics::Tonic { kind: Gills, rank: 0, thrown: true }, at);
        self.particles.update(&self.realm.world, 0.13, self.settings.particles);
        self.particles.build_instances(&self.realm.world);
        self.ui_pair(r, "burst");
    }

    pub(super) fn book_gallery(&mut self, r: &mut Renderer) {
        self.close_craft();
        self.needs.vitals.effects = Default::default();
        self.inv = Inventory::new();
        self.inv.add(craft::BOOK, 1);
        self.inv.add(craft::QUILL, 1);
        self.hotbar = 0;
        self.open_book();
        self.book_key(KeyCode::KeyA, "We found the gate");
        self.book_key(KeyCode::Enter, "");
        self.book_key(KeyCode::KeyA, "under the ridge.");
        self.ui_pair(r, "writing");
        let (w, h) = self.screen;
        let s = super::super::books::scale(w, h);
        self.book_click(w*0.5-51.*s, h*0.5+113.*s);
        self.book_key(KeyCode::KeyA, "Our crossing");
        self.ui_pair(r, "signing");
        self.book_click(w*0.5-51.*s, h*0.5+113.*s);
        assert!(self.inv.slot(0).unwrap().book.signed());
        self.open_book();
        self.ui_pair(r, "reading");
        self.close_craft();
        self.library_shot(r);
        self.ui_pair(r, "stand");
        self.close_craft();
        self.display_shot(r);
    }

    /// Looking through a farglass, then the live daywheel and homeneedle
    /// in the hotbar and hand, then a carrysack's panel.
    pub(super) fn handy_gallery(&mut self, r: &mut Renderer) {
        self.close_craft();
        self.inv = Inventory::new();
        for item in [craft::FARGLASS, craft::DAYWHEEL, craft::HOMENEEDLE, craft::CARRYSACK, craft::GLIMMER] {
            self.inv.add(item, 1);
        }
        self.hotbar = 0;
        self.mouse_right = true;
        for _ in 0..30 {
            self.update_zoom(STEP);
        }
        assert!(self.zoom_share() < 0.3, "the farglass zooms in");
        self.ui_pair(r, "farglass");
        self.mouse_right = false;
        for _ in 0..30 {
            self.update_zoom(STEP);
        }
        self.hotbar = 1;
        self.ui_pair(r, "daywheel");
        self.hotbar = 2;
        self.ui_pair(r, "homeneedle");
        self.hotbar = 3;
        assert!(self.open_sack());
        self.inv.add(craft::GLIMMER, 39);
        assert!(self.store_op(crate::net::StoreOp::QuickMove { slot: 4 }));
        self.ui_pair(r, "carrysack");
        self.close_craft();
        self.kinchest_shot(r);
    }

    /// The scripted player plays the tutorial chain; a picture of the
    /// panel for every step and hint (`smoke_ui_tutorial_*.png`).
    pub(super) fn tutorial_gallery(&mut self, r: &mut Renderer) {
        let (dir, y) = find_spawn(&self.realm.world, first_spawn_dir());
        let home = self.realm.world.grid.locate(dir);
        let mut shots = 0;
        let result = self.play_tutorial(home, y as i32, &mut |g, name| {
            let (up, feet) = (g.player.up(), g.player.body.y);
            g.sync_viewpoint_chunks(r, up, feet, true);
            g.ui_pair(r, name);
            shots += 1;
        });
        if let Err(e) = result {
            panic!("tutorial run failed: {e}");
        }
        println!("tutorial run: every step done, {shots} panel pictures at each size");
        self.guide_gallery(r);
        self.tutorial = Default::default();
    }

    /// Every page of the guide, one still locked, and the new-page mark on
    /// the hotbar (`smoke_ui_guide_*.png`).
    fn guide_gallery(&mut self, r: &mut Renderer) {
        let n = crate::defs::guide::PAGES.len();
        self.inv.add(craft::GUIDE_BOOK, 1);
        self.tutorial.rec.pages = (1 << n) - 1;
        self.tutorial.rec.unread = 0b1010;
        self.ui_pair(r, "guide_mark");
        self.open_guide();
        for i in 0..n {
            assert_eq!(self.inv_ui.guide.map(|g| g.page), Some(i));
            self.ui_pair(r, &format!("guide_page_{i:02}"));
            self.guide_key(KeyCode::ArrowRight);
        }
        self.tutorial.rec.pages &= !(1 << 8);
        self.read_page(8);
        self.ui_pair(r, "guide_locked");
        self.close_craft();
        println!("guide: {n} pages at each size");
    }

    pub(super) fn lan_ui_shots(&mut self, r: &mut Renderer) {
        let chat = std::mem::take(&mut self.chat);
        let ttl = self.message.1;
        self.message.1 = 0.;
        // A new guest gets the tutorial panel; these shots show the bare HUD.
        let tutorial = std::mem::replace(&mut self.settings.tutorial, false);
        if self.role.is_guest() {
            self.ui_pair(r, "guest");
            if let Role::Guest(g) = &mut self.role {
                g.lost = Some("The host closed the game.".into());
            }
            self.ui_pair(r, "disconnected");
            if let Role::Guest(g) = &mut self.role {
                g.lost = None;
            }
        } else {
            self.ui_pair(r, "host");
            self.help = true;
            self.ui_pair(r, "host_help");
            self.help = false;
        }
        self.keys.insert(KeyCode::Tab);
        self.ui_pair(r, "players");
        self.keys.remove(&KeyCode::Tab);
        self.chat = chat;
        self.message.1 = ttl;
        self.settings.tutorial = tutorial;
    }

    pub(super) fn ui_shots(&mut self, r: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.player.flying = false;
        self.player.body.y = self.realm.world.surface_height(self.player.body.tile) as f32 + 1.01;
        self.player.pitch = -0.16;
        self.grabbed = true;
        self.hotbar = 0;
        self.message.1 = 0.;
        self.chat = Default::default();
        self.ui_pair(r, "play");
        let xp = self.needs.vitals.xp;
        self.needs.vitals.xp = 87;
        self.ui_pair(r, "experience");
        let pack = self.inv.clone();
        self.inv = Inventory::new();
        for item in [craft::IRON_PICK,craft::IRON_SWORD,craft::IRON_HELM,craft::STAR_GRIT] {
            self.inv.add(item,1);
        }
        self.open_bench((self.player.body.tile, self.player.body.y as i32));
        self.ui_pair(r,"bench");
        self.close_craft();
        self.inv.add(craft::IRON_PICK,1);
        self.inv.add(craft::IRON_BAR,3);
        self.inv.damage_slot(0,200);
        self.open_mending((self.player.body.tile, self.player.body.y as i32));
        if let Some(m) = &mut self.inv_ui.mending { m.picks = [Some(0), Some(5)]; }
        self.ui_pair(r,"mending");
        self.close_craft();
        self.inv = pack;
        self.needs.vitals.xp = xp;
        self.chat.push("Mira: Near the bridge".into());
        self.chat.push("Kai: On my way".into());
        self.open_chat();
        self.ui_pair(r, "chat");
        self.chat = Default::default();
        self.overlay_key(KeyCode::KeyH);
        assert!(self.help);
        self.ui_pair(r, "help");
        self.overlay_key(KeyCode::KeyH);
        self.overlay_key(KeyCode::KeyV);
        assert!(self.settings_open);
        self.ui_pair(r, "settings_overlay");
        self.overlay_key(KeyCode::KeyV);
        assert!(!self.settings_open);
        self.overlay_key(KeyCode::F3);
        assert!(self.debug && self.frame_ms > 0.);
        self.ui_pair(r, "debug");
        self.overlay_key(KeyCode::F3);
        self.grabbed = false;
        self.ui_pair(r, "released");
        self.orbit = true;
        self.ui_pair(r, "orbit");
        self.orbit = false;
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.ui_pair(r, "inventory");
        self.inv_ui.held = Some((4, true));
        self.cursor = (480., 250.);
        self.ui_pair(r, "split");
        self.open_inventory(inv_ui::InvFocus::Craft);
        self.choose_pattern(0);
        self.ui_pair(r, "ghost");
        self.choose_pattern(17);
        assert_eq!(craft::matching(self.inv_ui.cells, None), Some(17));
        self.ui_pair(r, "craft");
        self.ui_pair(r, "grid");
        self.open_inventory(inv_ui::InvFocus::Craft);
        let tile = self.realm.world.grid.neighbors(self.player.body.tile)[0];
        let layer = self.player.body.y.floor() as i32;
        let old = self.realm.world.voxel(tile, layer);
        assert!(self.realm.world.set_raw(tile, layer, world::FURNACE));
        self.inv_ui.station = Some(world::FURNACE);
        self.choose_pattern(16);
        assert_eq!(craft::matching(self.inv_ui.cells, self.inv_ui.station), Some(16));
        self.ui_pair(r, "furnace");
        let previous = self.inv.clone();
        self.inv.add(craft::IRON_BAR, 64 * 36);
        self.inv_key(KeyCode::Enter);
        assert_eq!(self.message.0, "Inventory full");
        assert!(self.message.1 > 0. && self.message.1 <= 2.);
        self.ui_pair(r, "full");
        self.inv = previous;
        self.realm.world.set_raw(tile, layer, old);
        self.respawn();
        self.ui_pair(r, "death");
        self.open_pause();
        self.ui_pair(r, "pause");
        self.close_pause();
        let mut m = menu::Menu::new("Player".into());
        menu_pair(r, &mut m, "main");
        m.screen = menu::Screen::Settings;
        menu_pair(r, &mut m, "settings");
        m.screen = menu::Screen::Join;
        menu_pair(r, &mut m, "join");
        let games = (1..=5u8)
            .map(|i| net::Found {
                addr: std::net::SocketAddr::from(([192, 168, 1, i], net::DEFAULT_PORT)),
                beacon: net::Beacon {
                    protocol: net::PROTOCOL,
                    version: net::GAME_VERSION.into(),
                    name: format!("Player{i}"),
                    players: i,
                    port: net::DEFAULT_PORT,
                },
                seen: std::time::Instant::now(),
            })
            .collect();
        m.set_found_games(games);
        menu_pair(r, &mut m, "games");
        m.busy = true;
        m.info("Connecting");
        menu_pair(r, &mut m, "connecting");
        m.error("Name taken");
        menu_pair(r, &mut m, "error");
        Self::world_menu_shots(r);
    }

    /// The world list with one world of each size, the new world screen and
    /// the delete question.
    fn world_menu_shots(r: &mut Renderer) {
        let now = world::now_secs();
        let names = ["Tiny moon", "First planet", "Long journey with a long name", "Huge"];
        let ages = [90, 3 * 3600, 2 * 86_400, 40 * 86_400];
        let mut m = menu::Menu::new("Player".into());
        m.worlds.list = crate::planet::SIZES
            .iter()
            .zip(names.iter().zip(ages))
            .map(|(size, (name, age))| {
                let about = world::About { mode: u8::from(age == 90), last_played: now - age, ..world::About::new(&world::clean_world_name(name), size.freq, 1) };
                Place { dir: world::world_dir(name), about, old_file: None }
            })
            .collect();
        m.worlds.picked = 1;
        m.screen = menu::Screen::Worlds;
        menu_pair(r, &mut m, "worlds");
        m.screen = menu::Screen::Create;
        m.worlds.new_name = "Planet 5".into();
        m.worlds.size = 3;
        menu_pair(r, &mut m, "create");
        m.screen = menu::Screen::Rename;
        menu_pair(r, &mut m, "rename");
        m.screen = menu::Screen::Delete;
        menu_pair(r, &mut m, "delete");
    }
}

fn menu_pair(r: &mut Renderer, menu: &mut menu::Menu, name: &str) {
    for (w, h) in SIZES {
        let mut hud = checked_hud(w, h);
        menu.draw(&mut hud);
        let path = check(&hud, name);
        let frame = App::menu_sky(hud.w, hud.h, &hud.v);
        r.screenshot(&frame, w, h, &path).unwrap();
    }
}
