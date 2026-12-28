//! Hives. Every few seconds the host looks for hives near each player and
//! lets a bee out of each one by day in fair weather, up to `BEES_OUT` at
//! a time (`mobs::bee` flies them). A bee that comes back with pollen adds
//! honey to its hive, which is kept in the hive block's state. A player
//! empties a full hive with the right button. Smoke from a held smoke pot
//! or a fire just below keeps its bees calm; without it they and a few
//! more that rush out get angry and sting.
use super::*;
use crate::defs::creatures::{HIVES, HONEY_FULL};

/// Seconds between looks for hives.
const LOOK_EVERY: f32 = 2.0;
/// Hives this many tile steps from a player let bees out.
const NEAR: usize = 8;
/// Layers below and above a player's feet that are searched for hives.
const BELOW: i32 = 8;
const ABOVE: i32 = 12;
/// Most bees of one hive out at once.
pub(super) const BEES_OUT: usize = 3;
/// Bees stay in when the weather is wetter than this.
const FOUL: f32 = 0.35;
/// What a full hive gives.
const TAKE: [(Item, u32); 2] = [(craft::HONEY, 2), (craft::HONEYCOMB, 1)];
/// Bees that rush out of a hive emptied without smoke.
const GUARDS: usize = 3;
/// A fire this many cells below a hive or nearer calms its bees; the
/// smoke of a firering on a sheaf bale rises further (`firering::smoke_rise`).
pub(super) const SMOKE_RISE: i32 = 3;

#[derive(Default)]
pub struct Hives {
    timer: f32,
}

pub(super) fn is_hive(b: world::Block) -> bool {
    HIVES.contains(&b)
}

/// True if `v` is a hive full of honey.
pub(super) fn full_hive(v: world::Voxel) -> bool {
    is_hive(v.block()) && v.state() >= HONEY_FULL
}

/// True if smoke from a fire below rises to the hive at `(t, k)` through
/// open cells.
pub(super) fn smoked(w: &World, (t, k): Cell) -> bool {
    for d in 1..=firering::SIGNAL_RISE {
        let b = w.get(t, k - d);
        if b.def().smokes {
            return d <= firering::smoke_rise(w, (t, k - d));
        }
        if b.is_solid() {
            return false;
        }
    }
    false
}

/// The air cell that bees of the hive at `(t, k)` use as a door: the cell
/// below it, or else one beside it.
fn door(w: &World, (t, k): Cell) -> Option<Cell> {
    std::iter::once((t, k - 1))
        .chain(w.grid.neighbors(t).into_iter().map(|n| (n, k)))
        .find(|&(u, j)| j >= 1 && w.is_loaded(u) && w.get(u, j) == AIR)
}

impl realm::Realm {
    /// Let bees out of the hives near `players` that are in daylight.
    pub(super) fn step_hives(&mut self, players: &[&player::Body], sun: Vec3, dt: f32) {
        self.mobs.foul = self.weather.wet > FOUL;
        self.hives.timer -= dt;
        if self.hives.timer > 0.0 {
            return;
        }
        self.hives.timer = LOOK_EVERY;
        if self.mobs.foul {
            return;
        }
        let w = &self.world;
        let mut hives = Vec::new();
        for p in players {
            let y = p.y as i32;
            for t in w.grid.ring(p.tile, NEAR) {
                if !w.is_loaded(t) || w.grid.center(t).dot(sun) <= 0.1 {
                    continue;
                }
                for k in (y - BELOW).max(1)..(y + ABOVE).min(w.spec().layers - 1) {
                    if is_hive(w.get(t, k)) && !hives.contains(&(t, k)) {
                        hives.push((t, k));
                    }
                }
            }
        }
        for hive in hives {
            if self.mobs.bees_out(hive) < BEES_OUT
                && let Some(door) = door(&self.world, hive)
            {
                self.mobs.release_bee(&self.world, hive, door);
            }
        }
    }

    /// Empty the full hive at `cell` into `inv`, for the player at `body`
    /// holding slot `slot`. Without smoke the hive's bees get angry.
    pub(super) fn collect_hive(&mut self, creative: bool, inv: &mut Inventory, slot: usize, body: &player::Body, cell: Cell) -> bool {
        let v = self.world.voxel(cell.0, cell.1);
        if !full_hive(v) || slot >= craft::HOTBAR_SLOTS || !farm::in_reach(&self.world, body, cell) {
            return false;
        }
        let fire = smoked(&self.world, cell);
        let pot = inv.hotbar_item(slot).def().calms;
        if pot && !fire && !creative {
            inv.damage_slot(slot, 1);
        }
        for (item, n) in TAKE {
            for _ in 0..inv.add(item, n) {
                self.drops.mined(&self.world, cell, item, body.dir);
            }
        }
        self.world.set_edit(cell.0, cell.1, world::Voxel::new(v.block(), 0));
        if !(pot || fire) {
            if let Some(door) = door(&self.world, cell) {
                for _ in 0..GUARDS {
                    self.mobs.release_bee(&self.world, cell, door);
                }
            }
            self.mobs.anger_bees(&self.world, cell);
        }
        true
    }

    /// A bee went back into the hive at `(t, k)`; pollen adds honey.
    pub(super) fn bee_home(&mut self, (t, k): Cell, pollen: bool) {
        let v = self.world.voxel(t, k);
        if pollen && is_hive(v.block()) && v.state() < HONEY_FULL {
            self.world.set_edit(t, k, world::Voxel::new(v.block(), v.state() + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A survival game on flat ground at noon, with a wild hive held up in
    /// the air near the player and a sunpetal under it.
    pub(super) fn hive_game() -> (Game, Cell) {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        g.time = noon_at(g.player.up());
        let t = g.realm.world.grid.ring(g.player.body.tile, 3)[25];
        g.realm.world.set_edit(t, 104, world::WILD_HIVE);
        let flower = g.realm.world.grid.neighbors(t)[0];
        g.realm.world.set_edit(flower, 101, world::SUNPETAL);
        (g, (t, 104))
    }

    fn bees(g: &Game) -> usize {
        g.realm.mobs.list.iter().filter(|m| m.state.kind == Kind::Bee).count()
    }

    #[test]
    fn a_hive_lets_bees_out_by_day_and_not_at_night() {
        let (mut g, hive) = hive_game();
        g.time += DAY_LENGTH * 0.5;
        for _ in 0..300 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(bees(&g), 0, "no bees at night");
        g.time -= DAY_LENGTH * 0.5;
        for _ in 0..300 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert!(bees(&g) > 0, "bees come out by day");
        assert!(g.realm.mobs.bees_out(hive) <= BEES_OUT);
        g.realm.weather.set_forced(1.0);
        for _ in 0..600 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(bees(&g), 0, "rain sends them home");
    }

    #[test]
    fn bees_that_bring_pollen_home_fill_the_hive() {
        let (mut g, hive) = hive_game();
        for _ in 0..60 * 60 {
            g.update_mobs(1.0 / 60.0, false);
        }
        let honey = g.realm.world.voxel(hive.0, hive.1).state();
        assert!(honey >= 2, "honey {honey}");
        for _ in 0..60 * 120 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(g.realm.world.voxel(hive.0, hive.1).state(), HONEY_FULL, "a hive fills up and no further");
    }

    /// The hive of `hive_game` full of honey and the player holding `item`.
    fn full(item: Item) -> (Game, Cell) {
        let (mut g, hive) = hive_game();
        g.realm.world.set_edit(hive.0, hive.1, world::Voxel::new(world::WILD_HIVE, HONEY_FULL));
        g.inv = Inventory::new();
        g.inv.add(item, 1);
        g.hotbar = 0;
        (g, hive)
    }

    fn collect(g: &mut Game, hive: Cell) -> bool {
        g.realm.collect_hive(false, &mut g.inv, 0, &g.player.body, hive)
    }

    /// Health the player loses in `secs` seconds of play.
    fn stung(g: &mut Game, secs: f32) -> f32 {
        let before = g.player.health;
        for _ in 0..(secs * 60.0) as usize {
            g.update_mobs(1.0 / 60.0, false);
        }
        before - g.player.health
    }

    fn took(g: &Game) -> (u32, u32) {
        (g.inv.count(craft::HONEY), g.inv.count(craft::HONEYCOMB))
    }

    #[test]
    fn a_smoke_pot_keeps_the_bees_calm_while_a_full_hive_is_emptied() {
        let (mut g, hive) = full(craft::SMOKE_POT);
        g.realm.world.set_edit(hive.0, hive.1, world::Voxel::new(world::WILD_HIVE, HONEY_FULL - 1));
        assert!(!collect(&mut g, hive), "a hive that is not full gives nothing");
        g.realm.world.set_edit(hive.0, hive.1, world::Voxel::new(world::WILD_HIVE, HONEY_FULL));
        stung(&mut g, 4.0);
        assert!(collect(&mut g, hive));
        assert_eq!(took(&g), (2, 1));
        assert_eq!(g.realm.world.voxel(hive.0, hive.1).state(), 0);
        let pot = g.inv.slot(0).unwrap();
        assert_eq!(pot.durability, craft::SMOKE_POT.def().durability - 1, "the pot wears");
        assert_eq!(stung(&mut g, 8.0), 0.0, "calm bees do not sting");
    }

    #[test]
    fn emptying_a_hive_without_smoke_makes_its_bees_sting() {
        let (mut g, hive) = full(NOTHING);
        assert!(collect(&mut g, hive));
        assert_eq!(took(&g), (2, 1));
        assert!(g.realm.mobs.bees_out(hive) >= GUARDS, "guards rush out");
        assert!(stung(&mut g, 10.0) > 0.0, "angry bees sting");
    }

    #[test]
    fn a_fire_below_the_hive_calms_the_bees() {
        let (mut g, hive) = full(NOTHING);
        g.realm.world.set_edit(hive.0, hive.1 - 3, world::PITCH_TORCH);
        assert!(collect(&mut g, hive));
        assert_eq!(took(&g), (2, 1));
        assert_eq!(g.realm.mobs.bees_out(hive), 0, "no guards come out");
        assert_eq!(stung(&mut g, 8.0), 0.0);
    }

    #[test]
    fn firering_smoke_calms_the_bees_and_rises_far_from_a_sheaf_bale() {
        let (mut g, hive) = full(NOTHING);
        let fire = (hive.0, hive.1 - 3);
        g.realm.world.set_edit(fire.0, fire.1, world::FIRERING);
        assert!(smoked(&g.realm.world, hive));
        assert!(collect(&mut g, hive));
        assert_eq!(g.realm.mobs.bees_out(hive), 0, "no guards come out");
        assert_eq!(stung(&mut g, 8.0), 0.0, "calm bees do not sting");
        // ten cells below, only a firering on a sheaf bale reaches the hive
        g.realm.world.set_edit(fire.0, fire.1, AIR);
        let high = (hive.0, hive.1 + 10);
        g.realm.world.set_edit(high.0, high.1, world::WILD_HIVE);
        g.realm.world.set_edit(hive.0, hive.1, world::FIRERING);
        assert!(!smoked(&g.realm.world, high));
        g.realm.world.set_edit(hive.0, hive.1 - 1, world::SHEAF_BALE);
        assert!(smoked(&g.realm.world, high));
        g.realm.world.set_edit(hive.0, hive.1, world::FIRERING_COLD);
        assert!(!smoked(&g.realm.world, high), "a cold firering gives no smoke");
    }

    #[test]
    fn a_hive_box_works_like_a_wild_hive() {
        let (mut g, hive) = hive_game();
        g.realm.world.set_edit(hive.0, hive.1, world::HIVE_BOX);
        for _ in 0..60 * 180 {
            g.update_mobs(1.0 / 60.0, false);
        }
        assert_eq!(g.realm.world.voxel(hive.0, hive.1), world::Voxel::new(world::HIVE_BOX, HONEY_FULL), "its bees fill it");
        g.inv = Inventory::new();
        g.inv.add(craft::SMOKE_POT, 1);
        g.hotbar = 0;
        assert!(collect(&mut g, hive));
        assert_eq!(took(&g), (2, 1));
        assert_eq!(g.realm.world.voxel(hive.0, hive.1), world::HIVE_BOX.into(), "the box stays, empty");
    }

    #[test]
    fn breaking_a_hive_box_drops_its_honey_and_bees_out_survive_reload() {
        let dir = std::env::temp_dir().join(format!("hexorb-bee-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut g, hive) = hive_game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Bees", 40, g.world_seed), old_file: None });
        g.realm.world.set_edit(hive.0, hive.1, world::Voxel::new(world::HIVE_BOX, 0));
        // Let bees out and let at least one gather pollen before saving.
        let door = (hive.0, hive.1 - 1);
        let bi = g.realm.mobs.release_bee(&g.realm.world, hive, door);
        g.realm.mobs.list[bi].state.bee.pollen = true;
        g.write_place().unwrap();

        let mut back = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        back.open_place(Place::at(dir.clone()).unwrap());
        back.time = noon_at(back.player.up());
        assert_eq!(back.realm.mobs.bees_out(hive), 1, "bee out of hive is restored with its hive link");
        let restored_bee = back.realm.mobs.list.iter().find(|m| m.state.kind == Kind::Bee).unwrap();
        assert!(restored_bee.state.bee.pollen, "restored bee keeps its pollen");
        // Run until the restored bee flies back in and adds honey to its hive.
        for _ in 0..60 * 15 {
            back.update_mobs(1.0 / 60.0, false);
            if back.realm.world.voxel(hive.0, hive.1).state() > 0 {
                break;
            }
        }
        assert!(back.realm.world.voxel(hive.0, hive.1).state() >= 1, "restored bee returns pollen to its hive");
        std::fs::remove_dir_all(&dir).unwrap();

        // Breaking a full hive box drops both the box and its honey/honeycomb.
        let (mut g, hive) = hive_game();
        g.realm.world.set_edit(hive.0, hive.1, world::Voxel::new(world::HIVE_BOX, HONEY_FULL));
        g.target = Some((hive, None));
        g.mouse_left = true;
        g.dig_block(60.0);
        assert_eq!(g.realm.world.get(hive.0, hive.1), AIR);
        let items: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert_eq!(items.iter().filter(|&&i| i == craft::HONEY).count(), 2);
        assert!(items.contains(&craft::HONEYCOMB));
        assert!(items.contains(&craft::HIVE_BOX));
    }
}
