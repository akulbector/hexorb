//! Heartspire: a late-game spire built from Heartkeeper rewards.
//!
//! Placed atop a stepped 1 to 3 layer hexagonal base of solid metal blocks
//! with an unobstructed view of the sky, a Heartspire shoots a tall light
//! beam visible from far away and refreshes one chosen effect on players
//! in range. The effect is chosen with picture buttons and paid for with
//! an ingot or gem.

use super::*;
use crate::effects::Effect;
use crate::net::{InvAction, Msg, R, W};
use crate::world::Block;
use std::collections::BTreeMap;
use std::path::Path;

pub(super) const BEACON_FILE: &str = "beacons.bin";
const BEACON_MAGIC: &[u8; 4] = b"HXBC";
const BEACON_VERSION: u8 = 1;
const PULSE_SECS: f32 = 2.0;

/// The six effects a Heartspire can grant, in picture-button order.
pub const BEACON_EFFECTS: [Effect; 6] = [
    Effect::Pace,
    Effect::Spring,
    Effect::Might,
    Effect::Guard,
    Effect::Mend,
    Effect::Sight,
];

/// Icon drawn on each effect picture button: the same tonic picture that
/// shows under the health bar while the effect lasts.
pub fn effect_icon(effect: Effect) -> Item {
    craft::tonics::plain(effect)
}

/// Glowing block material used for the outer sleeve of a beacon's beam.
fn effect_beam_material(effect: Option<Effect>) -> crate::defs::looks::Material {
    match effect {
        Some(Effect::Pace) => world::QUILL_LAMP.material(),
        Some(Effect::Spring) => world::WELL_LIGHT.material(),
        Some(Effect::Might) => world::HEARTSTONE_ORE.material(),
        Some(Effect::Guard) => world::SEAM_LAMP.material(),
        Some(Effect::Mend) => world::HOME_LIGHT.material(),
        Some(Effect::Sight) => world::SHARD_BLOOM.material(),
        _ => world::HEARTSPIRE.material(),
    }
}

/// Solid metal blocks accepted in a Heartspire's stepped pyramid base.
pub fn is_base_metal(b: Block) -> bool {
    matches!(b, world::COPPER_BLOCK | world::IRON_BLOCK | world::COFFER)
}

/// Ingots and gems accepted as payment to set a Heartspire's effect.
pub fn is_payment(item: Item) -> bool {
    matches!(
        item,
        craft::COPPER_BAR
            | craft::IRON_BAR
            | craft::GLIMMER
            | craft::CORESTONE
            | craft::HEARTSTONE
            | craft::SEAM_CRYSTAL
            | craft::SKYQUILL
    )
}

/// Stepped hexagonal metal base tier (`0..=3`) directly under `(t, k)`.
pub fn base_tier(w: &World, t: u32, k: i32) -> u8 {
    let mut tier = 0u8;
    for level in 1..=3i32 {
        let j = k - level;
        if j < 0 {
            break;
        }
        let ok = w.grid.ring(t, level as usize).into_iter().all(|u| w.is_loaded(u) && is_base_metal(w.get(u, j)));
        if !ok {
            break;
        }
        tier = level as u8;
    }
    tier
}

/// Whether no opaque block blocks the column directly above `(t, k)`.
pub fn sky_clear(w: &World, t: u32, k: i32) -> bool {
    if !w.is_loaded(t) {
        return false;
    }
    let top = w.spec().layers;
    ((k + 1)..top).all(|j| !w.get(t, j).is_opaque())
}

/// Effect aura radius in blocks for pyramid tier `1..=3`.
pub fn tier_range(tier: u8) -> f32 {
    match tier {
        1 => 32.0,
        2 => 48.0,
        3 => 64.0,
        _ => 0.0,
    }
}

/// Effect strength level for pyramid tier `1..=3`.
pub fn tier_power(tier: u8) -> u8 {
    if tier >= 3 { 2 } else { 1 }
}

/// Tall beam height in layers above the Heartspire.
fn beam_height(tier: u8, active: bool) -> f32 {
    if !active {
        return 44.0;
    }
    match tier {
        1 => 76.0,
        2 => 108.0,
        _ => 144.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beacon {
    pub effect: Option<Effect>,
    pub tier: u8,
    pub lit: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beacons {
    pub list: BTreeMap<(u32, i32), Beacon>,
    pub pulse_cd: u16,
}

impl Beacons {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.0.extend_from_slice(BEACON_MAGIC);
        w.u8(BEACON_VERSION);
        w.u16(self.list.len().min(u16::MAX as usize) as u16);
        for (&(t, k), b) in self.list.iter().take(u16::MAX as usize) {
            w.u32(t);
            w.u16(k.clamp(0, u16::MAX as i32) as u16);
            let e = b.effect.and_then(|ef| BEACON_EFFECTS.iter().position(|&x| x == ef)).map_or(255u8, |i| i as u8);
            w.u8(e);
            w.u8(b.tier.min(3));
            w.u8(u8::from(b.lit));
        }
        w.0
    }

    pub fn decode(data: &[u8]) -> Result<Self, String> {
        let mut r = R::new(data);
        if data.len() < 4 || &data[..4] != BEACON_MAGIC {
            return Err("Bad beacons header".into());
        }
        for _ in 0..4 {
            let _ = r.u8()?;
        }
        if r.u8()? != BEACON_VERSION {
            return Err("Unknown beacons version".into());
        }
        let n = r.u16()? as usize;
        if n > 2048 || n.saturating_mul(9) > r.remaining() {
            return Err("Invalid beacons count".into());
        }
        let mut list = BTreeMap::new();
        for _ in 0..n {
            let t = r.u32()?;
            let k = r.u16()? as i32;
            let e = r.u8()?;
            let tier = r.u8()?;
            let lit = r.u8()?;
            if tier > 3 || lit > 1 || (e != 255 && e as usize >= BEACON_EFFECTS.len()) {
                return Err("Invalid beacon entry".into());
            }
            let effect = if e == 255 { None } else { Some(BEACON_EFFECTS[e as usize]) };
            list.insert((t, k), Beacon { effect, tier, lit: lit != 0 });
        }
        if !r.done() {
            return Err("Trailing bytes in beacons".into());
        }
        Ok(Self { list, pulse_cd: 0 })
    }

    pub fn write_file(&self, path: &Path) -> std::io::Result<()> {
        if self.list.is_empty() {
            let _ = std::fs::remove_file(path);
            return Ok(());
        }
        std::fs::write(path, self.encode())
    }

    pub fn read_file(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match Self::decode(&bytes) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("Skipped damaged {}: {e}", path.display());
                Self::default()
            }
        }
    }

    /// Refresh tier and sky status for `(t, k)` on the authoritative world.
    pub fn refresh_one(&mut self, w: &World, cell @ (t, k): (u32, i32)) -> bool {
        if !w.is_loaded(t) {
            return false;
        }
        if w.get(t, k) != world::HEARTSPIRE {
            return self.list.remove(&cell).is_some();
        }
        let tier = base_tier(w, t, k);
        let lit = tier > 0 && sky_clear(w, t, k);
        let prev = self.list.get(&cell).copied();
        let next = Beacon { effect: prev.and_then(|b| b.effect), tier, lit };
        self.list.insert(cell, next);
        prev != Some(next)
    }

    /// Consume 1 ingot/gem from `slot` and set the Heartspire at `cell` to `effect_idx`.
    pub fn activate(
        &mut self,
        w: &World,
        body: &player::Body,
        inv: &mut Inventory,
        cell_id: world::Cell,
        effect_idx: usize,
        slot: usize,
    ) -> bool {
        let Some(&effect) = BEACON_EFFECTS.get(effect_idx) else { return false };
        if !w.is_cell(cell_id) {
            return false;
        }
        let cell @ (t, k) = w.cell_of(cell_id);
        if w.get(t, k) != world::HEARTSPIRE || !craft::station_in_reach(w, body.tile, body.y, cell) {
            return false;
        }
        let tier = base_tier(w, t, k);
        let lit = tier > 0 && sky_clear(w, t, k);
        if !lit {
            return false;
        }
        let Some(st) = inv.slot(slot) else { return false };
        if !is_payment(st.item) {
            return false;
        }
        let mut slots = *inv.slots();
        let Some(entry) = slots[slot].as_mut() else { return false };
        if entry.count > 1 {
            entry.count -= 1;
        } else {
            slots[slot] = None;
        }
        inv.set_slots(slots);
        self.list.insert(cell, Beacon { effect: Some(effect), tier, lit: true });
        true
    }
}

fn pack_pos(i: usize) -> (f32, f32) {
    if i == craft::OFF_HAND {
        return (234.0, -40.0);
    }
    ((i % 10) as f32 * 50.0 - 225.0, (i / 10) as f32 * 50.0 + 18.0)
}

fn effect_pos(i: usize) -> (f32, f32) {
    (i as f32 * 64.0 - 160.0, -104.0)
}

const CONFIRM_POS: (f32, f32) = (176.0, -40.0);
const PAY_PREVIEW_POS: (f32, f32) = (112.0, -40.0);

impl Game {
    pub(super) fn open_beacon(&mut self, at: (u32, i32)) {
        if !self.role.is_guest() && self.realm.beacons.refresh_one(&self.realm.world, at) {
            self.broadcast_beacons();
        }
        self.open_inventory(inv_ui::InvFocus::Craft);
        self.inv_ui.beacon = Some(self.realm.world.cell_index(at.0, at.1));
        self.inv_ui.beacon_effect = self
            .realm
            .beacons
            .list
            .get(&at)
            .and_then(|b| b.effect)
            .and_then(|e| BEACON_EFFECTS.iter().position(|&x| x == e))
            .unwrap_or(0) as u8;
        if let Some(slot) = (0..craft::SLOTS).find(|&i| self.inv.slot(i).is_some_and(|s| is_payment(s.item))) {
            self.inv_ui.slot_cursor = slot;
        }
        self.ungrab = true;
    }

    pub(super) fn on_beacon_block_changed(&mut self, at: (u32, i32), old: Block, new: Block) {
        if self.role.is_guest() {
            return;
        }
        let mut dirty = false;
        if new == world::HEARTSPIRE {
            dirty |= self.realm.beacons.refresh_one(&self.realm.world, at);
        } else if old == world::HEARTSPIRE {
            dirty |= self.realm.beacons.list.remove(&at).is_some();
        }
        if is_base_metal(old) != is_base_metal(new) || old.is_opaque() != new.is_opaque() {
            let keys: Vec<(u32, i32)> = self.realm.beacons.list.keys().copied().collect();
            for cell in keys {
                dirty |= self.realm.beacons.refresh_one(&self.realm.world, cell);
            }
        }
        if dirty {
            self.broadcast_beacons();
        }
    }

    pub(super) fn broadcast_beacons(&mut self) {
        let Role::Host(h) = &mut self.role else { return };
        let data = self.realm.beacons.encode();
        let rid = self.realm.id;
        for c in &mut h.clients {
            if c.realm == rid {
                c.conn.send(&Msg::Beacons(data.clone()));
            }
        }
    }

    pub(super) fn apply_guest_beacons(&mut self, data: &[u8]) {
        if let Ok(b) = Beacons::decode(data) {
            self.realm.beacons = b;
        }
    }

    pub(super) fn step_beacons(&mut self, dt: f32) {
        if self.role.is_guest() || self.realm.beacons.list.is_empty() {
            return;
        }
        self.realm.beacons.pulse_cd = self.realm.beacons.pulse_cd.saturating_add((dt * 100.0).round() as u16);
        if (self.realm.beacons.pulse_cd as f32) < PULSE_SECS * 100.0 {
            return;
        }
        self.realm.beacons.pulse_cd = 0;

        let keys: Vec<(u32, i32)> = self.realm.beacons.list.keys().copied().collect();
        let mut dirty = false;
        for cell in keys {
            dirty |= self.realm.beacons.refresh_one(&self.realm.world, cell);
        }
        if dirty {
            self.broadcast_beacons();
        }

        let spec = self.realm.world.spec();
        let host_pos = self.player.body.world_at(spec, 0.9);
        let active: Vec<(Vec3, f32, Effect, u8)> = self
            .realm
            .beacons
            .list
            .iter()
            .filter_map(|(&(t, k), b)| {
                let effect = b.effect?;
                if !b.lit || b.tier == 0 {
                    return None;
                }
                let pos = self.realm.world.grid.center(t) * spec.radius(k as f32 + 0.5);
                Some((pos, tier_range(b.tier), effect, tier_power(b.tier)))
            })
            .collect();

        for &(pos, range, effect, power) in &active {
            let r2 = range * range;
            if host_pos.distance_squared(pos) <= r2 {
                self.needs.vitals.effects.apply(effect, power, false);
            }
            if let Role::Host(h) = &mut self.role {
                let rid = self.realm.id;
                for c in &mut h.clients {
                    if c.realm == rid
                        && let Some(body) = &c.body
                        && body.world_at(spec, 0.9).distance_squared(pos) <= r2
                    {
                        c.needs.vitals.effects.apply(effect, power, false);
                    }
                }
            }
        }
    }

    /// Emit tall self-lit Heartspire beams into `self.mob_buf` so they are visible from far away.
    pub(super) fn mesh_beacons(&mut self) {
        if self.realm.beacons.list.is_empty() {
            return;
        }
        let spec = self.realm.world.spec();
        let eye_dir = self.player.body.dir;
        let spin = self.time * 0.9;
        let core_mat = world::GATE_SOCKET_SET.material();
        for (&(t, k), b) in &self.realm.beacons.list {
            if !b.lit || b.tier == 0 {
                continue;
            }
            if !self.realm.world.grid.is_tile(t) {
                continue;
            }
            let up = self.realm.world.grid.center(t);
            if !spec.fits_whole() && up.dot(eye_dir) < -0.15 {
                continue;
            }
            let r0 = spec.radius(k as f32 + 1.0);
            let h = beam_height(b.tier, b.effect.is_some());
            let r1 = spec.radius(k as f32 + 1.0 + h);
            let base = up * r0;
            let top = up * r1;
            let mid = (base + top) * 0.5;
            let half_len = (top - base) * 0.5;
            let (e1, e2) = planet::tangent_frame(up);
            let (s, c) = spin.sin_cos();
            let a1 = e1 * c + e2 * s;
            let a2 = -e1 * s + e2 * c;
            // Bright inner crystal shaft + wider effect-tinted outer sleeve.
            let core_w = if b.effect.is_some() { 0.17 } else { 0.10 };
            mesh::push_cube(&mut self.mob_buf, mid, [half_len, a1 * core_w, a2 * core_w], core_mat);
            if b.effect.is_some() {
                let outer_w = 0.29 + 0.03 * (self.time * 2.4).sin();
                let o1 = (a1 + a2) * (std::f32::consts::FRAC_1_SQRT_2 * outer_w);
                let o2 = (a2 - a1) * (std::f32::consts::FRAC_1_SQRT_2 * outer_w);
                mesh::push_cube(&mut self.mob_buf, mid, [half_len, o1, o2], effect_beam_material(b.effect));
            }
        }
    }

    pub(super) fn beacon_click(&mut self, cell: world::Cell, x: f32, y: f32) {
        let (w, h) = self.screen;
        let s = text::ui_scale(w, h).min(w / 620.0).min(h / 450.0);
        let hit = |(a, b): (f32, f32), r: f32| ((x - w * 0.5) / s - a).abs() < r && ((y - h * 0.5) / s - b).abs() < r;
        if let Some(i) = (0..craft::SLOTS).find(|&i| hit(pack_pos(i), 23.0)) {
            self.inv_ui.slot_cursor = i;
            return;
        }
        if let Some(i) = (0..BEACON_EFFECTS.len()).find(|&i| hit(effect_pos(i), 27.0)) {
            self.inv_ui.beacon_effect = i as u8;
            return;
        }
        if hit(CONFIRM_POS, 26.0) {
            let effect = self.inv_ui.beacon_effect;
            let slot = self.inv_ui.slot_cursor;
            if self.role.is_guest() {
                self.send_inv_action(InvAction::Beacon { cell, effect, slot: slot as u8 });
            } else if self.realm.beacons.activate(&self.realm.world, &self.player.body, &mut self.inv, cell, effect as usize, slot) {
                self.earn_goal(crate::defs::goals::BUILD_BEACON);
                self.broadcast_beacons();
                self.audio.play(Sfx::Craft);
            }
        }
    }

    /// Picture-only Heartspire panel: stepped base pips, 6 effect icons, payment slot and checkmark.
    pub(super) fn draw_beacon(&self, hud: &mut Hud) {
        let (w, h) = (hud.w, hud.h);
        let s = text::ui_scale(w, h).min(w / 620.0).min(h / 450.0);
        let (cx, cy) = (w * 0.5, h * 0.5);
        let gold = [0.98, 0.80, 0.30, 1.0];
        let cyan = [0.42, 0.90, 1.0, 1.0];
        let green = [0.32, 0.88, 0.44, 1.0];
        let dim = [0.10, 0.13, 0.19, 1.0];

        hud.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.45]);
        hud.rect(cx - 278.0 * s, cy - 204.0 * s, cx + 278.0 * s, cy + 204.0 * s, [0.80, 0.66, 0.30, 0.88]);
        hud.rect(cx - 275.0 * s, cy - 201.0 * s, cx + 275.0 * s, cy + 201.0 * s, [0.03, 0.04, 0.07, 0.97]);

        let cell = self.inv_ui.beacon.map(|c| self.realm.world.cell_of(c));
        let (tier, lit, active_effect) = cell
            .and_then(|at| self.realm.beacons.list.get(&at).copied())
            .map(|b| (b.tier, b.lit, b.effect))
            .unwrap_or_else(|| {
                cell.map_or((0, false, None), |(t, k)| {
                    let tr = base_tier(&self.realm.world, t, k);
                    (tr, tr > 0 && sky_clear(&self.realm.world, t, k), None)
                })
            });

        // Header: spire icon, 3 stepped pyramid bars, sky status dot, active effect icon.
        Self::draw_item_icon(hud, cx - 248.0 * s, cy - 186.0 * s, 38.0 * s, craft::HEARTSPIRE);
        for level in 0..3 {
            let bw = (18.0 + level as f32 * 14.0) * s;
            let by = cy - (180.0 - level as f32 * 10.0) * s;
            let col = if tier > level as u8 { gold } else { [0.22, 0.25, 0.32, 0.9] };
            hud.rect(cx - 155.0 * s - bw * 0.5, by, cx - 155.0 * s + bw * 0.5, by + 7.0 * s, col);
        }
        let sky_col = if lit { cyan } else { [0.85, 0.25, 0.22, 0.95] };
        hud.rect(cx - 88.0 * s, cy - 176.0 * s, cx - 68.0 * s, cy - 156.0 * s, sky_col);
        hud.rect(cx + 186.0 * s, cy - 188.0 * s, cx + 230.0 * s, cy - 144.0 * s, if active_effect.is_some() { gold } else { dim });
        hud.rect(cx + 189.0 * s, cy - 185.0 * s, cx + 227.0 * s, cy - 147.0 * s, [0.06, 0.08, 0.12, 0.98]);
        if let Some(ef) = active_effect {
            Self::draw_item_icon(hud, cx + 193.0 * s, cy - 181.0 * s, 30.0 * s, effect_icon(ef));
        }

        // Six effect picture buttons.
        for (i, &ef) in BEACON_EFFECTS.iter().enumerate() {
            let (ax, ay) = effect_pos(i);
            let (ux, uy) = (cx + ax * s, cy + ay * s);
            let chosen = self.inv_ui.beacon_effect as usize == i;
            let frame = if chosen { gold } else if active_effect == Some(ef) { cyan } else { [0.24, 0.28, 0.36, 1.0] };
            hud.rect(ux - 26.0 * s, uy - 26.0 * s, ux + 26.0 * s, uy + 26.0 * s, frame);
            hud.rect(ux - 23.0 * s, uy - 23.0 * s, ux + 23.0 * s, uy + 23.0 * s, dim);
            Self::draw_item_icon(hud, ux - 18.0 * s, uy - 18.0 * s, 36.0 * s, effect_icon(ef));
        }

        // Payment preview slot + geometric checkmark confirm button.
        let slot = self.inv_ui.slot_cursor;
        let pay_item = self.inv.slot(slot).filter(|st| is_payment(st.item));
        let can_pay = lit && pay_item.is_some();
        let (px, py) = (cx + PAY_PREVIEW_POS.0 * s, cy + PAY_PREVIEW_POS.1 * s);
        hud.rect(px - 24.0 * s, py - 24.0 * s, px + 24.0 * s, py + 24.0 * s, if pay_item.is_some() { gold } else { dim });
        hud.rect(px - 21.0 * s, py - 21.0 * s, px + 21.0 * s, py + 21.0 * s, [0.06, 0.08, 0.12, 0.98]);
        if let Some(st) = pay_item {
            Self::draw_item_icon(hud, px - 17.0 * s, py - 17.0 * s, 34.0 * s, st.item);
        } else {
            Self::draw_item_icon(hud, px - 17.0 * s, py - 17.0 * s, 34.0 * s, craft::IRON_BAR);
            hud.rect(px - 21.0 * s, py - 21.0 * s, px + 21.0 * s, py + 21.0 * s, [0.04, 0.05, 0.08, 0.68]);
        }

        let (bx, by) = (cx + CONFIRM_POS.0 * s, cy + CONFIRM_POS.1 * s);
        hud.rect(bx - 24.0 * s, by - 24.0 * s, bx + 24.0 * s, by + 24.0 * s, if can_pay { green } else { [0.22, 0.25, 0.30, 0.9] });
        hud.rect(bx - 21.0 * s, by - 21.0 * s, bx + 21.0 * s, by + 21.0 * s, if can_pay { [0.08, 0.22, 0.12, 0.96] } else { dim });
        // Checkmark glyph built from rectangles (zero text).
        let ck = if can_pay { [0.92, 1.0, 0.94, 1.0] } else { [0.42, 0.45, 0.50, 0.8] };
        hud.rect(bx - 10.0 * s, by + 1.0 * s, bx - 3.0 * s, by + 8.0 * s, ck);
        hud.rect(bx - 5.0 * s, by - 2.0 * s, bx + 2.0 * s, by + 8.0 * s, ck);
        hud.rect(bx + 1.0 * s, by - 9.0 * s, bx + 11.0 * s, by + 1.0 * s, ck);

        // Inventory pack slots below; valid ingots/gems get a subtle gold rim.
        for i in 0..craft::SLOTS {
            let (ax, ay) = pack_pos(i);
            let (ux, uy) = (cx + ax * s, cy + ay * s);
            let valid = self.inv.slot(i).is_some_and(|st| is_payment(st.item));
            let frame = if i == slot { gold } else if valid { [0.58, 0.50, 0.24, 0.95] } else { dim };
            hud.rect(ux - 22.0 * s, uy - 22.0 * s, ux + 22.0 * s, uy + 22.0 * s, frame);
            hud.rect(ux - 19.0 * s, uy - 19.0 * s, ux + 19.0 * s, uy + 19.0 * s, [0.07, 0.09, 0.14, 0.96]);
            if let Some(st) = self.inv.slot(i) {
                self.gear_icon(hud, ux, uy, 32.0 * s, st);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_buttons_show_the_tonic_that_shows_under_the_health_bar() {
        for ef in BEACON_EFFECTS {
            assert_eq!(effect_icon(ef).def().tonic.map(|t| (t.kind, t.thrown)), Some((ef, false)), "{ef:?}");
        }
    }

    fn build_pyramid(w: &mut World, t: u32, top_k: i32, tiers: i32, metal: Block) {
        for level in 1..=tiers {
            for u in w.grid.ring(t, level as usize) {
                w.set_edit(u, top_k - level, metal);
            }
        }
        w.set_edit(t, top_k, world::HEARTSPIRE);
    }

    #[test]
    fn heartspire_tiers_sky_payment_aura_beam_and_save() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let t = g.player.body.tile;
        let k = 54;
        g.realm.world.set_edit(t, k, world::HEARTSPIRE);
        assert_eq!(base_tier(&g.realm.world, t, k), 0);

        // Build stepped metal base from tier 1 to tier 3.
        build_pyramid(&mut g.realm.world, t, k, 1, world::COPPER_BLOCK);
        assert_eq!(base_tier(&g.realm.world, t, k), 1);
        assert!(sky_clear(&g.realm.world, t, k));

        build_pyramid(&mut g.realm.world, t, k, 3, world::IRON_BLOCK);
        assert_eq!(base_tier(&g.realm.world, t, k), 3);

        // An opaque roof blocks the beam; glass does not.
        g.realm.world.set_edit(t, k + 3, world::STONE);
        assert!(!sky_clear(&g.realm.world, t, k));
        g.realm.world.set_edit(t, k + 3, world::GLASS);
        assert!(sky_clear(&g.realm.world, t, k));

        // Paying with stone fails; paying with an iron bar activates and awards BUILD_BEACON.
        let cell = g.realm.world.cell_index(t, k);
        g.inv = Inventory::new();
        g.inv.add(craft::STONE, 2);
        g.inv.add(craft::IRON_BAR, 2);
        g.player.body.y = k as f32;
        assert!(!g.realm.beacons.activate(&g.realm.world, &g.player.body, &mut g.inv, cell, 0, 0));
        assert!(g.realm.beacons.activate(&g.realm.world, &g.player.body, &mut g.inv, cell, 2, 1));
        assert_eq!(g.inv.count(craft::IRON_BAR), 1);
        assert_eq!(g.realm.beacons.list[&(t, k)].effect, Some(Effect::Might));

        // Stepping beacons grants power-2 Might to the player in range.
        g.realm.beacons.pulse_cd = 500;
        g.step_beacons(0.05);
        assert_eq!(g.needs.vitals.effects.dose(Effect::Might).power, 2);

        // Beam emits world geometry into mob_buf.
        g.mob_buf.clear();
        g.mesh_beacons();
        assert!(!g.mob_buf.is_empty(), "lit Heartspire draws a far-visible sky beam");

        // Save/decode round trip and truncation rejection.
        let bytes = g.realm.beacons.encode();
        assert_eq!(Beacons::decode(&bytes).unwrap(), Beacons { list: g.realm.beacons.list.clone(), pulse_cd: 0 });
        for cut in 0..bytes.len() {
            assert!(Beacons::decode(&bytes[..cut]).is_err(), "truncated at {cut}");
        }

        // Picture-only UI draws with zero text labels at both 1280x720 and 800x600.
        g.open_beacon((t, k));
        for (w, h) in [(1280.0, 720.0), (800.0, 600.0)] {
            let mut hud = Hud::from_buf(Vec::new(), w, h);
            hud.labels = Some(Vec::new());
            g.draw_beacon(&mut hud);
            assert!(hud.labels.as_ref().unwrap().is_empty(), "Heartspire UI must be picture-only");
            assert!(!hud.v.is_empty());
        }
    }
}
