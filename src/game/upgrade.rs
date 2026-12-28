//! Tempering bench (upgrade table): combines a finished best-tier piece with
//! an Embersteel bar to forge the top Embersteel tier while keeping all boons
//! and custom names. Works on solo play and LAN (`InvAction::Upgrade`).
use super::*;
use crate::net::InvAction;
use inv_ui::{count, icon};

pub(super) struct Upgrade {
    pub cell: world::Cell,
    pub picks: [Option<usize>; 2],
}

/// Maps each finished best-tier item to its Embersteel upgrade.
pub fn embersteel_target(item: Item) -> Option<Item> {
    Some(match item {
        craft::HEARTSTONE_PICK => craft::EMBERSTEEL_PICK,
        craft::HEARTSTONE_SWORD => craft::EMBERSTEEL_SWORD,
        craft::HEARTSTONE_MANTLE => craft::EMBERSTEEL_CUIRASS,
        craft::GLIMMER_SHOVEL => craft::EMBERSTEEL_SHOVEL,
        craft::GLIMMER_AXE => craft::EMBERSTEEL_AXE,
        craft::GLIMMER_HOE => craft::EMBERSTEEL_HOE,
        craft::GLIMMER_HELM => craft::EMBERSTEEL_HELM,
        craft::GLIMMER_GREAVES => craft::EMBERSTEEL_GREAVES,
        craft::GLIMMER_BOOTS => craft::EMBERSTEEL_BOOTS,
        _ => return None,
    })
}

/// Compute the upgraded stack when combining gear stack `a` with ingot stack `b`.
/// Preserves the gear's boon (`mark`) and custom `name`, scaling durability proportionally.
pub fn plan(a: craft::Stack, b: craft::Stack) -> Option<craft::Stack> {
    if b.item != craft::EMBERSTEEL_BAR || b.count == 0 {
        return None;
    }
    let next = embersteel_target(a.item)?;
    let old_max = u32::from(a.max_durability()).max(1);
    let new_max = u32::from(next.def().durability);
    let durability = if a.durability >= a.max_durability() {
        new_max as u16
    } else {
        ((u32::from(a.durability) * new_max).div_ceil(old_max)).clamp(1, new_max) as u16
    };
    Some(craft::Stack {
        item: next,
        count: 1,
        durability,
        ..a
    })
}

fn at_bench(w: &World, body: &player::Body, cell: world::Cell) -> bool {
    w.is_cell(cell)
        && w.voxel_at(cell).block() == world::TEMPER_BENCH
        && craft::station_in_reach(w, body.tile, body.y, w.cell_of(cell))
}

/// Upgrade slot `a` with an Embersteel bar from slot `b`.
pub(super) fn work(w: &World, body: &player::Body, inv: &mut Inventory, cell: world::Cell, a: usize, b: usize) -> bool {
    if a == b || !at_bench(w, body, cell) {
        return false;
    }
    let (Some(sa), Some(sb)) = (inv.slot(a), inv.slot(b)) else {
        return false;
    };
    let Some(result) = plan(sa, sb) else {
        return false;
    };
    if inv.take_from_slot(b, 1).is_none() {
        return false;
    }
    inv.set_slot(a, Some(result));
    true
}

const SLOT_Y: f32 = -110.;
const FIRST: f32 = -200.;
const SECOND: f32 = -100.;
const RESULT: f32 = 20.;
const CONFIRM: f32 = 150.;

const GOLD: [f32; 4] = [1., 0.83, 0.38, 1.];
const BLUE: [f32; 4] = [0.39, 0.82, 1., 1.];
const GREEN: [f32; 4] = [0.55, 1., 0.58, 1.];
const BASE: [f32; 4] = [0.10, 0.14, 0.21, 1.];
const EDGE: [f32; 4] = [0.24, 0.31, 0.40, 1.];

fn tick(hud: &mut Hud, x: f32, y: f32, s: f32, color: [f32; 4]) {
    let dot = |hud: &mut Hud, u: f32, v: f32| {
        hud.rect(x + (u - 2.5) * s, y + (v - 2.5) * s, x + (u + 2.5) * s, y + (v + 2.5) * s, color)
    };
    for i in 0..5 {
        dot(hud, -12. + i as f32 * 2., i as f32 * 2.);
    }
    for i in 0..9 {
        dot(hud, -3. + i as f32 * 2., 8. - i as f32 * 2.2);
    }
}

impl Game {
    pub(super) fn open_upgrade(&mut self, at: (u32, i32)) {
        self.open_inventory(inv_ui::InvFocus::Craft);
        let cell = self.realm.world.cell_index(at.0, at.1);
        self.inv_ui.upgrade = Some(Upgrade { cell, picks: [None; 2] });
        self.ungrab = true;
    }

    fn upgrade_picks(&self) -> [Option<usize>; 2] {
        let picks = self.inv_ui.upgrade.as_ref().map_or([None; 2], |u| u.picks);
        picks.map(|p| p.filter(|&i| self.inv.slot(i).is_some()))
    }

    fn upgrade_plan(&self) -> Option<craft::Stack> {
        let [Some(a), Some(b)] = self.upgrade_picks() else { return None };
        plan(self.inv.slot(a)?, self.inv.slot(b)?)
    }

    pub(super) fn upgrade_click(&mut self, x: f32, y: f32) {
        let (w, h) = self.screen;
        let s = text::ui_scale(w, h);
        let (u, v) = ((x - w / 2.) / s, (y - h / 2.) / s);
        let hit = |(a, b): (f32, f32), r: f32| (u - a).abs() < r && (v - b).abs() < r;
        let picks = self.upgrade_picks();
        let ready = self.upgrade_plan().is_some();
        let Some(up) = &mut self.inv_ui.upgrade else { return };
        if let Some(i) = (0..craft::SLOTS).find(|&i| hit(bench::pack(i), 24.)) {
            up.picks = picks;
            if let Some(k) = picks.iter().position(|&p| p == Some(i)) {
                up.picks[k] = None;
            } else if let Some(st) = self.inv.slot(i) {
                let slot_idx = if st.item == craft::EMBERSTEEL_BAR {
                    1
                } else if embersteel_target(st.item).is_some() {
                    0
                } else {
                    usize::from(picks[0].is_some())
                };
                up.picks[slot_idx] = Some(i);
            }
            return;
        }
        for (k, at) in [FIRST, SECOND].into_iter().enumerate() {
            if hit((at, SLOT_Y), 27.) {
                up.picks[k] = None;
                return;
            }
        }
        let (cell, [Some(a), Some(b)]) = (up.cell, picks) else { return };
        if !hit((CONFIRM, SLOT_Y), 27.) || !ready {
            return;
        }
        up.picks = [None; 2];
        if self.role.is_guest() {
            self.send_inv_action(InvAction::Upgrade { cell, a: a as u8, b: b as u8 });
        } else if work(&self.realm.world, &self.player.body, &mut self.inv, cell, a, b) {
            self.audio.play(Sfx::Craft);
        }
    }

    fn upgrade_slot(&self, hud: &mut Hud, at: f32, st: Option<craft::Stack>, edge: [f32; 4]) {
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

    pub(super) fn draw_upgrade(&self, hud: &mut Hud) {
        if self.inv_ui.upgrade.is_none() {
            return;
        }
        let (x, y, s) = (hud.w / 2., hud.h / 2., hud.scale);
        let picks = self.upgrade_picks();
        let result = self.upgrade_plan();
        hud.rect(x - 280. * s, y - 180. * s, x + 280. * s, y + 196. * s, [0.025, 0.04, 0.07, 0.97]);
        for i in 0..craft::SLOTS {
            let (a, b) = bench::pack(i);
            let (u, v) = (x + a * s, y + b * s);
            let edge = if picks[0] == Some(i) { GOLD } else if picks[1] == Some(i) { BLUE } else { BASE };
            hud.rect(u - 24. * s, v - 24. * s, u + 24. * s, v + 24. * s, edge);
            if edge != BASE {
                hud.rect(u - 21. * s, v - 21. * s, u + 21. * s, v + 21. * s, BASE);
            }
            let Some(st) = self.inv.slot(i) else { continue };
            self.gear_icon(hud, u, v - 2. * s, 32. * s, st);
            if st.max_durability() > 0 {
                Self::draw_durability_bar(hud, u - 18. * s, v + 15. * s, 36. * s, 3. * s, st.durability, st.max_durability());
            } else if st.count > 1 {
                count(hud, u + 21. * s, v + 21. * s, st.count, s);
            }
        }
        let [first, second] = picks.map(|p| p.and_then(|i| self.inv.slot(i)));
        self.upgrade_slot(hud, FIRST, first, GOLD);
        self.upgrade_slot(hud, SECOND, second, BLUE);
        if second.is_none() {
            icon(hud, x + SECOND * s, y + (SLOT_Y - 2.) * s, 36. * s, craft::EMBERSTEEL_BAR, true);
        }
        let mid = y + SLOT_Y * s;
        let plus = x + (FIRST + SECOND) / 2. * s;
        hud.rect(plus - 10. * s, mid - 2. * s, plus + 10. * s, mid + 2. * s, EDGE);
        hud.rect(plus - 2. * s, mid - 10. * s, plus + 2. * s, mid + 10. * s, EDGE);
        let arrow = x + (SECOND + RESULT) / 2. * s;
        let lit = if result.is_some() { GOLD } else { EDGE };
        hud.rect(arrow - 14. * s, mid - 3. * s, arrow + 8. * s, mid + 3. * s, lit);
        for i in 0..5 {
            let d = i as f32 * 3. * s;
            hud.rect(arrow + 6. * s - d, mid - d - 2. * s, arrow + 11. * s - d, mid - d + 2. * s, lit);
            hud.rect(arrow + 6. * s - d, mid + d - 2. * s, arrow + 11. * s - d, mid + d + 2. * s, lit);
        }
        self.upgrade_slot(hud, RESULT, result, lit);
        if result.is_some() {
            let c = x + CONFIRM * s;
            hud.hover(c, mid, 27. * s, "Temper");
            hud.rect(c - 27. * s, mid - 27. * s, c + 27. * s, mid + 27. * s, GREEN);
            hud.rect(c - 25. * s, mid - 25. * s, c + 25. * s, mid + 25. * s, [0.16, 0.38, 0.20, 1.]);
            tick(hud, c + 2. * s, mid, s, [1.; 4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::boon::{Boon, Mark};

    #[test]
    fn temper_bench_upgrades_gear_keeping_boons_and_name() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let t = g.realm.world.grid.locate(Vec3::Y);
        g.realm.world.set_edit(t, 51, world::TEMPER_BENCH);
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(g.realm.world.grid.neighbors(t)[0]), 51.01);
        let mut sword = craft::Stack::new(craft::HEARTSTONE_SWORD, 1).unwrap();
        sword.mark = Some(Mark { boon: Boon::Edge, rank: 3 });
        sword.name = craft::mend::item_name("Dawnfang").unwrap();
        g.inv.set_slot(0, Some(sword));
        g.inv.set_slot(1, craft::Stack::new(craft::EMBERSTEEL_BAR, 2));

        g.open_upgrade((t, 51));
        g.screen = (1280., 720.);
        let (ax, ay) = bench::pack(0);
        let (bx, by) = bench::pack(1);
        g.upgrade_click(640. + ax, 360. + ay);
        g.upgrade_click(640. + bx, 360. + by);
        g.upgrade_click(640. + CONFIRM, 360. + SLOT_Y);

        let out = g.inv.slot(0).expect("upgraded sword in slot 0");
        assert_eq!(out.item, craft::EMBERSTEEL_SWORD);
        assert_eq!(out.mark, sword.mark, "boon must survive upgrade");
        assert_eq!(out.name, sword.name, "custom name must survive upgrade");
        assert_eq!(out.durability, craft::EMBERSTEEL_SWORD.def().durability);
        assert_eq!(g.inv.count(craft::EMBERSTEEL_BAR), 1);
    }

    #[test]
    fn embersteel_items_do_not_burn_in_lava() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let t = g.realm.world.grid.locate(Vec3::Y);
        g.realm.world.set_edit(t, 51, world::LAVA);
        let pos = g.realm.world.grid.center(t) * g.realm.world.spec().radius(51.4);
        g.realm.drops.spawn(&g.realm.world, pos, craft::Stack::new(craft::IRON_SWORD, 1).unwrap());
        g.realm.drops.spawn(&g.realm.world, pos, craft::Stack::new(craft::EMBERSTEEL_SWORD, 1).unwrap());
        g.realm.drops.spawn(&g.realm.world, pos, craft::Stack::new(craft::EMBERSTEEL_BAR, 1).unwrap());
        g.realm.drops.spawn(&g.realm.world, pos, craft::Stack::new(craft::CINDERSLAG, 1).unwrap());
        for _ in 0..30 {
            g.update_drops(STEP);
        }
        let items: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert!(!items.contains(&craft::IRON_SWORD), "ordinary gear burns in lava");
        assert!(items.contains(&craft::EMBERSTEEL_SWORD), "Embersteel gear must survive lava");
        assert!(items.contains(&craft::EMBERSTEEL_BAR), "Embersteel bar must survive lava");
        assert!(items.contains(&craft::CINDERSLAG), "Cinderslag scrap must survive lava");
    }

    #[test]
    fn cinderslag_generates_in_deepest_surface_caves_and_cinderdeep_and_smelts() {
        // Smelting recipe check
        let mut cells = craft::EMPTY;
        cells[0] = craft::CINDERSLAG;
        cells[1] = craft::PITCHCOAL;
        let rec = craft::matching(cells, Some(world::FURNACE)).expect("furnace smelts cinderslag");
        assert_eq!(craft::RECIPES[rec].output, (craft::EMBERSTEEL_BAR, 1));

        // Surface deep caves (k <= 21) generate Cinderslag vein on v18.
        let w = World::generate(Grid::new(PlanetSpec::new(40)), 20261225, 2);
        let mut deep_slag = 0usize;
        let mut shallow_slag = 0usize;
        for t in w.tiles() {
            for k in 1..w.spec().layers {
                if w.get(t, k) == world::SLAG_ORE {
                    if k <= 21 { deep_slag += 1; } else { shallow_slag += 1; }
                }
            }
        }
        assert!(deep_slag > 0 && shallow_slag == 0, "surface cinderslag only at k<=21 (got deep={deep_slag}, shallow={shallow_slag})");

        // Cinderdeep generates Cinderslag vein on v18.
        let mut core_w = World::unloaded_in_version(
            crate::defs::realms::RealmId::CORE,
            Grid::new(PlanetSpec::new(40)),
            20261225,
            world::GENERATOR_VERSION,
        );
        world::regiongen::generate_all(&mut core_w, 2);
        let core_slag = core_w.tiles().map(|t| (1..core_w.spec().layers).filter(|&k| core_w.get(t, k) == world::SLAG_ORE).count()).sum::<usize>();
        assert!(core_slag > 0, "Cinderdeep should contain Cinderslag veins");
    }
}
