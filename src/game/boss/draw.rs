//! How the Heartkeeper looks: a glowing hex gem with one dark eye, held
//! in a ring of lilac hex plates, with a beam of light running from it up
//! to the Heartlight and a glowing chain down to each tether stone that
//! still holds. The plates close round the gem while it is guarded and
//! spread wide while it is open, and the eye opens wide with them; the gem
//! swells as a volley gathers; a ring marks where a slam will land, and
//! the wave is a ring of light running out over the floor, after short
//! rings pulse out from the altar while it winds up. Its health
//! shows as a bar at the top of the screen in a fight.

use super::*;
use crate::defs::blocks::TETHER_STONE;
use crate::defs::looks::{EYE, KEEPER_CORE, KEEPER_PLATE, LUMEN_GLOW, MIRE_EYE, VEIL};
use glam::Quat;
use mesh::push_box;
use std::f32::consts::{FRAC_PI_3, TAU};

/// A ring of `n` short flat bars of `look` round `centre` at `radius`
/// blocks, on the ground at layer `k`.
pub(in crate::game) fn ring(out: &mut Vec<mesh::Vertex>, spec: &PlanetSpec, (centre, radius): (Vec3, f32), k: f32, n: usize, tall: f32, look: crate::defs::looks::Material) {
    let s = spec.radius(k + 1.0) - spec.radius(k);
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let d = spec.along(centre, a, radius);
        let next = spec.along(centre, a + TAU / n as f32, radius);
        let p = d * spec.radius(k + tall * 0.5);
        let run = (next - d).normalize_or(planet::tangent_frame(d).0);
        let side = d.cross(run).normalize_or(planet::tangent_frame(d).1);
        let half = TAU * radius / n as f32 * 0.42;
        push_box(out, p, [run * half * s, d * tall * 0.5 * s, side * 0.16 * s], look, false);
    }
}

/// A chain of glowing links from `a` to `b`, `width` across, each link
/// turned a quarter turn from the last.
fn chain(out: &mut Vec<mesh::Vertex>, a: Vec3, b: Vec3, width: f32) {
    let n = (((b - a).length() / (width * 8.0)) as usize).clamp(4, 40);
    let step = (b - a) / n as f32;
    let (t1, t2) = planet::tangent_frame(step.normalize_or(Vec3::Y));
    for i in 0..n {
        let (wide, thin) = if i % 2 == 0 { (t1, t2) } else { (t2, t1) };
        let centre = a + step * (i as f32 + 0.5);
        let bar = wide * width * 0.52;
        let depth = thin * width * 0.52;
        let span = wide * width * 1.8;
        for sign in [-1.0, 1.0] {
            push_box(out, centre + span * sign, [bar, step * 0.63, depth], LUMEN_GLOW, false);
            push_box(out, centre + step * (0.56 * sign), [span - bar, step * 0.07, depth], LUMEN_GLOW, false);
        }
    }
}

/// A hex prism `r` across its corners and `tall` high, standing along
/// `up`: three boxes turned 60 degrees apart make its six sides.
fn hex_prism(out: &mut Vec<mesh::Vertex>, c: Vec3, up: Vec3, turn: Quat, r: f32, tall: f32, look: crate::defs::looks::Material) {
    let (e1, e2) = planet::tangent_frame(up);
    for i in 0..3 {
        let q = Quat::from_axis_angle(up, i as f32 * FRAC_PI_3) * turn;
        push_box(out, c, [q * e1 * r * 0.866, up * tall, q * e2 * r * 0.5], look, false);
    }
}

/// One hex plate centred at `c`, facing along `normal`, `size` blocks
/// across: three crossed lilac bars inside a glowing gold rim, with a gold
/// stud in the middle. A beaten keeper's plates are dark all over.
fn plate(out: &mut Vec<mesh::Vertex>, c: Vec3, normal: Vec3, up: Vec3, size: f32, spent: bool) {
    let (bars, rim) = if spent { (KEEPER_PLATE, KEEPER_PLATE) } else { (VEIL, KEEPER_CORE) };
    let side = normal.cross(up).normalize_or(planet::tangent_frame(normal).0);
    let up = side.cross(normal);
    for i in 0..3 {
        let r = Quat::from_axis_angle(normal, i as f32 * FRAC_PI_3);
        push_box(out, c, [r * side * size * 0.5, r * up * size * 0.29, normal * size * 0.06], bars, false);
    }
    for i in 0..6 {
        let a = i as f32 * FRAC_PI_3;
        let (out_dir, run) = (side * a.cos() + up * a.sin(), up * a.cos() - side * a.sin());
        push_box(out, c + out_dir * size * 0.48, [out_dir * size * 0.04, run * size * 0.3, normal * size * 0.08], rim, false);
    }
    push_box(out, c + normal * size * 0.07, [side * size * 0.12, up * size * 0.12, normal * size * 0.03], rim, false);
}

/// The eye on the gem's face at `front`, looking along `facing`, open by
/// `lid` from 0 to 1; open past halfway, its pupil glows hot orange.
fn eye(out: &mut Vec<mesh::Vertex>, front: Vec3, facing: Vec3, up: Vec3, r: f32, s: f32, lid: f32) {
    let across = facing.cross(up);
    push_box(out, front, [across * r * 0.34 * lid, up * r * 0.42, facing * s * 0.05], EYE, false);
    if lid > 0.4 {
        push_box(out, front + facing * s * 0.06, [across * r * 0.1, up * r * 0.12, facing * s * 0.03], MIRE_EYE, false);
    }
}

/// The plates round the gem at `core`, facing `gaze`: close when it is
/// guarded, spread when it is open, and while it sheds, the two it lost
/// fall away. Once beaten it has no gaze and they fold flat round it.
fn plates(out: &mut Vec<mesh::Vertex>, k: &Keeper, core: Vec3, up: Vec3, spin: f32, gaze: Option<Vec3>, s: f32) {
    let spent = gaze.is_none();
    let (gaze, e1) = match gaze {
        Some(g) => (g, g.cross(up).normalize_or(planet::tangent_frame(up).0)),
        None => (up, planet::tangent_frame(up).0),
    };
    let e2 = e1.cross(gaze);
    let open = k.open() || k.phase == Phase::Dying;
    let reach = if spent { 1.5 } else if open { 3.4 } else if k.phase == Phase::Tell(Attack::Slam) { 1.65 } else { 2.05 };
    let n = k.plates() as usize;
    for i in 0..n {
        let a = spin * 0.6 + i as f32 / n as f32 * TAU;
        let out_dir = e1 * a.cos() + e2 * a.sin();
        let drop = if k.phase == Phase::Dying { -k.t * 0.8 } else { 0.0 };
        let c = core + (out_dir * reach + up * drop) * s;
        plate(out, c, (gaze + out_dir * 0.72).normalize(), out_dir, 1.96 * s, spent);
    }
    if k.phase == Phase::Shed {
        for i in 0..2 {
            let a = spin * 0.6 + (i as f32 + 0.25) * TAU * 0.5;
            let out_dir = e1 * a.cos() + e2 * a.sin();
            let c = core + (out_dir * (1.6 + k.t * 1.5) - up * (k.t * k.t * 1.6)) * s;
            plate(out, c, (gaze + out_dir * 0.72).normalize(), out_dir, 1.96 * s, false);
        }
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
        // beaten, it lies dark and still on the floor to one side
        let spent = b.beaten();
        let spin = if spent { 0.0 } else { self.time * if k.awake() { 0.9 } else { 0.25 } };
        let swell = match k.phase {
            _ if spent => 0.6,
            Phase::Tell(Attack::Volley) => 1.0 + 0.45 * (k.t / 1.3).min(1.0),
            Phase::Dying => 1.0 - 0.6 * (k.t / 3.5).min(1.0),
            _ => 1.0,
        };
        let r = CORE_RADIUS * s * swell;
        let w = &self.realm.world;
        let eye_at = self.player.body.world_at(&spec, player::EYE);
        let tethers = heart::keep_tethers(&w.grid.lat, w.seed).map(|t| (w.get(t, altar.1) == TETHER_STONE).then(|| w.grid.center(t) * spec.radius(altar.1 as f32 + 1.0)));
        let out = &mut self.mob_buf;
        // the gem: a hex prism with a narrower one above and below
        let turn = Quat::from_axis_angle(up, spin * 0.5);
        let gem = if spent { KEEPER_PLATE } else { KEEPER_CORE };
        hex_prism(out, core, up, turn, r, r * 0.55, gem);
        for side in [1.0, -1.0] {
            hex_prism(out, core + up * side * r * 0.75, up, turn, r * 0.62, r * 0.25, gem);
        }
        // the eye watches the player: a slit while guarded, wide open
        // while the gem can be hurt, half shut while stunned
        let look = eye_at - core;
        let facing = (look - up * look.dot(up)).normalize_or(e1);
        let lid = match k.phase {
            Phase::Dormant => 0.0,
            Phase::Stunned => 0.45,
            Phase::Dying => 0.8 * (1.0 - k.t / 3.5).max(0.0),
            _ if k.open() => 1.0,
            _ => 0.18,
        };
        if lid > 0.0 {
            eye(out, core + facing * r, facing, up, r, s, lid);
        }
        plates(out, k, core, up, spin, (!spent).then(|| look.normalize_or(facing)), s);
        // a chain of light to each tether stone that still holds it
        if k.awake() && k.phase != Phase::Dying {
            for to in tethers.into_iter().flatten() {
                chain(out, core - up * r * 0.6, to, 0.07 * s);
            }
        }
        // the beam to the Heartlight; it flickers as the keeper dies
        let flicker = k.phase == Phase::Dying && (self.time * 14.0).sin() > 0.0;
        if !flicker && !spent {
            let len = 26.0 * s;
            push_box(out, core + up * (len + r), [e1 * 0.09 * s, up * len, e2 * 0.09 * s], LUMEN_GLOW, false);
        }
        if k.phase == Phase::Tell(Attack::Slam) {
            ring(out, &spec, (b.mark, SLAM_REACH), altar.1 as f32, 14, 0.12, LUMEN_GLOW);
        }
        if k.phase == Phase::Tell(Attack::Wave) {
            // three pulses, each sending a short ring out over the floor
            let pulse = (k.t / machine::tell(Attack::Wave) * 3.0).fract();
            let centre = self.realm.world.grid.center(altar.0);
            ring(out, &spec, (centre, 1.5 + pulse * 4.5), altar.1 as f32, 24, 0.12, LUMEN_GLOW);
        }
        if let Some(radius) = b.wave() {
            let centre = self.realm.world.grid.center(altar.0);
            let n = (radius * 5.0).clamp(12.0, 72.0) as usize;
            ring(out, &spec, (centre, radius), altar.1 as f32, n, 0.45, LUMEN_GLOW);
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
        let (cx, top) = (hud.w * 0.5, travel::wayglass_top(hud.w, s) + 34.0 * s);
        let h = 7.0 * s;
        hud.rect(cx - half - 2.0 * s, top - 2.0 * s, cx + half + 2.0 * s, top + h + 2.0 * s, [0.05, 0.03, 0.08, 0.8]);
        let f = (k.health / k.max_health.max(1.0)).clamp(0.0, 1.0);
        let col = if k.open() { [1.0, 0.86, 0.56, 0.95] } else { [0.74, 0.56, 0.98, 0.95] };
        hud.rect(cx - half, top, cx - half + 2.0 * half * f, top + h, col);
        for third in [1.0 / 3.0, 2.0 / 3.0] {
            let x = cx - half + 2.0 * half * third;
            hud.rect(x - 1.0 * s, top - 2.0 * s, x + 1.0 * s, top + h + 2.0 * s, [0.05, 0.03, 0.08, 0.9]);
        }
        if let Phase::Tell(a) = k.phase {
            let rem = (1.0 - k.t / machine::tell(a).max(0.01)).clamp(0.0, 1.0);
            let cue = match a {
                Attack::Volley => BossTell::Volley,
                Attack::Slam => BossTell::Slam,
                Attack::Wave => BossTell::Wave,
            };
            draw_boss_tell(hud, cx, top, cue, rem);
        }
    }
}

/// Which boss attack is winding up, for the symbol above the boss bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum BossTell {
    Charge,
    Stomp,
    Hurl,
    Volley,
    Slam,
    Wave,
}

/// Draw a clear attack symbol and shrinking timer bar directly above a boss bar.
pub(in crate::game) fn draw_boss_tell(hud: &mut Hud, cx: f32, bar_top: f32, cue: BossTell, remaining: f32) {
    let s = hud.scale;
    let rem = remaining.clamp(0.0, 1.0);
    let bw = 96.0 * s;
    let bh = 20.0 * s;
    let left = cx - bw * 0.5;
    let top = (bar_top - bh - 4.0 * s).max(2.0 * s);
    let accent = match cue {
        BossTell::Charge => [1.0, 0.34, 0.14, 0.98],
        BossTell::Stomp => [1.0, 0.72, 0.16, 0.98],
        BossTell::Hurl => [0.96, 0.52, 0.22, 0.98],
        BossTell::Volley => [1.0, 0.84, 0.36, 0.98],
        BossTell::Slam => [0.84, 0.54, 1.0, 0.98],
        BossTell::Wave => [0.56, 0.86, 1.0, 0.98],
    };
    let urgent = if rem < 0.28 { [1.0, 0.24, 0.18, 0.98] } else { accent };
    hud.rect(left - 2.0 * s, top - 2.0 * s, left + bw + 2.0 * s, top + bh + 2.0 * s, [0.05, 0.03, 0.04, 0.86]);
    hud.rect(left, top, left + bw, top + bh, [0.12, 0.08, 0.09, 0.88]);
    // 16x16 symbol on the left, drawn as crisp pixel blocks.
    let ix = left + 4.0 * s;
    let iy = top + 2.0 * s;
    let p = s;
    let px = |hud: &mut Hud, x0: f32, y0: f32, w: f32, h: f32, c: [f32; 4]| {
        hud.rect(ix + x0 * p, iy + y0 * p, ix + (x0 + w) * p, iy + (y0 + h) * p, c);
    };
    let hi = [1.0, 0.96, 0.88, 0.98];
    match cue {
        BossTell::Charge => {
            // Forward double chevron >> with speed streaks.
            for off in [1.0, 7.0] {
                px(hud, off, 2.0, 3.0, 2.0, urgent);
                px(hud, off + 2.0, 4.0, 3.0, 2.0, urgent);
                px(hud, off + 4.0, 6.0, 3.0, 4.0, hi);
                px(hud, off + 2.0, 10.0, 3.0, 2.0, urgent);
                px(hud, off, 12.0, 3.0, 2.0, urgent);
            }
        }
        BossTell::Stomp => {
            // Heavy downward hammer/arrow onto a ground shock line.
            px(hud, 6.0, 1.0, 4.0, 6.0, urgent);
            px(hud, 3.0, 6.0, 10.0, 2.0, hi);
            px(hud, 5.0, 8.0, 6.0, 2.0, hi);
            px(hud, 7.0, 10.0, 2.0, 2.0, hi);
            px(hud, 1.0, 13.0, 14.0, 2.0, urgent);
            px(hud, 1.0, 11.0, 2.0, 2.0, urgent);
            px(hud, 13.0, 11.0, 2.0, 2.0, urgent);
        }
        BossTell::Hurl => {
            // Parabolic boulder arc from left to a ground target on the right.
            px(hud, 1.0, 11.0, 2.0, 3.0, urgent);
            px(hud, 3.0, 7.0, 2.0, 4.0, urgent);
            px(hud, 5.0, 3.0, 6.0, 5.0, hi);
            px(hud, 6.0, 2.0, 4.0, 1.0, hi);
            px(hud, 11.0, 7.0, 2.0, 4.0, urgent);
            px(hud, 10.0, 12.0, 5.0, 3.0, urgent);
        }
        BossTell::Volley => {
            // Three diverging shard bolts fanned out from the centre.
            px(hud, 6.0, 6.0, 4.0, 4.0, hi);
            px(hud, 1.0, 2.0, 4.0, 3.0, urgent);
            px(hud, 11.0, 2.0, 4.0, 3.0, urgent);
            px(hud, 6.0, 1.0, 4.0, 4.0, urgent);
            px(hud, 2.0, 11.0, 3.0, 3.0, urgent);
            px(hud, 11.0, 11.0, 3.0, 3.0, urgent);
        }
        BossTell::Slam => {
            // Falling gem plunging into a horizontal floor ring.
            px(hud, 6.0, 1.0, 4.0, 3.0, hi);
            px(hud, 5.0, 4.0, 6.0, 4.0, urgent);
            px(hud, 7.0, 8.0, 2.0, 3.0, hi);
            px(hud, 2.0, 12.0, 12.0, 2.0, urgent);
            px(hud, 1.0, 13.0, 14.0, 2.0, hi);
        }
        BossTell::Wave => {
            // An up arrow, for a jump, over a wave running along the floor.
            px(hud, 7.0, 0.0, 2.0, 1.0, hi);
            px(hud, 6.0, 1.0, 4.0, 1.0, hi);
            px(hud, 5.0, 2.0, 6.0, 1.0, hi);
            px(hud, 4.0, 3.0, 8.0, 1.0, hi);
            px(hud, 7.0, 4.0, 2.0, 5.0, hi);
            for (x, y) in [(0.0, 13.0), (3.0, 11.0), (6.0, 13.0), (9.0, 11.0), (12.0, 13.0)] {
                px(hud, x, y, 3.0, 2.0, urgent);
            }
            px(hud, 0.0, 15.0, 16.0, 1.0, urgent);
        }
    }
    // Shrinking timer bar beside the symbol.
    let tx = left + 25.0 * s;
    let tw = bw - 30.0 * s;
    let ty = top + 7.0 * s;
    let th = 6.0 * s;
    hud.rect(tx - 1.0 * s, ty - 1.0 * s, tx + tw + 1.0 * s, ty + th + 1.0 * s, [0.03, 0.02, 0.03, 0.92]);
    if rem > 0.0 {
        hud.rect(tx, ty, tx + tw * rem, ty + th, urgent);
    }
}
