//! A scripted player that plays the whole tutorial chain with real input
//! in a small scene built round it: a tree, stone and pitchcoal, tall
//! grass, a cow and a sheep. Each step must show on the panel and then be
//! done by the action, or the run fails. The smoke run takes a picture of
//! the panel for every step; a test runs the same script on a flat world.
use super::*;
use crate::defs::tutorial::{self as td, HINTS, STEPS};
use inv_ui::InvFocus;

/// Frames an action may take before the run fails.
const PATIENCE: u32 = 60 * 30;

/// Where the scene's things are.
struct Scene {
    home: u32,
    k: i32,
    east: Vec3,
    north: Vec3,
    tree: u32,
    rocks: [u32; 3],
    coal: u32,
    meadow: u32,
}

type Shot<'a> = &'a mut dyn FnMut(&mut Game, &str);

impl Game {
    /// Play the chain from a fresh record at tile `home`, feet on layer `k`.
    /// `shot` is called with a picture name whenever the panel changes.
    pub(super) fn play_tutorial(&mut self, home: u32, k: i32, shot: Shot) -> Result<(), String> {
        let sc = self.tutorial_scene(home, k);
        self.start_tutorial();
        self.settings.tutorial = true;
        self.settings.hints = true;
        self.tutorial.hint = None;
        self.tutorial.rec.hints = td::ALL_HINTS;
        self.play_first_tools(&sc, shot)?;
        self.play_food(&sc, shot)?;
        self.play_night(&sc, shot)?;
        self.play_outward(&sc, shot)?;
        if self.current_step().is_some() {
            return Err("steps are left after the chain".into());
        }
        Ok(())
    }

    fn tutorial_scene(&mut self, home: u32, k: i32) -> Scene {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.close_craft();
        self.inv = Inventory::new();
        self.hotbar = 0;
        self.creative = false;
        self.message.1 = 0.;
        let dir = self.realm.world.grid.center(home);
        let (east, _) = planet::tangent_frame(dir);
        let north = dir.cross(east);
        // a flat field, walled round so the animals stay in it
        let field: HashSet<u32> = self.realm.world.grid.ring(home, 7).into_iter().collect();
        for t in self.realm.world.grid.ring(home, 8) {
            self.realm.world.set_edit(t, k - 1, world::GRASS);
            for h in k - 4..k - 1 {
                self.realm.world.set_edit(t, h, world::DIRT);
            }
            // clear well above, so no hillside is left hanging over the field
            for h in k..(k + 40).min(self.realm.world.spec().layers - 1) {
                let wall = h < k + 2 && !field.contains(&t);
                self.realm.world.set_edit(t, h, if wall { world::STONE } else { AIR });
            }
        }
        // the tiles two steps away, each used once; everything is east,
        // north or south, so the walk west is clear
        let grid = &self.realm.world.grid;
        let near: HashSet<u32> = grid.ring(home, 1).into_iter().collect();
        let mut free: Vec<u32> = grid.ring(home, 2).into_iter().filter(|t| !near.contains(t)).collect();
        let mut pick = |toward: Vec3| {
            let i = (0..free.len()).max_by(|&a, &b| grid.center(free[a]).dot(toward).total_cmp(&grid.center(free[b]).dot(toward))).unwrap_or(0);
            free.swap_remove(i)
        };
        let tree = pick(east);
        let rocks = [north, -north, (east + north).normalize()].map(&mut pick);
        let coal = pick((east - north).normalize());
        let meadow = self.tiles_toward(home, north, 4);
        for h in k..k + 4 {
            self.realm.world.set_edit(tree, h, world::LOG);
        }
        for &r in &rocks {
            for h in k..k + 3 {
                self.realm.world.set_edit(r, h, world::STONE);
            }
        }
        self.realm.world.set_edit(coal, k, world::COAL_ORE);
        self.realm.world.set_edit(coal, k + 1, world::COAL_ORE);
        for t in self.realm.world.grid.ring(meadow, 1) {
            self.realm.world.set_edit(t, k, world::TALL_GRASS);
        }
        self.player = Player::new(&self.realm.world, dir, k as f32 + 0.01);
        self.time = noon_at(dir);
        self.needs.vitals.food = 100.;
        Scene { home, k, east, north, tree, rocks, coal, meadow }
    }

    /// One frame of play, with `input` for the player's legs.
    fn play_frame(&mut self, input: Option<&Input>) {
        if let Some(i) = input {
            self.move_player(i, STEP, false);
        }
        self.update(STEP);
    }

    /// Wait until the panel shows step `id`, take its picture, and return.
    fn expect_step(&mut self, id: u8, shot: Shot) -> Result<(), String> {
        for _ in 0..PATIENCE {
            if self.tutorial.flash.is_none() && self.tutorial.slide <= 0. && !self.night_guidance()
                && self.current_step().map(|s| s.id) == Some(id)
            {
                shot(self, &format!("tutorial_step_{id:02}"));
                return Ok(());
            }
            self.play_frame(None);
        }
        Err(format!("step {id} ({}) never showed; the panel shows {:?}", STEPS[id as usize].text, self.current_step().map(|s| s.id)))
    }

    /// Play frames until step `id` is done.
    fn until_done(&mut self, id: u8) -> Result<(), String> {
        for _ in 0..PATIENCE {
            if self.tutorial.rec.steps & (1 << id) != 0 {
                return Ok(());
            }
            self.play_frame(None);
        }
        Err(format!("step {id} ({}) was not done", STEPS[id as usize].text))
    }

    /// Walk to the middle of tile `t`, jumping up any step on the way.
    fn walk_to(&mut self, t: u32) -> Result<(), String> {
        self.walk_within(t, 0.45, true)
    }

    /// Walk to within `near` blocks of the middle of tile `t`, jumping
    /// all the way when `jump` is set.
    fn walk_within(&mut self, t: u32, near: f32, jump: bool) -> Result<(), String> {
        let goal = self.realm.world.grid.center(t);
        for _ in 0..PATIENCE {
            let spec = self.realm.world.spec();
            if spec.blocks_between(self.player.up(), goal) < near {
                self.play_frame(None);
                return Ok(());
            }
            let at = goal * spec.radius(self.player.body.y + crate::player::EYE);
            self.look_at(at);
            self.play_frame(Some(&Input { forward: 1., jump, ..Input::none() }));
        }
        let left = self.realm.world.spec().blocks_between(self.player.up(), goal);
        Err(format!("could not walk to tile {t}: {left:.2} blocks left, feet at {:.2}, flying {}", self.player.body.y, self.player.flying))
    }

    /// Hold the left button on cell `c` until it is gone.
    fn dig_out(&mut self, c: Cell) -> Result<(), String> {
        for _ in 0..PATIENCE {
            if self.realm.world.get(c.0, c.1) == AIR {
                self.mouse_left = false;
                for _ in 0..30 {
                    self.play_frame(None);
                }
                return Ok(());
            }
            let at = self.cell_point(c.0, c.1 as f32 + 0.5);
            self.look_at(at);
            self.mouse_left = true;
            self.play_frame(None);
        }
        self.mouse_left = false;
        Err(format!("could not dig {} at {c:?}", self.realm.world.get(c.0, c.1).name()))
    }

    /// Right-click with the item in hotbar slot holding `item` (or an
    /// empty slot for NOTHING) on `target`, the face of `against`.
    fn click_cell(&mut self, item: craft::Item, against: Cell, before: Option<Cell>) -> Result<(), String> {
        self.select(item)?;
        self.target = Some((against, before));
        self.pending_place = true;
        self.place_block();
        Ok(())
    }

    fn select(&mut self, item: craft::Item) -> Result<(), String> {
        let slot = if item == NOTHING {
            if (0..9).all(|i| self.inv.slot(i).is_some()) && let Some(free) = (9..craft::OFF_HAND).find(|&i| self.inv.slot(i).is_none()) {
                self.inv.swap(8, free);
            }
            (0..9).find(|&i| self.inv.slot(i).is_none())
        } else {
            if self.inv.find_in_hotbar(item).is_none() && let Some(from) = (9..craft::OFF_HAND).find(|&i| self.inv.slot(i).is_some_and(|s| s.item == item)) {
                let to = (0..9).find(|&i| self.inv.slot(i).is_none()).unwrap_or(8);
                self.inv.swap(from, to);
            }
            self.inv.find_in_hotbar(item)
        };
        self.hotbar = slot.ok_or_else(|| format!("no hotbar slot for {}", item.name()))?;
        Ok(())
    }

    /// Open the crafting screen, pick the recipe for `item` and press Enter.
    fn craft_on_screen(&mut self, item: craft::Item) -> Result<(), String> {
        let station = self.inv_ui.station.filter(|_| self.craft_open);
        if !self.craft_open {
            self.open_inventory(InvFocus::Craft);
        }
        let id = RECIPES.iter().position(|r| r.output.0 == item && r.station == station && self.inv.can_craft_with(r, |_| true))
            .ok_or_else(|| format!("no recipe for {} that the pack can pay for", item.name()))?;
        self.choose_pattern(id);
        self.inv_key(KeyCode::Enter);
        self.close_craft();
        match self.inv.count(item) {
            0 => Err(format!("crafting {} failed: {}", item.name(), self.message.0)),
            _ => Ok(()),
        }
    }

    /// Walk, punch the tree, craft the wooden then stone tools, dig
    /// pitchcoal and make torches and a furnace, then place it.
    fn play_first_tools(&mut self, sc: &Scene, shot: Shot) -> Result<(), String> {
        self.expect_step(0, shot)?;
        let away = self.tiles_toward(sc.home, -sc.east, 4);
        self.walk_to(away)?;
        self.walk_to(sc.home)?;
        self.until_done(0)?;
        self.expect_step(1, shot)?;
        self.tutorial.idle = tutorial::IDLE_SECS;
        for _ in 0..70 {
            self.play_frame(None);
        }
        if self.tutorial.marker.is_none() {
            return Err("the idle marker did not find the tree".into());
        }
        shot(self, "tutorial_marker");
        for h in (sc.k..sc.k + 4).rev() {
            self.dig_out((sc.tree, h))?;
        }
        self.walk_to(sc.tree)?;
        self.walk_to(sc.home)?;
        self.until_done(1)?;
        for (id, item) in [(2, craft::PLANKS), (3, craft::STICK), (4, craft::WOOD_PICK)] {
            self.expect_step(id, shot)?;
            if id == 3 {
                self.craft_on_screen(craft::PLANKS)?;
                self.craft_on_screen(craft::PLANKS)?;
            }
            self.craft_on_screen(item)?;
            self.until_done(id)?;
        }
        self.craft_on_screen(craft::PLANKS)?;
        self.craft_on_screen(craft::STICK)?;
        self.expect_step(5, shot)?;
        self.select(craft::WOOD_PICK)?;
        for &r in &sc.rocks {
            self.walk_to(sc.home)?;
            for h in (sc.k..sc.k + 3).rev() {
                self.dig_out((r, h))?;
            }
            self.walk_to(r)?;
        }
        self.until_done(5)?;
        self.expect_step(6, shot)?;
        self.craft_on_screen(craft::STONE_PICK)?;
        self.until_done(6)?;
        self.expect_step(7, shot)?;
        self.select(craft::STONE_PICK)?;
        self.walk_to(sc.home)?;
        for h in [sc.k + 1, sc.k] {
            self.dig_out((sc.coal, h))?;
        }
        self.walk_to(sc.coal)?;
        self.until_done(7)?;
        self.expect_step(8, shot)?;
        self.craft_on_screen(craft::PITCH_TORCH)?;
        self.until_done(8)?;
        self.expect_step(9, shot)?;
        self.craft_on_screen(craft::FURNACE)?;
        self.until_done(9)?;
        self.expect_step(10, shot)?;
        self.walk_to(sc.home)?;
        let spot = self.tiles_toward(sc.home, sc.north, 1);
        self.click_cell(craft::FURNACE, (spot, sc.k - 1), Some((spot, sc.k)))?;
        self.until_done(10)
    }

    /// Hunt a cow, cook its meat, eat it when hungry, take wool from a
    /// sheep and craft a bed.
    fn play_food(&mut self, sc: &Scene, shot: Shot) -> Result<(), String> {
        self.expect_step(11, shot)?;
        let field = self.tiles_toward(sc.home, -sc.east, 3);
        let w = &self.realm.world;
        self.realm.mobs.spawn(w, Kind::Cow, w.grid.center(field), sc.k as f32 + 0.01);
        self.select(craft::STONE_PICK)?;
        self.hunt(Kind::Cow)?;
        self.gather(craft::RAW_MEAT)?;
        self.until_done(11)?;
        self.expect_step(12, shot)?;
        self.walk_to(sc.home)?;
        let furnace = self.tiles_toward(sc.home, sc.north, 1);
        self.click_cell(craft::STONE_PICK, (furnace, sc.k), None)?;
        if !self.craft_open || self.inv_ui.station != Some(world::FURNACE) {
            return Err("right-clicking the furnace did not open it".into());
        }
        self.craft_on_screen(craft::ROAST)?;
        self.until_done(12)?;
        // half a day of work makes the player hungry
        self.needs.vitals.food = 70.;
        self.expect_step(13, shot)?;
        self.select(craft::ROAST)?;
        self.mouse_right = true;
        let done = self.until_done(13);
        self.mouse_right = false;
        done?;
        self.expect_step(14, shot)?;
        let mut flock = Vec::new();
        for side in [-1., 0., 1.] {
            let at = self.ahead(3., side * 1.5);
            let i = self.realm.mobs.spawn(&self.realm.world, Kind::Sheep, at, sc.k as f32 + 0.01);
            flock.push(self.realm.mobs.list[i].id);
        }
        for id in flock {
            let wool = |g: &Game| g.inv.count(craft::WOOL) + g.realm.drops.list.iter().filter(|d| d.state.stack.item == craft::WOOL).count() as u32;
            let before = wool(self);
            for _ in 0..10 {
                self.walk_near(id, 1.8)?;
                let i = self.realm.mobs.list.iter().position(|m| m.id == id).ok_or("a sheep is gone")?;
                let at = self.realm.mobs.list[i].body.world_at(self.realm.world.spec(), 0.6);
                self.look_at(at);
                // wool lands in the empty slot, so pick an empty one each time
                self.select(NOTHING)?;
                self.pending_place = true;
                self.play_frame(None);
                if wool(self) > before {
                    break;
                }
            }
            self.gather(craft::WOOL)?;
        }
        self.until_done(14)?;
        self.expect_step(15, shot)?;
        self.craft_on_screen(craft::BED)?;
        self.until_done(15)
    }

    fn nearest_kind(&self, kind: Kind) -> Option<usize> {
        let spec = self.realm.world.spec();
        let up = self.player.up();
        (0..self.realm.mobs.list.len()).filter(|&i| self.realm.mobs.list[i].state.kind == kind && self.realm.mobs.list[i].state.health > 0.)
            .min_by(|&a, &b| {
                let d = |i: usize| spec.blocks_between(self.realm.mobs.list[i].body.dir, up);
                d(a).total_cmp(&d(b))
            })
    }

    /// Walk until the creature with id `id` is within `reach` blocks, or gone.
    fn walk_near(&mut self, id: u32, reach: f32) -> Result<(), String> {
        for _ in 0..PATIENCE {
            let spec = self.realm.world.spec();
            let Some(m) = self.realm.mobs.list.iter().find(|m| m.id == id) else { return Ok(()) };
            if spec.blocks_between(m.body.dir, self.player.up()) < reach {
                return Ok(());
            }
            let at = m.body.dir * spec.radius(self.player.body.y + crate::player::EYE);
            self.look_at(at);
            self.play_frame(Some(&Input { forward: 1., ..Input::none() }));
        }
        Err("could not reach the creature".into())
    }

    /// Chase and hit the nearest creature of `kind` until it is dead.
    fn hunt(&mut self, kind: Kind) -> Result<(), String> {
        for _ in 0..PATIENCE {
            let Some(i) = self.nearest_kind(kind) else {
                self.mouse_left = false;
                return Ok(());
            };
            let id = self.realm.mobs.list[i].id;
            self.walk_near(id, 2.0)?;
            let Some(m) = self.realm.mobs.list.iter().find(|m| m.id == id) else { continue };
            let at = m.body.world_at(self.realm.world.spec(), m.body.height * 0.5);
            self.look_at(at);
            self.mouse_left = true;
            self.play_frame(None);
        }
        self.mouse_left = false;
        Err(format!("could not hunt the {}", kind.def().name))
    }

    /// Walk over the dropped `item` until it is in the pack.
    fn gather(&mut self, item: craft::Item) -> Result<(), String> {
        for _ in 0..PATIENCE {
            let d = self.realm.drops.list.iter().find(|d| d.state.stack.item == item);
            let Some(d) = d else { return Ok(()) };
            let t = d.body.tile;
            self.walk_to(t)?;
            self.play_frame(None);
        }
        Err(format!("could not pick up {}", item.name()))
    }

    /// Place the bed, see the night advice at dusk, dig in and roof over,
    /// then sleep.
    fn play_night(&mut self, sc: &Scene, shot: Shot) -> Result<(), String> {
        self.expect_step(td::SHELTER, shot)?;
        // stand in the middle so the bed does not overlap the player
        self.walk_within(sc.home, 0.12, false)?;
        let side = self.tiles_toward(sc.home, -sc.east, 1);
        let furnace = self.tiles_toward(sc.home, sc.north, 1);
        // a sheep may stand in the way, so try each tile round the player
        // that is clear of the way out of the pit
        let mut bed = None;
        let way_out = self.realm.world.grid.neighbors(side);
        for t in self.realm.world.grid.neighbors(sc.home) {
            if t != side && t != furnace && !way_out.contains(&t) && bed.is_none() {
                self.click_cell(craft::BED, (t, sc.k - 1), Some((t, sc.k)))?;
                bed = self.realm.world.get(t, sc.k).def().bed.then_some(t);
            }
        }
        let bed = bed.ok_or_else(|| format!("the bed was not placed: {}", self.message.0))?;
        self.time = dusk_at(self.player.up());
        self.play_frame(None);
        if !self.night_guidance() {
            return Err("no night advice at dusk".into());
        }
        shot(self, "tutorial_night");
        self.select(craft::STONE_PICK)?;
        // stand in the middle so the player drops into the pit
        self.walk_within(sc.home, 0.12, false)?;
        self.dig_out((sc.home, sc.k - 1))?;
        self.dig_out((sc.home, sc.k - 2))?;
        self.click_cell(craft::DIRT, (side, sc.k - 1), Some((side, sc.k)))?;
        self.click_cell(craft::DIRT, (side, sc.k), Some((sc.home, sc.k)))?;
        if self.realm.world.get(sc.home, sc.k) == AIR {
            return Err(format!("the roof was not placed: {}", self.message.0));
        }
        self.until_done(td::SHELTER)?;
        self.expect_step(td::SLEEP, shot)?;
        self.click_cell(NOTHING, (bed, sc.k), None)?;
        if !self.sleeping {
            return Err(format!("could not sleep: {}", self.message.0));
        }
        self.until_done(td::SLEEP)?;
        for _ in 0..PATIENCE {
            if !self.sleeping {
                break;
            }
            self.play_frame(None);
        }
        if self.sleeping {
            return Err("the player never woke".into());
        }
        // open the roof, dig a step out of the pit and walk out
        let side = self.tiles_toward(sc.home, -sc.east, 1);
        self.select(craft::STONE_PICK)?;
        self.dig_out((sc.home, sc.k))?;
        self.dig_out((side, sc.k))?;
        self.dig_out((side, sc.k - 1))?;
        self.walk_to(self.tiles_toward(side, -sc.east, 1))
    }

    /// The outward chain: the court and the well are reached by their own
    /// smoke runs, so here their goals are given; the crop is really sown.
    fn play_outward(&mut self, sc: &Scene, shot: Shot) -> Result<(), String> {
        self.expect_step(18, shot)?;
        self.earn_goal(crate::defs::goals::COURT_TRADE);
        self.until_done(18)?;
        self.expect_step(19, shot)?;
        self.select(NOTHING)?;
        self.walk_to(sc.meadow)?;
        let mut soil = sc.meadow;
        for t in self.realm.world.grid.ring(sc.meadow, 1) {
            if self.inv.count(craft::SEEDS) > 0 {
                break;
            }
            self.dig_out((t, sc.k))?;
            self.gather(craft::SEEDS)?;
            soil = t;
        }
        if self.inv.count(craft::SEEDS) == 0 {
            return Err("the tall grass gave no seeds".into());
        }
        self.craft_on_screen(craft::WOOD_HOE)?;
        // the grass was cleared from the last tile dug, so it can be tilled
        let k = sc.k;
        self.click_cell(craft::WOOD_HOE, (soil, k - 1), Some((soil, k)))?;
        self.click_cell(craft::SEEDS, (soil, k - 1), Some((soil, k)))?;
        self.until_done(19)?;
        self.expect_step(20, shot)?;
        self.earn_goal(crate::defs::goals::ENTER_CINDERDEEP);
        self.until_done(20)?;
        for h in &HINTS {
            self.tutorial.hint = Some((h.id, tutorial::HINT_SECS));
            shot(self, &format!("tutorial_hint_{:02}", h.id));
        }
        self.tutorial.hint = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scripted_player_finishes_the_tutorial_on_a_flat_world() {
        let mut g = Game::new(World::flat(Grid::new(planet::SIZES[0].spec()), 50), GameOpts { smoke: true });
        g.realm.world.relight();
        let home = g.realm.world.grid.locate(Vec3::X);
        let mut shown = Vec::new();
        let result = g.play_tutorial(home, 51, &mut |_, name| shown.push(name.to_string()));
        assert_eq!(result, Ok(()));
        for s in &STEPS {
            assert!(shown.contains(&format!("tutorial_step_{:02}", s.id)), "step {} had no picture", s.id);
        }
        assert!(shown.contains(&"tutorial_night".to_string()));
    }
}
