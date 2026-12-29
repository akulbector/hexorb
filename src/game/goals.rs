//! Per-player progression goals, saved in the `"goals"` section, synced to
//! LAN guests via `Msg::Goals`, and shown on a picture-only icon tree (`X`)
//! with a small icon-only corner toast when a goal is earned.

use super::*;
use crate::defs::goals::{self as gd, ALL_MASK, COLS, GOALS, ROWS};
use crate::net::{Msg, R, W};
use std::collections::{BTreeMap, VecDeque};

pub(super) const SECTION: &str = "goals";
/// Seconds each earned-goal corner toast stays visible.
const TOAST_SECS: f32 = 2.8;

#[derive(Default)]
pub(super) struct GoalState {
    /// Earned goal bitmask for this local player (host/solo or synced guest).
    pub bits: u64,
    /// Saved bitmasks per lower-case player name ("" for host/solo).
    pub saved: HashMap<String, u64>,
    /// Queued newly earned goal ids waiting to show in the corner toast.
    pub toasts: VecDeque<u8>,
    /// Seconds remaining on the currently visible corner toast.
    pub toast_left: f32,
    /// Periodic inventory sweep timer (once per second).
    sweep_cd: f32,
}

impl GoalState {
    /// Queue corner toasts for every newly earned bit in `added`.
    pub fn queue_toasts(&mut self, added: u64) {
        let mut mask = added & ALL_MASK;
        while mask != 0 {
            let id = mask.trailing_zeros() as u8;
            mask &= mask - 1;
            self.toasts.push_back(id);
        }
        if self.toast_left <= 0.0 && !self.toasts.is_empty() {
            self.toast_left = TOAST_SECS;
        }
    }

    pub fn step_toast(&mut self, dt: f32) {
        if self.toasts.is_empty() {
            self.toast_left = 0.0;
            return;
        }
        self.toast_left -= dt;
        if self.toast_left <= 0.0 {
            self.toasts.pop_front();
            self.toast_left = if self.toasts.is_empty() { 0.0 } else { TOAST_SECS };
        }
    }
}

/// Encode per-player goal bitmasks for the `"goals"` world section.
pub(super) fn encode(host_bits: u64, saved: &HashMap<String, u64>, guests: &[(&str, u64)]) -> Vec<u8> {
    let mut merged: BTreeMap<String, u64> = saved.iter().map(|(k, &v)| (k.clone(), v & ALL_MASK)).collect();
    merged.insert(String::new(), host_bits & ALL_MASK);
    for &(name, bits) in guests {
        merged.insert(name.to_lowercase(), bits & ALL_MASK);
    }
    let mut w = W::default();
    w.u8(1);
    w.u32(merged.len() as u32);
    for (name, bits) in merged {
        w.str(&name);
        w.u64(bits);
    }
    w.0
}

/// Decode per-player goal bitmasks from the `"goals"` section.
pub(super) fn decode(data: &[u8]) -> Result<HashMap<String, u64>, String> {
    let mut r = R::new(data);
    if r.u8()? != 1 {
        return Err("Unknown goals format".into());
    }
    let n = r.count(10)?;
    if n > 4096 {
        return Err("Too many goal records".into());
    }
    let mut out = HashMap::with_capacity(n);
    for _ in 0..n {
        let name = r.str()?;
        let bits = r.u64()? & ALL_MASK;
        if name.len() > 256 || out.insert(name, bits).is_some() {
            return Err("Invalid goal record".into());
        }
    }
    if !r.done() {
        return Err("Extra goal bytes".into());
    }
    Ok(out)
}

/// The tool tier of `item`, 0 for anything that is not a tool.
fn tier(item: craft::Item) -> u8 {
    item.def().tool.map_or(0, |t| t.tier)
}

/// Goal bits that can be inferred directly from items carried in `inv`.
pub(super) fn inventory_bits(inv: &Inventory) -> u64 {
    let mut bits = 0u64;
    let mut mark = |id: u8| bits |= 1u64 << id;
    for slot in inv.slots().iter().flatten() {
        let item = slot.item;
        let def = item.def();
        if matches!(item, craft::LOG | craft::PLANKS) {
            mark(gd::FIRST_LOG);
        }
        if def.tool.is_some() {
            mark(gd::FIRST_TOOL);
            if tier(item) >= tier(craft::STONE_PICK) {
                mark(gd::STONE_AGE);
            }
            if tier(item) >= tier(craft::GLIMMER_PICK) {
                mark(gd::GLIMMER_TOOL);
            }
        }
        if item == craft::FURNACE { mark(gd::FIRST_FURNACE); }
        if item == craft::COPPER_BAR { mark(gd::COPPER_BAR); }
        if item == craft::IRON_BAR { mark(gd::IRON_BAR); }
        if matches!(item, craft::IRON_HELM | craft::IRON_CUIRASS | craft::IRON_GREAVES | craft::IRON_BOOTS) {
            mark(gd::IRON_ARMOUR);
        }
        if matches!(item, craft::CRATE | craft::COFFER) { mark(gd::FIRST_CRATE); }
        if item == craft::BED { mark(gd::FIRST_BED); }
        if matches!(item, craft::GRAIN | craft::ROOT | craft::POD | craft::MELON | craft::LOAF) {
            mark(gd::FIRST_CROP);
        }
        if matches!(item, craft::COMPOST | craft::COMPOST_BIN) { mark(gd::COMPOST_BIN); }
        if matches!(item, craft::HONEY | craft::HONEYCOMB | craft::HIVE_BOX) { mark(gd::HARVEST_HONEY); }
        if item == craft::STEEPER { mark(gd::FIRST_STEEPER); }
        if def.tonic.is_some() { mark(gd::BREW_TONIC); }
        if matches!(item, craft::CHART | craft::WIDE_CHART | craft::FAR_CHART) { mark(gd::FIRST_CHART); }
        if item == craft::DIVING_HELM { mark(gd::DIVING_HELM); }
        if item == craft::WIRE { mark(gd::SIGNAL_WIRE); }
        if item == craft::FUNNEL { mark(gd::FIRST_FUNNEL); }
        if matches!(item, craft::READER | craft::WATCHER) { mark(gd::FIRST_READER); }
        if item == craft::DELVING_BELL { mark(gd::COURT_CROWN); }
        if item == craft::HEARTH_EMBER { mark(gd::KINDLE_HEARTH); }
        if matches!(item, craft::HEARTSTONE | craft::HEARTSTONE_PICK | craft::HEARTSTONE_SWORD | craft::HEARTSTONE_MANTLE) {
            mark(gd::HEARTSTONE_GEAR);
        }
        if item == craft::HEARTKEY { mark(gd::CRAFT_HEARTKEY); }
        if item == craft::KEEPER_TROPHY { mark(gd::DEFEAT_KEEPER); }
        if slot.mark.is_some() { mark(gd::FACET_IMPRINT); }
    }
    bits
}

impl Game {
    /// Award goal `id` to the local player (or host player in LAN).
    pub(super) fn earn_goal(&mut self, id: u8) {
        if self.role.is_guest() || id as usize >= GOALS.len() {
            return;
        }
        let bit = 1u64 << id;
        if self.goals.bits & bit == 0 {
            self.goals.bits |= bit;
            self.goals.queue_toasts(bit);
        }
    }

    /// Award goal `id` to player `player_id` (0 = host/solo, >0 = LAN guest).
    pub(super) fn earn_goal_for(&mut self, player_id: u16, id: u8) {
        if id as usize >= GOALS.len() {
            return;
        }
        if player_id == 0 {
            self.earn_goal(id);
            return;
        }
        if let Role::Host(h) = &mut self.role
            && let Some(c) = h.clients.iter_mut().find(|c| c.id == player_id)
        {
            let bit = 1u64 << id;
            if c.goals & bit == 0 {
                c.goals |= bit;
                c.conn.send(&Msg::Goals { bits: c.goals });
            }
        }
    }

    /// Award goal `id` by lower-case player name ("" for host/solo).
    pub(super) fn earn_goal_named(&mut self, name: &str, id: u8) {
        if name.is_empty() {
            self.earn_goal(id);
            return;
        }
        let pid = match &self.role {
            Role::Host(h) => h.clients.iter().find(|c| c.name.to_lowercase() == name).map(|c| c.id),
            _ => None,
        };
        if let Some(pid) = pid {
            self.earn_goal_for(pid, id);
        } else if !self.role.is_guest() && (id as usize) < GOALS.len() {
            *self.goals.saved.entry(name.to_lowercase()).or_default() |= 1u64 << id;
        }
    }

    /// Guest received authoritative goals bitmask from host.
    pub(super) fn apply_guest_goals(&mut self, bits: u64, initial: bool) {
        let bits = bits & ALL_MASK;
        let added = bits & !self.goals.bits;
        self.goals.bits = bits;
        if !initial && added != 0 {
            self.goals.queue_toasts(added);
        }
    }

    /// Periodic goal checks (inventory sweep, riding, gliding, realm, toasts).
    pub(super) fn step_goals(&mut self, dt: f32) {
        self.goals.step_toast(dt);
        if self.role.is_guest() {
            return;
        }
        self.goals.sweep_cd -= dt;
        if self.goals.sweep_cd > 0.0 {
            return;
        }
        self.goals.sweep_cd = 1.0;

        // Local/host player passive checks.
        let mut add = inventory_bits(&self.inv);
        if self.riding_raft() { add |= 1u64 << gd::SAIL_RAFT; }
        if self.riding_cart() { add |= 1u64 << gd::RIDE_CART; }
        if self.glide_secs > 0.0 { add |= 1u64 << gd::GLIDE_WING; }
        if self.realm.id == crate::defs::realms::RealmId::CORE { add |= 1u64 << gd::ENTER_CINDERDEEP; }
        if self.realm.id == crate::defs::realms::RealmId::HOLLOW { add |= 1u64 << gd::ENTER_HOLLOWHEART; }
        if self.kindled { add |= 1u64 << gd::KINDLE_HEARTH; }
        if self.realm.mobs.mount_of(0).is_some() { add |= 1u64 << gd::TAME_HORSE; }
        let owner0 = mobs::owner_key("");
        for m in &self.realm.mobs.list {
            if m.state.bond.owner == Some(owner0) {
                match m.state.kind {
                    Kind::Dog => add |= 1u64 << gd::TAME_DOG,
                    Kind::Cat => add |= 1u64 << gd::TAME_CAT,
                    Kind::Horse => add |= 1u64 << gd::TAME_HORSE,
                    _ => {}
                }
            }
        }
        let new_local = add & !self.goals.bits;
        if new_local != 0 {
            self.goals.bits |= new_local;
            self.goals.queue_toasts(new_local);
        }

        // LAN guests passive checks on host.
        if let Role::Host(h) = &mut self.role {
            let mobs = &self.realm.mobs;
            let rafts = &self.realm.rafts;
            let carts = &self.realm.carts;
            let kindled = self.kindled;
            for c in &mut h.clients {
                let mut gadd = inventory_bits(&c.inv);
                if rafts.rider_seat(c.id).is_some() { gadd |= 1u64 << gd::SAIL_RAFT; }
                if carts.rider_cart(c.id).is_some() { gadd |= 1u64 << gd::RIDE_CART; }
                if c.glide_secs > 0.0 { gadd |= 1u64 << gd::GLIDE_WING; }
                if c.realm == crate::defs::realms::RealmId::CORE { gadd |= 1u64 << gd::ENTER_CINDERDEEP; }
                if c.realm == crate::defs::realms::RealmId::HOLLOW { gadd |= 1u64 << gd::ENTER_HOLLOWHEART; }
                if kindled && c.realm == crate::defs::realms::RealmId::CORE { gadd |= 1u64 << gd::KINDLE_HEARTH; }
                if mobs.mount_of(c.id).is_some() { gadd |= 1u64 << gd::TAME_HORSE; }
                let gowner = mobs::owner_key(&c.name);
                for m in &mobs.list {
                    if m.state.bond.owner == Some(gowner) {
                        match m.state.kind {
                            Kind::Dog => gadd |= 1u64 << gd::TAME_DOG,
                            Kind::Cat => gadd |= 1u64 << gd::TAME_CAT,
                            Kind::Horse => gadd |= 1u64 << gd::TAME_HORSE,
                            _ => {}
                        }
                    }
                }
                let gnew = gadd & !c.goals;
                if gnew != 0 {
                    c.goals |= gnew;
                    c.conn.send(&Msg::Goals { bits: c.goals });
                }
            }
        }
    }

    pub(super) fn encode_goals(&self) -> Vec<u8> {
        let guests: Vec<(&str, u64)> = match &self.role {
            Role::Host(h) => h.clients.iter().map(|c| (c.name.as_str(), c.goals)).collect(),
            _ => Vec::new(),
        };
        encode(self.goals.bits, &self.goals.saved, &guests)
    }

    pub(super) fn load_goals(&mut self) {
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| decode(b));
        match saved {
            Some(Ok(map)) => {
                self.goals.bits = map.get("").copied().unwrap_or(0) & ALL_MASK;
                self.goals.saved = map;
            }
            Some(Err(e)) => eprintln!("Skipped damaged goals: {e}"),
            None => {}
        }
    }

    /// Picture-only goals tree overlay (`X` key). Fits cleanly at 800x600 and 1280x720.
    pub(super) fn draw_goals_screen(&self, hud: &mut Hud) {
        let (w, h) = (hud.w, hud.h);
        let s = crate::text::ui_scale(w, h).min(w / 620.0).min(h / 430.0);
        let tile = 44.0 * s;
        let gap_x = 18.0 * s;
        let gap_y = 18.0 * s;
        let grid_w = COLS as f32 * tile + (COLS - 1) as f32 * gap_x;
        let grid_h = ROWS as f32 * tile + (ROWS - 1) as f32 * gap_y;
        let pad = 22.0 * s;
        let bar_h = 8.0 * s;
        let pw = grid_w + pad * 2.0;
        let ph = grid_h + pad * 2.0 + bar_h + 14.0 * s;
        let x0 = (w - pw) * 0.5;
        let y0 = (h - ph) * 0.5;

        // Backdrop and dark slate frame with subtle gold border.
        hud.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.45]);
        hud.rect(x0 - 2.0 * s, y0 - 2.0 * s, x0 + pw + 2.0 * s, y0 + ph + 2.0 * s, [0.82, 0.66, 0.28, 0.85]);
        hud.rect(x0, y0, x0 + pw, y0 + ph, [0.03, 0.04, 0.07, 0.96]);

        // Top visual progress bar (earned / total goals, zero words).
        let gx = x0 + pad;
        let bar_y = y0 + pad * 0.7;
        let done_count = (self.goals.bits & ALL_MASK).count_ones() as f32;
        let frac = (done_count / GOALS.len() as f32).clamp(0.0, 1.0);
        hud.rect(gx, bar_y, gx + grid_w, bar_y + bar_h, [0.10, 0.12, 0.17, 0.95]);
        if frac > 0.0 {
            hud.rect(gx, bar_y, gx + grid_w * frac, bar_y + bar_h, [0.96, 0.78, 0.26, 0.98]);
        }

        let gy = bar_y + bar_h + 14.0 * s;
        let pos = |row: u8, col: u8| -> (f32, f32) {
            (gx + col as f32 * (tile + gap_x), gy + row as f32 * (tile + gap_y))
        };
        let earned = |id: u8| (self.goals.bits & (1u64 << id)) != 0;

        // Draw tree connector lines behind nodes.
        let line_w = (3.0 * s).max(2.0);
        for goal in &GOALS {
            let Some(pid) = goal.parent else { continue };
            let p = &GOALS[pid as usize];
            let (px, py) = pos(p.row, p.col);
            let (cx, cy) = pos(goal.row, goal.col);
            let (pcx, pcy) = (px + tile * 0.5, py + tile * 0.5);
            let (ccx, ccy) = (cx + tile * 0.5, cy + tile * 0.5);
            let col = if earned(goal.id) && earned(pid) {
                [0.95, 0.78, 0.28, 0.95]
            } else if earned(pid) {
                [0.45, 0.48, 0.56, 0.85]
            } else {
                [0.18, 0.20, 0.26, 0.75]
            };
            if p.row == goal.row {
                let (l, r) = (pcx.min(ccx), pcx.max(ccx));
                hud.rect(l, pcy - line_w * 0.5, r, pcy + line_w * 0.5, col);
            } else {
                // Orthogonal elbow from parent to child branch.
                let mid_y = ccy - (tile + gap_y) * 0.5;
                let (t1, b1) = (pcy.min(mid_y), pcy.max(mid_y));
                hud.rect(pcx - line_w * 0.5, t1, pcx + line_w * 0.5, b1, col);
                let (l, r) = (pcx.min(ccx), pcx.max(ccx));
                hud.rect(l, mid_y - line_w * 0.5, r, mid_y + line_w * 0.5, col);
                let (t2, b2) = (mid_y.min(ccy), mid_y.max(ccy));
                hud.rect(ccx - line_w * 0.5, t2, ccx + line_w * 0.5, b2, col);
            }
        }

        // Draw every goal node icon (lit gold when done, recessed & dimmed when locked).
        let border = (2.5 * s).max(2.0);
        let inset = 6.0 * s;
        for goal in &GOALS {
            let (x, y) = pos(goal.row, goal.col);
            let done = earned(goal.id);
            let frame = if done { [0.98, 0.80, 0.26, 1.0] } else { [0.22, 0.25, 0.32, 0.92] };
            let fill = if done { [0.16, 0.14, 0.08, 0.98] } else { [0.06, 0.07, 0.11, 0.95] };
            hud.rect(x, y, x + tile, y + tile, frame);
            hud.rect(x + border, y + border, x + tile - border, y + tile - border, fill);
            draw_goal_picture(hud, x + inset, y + inset, tile - inset * 2.0, goal);
            hud.hover(x + tile / 2., y + tile / 2., tile / 2., gd::HINTS[goal.id as usize]);
            if !done {
                // Light enough that the material colours of locked goals still show.
                hud.rect(x + border, y + border, x + tile - border, y + tile - border, [0.04, 0.05, 0.08, 0.45]);
            }
        }
    }

    /// Small top-right corner icon toast when a goal is newly earned (no words).
    pub(super) fn draw_goal_toast(&self, hud: &mut Hud) {
        let Some(&id) = self.goals.toasts.front() else { return };
        let Some(goal) = GOALS.get(id as usize) else { return };
        let s = hud.scale;
        let alpha = (self.goals.toast_left / 0.45).min((TOAST_SECS - self.goals.toast_left) / 0.25).clamp(0.0, 1.0);
        let size = 46.0 * s;
        let margin = 16.0 * s;
        let x = hud.w - margin - size;
        let y = margin;
        let b = 3.0 * s;
        let inset = 7.0 * s;
        hud.rect(x, y, x + size, y + size, [0.98, 0.80, 0.28, alpha]);
        hud.rect(x + b, y + b, x + size - b, y + size - b, [0.10, 0.09, 0.06, 0.94 * alpha]);
        draw_goal_picture(hud, x + inset, y + inset, size - inset * 2.0, goal);
    }
}

/// A goal's picture in the square at (x, y) of side `size`, with its
/// action sign over the bottom-right corner.
fn draw_goal_picture(hud: &mut Hud, x: f32, y: f32, size: f32, goal: &gd::GoalDef) {
    Game::draw_item_icon(hud, x, y, size, goal.icon);
    if let Some(sign) = gd::sign(goal.id) {
        super::hud::draw_pixels(hud, x + size * 0.5, y + size * 0.5, size * 0.62, sign.pixels());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What earns each goal: carrying an item, or an event elsewhere in the
    /// game that no carried item stands in for.
    enum Trigger {
        Item(craft::Item),
        Event,
    }

    fn trigger(goal: u8) -> Trigger {
        use Trigger::*;
        match goal {
            gd::FIRST_LOG => Item(craft::LOG),
            gd::FIRST_TOOL => Item(craft::WOOD_PICK),
            gd::STONE_AGE => Item(craft::STONE_PICK),
            gd::FIRST_FURNACE => Item(craft::FURNACE),
            gd::COPPER_BAR => Item(craft::COPPER_BAR),
            gd::IRON_BAR => Item(craft::IRON_BAR),
            gd::IRON_ARMOUR => Item(craft::IRON_CUIRASS),
            gd::GLIMMER_TOOL => Item(craft::GLIMMER_PICK),
            gd::FIRST_CRATE => Item(craft::CRATE),
            gd::FIRST_BED => Item(craft::BED),
            gd::FIRST_CROP => Item(craft::GRAIN),
            gd::COMPOST_BIN => Item(craft::COMPOST),
            gd::HARVEST_HONEY => Item(craft::HONEY),
            gd::FIRST_STEEPER => Item(craft::STEEPER),
            gd::BREW_TONIC => Item(crate::defs::items::tonics::plain(crate::effects::Effect::Mend)),
            gd::FIRST_CHART => Item(craft::CHART),
            gd::DIVING_HELM => Item(craft::DIVING_HELM),
            gd::SIGNAL_WIRE => Item(craft::WIRE),
            gd::FIRST_FUNNEL => Item(craft::FUNNEL),
            gd::FIRST_READER => Item(craft::READER),
            gd::COURT_CROWN => Item(craft::DELVING_BELL),
            gd::KINDLE_HEARTH => Item(craft::HEARTH_EMBER),
            gd::HEARTSTONE_GEAR => Item(craft::HEARTSTONE),
            gd::CRAFT_HEARTKEY => Item(craft::HEARTKEY),
            gd::DEFEAT_KEEPER => Item(craft::KEEPER_TROPHY),
            _ => Event,
        }
    }

    fn bits_of(item: craft::Item) -> u64 {
        let mut inv = Inventory::new();
        inv.add(item, 1);
        inventory_bits(&inv)
    }

    #[test]
    fn every_goal_is_earned_by_its_own_trigger_and_nothing_earlier() {
        let items: Vec<craft::Item> = (1..).map_while(craft::Item::known).collect();
        for goal in &GOALS {
            let bit = 1u64 << goal.id;
            match trigger(goal.id) {
                Trigger::Item(item) => {
                    assert_ne!(bits_of(item) & bit, 0, "goal {} is not earned by {}", goal.id, item.name());
                    // The triggers of the goals before it in its row do not earn it.
                    for earlier in GOALS.iter().filter(|e| e.row == goal.row && e.col < goal.col) {
                        if let Trigger::Item(e) = trigger(earlier.id) {
                            assert_eq!(bits_of(e) & bit, 0, "{} earns goal {} early", e.name(), goal.id);
                        }
                    }
                }
                Trigger::Event => {
                    for &item in &items {
                        assert_eq!(bits_of(item) & bit, 0, "carrying {} earns event goal {}", item.name(), goal.id);
                    }
                }
            }
        }
        // Tool tiers: wood earns no stone goal, and iron earns no glimmer goal.
        let stone = 1u64 << gd::STONE_AGE;
        let glimmer = 1u64 << gd::GLIMMER_TOOL;
        assert_eq!(bits_of(craft::WOOD_PICK) & stone, 0);
        assert_eq!(bits_of(craft::WOOD_SWORD) & stone, 0);
        for iron in [craft::IRON_PICK, craft::IRON_SWORD, craft::COPPER_PICK] {
            assert_eq!(bits_of(iron) & glimmer, 0, "{} earns the glimmer goal", iron.name());
        }
        assert_ne!(bits_of(craft::COPPER_PICK) & stone, 0);
        assert_ne!(bits_of(craft::CORESTONE_PICK) & glimmer, 0);
    }

    #[test]
    fn goals_release_the_pointer_and_show_one_short_action() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.overlay_key(KeyCode::KeyX);
        assert!(g.ungrab);
        let mut hud = Hud::from_buf(Vec::new(), 800., 600.);
        hud.labels = Some(Vec::new());
        g.cursor = (400. - 217.*hud.scale, 300. - 120.*hud.scale);
        g.paint_hud(&mut hud);
        let labels = hud.labels.unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].1, gd::HINTS[0]);
        assert!(gd::HINTS.iter().all(|s| s.split_whitespace().count() <= 4));
        g.overlay_key(KeyCode::Escape);
        assert!(g.regrab);
    }

    #[test]
    fn goals_earn_toast_save_and_sync_to_guests() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        assert_eq!(g.goals.bits, 0);
        g.inv = Inventory::new();
        g.inv.add(craft::WOOD_PICK, 1);
        g.inv.add(craft::FURNACE, 1);
        g.goals.sweep_cd = 0.0;
        g.step_goals(0.05);
        assert_ne!(g.goals.bits & (1u64 << gd::FIRST_TOOL), 0);
        assert_ne!(g.goals.bits & (1u64 << gd::FIRST_FURNACE), 0);
        assert!(!g.goals.toasts.is_empty(), "earning goals queues icon toasts");

        // Save/decode round trip preserves host and guest bitmasks separately.
        g.goals.saved.insert("ada".into(), (1u64 << gd::CATCH_FISH) | (1u64 << gd::WIN_RAID));
        let bytes = g.encode_goals();
        let back = decode(&bytes).unwrap();
        assert_eq!(back[""], g.goals.bits);
        assert_eq!(back["ada"], (1u64 << gd::CATCH_FISH) | (1u64 << gd::WIN_RAID));
        for cut in 0..bytes.len() {
            assert!(decode(&bytes[..cut]).is_err(), "truncated at {cut}");
        }

        // Guest initial sync sets bits silently; subsequent delta queues a toast.
        let mut guest = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        guest.apply_guest_goals(1u64 << gd::FIRST_TOOL, true);
        assert!(guest.goals.toasts.is_empty(), "initial sync does not spam toasts");
        guest.apply_guest_goals((1u64 << gd::FIRST_TOOL) | (1u64 << gd::WIN_RAID), false);
        assert_eq!(guest.goals.toasts.front().copied(), Some(gd::WIN_RAID));

        // Picture-only goals screen draws cleanly with zero text labels at both 1280x720 and 800x600.
        for (w, h) in [(1280.0, 720.0), (800.0, 600.0)] {
            let mut hud = Hud::from_buf(Vec::new(), w, h);
            hud.labels = Some(Vec::new());
            g.draw_goals_screen(&mut hud);
            g.draw_goal_toast(&mut hud);
            assert!(hud.labels.as_ref().unwrap().is_empty(), "goals UI is picture-only");
            assert!(!hud.v.is_empty());
        }
    }
}
