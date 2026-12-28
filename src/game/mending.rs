//! The mending bench screen. Like the Facet bench, its two input slots
//! point into the pack, so closing it never leaves an item behind. The
//! host does the work for guests (`InvAction::Mend` and `NameItem`).
use super::*;
use craft::mend::{self, Plan, Work};
use crate::net::InvAction;
use experience::LEVEL;
use inv_ui::{count, icon};

pub(super) struct Mending {
    pub cell: world::Cell,
    /// the pack slots of the gear to change and of the second stack
    pub picks: [Option<usize>; 2],
    /// the name being typed, while the name field is open
    pub typing: Option<String>,
}

fn at_bench(w: &World, body: &player::Body, cell: world::Cell) -> bool {
    w.is_cell(cell) && w.voxel_at(cell).block() == world::MENDING_BENCH
        && craft::station_in_reach(w, body.tile, body.y, w.cell_of(cell))
}

/// Works slot `a` with slot `b`, spending experience for a moved boon.
pub(super) fn work(w: &World, body: &player::Body, inv: &mut Inventory, v: &mut world::Vitals,
                   cell: world::Cell, a: usize, b: usize) -> bool {
    if !at_bench(w, body, cell) { return false; }
    let Some(plan) = inv.bench_plan(a, b) else { return false };
    let cost = plan.levels * LEVEL;
    if v.xp < cost { return false; }
    v.xp -= cost;
    inv.apply_plan(a, b, &plan);
    true
}

pub(super) fn rename(w: &World, body: &player::Body, inv: &mut Inventory, cell: world::Cell,
                     slot: usize, name: mend::ItemName) -> bool {
    at_bench(w, body, cell) && inv.name_slot(slot, name)
}

const SLOT_Y: f32 = -110.;
/// x of the gear slot, the second slot, the result, the cost and the confirm button
const FIRST: f32 = -220.;
const SECOND: f32 = -120.;
const RESULT: f32 = -20.;
const COST: f32 = 60.;
const CONFIRM: f32 = 150.;
const FIELD: (f32, f32, f32, f32) = (-250., -200., 110., -166.);

const GOLD: [f32; 4] = [1., 0.83, 0.38, 1.];
const BLUE: [f32; 4] = [0.39, 0.82, 1., 1.];
const GREEN: [f32; 4] = [0.55, 1., 0.58, 1.];
const RED: [f32; 4] = [1., 0.48, 0.38, 1.];
const BASE: [f32; 4] = [0.10, 0.14, 0.21, 1.];
const EDGE: [f32; 4] = [0.24, 0.31, 0.40, 1.];

/// A green experience mote.
fn orb(hud: &mut Hud, x: f32, y: f32, r: f32) {
    hud.hex(x, y, r, [0.20, 0.55, 0.24, 1.]);
    hud.hex(x, y, r * 0.65, GREEN);
}

/// A tick drawn from squares, for the confirm button.
fn tick(hud: &mut Hud, x: f32, y: f32, s: f32, color: [f32; 4]) {
    let dot = |hud: &mut Hud, u: f32, v: f32| hud.rect(x + (u - 2.5) * s, y + (v - 2.5) * s, x + (u + 2.5) * s, y + (v + 2.5) * s, color);
    for i in 0..5 { dot(hud, -12. + i as f32 * 2., i as f32 * 2.); }
    for i in 0..9 { dot(hud, -3. + i as f32 * 2., 8. - i as f32 * 2.2); }
}

impl Game {
    pub(super) fn open_mending(&mut self, at: (u32, i32)) {
        self.open_inventory(inv_ui::InvFocus::Craft);
        let cell = self.realm.world.cell_index(at.0, at.1);
        self.inv_ui.mending = Some(Mending { cell, picks: [None; 2], typing: None });
        self.ungrab = true;
    }

    /// The picked slots that still hold something.
    fn mending_picks(&self) -> [Option<usize>; 2] {
        let picks = self.inv_ui.mending.as_ref().map_or([None; 2], |m| m.picks);
        picks.map(|p| p.filter(|&i| self.inv.slot(i).is_some()))
    }

    fn mending_plan(&self) -> Option<Plan> {
        let [Some(a), Some(b)] = self.mending_picks() else { return None };
        self.inv.bench_plan(a, b)
    }

    /// True while the name field takes the keyboard.
    pub(in crate::game) fn typing_item_name(&self) -> bool {
        self.inv_ui.mending.as_ref().is_some_and(|m| m.typing.is_some())
    }

    pub(in crate::game) fn mending_key(&mut self, key: KeyCode, text: &str) {
        let first = self.mending_picks()[0];
        let Some(m) = &mut self.inv_ui.mending else { return };
        let Some(line) = &mut m.typing else { return };
        match key {
            KeyCode::Escape => m.typing = None,
            KeyCode::Backspace => { line.pop(); }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let (cell, name) = (m.cell, mend::item_name(line));
                m.typing = None;
                if let (Some(slot), Some(name)) = (first, name) {
                    if self.role.is_guest() {
                        self.send_inv_action(InvAction::NameItem { cell, slot: slot as u8, name });
                    } else if rename(&self.realm.world, &self.player.body, &mut self.inv, cell, slot, name) {
                        self.audio.play(Sfx::Place);
                    }
                }
            }
            _ => for c in text.chars() {
                if line.len() < mend::ITEM_NAME_MAX && (' '..='~').contains(&c) { line.push(c); }
            },
        }
    }

    pub(super) fn mending_click(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        let s = text::ui_scale(w, h);
        let (u, v) = ((x - w / 2.) / s, (y - h / 2.) / s);
        let hit = |(a, b): (f32, f32), r: f32| (u - a).abs() < r && (v - b).abs() < r;
        let picks = self.mending_picks();
        let plan = self.mending_plan();
        let ready = plan.is_some_and(|p| self.needs.vitals.xp >= p.levels * LEVEL);
        let first_named = picks[0].and_then(|i| self.inv.slot(i)).filter(|st| mend::nameable(st.item));
        let Some(m) = &mut self.inv_ui.mending else { return };
        m.typing = None;
        let (l, t, r, b) = FIELD;
        if (l..r).contains(&u) && (t..b).contains(&v) {
            m.typing = first_named.map(|st| st.name.as_str().to_owned());
            return;
        }
        if let Some(i) = (0..craft::SLOTS).find(|&i| hit(bench::pack(i), 24.)) {
            m.picks = picks;
            if let Some(k) = picks.iter().position(|&p| p == Some(i)) {
                m.picks[k] = None;
            } else if self.inv.slot(i).is_some() {
                m.picks[usize::from(picks[0].is_some())] = Some(i);
            }
            return;
        }
        for (k, at) in [FIRST, SECOND].into_iter().enumerate() {
            if hit((at, SLOT_Y), 27.) { m.picks[k] = None; return; }
        }
        let (cell, [Some(a), Some(b)]) = (m.cell, picks) else { return };
        if !hit((CONFIRM, SLOT_Y), 27.) || !ready { return; }
        m.picks[1] = None;
        if self.role.is_guest() {
            self.send_inv_action(InvAction::Mend { cell, a: a as u8, b: b as u8 });
        } else if work(&self.realm.world, &self.player.body, &mut self.inv, &mut self.needs.vitals, cell, a, b) {
            self.audio.play(Sfx::Craft);
        }
    }

    fn mending_slot(&self, hud: &mut Hud, at: f32, st: Option<craft::Stack>, edge: [f32; 4]) {
        let (x, y, s) = (hud.w / 2. + at * hud.scale, hud.h / 2. + SLOT_Y * hud.scale, hud.scale);
        hud.rect(x - 27. * s, y - 27. * s, x + 27. * s, y + 27. * s, edge);
        hud.rect(x - 25. * s, y - 25. * s, x + 25. * s, y + 25. * s, BASE);
        let Some(st) = st else { return };
        self.gear_icon(hud, x, y - 2. * s, 36. * s, st);
        if st.max_durability() > 0 {
            Self::draw_durability_bar(hud, x - 20. * s, y + 18. * s, 40. * s, 3. * s, st.durability, st.max_durability());
        } else {
            count(hud, x + 23. * s, y + 23. * s, st.count, s);
        }
    }

    pub(super) fn draw_mending(&self, hud: &mut Hud) {
        let Some(m) = &self.inv_ui.mending else { return };
        let (x, y, s) = (hud.w / 2., hud.h / 2., hud.scale);
        let picks = self.mending_picks();
        let plan = self.mending_plan();
        let xp = self.needs.vitals.xp;
        hud.rect(x - 280. * s, y - 220. * s, x + 280. * s, y + 196. * s, [0.025, 0.04, 0.07, 0.97]);
        let (l, t, r, b) = FIELD;
        hud.rect(x + l * s, y + t * s, x + r * s, y + b * s, if m.typing.is_some() { BLUE } else { EDGE });
        hud.rect(x + (l + 2.) * s, y + (t + 2.) * s, x + (r - 2.) * s, y + (b - 2.) * s, BASE);
        icon(hud, x + (l + 18.) * s, y + (t + b) / 2. * s, 24. * s, craft::NAME_TAG, picks[0].is_none());
        let shown = match &m.typing {
            Some(line) => format!("{line}_"),
            None => picks[0].and_then(|i| self.inv.slot(i)).map_or(String::new(), |st| st.name.as_str().to_owned()),
        };
        hud.text(x + (l + 36.) * s, y + (t + 10.) * s, &shown, 2. * s, [1.; 4]);
        orb(hud, x + 170. * s, y - 183. * s, 10. * s);
        hud.text(x + 186. * s, y - 190. * s, &(xp / LEVEL).to_string(), 2. * s, GREEN);
        for i in 0..craft::SLOTS {
            let (a, b) = bench::pack(i);
            let (u, v) = (x + a * s, y + b * s);
            let edge = if picks[0] == Some(i) { GOLD } else if picks[1] == Some(i) { BLUE } else { BASE };
            hud.rect(u - 24. * s, v - 24. * s, u + 24. * s, v + 24. * s, edge);
            if edge != BASE { hud.rect(u - 21. * s, v - 21. * s, u + 21. * s, v + 21. * s, BASE); }
            let Some(st) = self.inv.slot(i) else { continue };
            self.gear_icon(hud, u, v - 2. * s, 32. * s, st);
            if st.max_durability() > 0 {
                Self::draw_durability_bar(hud, u - 18. * s, v + 15. * s, 36. * s, 3. * s, st.durability, st.max_durability());
            }
        }
        let [first, second] = picks.map(|p| p.and_then(|i| self.inv.slot(i)));
        self.mending_slot(hud, FIRST, first, GOLD);
        self.mending_slot(hud, SECOND, second, BLUE);
        if let (Some(st), None) = (first, second) && let Some(item) = mend::material(st.item) {
            icon(hud, x + SECOND * s, y + (SLOT_Y - 2.) * s, 36. * s, item, true);
        }
        let mid = y + SLOT_Y * s;
        let plus = x + (FIRST + SECOND) / 2. * s;
        hud.rect(plus - 10. * s, mid - 2. * s, plus + 10. * s, mid + 2. * s, EDGE);
        hud.rect(plus - 2. * s, mid - 10. * s, plus + 2. * s, mid + 10. * s, EDGE);
        let arrow = x + (SECOND + RESULT) / 2. * s;
        let lit = if plan.is_some() { GOLD } else { EDGE };
        hud.rect(arrow - 14. * s, mid - 3. * s, arrow + 8. * s, mid + 3. * s, lit);
        for i in 0..5 {
            let d = i as f32 * 3. * s;
            hud.rect(arrow + 6. * s - d, mid - d - 2. * s, arrow + 11. * s - d, mid - d + 2. * s, lit);
            hud.rect(arrow + 6. * s - d, mid + d - 2. * s, arrow + 11. * s - d, mid + d + 2. * s, lit);
        }
        self.mending_slot(hud, RESULT, plan.map(|p| p.result), if plan.is_some() { GOLD } else { EDGE });
        let Some(plan) = plan else { return };
        let affordable = xp >= plan.levels * LEVEL;
        let cost = x + COST * s;
        match plan.work {
            Work::Patch => if let Some(st) = second {
                icon(hud, cost, mid, 32. * s, st.item, false);
                count(hud, cost + 24. * s, mid + 22. * s, plan.used, s);
            },
            Work::Move => {
                orb(hud, cost - 8. * s, mid, 11. * s);
                let n = plan.levels.to_string();
                hud.text(cost + 8. * s, mid - 7. * s, &n, 2. * s, if affordable { GREEN } else { RED });
            }
            Work::Join => {}
        }
        let c = x + CONFIRM * s;
        let (fill, mark) = if affordable { ([0.16, 0.38, 0.20, 1.], [1.; 4]) } else { (BASE, EDGE) };
        hud.hover(c, mid, 27. * s, "Mend");
        hud.hover(x + (l+r)*s/2., y + (t+b)*s/2., 17.*s, "Rename");
        hud.rect(c - 27. * s, mid - 27. * s, c + 27. * s, mid + 27. * s, if affordable { GREEN } else { EDGE });
        hud.rect(c - 25. * s, mid - 25. * s, c + 25. * s, mid + 25. * s, fill);
        tick(hud, c + 2. * s, mid, s, mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::boon::{Boon, Mark};

    fn bench_game() -> (Game, world::Cell) {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        let t = g.realm.world.grid.locate(Vec3::Y);
        g.realm.world.set_edit(t, 51, world::MENDING_BENCH);
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(t), 52.);
        g.inv = Inventory::new();
        let cell = g.realm.world.cell_index(t, 51);
        (g, cell)
    }

    #[test]
    fn a_boon_move_costs_levels_and_needs_the_bench() {
        let (mut g, cell) = bench_game();
        let mut sword = craft::Stack::new(craft::IRON_SWORD, 1).unwrap();
        sword.mark = Some(Mark { boon: Boon::Edge, rank: 1 });
        g.inv.add(craft::GLIMMER_SWORD, 1);
        g.inv.add_stack(sword);
        g.inv.add(craft::IRON_PICK, 1);
        let mut v = world::Vitals { xp: LEVEL + 5, ..Default::default() };
        let (w, body, inv) = (&g.realm.world, &g.player.body, &mut g.inv);
        assert!(!work(w, body, inv, &mut v, cell, 0, 1), "two levels are needed");
        assert!(!work(w, body, inv, &mut v, cell, 2, 1), "a pick cannot carry Edge");
        v.xp = 2 * LEVEL + 5;
        assert!(!work(w, body, inv, &mut v, cell + 1, 0, 1), "no bench there");
        assert!(work(w, body, inv, &mut v, cell, 0, 1));
        assert_eq!(v.xp, 5);
        assert_eq!((g.inv.slot(0).unwrap().mark, g.inv.slot(1).unwrap().mark), (sword.mark, None));
    }

    #[test]
    fn clicks_pick_slots_and_confirm_repairs_with_material() {
        let (mut g, cell) = bench_game();
        g.screen = (1280., 720.);
        g.inv.add_stack(craft::Stack::with_durability(craft::WOOD_PICK, 1, 3).unwrap());
        g.inv.add(craft::PLANKS, 5);
        g.open_mending(g.realm.world.cell_of(cell));
        let click = |g: &mut Game, (a, b): (f32, f32)| g.mending_click(640. + a, 360. + b);
        click(&mut g, bench::pack(0));
        click(&mut g, bench::pack(1));
        assert_eq!(g.mending_picks(), [Some(0), Some(1)]);
        assert_eq!(g.mending_plan().unwrap().work, Work::Patch);
        click(&mut g, (CONFIRM, SLOT_Y));
        assert_eq!(g.inv.slot(0).unwrap().durability, craft::WOOD_PICK.def().durability);
        assert!(g.inv.count(craft::PLANKS) < 5);
        click(&mut g, (0., -183.));
        assert!(g.typing_item_name());
        g.mending_key(KeyCode::KeyA, "Splinter and more letters");
        g.mending_key(KeyCode::Enter, "");
        assert_eq!(g.inv.slot(0).unwrap().name.as_str(), &"Splinter and more letters"[..mend::ITEM_NAME_MAX]);
    }

    #[test]
    fn a_name_shows_on_hover_in_the_pack_and_never_during_play() {
        let (mut g, _) = bench_game();
        let mut pick = craft::Stack::new(craft::IRON_PICK, 1).unwrap();
        pick.name = mend::item_name("Old Faithful").unwrap();
        g.inv.add_stack(pick);
        let labels = |g: &Game| {
            let mut hud = Hud::from_buf(Vec::new(), 1280., 720.);
            hud.labels = Some(Vec::new());
            g.paint_hud(&mut hud);
            hud.labels.unwrap().into_iter().map(|(_, s)| s).collect::<Vec<_>>()
        };
        assert!(!labels(&g).iter().any(|s| s.contains("Old Faithful")));
        g.open_inventory(inv_ui::InvFocus::Slots);
        g.inv_ui.slot_cursor = 0;
        assert!(labels(&g).iter().any(|s| s == "Old Faithful"));
    }

    #[test]
    fn the_screen_draws_only_numbers_and_the_name_inside_the_window() {
        let (mut g, cell) = bench_game();
        let mut pick = craft::Stack::with_durability(craft::IRON_PICK, 1, 9).unwrap();
        pick.name = mend::item_name("Old Faithful").unwrap();
        g.inv.add_stack(pick);
        let mut other = craft::Stack::with_durability(craft::GLIMMER_PICK, 1, 9).unwrap();
        other.mark = Some(Mark { boon: Boon::Vein, rank: 3 });
        g.inv.add_stack(other);
        g.inv.add(craft::IRON_BAR, 30);
        g.needs.vitals.xp = 40 * LEVEL;
        g.open_mending(g.realm.world.cell_of(cell));
        for picks in [[Some(0), Some(2)], [Some(0), Some(1)], [Some(1), None]] {
            for typing in [None, Some("x".repeat(mend::ITEM_NAME_MAX))] {
                let m = g.inv_ui.mending.as_mut().unwrap();
                (m.picks, m.typing) = (picks, typing);
                for (w, h) in [(800., 600.), (1280., 720.)] {
                    let mut hud = Hud::from_buf(Vec::new(), w, h);
                    hud.labels = Some(Vec::new());
                    g.paint_hud(&mut hud);
                    assert!(hud.v.iter().all(|v| v.pos[0].abs() <= 1. && v.pos[1].abs() <= 1.), "drawn past the window edge");
                    for ([l, t, r, b], text) in hud.labels.as_ref().unwrap() {
                        assert!(*l >= 6. && *t >= 6. && *r <= w - 6. && *b <= h - 6., "{text} near the edge");
                        let name = text.trim_end_matches('_');
                        assert!(text.bytes().all(|c| c.is_ascii_digit()) || name == "Old Faithful" || name.bytes().all(|c| c == b'x'), "words on the bench: {text}");
                    }
                }
            }
        }
    }
}
