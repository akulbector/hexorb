//! The firering cooks food slowly. A right-click with a raw food puts one
//! on it, up to four. Each cooks for `COOK_TIME` cooking ticks (30
//! seconds; the furnace cooks at once) and then jumps off the fire as the
//! cooked food. A right-click with an empty hand puts the fire out, and a
//! cinder lights it again; food on a cold firering waits. A lit firering
//! gives light and smoke. Its smoke calms the bees of a hive above it
//! (`bees`), and rises `SIGNAL_RISE` cells from a firering on a sheaf
//! bale, so it can be seen from far away.
//!
//! The food on a firering is in the realm's storage, like a frame's item,
//! so it is saved and spills when the block breaks; how long each food
//! has cooked is in `Storage::cooked`. On a LAN the host cooks. A guest
//! asks with the use request and learns what lies on the fire from
//! `Msg::StoreContents`, as for a frame.
use super::*;
use crate::craft::Stack;
use crate::defs::blocks::FIRE_SLOTS;
use crate::particles::ParticleKind;

/// Simulation steps in one cooking tick.
pub(super) const COOK_TICK: u64 = 6;
/// Cooking ticks a food needs on the fire.
pub(super) const COOK_TIME: u16 = 300;
/// How far a player may be from a firering to use it, in blocks.
const USE_REACH: f32 = 7.0;
/// Cells the smoke of a firering on a sheaf bale rises.
pub(super) const SIGNAL_RISE: i32 = 24;
/// Firerings this many blocks away or nearer smoke for the player.
const SMOKE_SEEN: f32 = 160.0;

/// What `item` becomes when it cooks, if it is a food the furnace cooks.
pub(super) fn cooked(item: Item) -> Option<Item> {
    if item.def().nutrition == 0 {
        return None;
    }
    craft::RECIPES.iter()
        .find(|r| r.station == Some(world::FURNACE) && r.cells[0] == item && r.output.0.def().nutrition > 0)
        .map(|r| r.output.0)
}

/// How many cells the smoke of the fire at `(t, k)` rises.
pub(super) fn smoke_rise(w: &World, (t, k): Cell) -> i32 {
    if w.get(t, k) == world::FIRERING && w.get(t, k - 1) == world::SHEAF_BALE { SIGNAL_RISE } else { bees::SMOKE_RISE }
}

impl realm::Realm {
    /// Use hotbar `slot` of `inv` on the firering at `at` for a player at
    /// `body`: put out a lit fire with an empty hand, or put one raw food
    /// on it. False if nothing happened.
    pub(super) fn use_firering(&mut self, creative: bool, inv: &mut Inventory, slot: usize, body: &player::Body, at: Cell) -> bool {
        let v = self.world.voxel(at.0, at.1);
        if slot >= craft::HOTBAR_SLOTS || !v.block().def().cooks || !storage::in_reach(&self.world, body, at, USE_REACH) {
            return false;
        }
        let held = inv.hotbar_item(slot);
        if held == NOTHING {
            return v.block() == world::FIRERING && self.world.set_edit(at.0, at.1, world::FIRERING_COLD);
        }
        if cooked(held).is_none() {
            return false;
        }
        let slots = self.storage.slots_at(at, FIRE_SLOTS as usize);
        let Some(free) = slots.iter().position(Option::is_none) else { return false };
        if !creative && inv.take_from_slot(slot, 1).is_none() {
            return false;
        }
        self.storage.ensure(at, FIRE_SLOTS as usize).slots[free] = Stack::new(held, 1);
        self.storage.cooked.entry(at).or_default()[free] = 0;
        self.shown_changed(at);
        true
    }

    /// One cooking tick of every lit firering in loaded regions: the food
    /// on it cooks a little, and cooked food jumps off.
    pub(super) fn step_firerings(&mut self) {
        let fires: Vec<Cell> = self.storage.boxes.keys()
            .filter_map(|k| match *k { crate::net::StoreKey::Block(at) => Some(at), _ => None })
            .filter(|&(t, k)| self.world.grid.is_tile(t) && self.world.is_loaded(t) && self.world.get(t, k) == world::FIRERING)
            .collect();
        self.storage.cooked.retain(|at, _| self.storage.boxes.contains_key(&(*at).into()));
        for at in fires {
            let mut slots = self.storage.slots_at(at, FIRE_SLOTS as usize);
            let times = self.storage.cooked.entry(at).or_default();
            let mut done = Vec::new();
            for (i, s) in slots.iter_mut().enumerate() {
                let Some(food) = s.map(|s| s.item).and_then(cooked) else { continue };
                times[i] += 1;
                if times[i] >= COOK_TIME {
                    times[i] = 0;
                    *s = None;
                    done.push(food);
                }
            }
            if done.is_empty() {
                continue;
            }
            self.storage.ensure(at, FIRE_SLOTS as usize).slots = slots;
            self.storage.prune(at);
            let pos = self.world.grid.center(at.0) * self.world.spec().radius(at.1 as f32 + 0.9);
            for food in done {
                if let Some(stack) = Stack::new(food, 1) {
                    self.drops.spawn(&self.world, pos, stack);
                }
            }
            self.shown_changed(at);
        }
    }
}

impl Game {
    /// The right button on a firering. True if the click went to it.
    pub(super) fn use_firering(&mut self) -> bool {
        let Some((at, _)) = self.target else { return false };
        let v = self.realm.world.voxel(at.0, at.1);
        let held = self.held();
        let wanted = v.block().def().cooks && ((held == NOTHING && v.block() == world::FIRERING) || cooked(held).is_some());
        if !wanted {
            return false;
        }
        if self.role.is_guest() {
            let cell = self.realm.world.cell_index(at.0, at.1);
            self.send_inv_action(crate::net::InvAction::Use { slot: self.hotbar as u8, cell });
        } else if self.realm.use_firering(self.creative, &mut self.inv, self.hotbar, &self.player.body, at) {
            self.audio.play(Sfx::Place);
            self.shown.stale();
        }
        true
    }

    /// Smoke rising from the lit firerings near the player.
    pub(super) fn fire_smoke(&mut self) {
        if !self.sim_steps.is_multiple_of(8) {
            return;
        }
        let w = &self.realm.world;
        let me = self.player.body.dir;
        for &(t, k) in &w.firerings {
            if !w.grid.is_tile(t) || !w.is_loaded(t) || w.get(t, k) != world::FIRERING || w.spec().blocks_between(w.grid.center(t), me) > SMOKE_SEEN {
                continue;
            }
            let kind = if smoke_rise(w, (t, k)) >= SIGNAL_RISE { ParticleKind::SignalSmoke } else { ParticleKind::CampSmoke };
            let pos = w.grid.center(t) * w.spec().radius(k as f32 + 0.6);
            self.particles.emit(kind, pos, None, self.settings.particles, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g
    }

    /// A lit firering beside the player, aimed at.
    fn fire(g: &mut Game) -> Cell {
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[1];
        g.realm.world.set_edit(t, 51, world::FIRERING);
        g.target = Some(((t, 51), None));
        (t, 51)
    }

    #[test]
    fn raw_food_is_what_the_furnace_cooks() {
        assert_eq!(cooked(craft::RAW_MEAT), Some(craft::ROAST));
        assert_eq!(cooked(craft::FIN), Some(craft::SEARED_FISH));
        assert_eq!((cooked(craft::ROAST), cooked(craft::STONE), cooked(craft::RAW_IRON)), (None, None, None));
    }

    #[test]
    fn a_firering_cooks_four_foods_slowly_and_they_jump_off() {
        let mut g = game();
        let at = fire(&mut g);
        g.inv.add(craft::RAW_MEAT, 3);
        g.inv.add(craft::FIN, 2);
        g.inv.add(craft::STONE, 1);
        g.hotbar = 2;
        assert!(!g.use_firering(), "stone does not go on the fire");
        g.hotbar = 0;
        for _ in 0..3 {
            assert!(g.use_firering());
        }
        g.hotbar = 1;
        assert!(g.use_firering() && g.use_firering());
        assert_eq!(g.inv.count(craft::FIN), 1, "the fifth food does not fit");
        assert_eq!(g.realm.storage.slots_at(at, 4).iter().flatten().count(), 4);
        let ticks = |g: &mut Game, n: u16| {
            for _ in 0..n {
                g.realm.step_firerings();
            }
        };
        ticks(&mut g, COOK_TIME - 1);
        assert!(g.realm.drops.list.is_empty(), "nothing is done before its time");
        ticks(&mut g, 1);
        let mut made: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        made.sort();
        let mut want = vec![craft::ROAST, craft::ROAST, craft::ROAST, craft::SEARED_FISH];
        want.sort();
        assert_eq!(made, want, "all four come off cooked");
        assert!(g.realm.storage.slots_at(at, 4).iter().all(Option::is_none));
        assert!(f32::from(COOK_TIME) * COOK_TICK as f32 * STEP > 20.0, "cooking takes much longer than the furnace");
    }

    #[test]
    fn a_cold_firering_does_not_cook_and_an_empty_hand_puts_it_out() {
        let mut g = game();
        let at = fire(&mut g);
        g.inv.add(craft::RAW_MEAT, 1);
        g.hotbar = 0;
        assert!(g.use_firering());
        g.hotbar = 1;
        assert!(g.use_firering(), "an empty hand puts it out");
        assert_eq!(g.realm.world.get(at.0, at.1), world::FIRERING_COLD);
        for _ in 0..COOK_TIME * 2 {
            g.realm.step_firerings();
        }
        assert!(g.realm.drops.list.is_empty(), "food waits on a cold fire");
        // a cinder lights it again
        g.inv.add(craft::CINDER, 1);
        g.hotbar = g.inv.find_in_hotbar(craft::CINDER).unwrap();
        assert!(g.use_field());
        assert_eq!(g.realm.world.get(at.0, at.1), world::FIRERING);
    }

    #[test]
    fn food_on_a_firering_and_its_cooking_time_survive_save_and_load() {
        let dir = std::env::temp_dir().join(format!("hexorb-firering-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Fire", 40, g.world_seed), old_file: None });
        let at = fire(&mut g);
        g.inv.add(craft::ROOT, 1);
        assert!(g.use_firering());
        for _ in 0..100 {
            g.realm.step_firerings();
        }
        g.write_place().unwrap();
        let mut back = game();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(back.realm.storage.slots_at(at, 4)[0], Stack::new(craft::ROOT, 1));
        assert_eq!(back.realm.storage.cooked.get(&at).map(|t| t[0]), Some(100));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sheaf_bale_under_a_firering_sends_its_smoke_much_higher() {
        let mut g = game();
        let at = fire(&mut g);
        assert_eq!(smoke_rise(&g.realm.world, at), bees::SMOKE_RISE);
        g.realm.world.set_edit(at.0, at.1 - 1, world::SHEAF_BALE);
        assert_eq!(smoke_rise(&g.realm.world, at), SIGNAL_RISE);
        const { assert!(SIGNAL_RISE >= 6 * bees::SMOKE_RISE) };
        g.sim_steps = 0;
        g.particles.clear();
        g.fire_smoke();
        assert!(g.particles.len() > 0, "the fire smokes");
        let spec = ParticleKind::SignalSmoke.spec();
        let low = ParticleKind::CampSmoke.spec();
        let height = |s: &crate::particles::ParticleSpec| s.speed.1 * s.lifetime.1;
        assert!(height(spec) > 3.0 * height(low), "signal smoke rises far higher");
    }
}
