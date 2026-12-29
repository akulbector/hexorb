//! Held regional maps using an Azimuthal Equidistant projection tangent to the
//! planet sphere.
//!
//! Each chart covers a circular/square tangent window around the direction
//! `origin` where it was first opened, in one of three scales (`0` local,
//! `1` regional, `2` far). Pixels fill in with far-terrain colours as players
//! explore, and live marks (player, LAN players, known Hexfolk courts, dyed
//! marker posts, bed) are composited on top before upload to the GPU.

use crate::coarse::build::sample_map_color;
use crate::net::{R, W};
use crate::planet::PlanetSpec;
use glam::Vec3;
use std::collections::BTreeMap;

/// Pixel resolution along each edge of a held chart (`64 x 64`).
pub const MAP_SIZE: usize = 64;
pub const MAP_PIXELS: usize = MAP_SIZE * MAP_SIZE;
const MASK_BYTES: usize = MAP_PIXELS / 8;
pub const MAX_CHARTS: usize = 256;
pub const SCALE_COUNT: u8 = 3;

/// Nominal half-width of each chart scale in surface blocks (clamped to under
/// one planet hemisphere so the projection remains strictly invertible).
const SCALE_HALF_BLOCKS: [f32; 3] = [48.0, 128.0, 320.0];
/// Exploration reveal radius in surface blocks for each scale.
const SCALE_REVEAL_BLOCKS: [f32; 3] = [24.0, 44.0, 76.0];

/// A single bound regional chart.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub id: u16,
    /// 0 = Local, 1 = Regional, 2 = Far
    pub scale: u8,
    /// Unit sphere direction at the centre of the chart.
    pub origin: Vec3,
    /// Planet sea radius at creation time (blocks per radian).
    pub r_sea: f32,
    /// Explored bitmask (1 bit per pixel, row-major `y * MAP_SIZE + x`).
    pub explored: [u8; MASK_BYTES],
    /// Explored terrain sRGB colour per pixel (valid when explored bit is set).
    pub rgb: [[u8; 3]; MAP_PIXELS],
    /// Optional buried treasure cache direction marked with a crimson X on the map.
    pub treasure: Option<Vec3>,
}

/// Live marks drawn on top of a chart's explored terrain.
pub struct ChartMarks<'a> {
    pub player: Option<(Vec3, Vec3)>,
    pub others: &'a [(Vec3, u16)],
    pub courts: &'a [Vec3],
    pub markers: &'a [(Vec3, u8)],
    pub bed: Option<Vec3>,
}

/// Orthonormal `(east, north)` tangent basis on the sphere at `origin`.
pub fn tangent_en(origin: Vec3) -> (Vec3, Vec3) {
    let o = origin.normalize_or(Vec3::Y);
    let ref_north = if o.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let east = ref_north.cross(o).normalize();
    let north = o.cross(east).normalize();
    (east, north)
}

impl Chart {
    pub fn new(id: u16, scale: u8, origin: Vec3, r_sea: f32) -> Self {
        let origin = if (origin.length_squared() - 1.0).abs() <= 1e-5 {
            origin
        } else {
            origin.normalize_or(Vec3::Y)
        };
        Self {
            id,
            scale: scale.min(SCALE_COUNT - 1),
            origin,
            r_sea: r_sea.max(16.0),
            explored: [0; MASK_BYTES],
            rgb: [[0; 3]; MAP_PIXELS],
            treasure: None,
        }
    }

    /// Half-width in surface blocks covered by this chart, capped within a hemisphere.
    pub fn half_span_blocks(&self) -> f32 {
        let want = SCALE_HALF_BLOCKS[self.scale.min(SCALE_COUNT - 1) as usize];
        want.min(self.r_sea * 1.10)
    }

    pub fn blocks_per_pixel(&self) -> f32 {
        (2.0 * self.half_span_blocks()) / MAP_SIZE as f32
    }

    pub fn reveal_radius_blocks(&self) -> f32 {
        let want = SCALE_REVEAL_BLOCKS[self.scale.min(SCALE_COUNT - 1) as usize];
        want.min(self.half_span_blocks() * 0.75)
    }

    #[inline]
    pub fn is_explored(&self, idx: usize) -> bool {
        idx < MAP_PIXELS && (self.explored[idx >> 3] & (1u8 << (idx & 7))) != 0
    }

    #[inline]
    pub fn set_pixel(&mut self, idx: usize, col: [u8; 3]) -> bool {
        if idx >= MAP_PIXELS {
            return false;
        }
        let bit = 1u8 << (idx & 7);
        let was = (self.explored[idx >> 3] & bit) != 0 && self.rgb[idx] == col;
        self.explored[idx >> 3] |= bit;
        self.rgb[idx] = col;
        !was
    }

    #[cfg(test)]
    pub fn explored_count(&self) -> usize {
        self.explored.iter().map(|b| b.count_ones() as usize).sum()
    }

    /// Project unit sphere direction `dir` into normalized map coordinates `(u, v)`
    /// (`u` east in `0..=1`, `v` south in `0..=1`, centre `(0.5, 0.5)`) using
    /// Azimuthal Equidistant projection. Returns `None` if `dir` lies in the
    /// antipodal hemisphere (`angle >= 0.49 * PI`).
    pub fn project(&self, dir: Vec3) -> Option<(f32, f32)> {
        let d = dir.normalize_or_zero();
        if d == Vec3::ZERO {
            return None;
        }
        let cos_c = self.origin.dot(d).clamp(-1.0, 1.0);
        let c = cos_c.acos();
        if c >= std::f32::consts::FRAC_PI_2 * 0.98 {
            return None;
        }
        let half = self.half_span_blocks();
        if c < 1e-6 {
            return Some((0.5, 0.5));
        }
        let (east, north) = tangent_en(self.origin);
        let tangent = (d - self.origin * cos_c).normalize();
        let dist = c * self.r_sea;
        let nx = tangent.dot(east) * dist;
        let ny = tangent.dot(north) * dist;
        Some((0.5 + nx / (2.0 * half), 0.5 - ny / (2.0 * half)))
    }

    /// Inverse Azimuthal Equidistant projection: normalized `(u, v)` -> unit sphere direction.
    pub fn unproject(&self, u: f32, v: f32) -> Option<Vec3> {
        let half = self.half_span_blocks();
        let nx = (u - 0.5) * 2.0 * half;
        let ny = (0.5 - v) * 2.0 * half;
        let dist = (nx * nx + ny * ny).sqrt();
        let c = dist / self.r_sea;
        if c >= std::f32::consts::FRAC_PI_2 * 0.98 {
            return None;
        }
        if c < 1e-6 {
            return Some(self.origin);
        }
        let (east, north) = tangent_en(self.origin);
        let t_dir = (east * nx + north * ny) / dist;
        Some((self.origin * c.cos() + t_dir * c.sin()).normalize())
    }

    /// Reveal up to `budget` unexplored pixels around `player_dir` using far-terrain colours.
    /// Returns the list of newly painted `(pixel_index, rgb)` pairs for LAN syncing.
    pub fn explore(&mut self, seed: u64, spec: &PlanetSpec, player_dir: Vec3, budget: usize) -> Vec<(u16, [u8; 3])> {
        let mut out = Vec::new();
        let Some((pu, pv)) = self.project(player_dir) else { return out };
        let bpp = self.blocks_per_pixel();
        let rad_px = (self.reveal_radius_blocks() / bpp).ceil().max(2.0);
        let r2 = rad_px * rad_px;
        let cx = pu * MAP_SIZE as f32;
        let cy = pv * MAP_SIZE as f32;
        let x0 = ((cx - rad_px).floor() as i32).clamp(0, MAP_SIZE as i32 - 1);
        let x1 = ((cx + rad_px).ceil() as i32).clamp(0, MAP_SIZE as i32 - 1);
        let y0 = ((cy - rad_px).floor() as i32).clamp(0, MAP_SIZE as i32 - 1);
        let y1 = ((cy + rad_px).ceil() as i32).clamp(0, MAP_SIZE as i32 - 1);
        let clim = crate::world::climate::ClimateGen::new(seed, spec);

        for py in y0..=y1 {
            for px in x0..=x1 {
                if out.len() >= budget {
                    return out;
                }
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                if dx * dx + dy * dy > r2 {
                    continue;
                }
                let idx = py as usize * MAP_SIZE + px as usize;
                if self.is_explored(idx) {
                    continue;
                }
                let u = (px as f32 + 0.5) / MAP_SIZE as f32;
                let v = (py as f32 + 0.5) / MAP_SIZE as f32;
                let Some(dir) = self.unproject(u, v) else { continue };
                let (mut rgb, h, is_water) = sample_map_color(&clim, spec, dir, bpp);
                // Gentle northwest elevation shading so ridges and coastlines read clearly.
                if !is_water {
                    let h_nw = self
                        .unproject((px as f32 - 0.5) / MAP_SIZE as f32, (py as f32 - 0.5) / MAP_SIZE as f32)
                        .map_or(h, |dnw| sample_map_color(&clim, spec, dnw, bpp).1);
                    let slope = (h - h_nw).clamp(-6, 6) as f32;
                    let shade = (1.0 + slope * 0.045).clamp(0.76, 1.24);
                    rgb = [
                        ((rgb[0] as f32 * shade).round() as i32).clamp(0, 255) as u8,
                        ((rgb[1] as f32 * shade).round() as i32).clamp(0, 255) as u8,
                        ((rgb[2] as f32 * shade).round() as i32).clamp(0, 255) as u8,
                    ];
                }
                self.set_pixel(idx, rgb);
                out.push((idx as u16, rgb));
            }
        }
        out
    }

    /// Composite parchment background, explored land, subtle compass edge ticks,
    /// and live marks into a `64 x 64` RGBA8 buffer for GPU upload.
    pub fn render_rgba(&self, marks: &ChartMarks<'_>, out: &mut [u8; MAP_PIXELS * 4]) {
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                let idx = y * MAP_SIZE + x;
                let border = x == 0 || y == 0 || x == MAP_SIZE - 1 || y == MAP_SIZE - 1;
                let inner_frame = x == 1 || y == 1 || x == MAP_SIZE - 2 || y == MAP_SIZE - 2;
                let rgb = if border {
                    [92, 68, 42]
                } else if inner_frame {
                    // Subtle compass ticks at N (gold), E/S/W (dark brown) — no text.
                    let mid = (MAP_SIZE / 2 - 1..=MAP_SIZE / 2).contains(&x) || (MAP_SIZE / 2 - 1..=MAP_SIZE / 2).contains(&y);
                    if y == 1 && (MAP_SIZE / 2 - 1..=MAP_SIZE / 2).contains(&x) {
                        [224, 178, 62]
                    } else if mid {
                        [116, 86, 52]
                    } else {
                        [184, 160, 118]
                    }
                } else if self.is_explored(idx) {
                    self.rgb[idx]
                } else {
                    // Warm textured parchment for unexplored cells.
                    let weave = (((x * 13 + y * 29) ^ (x * 7)) & 7) as i32 - 3;
                    [
                        (218 + weave).clamp(0, 255) as u8,
                        (200 + weave).clamp(0, 255) as u8,
                        (162 + weave).clamp(0, 255) as u8,
                    ]
                };
                let o = idx * 4;
                out[o] = rgb[0];
                out[o + 1] = rgb[1];
                out[o + 2] = rgb[2];
                out[o + 3] = 255;
            }
        }

        // Known Hexfolk courts: warm gold diamond.
        for &cdir in marks.courts {
            if let Some((px, py, true)) = self.pixel_of(cdir) {
                draw_diamond(out, px, py, [248, 206, 68], [86, 54, 14]);
            }
        }

        // Dyed marker posts: coloured 3x3 pin with dark outline.
        for &(mdir, colour_idx) in marks.markers {
            if let Some((px, py, true)) = self.pixel_of(mdir) {
                let c = crate::defs::blocks::MARKER_COLORS
                    .get(colour_idx as usize)
                    .copied()
                    .unwrap_or([1.0, 1.0, 1.0]);
                let rgb = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8];
                draw_pin(out, px, py, rgb);
            }
        }

        // Bed / home spawn: crimson roof + white centre.
        if let Some(bdir) = marks.bed
            && let Some((px, py, true)) = self.pixel_of(bdir)
        {
            draw_bed_mark(out, px, py);
        }

        // Buried treasure cache: bold crimson X.
        if let Some(tdir) = self.treasure
            && let Some((px, py, true)) = self.pixel_of(tdir)
        {
            draw_treasure_x(out, px, py);
        }

        // Other LAN players: distinct bright pins (clamped to border if outside chart).
        const OTHER_COLS: [[u8; 3]; 4] = [
            [70, 224, 248],
            [236, 118, 245],
            [110, 240, 128],
            [252, 168, 74],
        ];
        for &(odir, id) in marks.others {
            if let Some((px, py, _)) = self.pixel_of(odir) {
                draw_pin(out, px, py, OTHER_COLS[(id as usize) % OTHER_COLS.len()]);
            }
        }

        // Local player: directional arrow (inside) or bright edge marker (outside).
        if let Some((pdir, heading)) = marks.player
            && let Some((px, py, inside)) = self.pixel_of(pdir)
        {
            if inside {
                let (east, north) = tangent_en(self.origin);
                let hx = heading.dot(east);
                let hy = -heading.dot(north);
                draw_player_arrow(out, px, py, hx, hy);
            } else {
                draw_pin(out, px, py, [255, 255, 255]);
            }
        }
    }

    /// The pixel that `dir` falls in, the same pixel `explore` paints for
    /// that ground, kept two pixels in from the frame; and whether `dir` is
    /// on the chart at all.
    fn pixel_of(&self, dir: Vec3) -> Option<(i32, i32, bool)> {
        let (u, v) = self.project(dir)?;
        let inside = (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v);
        let px = ((u * MAP_SIZE as f32).floor() as i32).clamp(2, MAP_SIZE as i32 - 3);
        let py = ((v * MAP_SIZE as f32).floor() as i32).clamp(2, MAP_SIZE as i32 - 3);
        Some((px, py, inside))
    }

    pub fn write(&self, w: &mut W) {
        w.u16(self.id);
        let flags = self.scale | if self.treasure.is_some() { 0x80 } else { 0 };
        w.u8(flags);
        w.f32(self.origin.x);
        w.f32(self.origin.y);
        w.f32(self.origin.z);
        w.f32(self.r_sea);
        w.0.extend_from_slice(&self.explored);
        for idx in 0..MAP_PIXELS {
            if self.is_explored(idx) {
                w.0.extend_from_slice(&self.rgb[idx]);
            }
        }
        if let Some(t) = self.treasure {
            w.f32(t.x);
            w.f32(t.y);
            w.f32(t.z);
        }
    }

    pub fn read(r: &mut R) -> Result<Self, String> {
        let id = r.u16()?;
        let flags = r.u8()?;
        let scale = flags & 0x7f;
        let has_treasure = (flags & 0x80) != 0;
        let ox = r.f32()?;
        let oy = r.f32()?;
        let oz = r.f32()?;
        let r_sea = r.f32()?;
        if id == 0 || scale >= SCALE_COUNT || !r_sea.is_finite() || !(8.0..=1e6).contains(&r_sea) {
            return Err("invalid chart header".into());
        }
        let origin = Vec3::new(ox, oy, oz);
        if !origin.is_finite() || origin.length_squared() < 0.01 {
            return Err("invalid chart origin".into());
        }
        if r.remaining() < MASK_BYTES {
            return Err("truncated chart mask".into());
        }
        let mut explored = [0u8; MASK_BYTES];
        for b in &mut explored {
            *b = r.u8()?;
        }
        let count: usize = explored.iter().map(|b| b.count_ones() as usize).sum();
        let tail = if has_treasure { 12 } else { 0 };
        if count.saturating_mul(3) + tail > r.remaining() {
            return Err("truncated chart pixels".into());
        }
        let mut chart = Chart::new(id, scale, origin, r_sea);
        chart.explored = explored;
        for idx in 0..MAP_PIXELS {
            if chart.is_explored(idx) {
                chart.rgb[idx] = [r.u8()?, r.u8()?, r.u8()?];
            }
        }
        if has_treasure {
            let tx = r.f32()?;
            let ty = r.f32()?;
            let tz = r.f32()?;
            let t = Vec3::new(tx, ty, tz);
            if !t.is_finite() || t.length_squared() < 0.01 {
                return Err("invalid treasure mark".into());
            }
            chart.treasure = Some(t.normalize());
        }
        Ok(chart)
    }
}

/// Collection of all bound charts in a world, indexed by `id >= 1`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapBook {
    pub charts: BTreeMap<u16, Chart>,
    next_id: u16,
}

impl MapBook {
    pub fn create(&mut self, scale: u8, origin: Vec3, r_sea: f32) -> u16 {
        let mut id = self.next_id.max(1);
        while self.charts.contains_key(&id) || id == 0 {
            id = id.wrapping_add(1).max(1);
        }
        self.next_id = id.wrapping_add(1).max(1);
        self.charts.insert(id, Chart::new(id, scale, origin, r_sea));
        id
    }

    pub fn insert(&mut self, chart: Chart) {
        if self.charts.len() >= MAX_CHARTS && !self.charts.contains_key(&chart.id) {
            return;
        }
        self.next_id = self.next_id.max(chart.id.wrapping_add(1));
        self.charts.insert(chart.id, chart);
    }

    pub fn get(&self, id: u16) -> Option<&Chart> {
        self.charts.get(&id)
    }

    pub fn get_mut(&mut self, id: u16) -> Option<&mut Chart> {
        self.charts.get_mut(&id)
    }

    pub fn write(&self, w: &mut W) {
        w.u16(self.charts.len().min(MAX_CHARTS) as u16);
        for chart in self.charts.values().take(MAX_CHARTS) {
            chart.write(w);
        }
    }

    pub fn read(r: &mut R) -> Result<Self, String> {
        let n = r.u16()? as usize;
        if n > MAX_CHARTS {
            return Err("too many charts".into());
        }
        let mut book = MapBook::default();
        for _ in 0..n {
            let c = Chart::read(r)?;
            book.insert(c);
        }
        Ok(book)
    }
}

#[inline]
fn put_px(out: &mut [u8; MAP_PIXELS * 4], x: i32, y: i32, rgb: [u8; 3]) {
    if (2..MAP_SIZE as i32 - 2).contains(&x) && (2..MAP_SIZE as i32 - 2).contains(&y) {
        let o = (y as usize * MAP_SIZE + x as usize) * 4;
        out[o] = rgb[0];
        out[o + 1] = rgb[1];
        out[o + 2] = rgb[2];
        out[o + 3] = 255;
    }
}

fn draw_diamond(out: &mut [u8; MAP_PIXELS * 4], cx: i32, cy: i32, fill: [u8; 3], rim: [u8; 3]) {
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            let d = dx.abs() + dy.abs();
            if d == 2 {
                put_px(out, cx + dx, cy + dy, rim);
            } else if d <= 1 {
                put_px(out, cx + dx, cy + dy, fill);
            }
        }
    }
}

fn draw_pin(out: &mut [u8; MAP_PIXELS * 4], cx: i32, cy: i32, fill: [u8; 3]) {
    for dy in -1..=1 {
        for dx in -1..=1 {
            put_px(out, cx + dx, cy + dy, [24, 20, 18]);
        }
    }
    put_px(out, cx, cy, fill);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        put_px(out, cx + dx, cy + dy, fill);
    }
}

fn draw_treasure_x(out: &mut [u8; MAP_PIXELS * 4], cx: i32, cy: i32) {
    // Dark outline around both diagonals, then bright crimson cross.
    for d in -3i32..=3 {
        for (dx, dy) in [(d, d), (d, -d)] {
            for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                put_px(out, cx + dx + ox, cy + dy + oy, [34, 14, 14]);
            }
        }
    }
    for d in -3i32..=3 {
        put_px(out, cx + d, cy + d, [226, 38, 34]);
        put_px(out, cx + d, cy - d, [226, 38, 34]);
    }
}

fn draw_bed_mark(out: &mut [u8; MAP_PIXELS * 4], cx: i32, cy: i32) {
    for dy in -1..=1 {
        for dx in -1..=1 {
            put_px(out, cx + dx, cy + dy, [215, 42, 42]);
        }
    }
    put_px(out, cx, cy, [252, 246, 236]);
}

fn draw_player_arrow(out: &mut [u8; MAP_PIXELS * 4], cx: i32, cy: i32, hx: f32, hy: f32) {
    let len = (hx * hx + hy * hy).sqrt();
    let (fx, fy) = if len > 1e-4 { (hx / len, hy / len) } else { (0.0, -1.0) };
    let (sx, sy) = (-fy, fx);
    // Dark outline around chevron, then crisp white body and crimson tip.
    for &(ax, ay, col) in &[
        (2.0, 0.0, [245, 58, 48]),
        (1.0, 0.0, [255, 255, 255]),
        (0.0, 0.0, [255, 255, 255]),
        (-1.0, 1.0, [255, 255, 255]),
        (-1.0, -1.0, [255, 255, 255]),
    ] {
        let px = cx + (fx * ax + sx * ay).round() as i32;
        let py = cy + (fy * ax + sy * ay).round() as i32;
        for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            put_px(out, px + ox, py + oy, [20, 18, 16]);
        }
        let _ = col;
    }
    for &(ax, ay, col) in &[
        (2.0, 0.0, [245, 58, 48]),
        (1.0, 0.0, [255, 255, 255]),
        (0.0, 0.0, [255, 255, 255]),
        (-1.0, 1.0, [255, 255, 255]),
        (-1.0, -1.0, [255, 255, 255]),
    ] {
        let px = cx + (fx * ax + sx * ay).round() as i32;
        let py = cy + (fy * ax + sy * ay).round() as i32;
        put_px(out, px, py, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::{Grid, PlanetSpec, SIZES};

    #[test]
    fn azimuthal_equidistant_projection_round_trips_at_equator_and_poles() {
        let origins = [
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.4, 0.6, 0.6928).normalize(),
            Vec3::Y,
            -Vec3::Y,
        ];
        for scale in 0..SCALE_COUNT {
            for origin in origins {
                let c = Chart::new(1, scale, origin, 400.0);
                // Centre maps to (0.5, 0.5) and back to origin.
                let (cu, cv) = c.project(origin).unwrap();
                assert!((cu - 0.5).abs() < 1e-5 && (cv - 0.5).abs() < 1e-5);
                assert!(c.unproject(0.5, 0.5).unwrap().dot(origin) > 0.99999);
                // Grid of points across the chart round-trips accurately.
                for gy in [0.1, 0.25, 0.5, 0.75, 0.9] {
                    for gx in [0.1, 0.25, 0.5, 0.75, 0.9] {
                        let d = c.unproject(gx, gy).unwrap();
                        let (u2, v2) = c.project(d).unwrap();
                        assert!((u2 - gx).abs() < 1e-3 && (v2 - gy).abs() < 1e-3, "scale {scale} ({gx},{gy}) -> ({u2},{v2})");
                    }
                }
                // Antipode is cleanly rejected.
                assert!(c.project(-origin).is_none());
            }
        }
    }

    #[test]
    fn exploring_fills_far_terrain_colours_and_renders_all_marks() {
        let world = crate::world::World::generate(Grid::new(SIZES[0].spec()), 20261225, 4);
        let origin = Vec3::new(0.3, 0.5, 0.81).normalize();
        let mut chart = Chart::new(1, 0, origin, world.spec().r_sea);
        assert_eq!(chart.explored_count(), 0);
        let delta = chart.explore(world.seed, world.spec(), origin, 5000);
        assert!(delta.len() > 200, "exploration should fill pixels around origin (got {})", delta.len());
        assert_eq!(chart.explored_count(), delta.len());
        // Calling explore again at the same spot does no redundant work.
        assert!(chart.explore(world.seed, world.spec(), origin, 5000).is_empty());

        let (east, north) = tangent_en(origin);
        let court_dir = chart.unproject(0.30, 0.30).unwrap();
        let marker_dir = chart.unproject(0.70, 0.30).unwrap();
        let bed_dir = chart.unproject(0.30, 0.70).unwrap();
        let other_dir = chart.unproject(0.70, 0.70).unwrap();
        let mut rgba = [0u8; MAP_PIXELS * 4];
        chart.render_rgba(
            &ChartMarks {
                player: Some((origin, north)),
                others: &[(other_dir, 1)],
                courts: &[court_dir],
                markers: &[(marker_dir, 2)],
                bed: Some(bed_dir),
            },
            &mut rgba,
        );
        let px_at = |u: f32, v: f32| -> [u8; 3] {
            let x = (u * (MAP_SIZE - 1) as f32).round() as usize;
            let y = (v * (MAP_SIZE - 1) as f32).round() as usize;
            let o = (y * MAP_SIZE + x) * 4;
            [rgba[o], rgba[o + 1], rgba[o + 2]]
        };
        assert_eq!(px_at(0.30, 0.30), [248, 206, 68], "court mark");
        assert_eq!(px_at(0.30, 0.70), [252, 246, 236], "bed centre mark");
        assert_eq!(px_at(0.50, 0.50), [255, 255, 255], "player arrow centre");
        let _ = east;
    }

    #[test]
    fn chart_book_codec_round_trips_and_rejects_bad_inputs() {
        let mut book = MapBook::default();
        let id = book.create(1, Vec3::new(0.0, 1.0, 0.0), PlanetSpec::default_size().r_sea);
        book.get_mut(id).unwrap().set_pixel(100, [40, 120, 60]);
        book.get_mut(id).unwrap().set_pixel(2048, [20, 80, 180]);
        let mut w = W::default();
        book.write(&mut w);
        let mut r = R::new(&w.0);
        let back = MapBook::read(&mut r).unwrap();
        assert!(r.done());
        assert_eq!(back, book);

        // Damaged / adversarial payloads must fail cleanly without panicking.
        assert!(MapBook::read(&mut R::new(&[])).is_err());
        assert!(MapBook::read(&mut R::new(&w.0[..w.0.len() - 1])).is_err());
        let mut bad_count = W::default();
        bad_count.u16(u16::MAX);
        assert!(MapBook::read(&mut R::new(&bad_count.0)).is_err());
        let mut bad_scale = W::default();
        bad_scale.u16(1);
        bad_scale.u16(1);
        bad_scale.u8(9);
        assert!(MapBook::read(&mut R::new(&bad_scale.0)).is_err());
        let mut nan_origin = W::default();
        nan_origin.u16(1);
        nan_origin.u16(1);
        nan_origin.u8(0);
        nan_origin.f32(f32::NAN);
        nan_origin.f32(0.0);
        nan_origin.f32(1.0);
        nan_origin.f32(200.0);
        assert!(MapBook::read(&mut R::new(&nan_origin.0)).is_err());
    }
}
