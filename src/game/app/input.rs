use super::*;

impl App {
    pub(super) fn set_grab(&mut self, grab: bool) {
        let (Some(window), Some(game)) = (&self.window, &mut self.game) else { return };
        if game.smoke {
            return;
        }
        if grab {
            let _ = window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            window.set_cursor_visible(false);
            game.grabbed = true;
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
            game.grabbed = false;
            game.sprint = Default::default();
            game.mouse_left = false;
            // letting go of the window puts a drawn launcher down unthrown
            game.mouse_right = false;
            game.drawn = 0.0;
        }
    }

    fn key(&mut self, code: KeyCode) {
        let Some(game) = &mut self.game else { return };
        if game.lost_reason().is_some() {
            if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape) {
                self.back_to_menu();
            }
            return;
        }
        if game.settings_open {
            game.overlay_key(code);
            return;
        }
        if game.pause_open {
            let action = game.pause_key(code);
            self.apply_pause_action(action);
            return;
        }
        if game.spectator && !matches!(code, KeyCode::KeyT | KeyCode::Escape) { return; }
        if game.overlay_key(code) {
            return;
        }
        if game.inv_ui.guide.is_some() {
            game.guide_key(code);
            if !game.craft_open {
                self.set_grab(true);
            }
            return;
        }
        if game.craft_open {
            if game.inv_key(code) {
                self.set_grab(true);
            }
            return;
        }
        match code {
            KeyCode::KeyT => game.open_chat(),
            KeyCode::Escape => {
                game.open_pause();
                self.set_grab(false);
            }
            KeyCode::KeyC => {
                game.open_inventory(inv_ui::InvFocus::Craft);
                self.set_grab(false);
            }
            KeyCode::KeyE => {
                game.open_inventory(inv_ui::InvFocus::Slots);
                self.set_grab(false);
            }
            key if game.creative_key(key) => {}
            KeyCode::KeyZ => { game.inv_swap(game.hotbar, craft::OFF_HAND); }
            KeyCode::KeyF => game.player.flying = !game.player.flying,
            KeyCode::KeyO => game.orbit = !game.orbit,
            KeyCode::F5 => game.camera_view = game.camera_view.next(),
            KeyCode::F2 => game.toggle_tutorial_panel(),
            KeyCode::F1 => {
                game.open_guide();
                self.set_grab(false);
            }
            KeyCode::KeyQ => game.drop_held(game.keys.contains(&KeyCode::ShiftLeft) || game.keys.contains(&KeyCode::ShiftRight)),
            KeyCode::KeyP => game.save(),
            KeyCode::KeyM => {
                let m = game.audio.toggle_mute();
                game.say(if m { "Muted" } else { "Sound on" });
            }
            KeyCode::Digit1 => game.hotbar = 0,
            KeyCode::Digit2 => game.hotbar = 1,
            KeyCode::Digit3 => game.hotbar = 2,
            KeyCode::Digit4 => game.hotbar = 3,
            KeyCode::Digit5 => game.hotbar = 4,
            KeyCode::Digit6 => game.hotbar = 5,
            KeyCode::Digit7 => game.hotbar = 6,
            KeyCode::Digit8 => game.hotbar = 7,
            KeyCode::Digit9 => game.hotbar = 8,
            _ => {}
        }
    }
    fn handle_keyboard(&mut self, event: winit::event::KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else { return };
        if self.game.is_none() {
            if event.state == ElementState::Pressed {
                let prev = self.menu.settings;
                let a = self.menu.key(code);
                if let Some(t) = &event.text
                    && !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Backspace | KeyCode::Tab | KeyCode::Escape)
                {
                    self.menu.text(t);
                }
                if !self.cli.any_smoke() && self.menu.settings != prev {
                    self.menu.settings.save_default();
                }
                self.menu_action(a);
            }
        } else if event.state == ElementState::Pressed {
            if let Some(g) = &mut self.game && g.inv_ui.reader.is_some() && g.lost_reason().is_none() {
                g.book_key(code, event.text.as_deref().unwrap_or_default());
                return;
            }
            if let Some(g) = &mut self.game && g.typing_item_name() && g.lost_reason().is_none() {
                g.mending_key(code, event.text.as_deref().unwrap_or_default());
                return;
            }
            if let Some(g) = &mut self.game && g.chat.entry.is_some() && g.lost_reason().is_none() {
                g.type_line(code, event.text.as_deref().unwrap_or_default());
                return;
            }
            if self.game.as_mut().is_some_and(|g| g.skip_ending()) {
                return;
            }
            if !event.repeat {
                self.key(code);
            }
            if let Some(g) = &mut self.game {
                if code == KeyCode::KeyW && !event.repeat && g.grabbed && !g.craft_open && !g.help && !g.settings_open && !g.pause_open {
                    g.sprint.tap();
                }
                g.keys.insert(code);
            }
        } else if let Some(g) = &mut self.game {
            g.keys.remove(&code);
            if code == KeyCode::KeyW { g.sprint.latched = false; }
        }
    }

    fn handle_mouse_input(&mut self, state: ElementState, button: MouseButton) {
        if self.game.is_none() {
            if state == ElementState::Pressed && button == MouseButton::Left {
                let prev = self.menu.settings;
                let a = self.menu.click(self.cursor.0, self.cursor.1);
                if !self.cli.any_smoke() && self.menu.settings != prev {
                    self.menu.settings.save_default();
                }
                self.menu_action(a);
            }
            return;
        }
        let Some(g) = &mut self.game else { return };
        if g.lost_reason().is_some() {
            if state == ElementState::Pressed && button == MouseButton::Left {
                let (w, h) = g.screen;
                let (x, y) = self.cursor;
                for (quit, _, rect) in hud::disconnect_buttons(w, h) {
                    if crate::menu::hit_rect(rect, x, y) {
                        if quit {
                            self.done = true;
                        } else {
                            self.back_to_menu();
                        }
                        break;
                    }
                }
            }
            return;
        }
        if g.chat.entry.is_some() || g.help || g.goals_open {
            return;
        }
        if state == ElementState::Pressed && g.skip_ending() {
            return;
        }
        if g.settings_open {
            if state == ElementState::Pressed && button == MouseButton::Left {
                g.settings_click(g.cursor.0, g.cursor.1);
            }
            return;
        }
        if g.pause_open {
            if state == ElementState::Pressed && button == MouseButton::Left {
                let action = g.pause_click(g.cursor.0, g.cursor.1);
                self.apply_pause_action(action);
            }
            return;
        }
        if g.craft_open {
            if state == ElementState::Pressed {
                match button {
                    MouseButton::Left => g.inv_click(g.cursor.0, g.cursor.1, false),
                    MouseButton::Right => g.inv_click(g.cursor.0, g.cursor.1, true),
                    _ => {}
                }
            }
            return;
        }
        if !g.grabbed {
            if state == ElementState::Pressed && g.lost_reason().is_none() {
                self.set_grab(true);
            }
            return;
        }
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                g.mouse_left = true;
                g.pending_attack = true;
            }
            (MouseButton::Left, ElementState::Released) => g.mouse_left = false,
            (MouseButton::Right, ElementState::Pressed) => {
                g.pending_place = true;
                g.mouse_right = true;
            }
            (MouseButton::Right, ElementState::Released) => g.mouse_right = false,
            _ => {}
        }
    }

    fn handle_scroll(&mut self, delta: MouseScrollDelta) {
        let d = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(p) => (p.y / 20.0) as f32,
        };
        if self.game.is_none() {
            if d.abs() >= 0.5 {
                self.menu.scroll(d);
            }
            return;
        }
        let Some(g) = &mut self.game else { return };
        if g.chat.entry.is_none() && !g.help && !g.settings_open && !g.pause_open && d.abs() >= 0.5 {
            if g.craft_open {
                g.inv_scroll(d);
            } else {
                g.hotbar = ((g.hotbar as i32 - d.signum() as i32).rem_euclid(9)) as usize;
            }
        }
    }
}

/// Display refresh period for frame pacing, in nanoseconds, derived from the
/// monitor's reported millihertz rate (falling back to 60 Hz).
pub(super) fn refresh_period(mhz: Option<u32>) -> Duration {
    let mhz = mhz.unwrap_or(60_000).clamp(30_000, 240_000) as u64;
    Duration::from_nanos(1_000_000_000_000 / mhz)
}

/// Advance the frame deadline by `period` without bursting if a frame ran late.
pub(super) fn advance_deadline(deadline: Instant, now: Instant, period: Duration) -> Instant {
    let next = deadline + period;
    if next <= now { now + period } else { next }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes().with_title("Hexorb").with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        if self.cli.any_smoke() {
            attrs = attrs.with_active(false);
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let refresh_mhz = window.current_monitor().and_then(|m| m.refresh_rate_millihertz());
        self.begin(Some(window));
        if self.done {
            event_loop.exit();
            return;
        }
        #[cfg(target_os = "macos")]
        if !self.cli.uncapped && !self.cli.any_smoke() {
            let period = refresh_period(refresh_mhz);
            self.frame_period = Some(period);
            self.next_frame = Some(Instant::now());
            if self.frame_log.is_some()
                && let Some(r) = &self.renderer
            {
                println!(
                    "frame-log: surface {}x{}, mode {:?}, refresh {:.2} Hz",
                    r.config.width,
                    r.config.height,
                    r.config.present_mode,
                    1_000_000_000.0 / period.as_nanos() as f64
                );
            }
        }
        let _ = refresh_mhz;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let smoke = self.cli.any_smoke();
        match event {
            WindowEvent::CloseRequested => {
                self.quit();
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => self.set_grab(false),
            _ if smoke => {}
            WindowEvent::KeyboardInput { event, .. } => self.handle_keyboard(event),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if self.game.is_none() {
                    self.menu.hover(self.cursor.0, self.cursor.1);
                }
                if let Some(g) = &mut self.game {
                    g.cursor = self.cursor;
                    if g.lost_reason().is_some() {
                        let (w, h) = g.screen;
                        g.disconnect_sel = hud::disconnect_buttons(w, h)
                            .iter()
                            .position(|(_, _, r)| crate::menu::hit_rect(*r, g.cursor.0, g.cursor.1));
                    } else if g.settings_open {
                        g.settings_hover(g.cursor.0, g.cursor.1);
                    } else if g.pause_open {
                        g.pause_hover(g.cursor.0, g.cursor.1);
                    } else if g.craft_open && !g.help {
                        g.inv_hover(g.cursor.0, g.cursor.1);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => self.handle_mouse_input(state, button),
            WindowEvent::MouseWheel { delta, .. } => self.handle_scroll(delta),
            _ => {}
        }
        if self.done {
            event_loop.exit();
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event
            && let Some(g) = &mut self.game
            && g.grabbed
            && g.chat.entry.is_none()
            && !g.smoke
            && !g.craft_open
            && !g.help
            && !g.settings_open
            && !g.pause_open
        {
            g.player.turn(delta.0 as f32 * 0.0025, delta.1 as f32 * 0.0025);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(period) = self.frame_period {
            let now = Instant::now();
            let target = self.next_frame.unwrap_or(now);
            // Leave a tiny cushion for macOS CFRunLoopTimer wake jitter, then
            // align tightly to `target` without burning CPU.
            if now + Duration::from_micros(600) < target {
                event_loop.set_control_flow(ControlFlow::WaitUntil(target - Duration::from_micros(400)));
                return;
            }
            while Instant::now() < target {
                std::hint::spin_loop();
            }
            let tick_now = Instant::now();
            let next = advance_deadline(target, tick_now, period);
            self.next_frame = Some(next);
            if !self.tick() {
                event_loop.exit();
                return;
            }
            let after = Instant::now();
            if after + Duration::from_micros(600) < next {
                event_loop.set_control_flow(ControlFlow::WaitUntil(next - Duration::from_micros(400)));
            } else {
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            return;
        }
        if !self.tick() {
            event_loop.exit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let cli = Cli::parse_args(&[]).unwrap();
        let mut app = App::new(cli, Instant::now());
        let w = World::flat(Grid::new(crate::planet::PlanetSize::by_name("Small").unwrap().spec()), 100);
        let mut g = Game::new(w, GameOpts { smoke: false });
        g.grabbed = true;
        app.game = Some(g);
        app
    }

    #[test]
    fn z_swaps_the_selected_stack_with_the_off_hand() {
        let mut app = test_app();
        let g = app.game.as_mut().unwrap();
        g.inv = Inventory::new();
        g.hotbar = 0;
        g.inv.add(craft::PITCH_TORCH, 4);
        app.key(KeyCode::KeyZ);
        let g = app.game.as_ref().unwrap();
        assert_eq!(g.inv.off_hand(), craft::PITCH_TORCH);
        assert!(g.held_light() > 0.);
        assert_eq!(g.net_player(0).off_hand, craft::PITCH_TORCH.0);
        app.key(KeyCode::KeyZ);
        assert_eq!(app.game.as_ref().unwrap().inv.count(craft::PITCH_TORCH), 4);
    }

    #[test]
    fn escape_opens_pause_never_quits_and_closes_other_screens_first() {
        let mut app = test_app();
        // Escape opens pause menu and never quits even if pressed repeatedly
        app.key(KeyCode::Escape);
        assert!(app.game.as_ref().unwrap().pause_open && !app.done);
        app.key(KeyCode::Escape);
        assert!(!app.game.as_ref().unwrap().pause_open && !app.done);
        app.key(KeyCode::Escape);
        app.key(KeyCode::Escape);
        assert!(!app.done);

        // Escape with crafting open closes crafting, does not open pause
        app.game.as_mut().unwrap().open_inventory(inv_ui::InvFocus::Craft);
        app.key(KeyCode::Escape);
        assert!(!app.game.as_ref().unwrap().craft_open && !app.game.as_ref().unwrap().pause_open);

        // Escape with inventory open closes inventory, does not open pause
        app.game.as_mut().unwrap().open_inventory(inv_ui::InvFocus::Slots);
        app.key(KeyCode::Escape);
        assert!(!app.game.as_ref().unwrap().craft_open && !app.game.as_ref().unwrap().pause_open);

        // Escape with help open closes help, does not open pause
        app.key(KeyCode::KeyH);
        assert!(app.game.as_ref().unwrap().help);
        app.key(KeyCode::Escape);
        assert!(!app.game.as_ref().unwrap().help && !app.game.as_ref().unwrap().pause_open);

        // Escape with a storage container open closes container, does not open pause
        {
            let g = app.game.as_mut().unwrap();
            let tile = g.player.body.tile;
            let layer = g.player.body.y.floor() as i32;
            g.realm.world.set_edit(tile, layer, crate::defs::blocks::CRATE);
            g.open_storage((tile, layer));
            assert!(g.craft_open && g.inv_ui.store.is_some());
        }
        app.key(KeyCode::Escape);
        assert!(!app.game.as_ref().unwrap().craft_open && app.game.as_ref().unwrap().inv_ui.store.is_none());
        assert!(!app.game.as_ref().unwrap().pause_open);
    }

    #[test]
    fn pause_save_to_menu_and_quit_save_the_world() {
        let base = std::env::temp_dir().join(format!("hexorb-pause-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("SavedWorld");
        let place = Place { dir: dir.clone(), about: crate::world::About::new("SavedWorld", 160, 1), old_file: None };

        let mut app = test_app();
        app.cli.size = crate::planet::PlanetSize::by_name("Small").unwrap();
        app.game.as_mut().unwrap().place = Some(place.clone());
        app.apply_pause_action(overlays::PauseAction::SaveToMenu);
        assert!(app.game.is_none() && !app.done);
        assert!(dir.join("world.bin").exists(), "Save and quit to menu writes save");

        // Quit game saves and marks app done
        let _ = std::fs::remove_dir_all(&dir);
        let mut app2 = test_app();
        app2.game.as_mut().unwrap().place = Some(place);
        app2.apply_pause_action(overlays::PauseAction::QuitGame);
        assert!(app2.done);
        assert!(dir.join("world.bin").exists(), "Quit game writes save");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn refresh_period_and_deadline_advance_pace_cleanly() {
        let p60 = refresh_period(Some(60_000));
        assert!((p60.as_secs_f64() * 1000.0 - 16.666_666).abs() < 0.001);
        assert_eq!(refresh_period(None), p60);
        assert_eq!(refresh_period(Some(120_000)), Duration::from_nanos(8_333_333));
        assert_eq!(refresh_period(Some(1_000)), Duration::from_nanos(33_333_333));

        let t0 = Instant::now();
        // Normal frame: deadline advances monotonically by one period.
        let t1 = advance_deadline(t0, t0 + Duration::from_millis(1), p60);
        assert_eq!(t1, t0 + p60);
        // Late frame: resyncs from `now` instead of bursting multiple frames.
        let late = t0 + p60 + Duration::from_millis(5);
        assert_eq!(advance_deadline(t0, late, p60), late + p60);
    }
}
