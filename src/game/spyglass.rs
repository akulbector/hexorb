//! The farglass. While the right button is held with it in the main hand,
//! the view narrows to a quarter of its width and a dark ring closes in
//! round the edges of the screen. Letting go widens the view again.
use super::*;

/// The field of view at full zoom, as a share of the normal one.
const ZOOMED_FOV: f32 = 0.25;
/// How fast the view narrows and widens, per second.
const ZOOM_RATE: f32 = 14.0;
/// The radius of the clear circle at full zoom, as a share of half the
/// shorter side of the screen.
const CLEAR: f32 = 0.94;
/// The ring darkens over this share of the clear radius.
const SOFT: f32 = 0.10;
/// Segments of the ring.
const SEGMENTS: usize = 64;

impl Game {
    /// True while the farglass is held up to the eye.
    pub(super) fn looking_far(&self) -> bool {
        self.held() == craft::FARGLASS && self.mouse_right && !self.orbit
            && !self.craft_open && !self.pause_open && !self.settings_open && !self.help
    }

    /// Move the zoom toward full while looking through the farglass and
    /// back to none otherwise.
    pub(super) fn update_zoom(&mut self, dt: f32) {
        let target = if self.looking_far() { 1.0 } else { 0.0 };
        self.zoom += (target - self.zoom) * (ZOOM_RATE * dt).min(1.0);
        if (target - self.zoom).abs() < 0.002 {
            self.zoom = target;
        }
    }

    /// The share of the normal field of view in use now.
    pub(super) fn zoom_share(&self) -> f32 {
        1.0 - (1.0 - ZOOMED_FOV) * self.zoom
    }

    /// The dark ring round the view through the farglass.
    pub(super) fn draw_farglass(&self, hud: &mut Hud) {
        if self.zoom <= 0.001 {
            return;
        }
        let (w, h) = (hud.w, hud.h);
        let (cx, cy) = (w * 0.5, h * 0.5);
        // the ring closes in from the corners as the zoom grows
        let far = cx.hypot(cy) + 2.0;
        let inner = far + (cx.min(cy) * CLEAR - far) * self.zoom;
        let soft = inner * (1.0 + SOFT);
        let to = |r: f32, a: f32| [(cx + r * a.cos()) / w * 2.0 - 1.0, 1.0 - (cy + r * a.sin()) / h * 2.0];
        let dark = [0.0, 0.0, 0.0, self.zoom];
        let clear = [0.0, 0.0, 0.0, 0.0];
        for i in 0..SEGMENTS {
            let (a0, a1) = (i as f32 / SEGMENTS as f32 * std::f32::consts::TAU, (i + 1) as f32 / SEGMENTS as f32 * std::f32::consts::TAU);
            for (r0, r1, c0, c1) in [(inner, soft, clear, dark), (soft, far * 1.5, dark, dark)] {
                let quad = [(to(r0, a0), c0), (to(r0, a1), c0), (to(r1, a1), c1), (to(r0, a0), c0), (to(r1, a1), c1), (to(r1, a0), c1)];
                hud.v.extend(quad.map(|(pos, color)| crate::render::HudVertex { pos, color }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_farglass_zooms_while_the_button_is_held_and_not_after() {
        let world = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let mut g = Game::new(world, GameOpts { smoke: true });
        let base = g.effective_fov_deg();
        g.inv.stock(0, craft::FARGLASS);
        g.hotbar = 0;
        // the button alone with something else in hand does nothing
        g.hotbar = 1;
        g.mouse_right = true;
        for _ in 0..30 {
            g.update_camera_motion(&Input::none(), STEP);
        }
        assert_eq!(g.effective_fov_deg(), base);
        g.hotbar = 0;
        for _ in 0..30 {
            g.update_camera_motion(&Input::none(), STEP);
        }
        assert!((g.effective_fov_deg() - base * ZOOMED_FOV).abs() < 0.01, "the view narrows to a quarter");
        let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
        hud.labels = Some(Vec::new());
        g.draw_farglass(&mut hud);
        assert!(hud.v.len() >= SEGMENTS * 12, "a ring is drawn round the view");
        assert!(hud.labels.as_ref().unwrap().is_empty(), "the farglass draws no text");
        // the corners are dark and the centre is clear
        assert!(hud.v.iter().any(|v| v.color[3] > 0.99 && v.pos[0].abs() > 1.0));
        assert!(hud.v.iter().all(|v| v.pos[0].hypot(v.pos[1] * 0.75) > 0.6));
        g.mouse_right = false;
        for _ in 0..30 {
            g.update_camera_motion(&Input::none(), STEP);
        }
        assert_eq!(g.effective_fov_deg(), base, "letting go widens the view again");
        let mut hud = Hud::from_buf(Vec::new(), 800.0, 600.0);
        g.draw_farglass(&mut hud);
        assert!(hud.v.is_empty(), "no ring without zoom");
    }
}
