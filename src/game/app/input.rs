use super::*;

impl App {
    pub(super) fn set_grab(&mut self, grab: bool) {
        let (Some(window), Some(game)) = (&self.window, &mut self.game) else { return };
        if game.smoke {
            return;
        }
        if grab {
            let _ = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            window.set_cursor_visible(false);
            game.grabbed = true;
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
            game.grabbed = false;
            game.mouse_left = false;
        }
    }

    fn key(&mut self, code: KeyCode) {
        let Some(game) = &mut self.game else { return };
        if game.lost_reason().is_some() {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let why = game.lost_reason().map(|s| s.to_string());
                    self.back_to_menu(why);
                }
                KeyCode::Escape => self.done = true,
                _ => {}
            }
            return;
        }
        if game.craft_open {
            match code {
                KeyCode::ArrowUp | KeyCode::KeyW => game.craft_sel = (game.craft_sel + RECIPES.len() - 1) % RECIPES.len(),
                KeyCode::ArrowDown | KeyCode::KeyS => game.craft_sel = (game.craft_sel + 1) % RECIPES.len(),
                KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                    let r = game.craft_sel;
                    game.craft(r);
                }
                KeyCode::KeyC | KeyCode::KeyE | KeyCode::Escape => {
                    game.craft_open = false;
                    self.set_grab(true);
                }
                _ => {}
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
            KeyCode::KeyC | KeyCode::KeyE => {
                game.craft_open = true;
                self.set_grab(false);
            }
            KeyCode::KeyF => game.player.flying = !game.player.flying,
            KeyCode::KeyO => game.orbit = !game.orbit,
            KeyCode::KeyP => game.save(),
            KeyCode::KeyM => {
                let m = game.audio.toggle_mute();
                game.say(if m { "Sound muted" } else { "Sound on" });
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
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("Hexorb")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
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
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                if self.game.is_none() {
                    if event.state == ElementState::Pressed {
                        let a = self.menu.key(code);
                        if let Some(t) = &event.text {
                            if !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Backspace | KeyCode::Tab | KeyCode::Escape) {
                                self.menu.text(t);
                            }
                        }
                        self.menu_action(a);
                    }
                } else if event.state == ElementState::Pressed {
                    if !event.repeat {
                        self.key(code);
                    }
                    if let Some(g) = &mut self.game {
                        g.keys.insert(code);
                    }
                } else if let Some(g) = &mut self.game {
                    g.keys.remove(&code);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if self.game.is_none() {
                    self.menu.hover(self.cursor.0, self.cursor.1);
                }
                if let Some(g) = &mut self.game {
                    g.cursor = self.cursor;
                    if g.craft_open {
                        if let Some(r) = g.craft_row_at(g.cursor.0, g.cursor.1) {
                            g.craft_sel = r;
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.game.is_none() {
                    if state == ElementState::Pressed && button == MouseButton::Left {
                        let a = self.menu.click(self.cursor.0, self.cursor.1);
                        self.menu_action(a);
                    }
                    return;
                }
                let Some(g) = &mut self.game else { return };
                if g.craft_open {
                    if state == ElementState::Pressed && button == MouseButton::Left {
                        if let Some(r) = g.craft_row_at(g.cursor.0, g.cursor.1) {
                            g.craft_sel = r;
                            g.craft(r);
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
                    (MouseButton::Right, ElementState::Pressed) => g.pending_place = true,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(g) = &mut self.game {
                    let d = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y / 20.0) as f32,
                    };
                    if d.abs() >= 0.5 {
                        if g.craft_open {
                            let n = RECIPES.len() as i32;
                            g.craft_sel = ((g.craft_sel as i32 - d.signum() as i32).rem_euclid(n)) as usize;
                        } else {
                            g.hotbar = ((g.hotbar as i32 - d.signum() as i32).rem_euclid(9)) as usize;
                        }
                    }
                }
            }
            _ => {}
        }
        if self.done {
            event_loop.exit();
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if let Some(g) = &mut self.game {
                if g.grabbed && !g.smoke && !g.craft_open {
                    g.player.turn(delta.0 as f32 * 0.0025, delta.1 as f32 * 0.0025);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.tick() {
            event_loop.exit();
        }
    }
}
