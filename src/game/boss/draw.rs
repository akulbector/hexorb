//! How the Heartkeeper looks: a faceted glowing core held in a ring of hex
//! plates, with a beam of light running from it up to the Heartlight. The
//! plates close round the core while it is guarded and spread wide while
//! it is open; the core swells as a volley gathers; a ring marks where a
//! slam will land, and the wave is a ring of light running out over the
//! floor. Its health shows as a bar at the top of the screen in a fight.

use super::*;
use crate::defs::looks::{KEEPER_CORE, KEEPER_PLATE, LUMEN_GLOW};
use glam::Quat;
use mesh::push_box;
use std::f32::consts::{FRAC_PI_3, TAU};

/// A point `blocks` from `centre` along the ground towards angle `a`.
fn along(spec: &PlanetSpec, centre: Vec3, a: f32, blocks: f32) -> Vec3 {
    let (e1, e2) = planet::tangent_frame(centre);
    let ang = blocks / spec.r_sea;
    (centre * ang.cos() + (e1 * a.cos() + e2 * a.sin()) * ang.sin()).normalize()
}

/// A ring of `n` short flat bars of light round `centre` at `radius`
/// blocks, on the ground at layer `k`.
fn ring(out: &mut Vec<mesh::Vertex>, spec: &PlanetSpec, centre: Vec3, radius: f32, k: f32, n: usize, tall: f32) {
    let s = spec.radius(k + 1.0) - spec.radius(k);
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let d = along(spec, centre, a, radius);
        let next = along(spec, centre, a + TAU / n as f32, radius);
        let p = d * spec.radius(k + tall * 0.5);
        let run = (next - d).normalize_or(planet::tangent_frame(d).0);
        let side = d.cross(run).normalize_or(planet::tangent_frame(d).1);
        let half = TAU * radius / n as f32 * 0.42;
        push_box(out, p, [run * half * s, d * tall * 0.5 * s, side * 0.16 * s], LUMEN_GLOW, false);
    }
}

/// One hex plate centred at `c`, facing along `normal`, `size` blocks
/// across, made of three crossed bars.
fn plate(out: &mut Vec<mesh::Vertex>, c: Vec3, normal: Vec3, up: Vec3, size: f32) {
    let side = normal.cross(up).normalize_or(planet::tangent_frame(normal).0);
    let up = side.cross(normal);
    for i in 0..3 {
        let r = Quat::from_axis_angle(normal, i as f32 * FRAC_PI_3);
        push_box(out, c, [r * side * size * 0.5, r * up * size * 0.29, normal * size * 0.06], KEEPER_PLATE, false);
    }
}

impl Game {
    /// The keeper's geometry for this frame, when it is in the land here.
    pub(in crate::game) fn mesh_keeper(&mut self) {
        let Some(altar) = self.keep_altar() else { return };
        let spec = self.realm.world.spec().clone();
        let b = &self.realm.boss;
        let k = &b.k;
        let core = b.core(&spec, altar);
        let up = core.normalize();
        let s = core.length() * (spec.q - 1.0);
        let (e1, e2) = planet::tangent_frame(up);
        let spin = self.time * if k.awake() { 0.9 } else { 0.25 };
        let out = &mut self.mob_buf;
        // the core: three boxes turned against each other read as a cut gem
        let swell = match k.phase {
            Phase::Tell(Attack::Volley) => 1.0 + 0.45 * (k.t / 1.3).min(1.0),
            Phase::Dying => 1.0 - 0.6 * (k.t / 3.5).min(1.0),
            _ => 1.0,
        };
        let r = 0.72 * s * swell;
        let turn = Quat::from_axis_angle(up, spin);
        let tilt = Quat::from_axis_angle(turn * e1, 0.62);
        for q in [turn, turn * Quat::from_axis_angle(up, FRAC_PI_3 * 0.75), tilt * turn] {
            push_box(out, core, [q * e1 * r, q * up * r, q * e2 * r], KEEPER_CORE, false);
        }
        // plates: close round the core when guarded, spread when open
        let open = k.open() || k.phase == Phase::Dying;
        let reach = if open { 2.7 } else if k.phase == Phase::Tell(Attack::Slam) { 1.15 } else { 1.45 };
        let n = k.plates() as usize;
        for i in 0..n {
            let a = spin * 0.6 + i as f32 / n as f32 * TAU;
            let out_dir = e1 * a.cos() + e2 * a.sin();
            let drop = if k.phase == Phase::Dying { -k.t * 0.8 } else { 0.0 };
            let c = core + (out_dir * reach + up * (drop + 0.25 * (a * 2.0 + self.time).sin())) * s;
            plate(out, c, out_dir, up, 1.5 * s);
        }
        // the beam to the Heartlight; it flickers as the keeper dies
        let flicker = k.phase == Phase::Dying && (self.time * 14.0).sin() > 0.0;
        if !flicker {
            let len = 26.0 * s;
            push_box(out, core + up * (len + r), [e1 * 0.09 * s, up * len, e2 * 0.09 * s], LUMEN_GLOW, false);
        }
        if k.phase == Phase::Tell(Attack::Slam) {
            ring(out, &spec, b.mark, SLAM_REACH, altar.1 as f32, 14, 0.12);
        }
        if let Some(radius) = b.wave() {
            let centre = self.realm.world.grid.center(altar.0);
            let n = (radius * 5.0).clamp(12.0, 72.0) as usize;
            ring(out, &spec, centre, radius, altar.1 as f32, n, 0.45);
        }
    }

    /// The keeper's health across the top of the screen during a fight.
    pub(in crate::game) fn draw_keeper_bar(&self, hud: &mut Hud) {
        let Some(altar) = self.keep_altar() else { return };
        let k = &self.realm.boss.k;
        let w = &self.realm.world;
        let near = w.spec().blocks_between(self.player.body.dir, w.grid.center(altar.0)) < 60.0;
        if !k.awake() || !near || self.travel.is_some() {
            return;
        }
        let s = hud.scale;
        let half = (hud.w * 0.3).min(260.0 * s);
        let (cx, top) = (hud.w * 0.5, travel::wayglass_top(hud.w, s) + 22.0 * s);
        let h = 7.0 * s;
        hud.rect(cx - half - 2.0 * s, top - 2.0 * s, cx + half + 2.0 * s, top + h + 2.0 * s, [0.05, 0.03, 0.08, 0.8]);
        let f = (k.health / k.max_health.max(1.0)).clamp(0.0, 1.0);
        let col = if k.open() { [1.0, 0.86, 0.56, 0.95] } else { [0.74, 0.56, 0.98, 0.95] };
        hud.rect(cx - half, top, cx - half + 2.0 * half * f, top + h, col);
        for third in [1.0 / 3.0, 2.0 / 3.0] {
            let x = cx - half + 2.0 * half * third;
            hud.rect(x - 1.0 * s, top - 2.0 * s, x + 1.0 * s, top + h + 2.0 * s, [0.05, 0.03, 0.08, 0.9]);
        }
    }
}
