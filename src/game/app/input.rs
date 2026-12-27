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
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.back_to_menu();
                }
                KeyCode::Escape => self.done = true,
                _ => {}
            }
            return;
        }
        if game.overlay_key(code) {
            return;
        }
        if game.craft_open {
            if game.inv_key(code) {
                self.set_grab(true);
            }
            return;
        }
        match code {
            KeyCode::Escape => {
                if game.grabbed {
                    self.set_grab(false);
                } else {
                    self.quit();
                }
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
            KeyCode::KeyF => game.player.flying = !game.player.flying,
            KeyCode::KeyO => game.orbit = !game.orbit,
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
            if !event.repeat {
                self.key(code);
            }
            if let Some(g) = &mut self.game {
                if code == KeyCode::KeyW && !event.repeat && g.grabbed && !g.craft_open && !g.help && !g.settings_open {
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
                for (key, _, [l, t, r, b]) in hud::disconnect_buttons(w, h) {
                    if x >= l && x <= r && y >= t && y <= b {
                        self.key(key);
                        break;
                    }
                }
            }
            return;
        }
        if g.help {
            return;
        }
        if g.settings_open {
            if state == ElementState::Pressed && button == MouseButton::Left {
                g.settings_click(g.cursor.0, g.cursor.1);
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
        if !g.help && !g.settings_open && d.abs() >= 0.5 {
            if g.craft_open {
                g.inv_scroll(d);
            } else {
                g.hotbar = ((g.hotbar as i32 - d.signum() as i32).rem_euclid(9)) as usize;
            }
        }
    }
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
        self.begin(Some(window));
        if self.done {
            event_loop.exit();
        }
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
                    if g.craft_open && !g.help {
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
            && !g.smoke
            && !g.craft_open
            && !g.help
            && !g.settings_open
        {
            g.player.turn(delta.0 as f32 * 0.0025, delta.1 as f32 * 0.0025);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.tick() {
            event_loop.exit();
        }
    }
}
