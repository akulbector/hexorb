//! Compost bins. A right-click with plant matter (`BIN_MATTER`) puts one
//! in and raises the fill, which is the bin's block state. A full bin
//! turns ready after a short wait (`world::farm`), and a right-click then
//! takes out leaf compost and empties the bin. A dropper facing a bin puts
//! the plant matter it holds in, and a dropper under a ready bin takes the
//! compost out into its own slots. The fill is saved with the world and
//! reaches LAN guests with the cell.
use super::*;
use crate::craft::Stack;
use crate::defs::blocks::{bin_matter, BIN_FULL, BIN_GIVES, BIN_READY};

/// True if a right-click with `held` on `v` does something: `v` is a
/// ready bin, or a bin with room and `held` is plant matter.
pub(super) fn takes(v: world::Voxel, held: Item) -> bool {
    v.block() == world::COMPOST_BIN && (v.state() >= BIN_READY || (v.state() < BIN_FULL && bin_matter(held).is_some()))
}

/// Put one `item` into the bin at `(t, k)`. True if it went in.
pub(super) fn feed(w: &mut World, (t, k): Cell, item: Item) -> bool {
    let v = w.voxel(t, k);
    let Some(fill) = bin_matter(item) else { return false };
    v.block() == world::COMPOST_BIN && v.state() < BIN_FULL && w.set_edit(t, k, world::Voxel::new(v.block(), (v.state() + fill).min(BIN_FULL)))
}

/// Empty the bin at `(t, k)` if it is ready. True if it was.
fn empty(w: &mut World, (t, k): Cell) -> bool {
    let v = w.voxel(t, k);
    v.block() == world::COMPOST_BIN && v.state() >= BIN_READY && w.set_edit(t, k, world::Voxel::new(world::COMPOST_BIN, 0))
}

/// Move the compost of a ready bin just above the dropper at `(t, k)`
/// into the dropper's slots, if they have room for all of it. True if it
/// moved.
pub(super) fn drain(w: &mut World, storage: &mut storage::Storage, (t, k): Cell) -> bool {
    let Some(compost) = Stack::new(craft::COMPOST, BIN_GIVES) else { return false };
    let cap = w.get(t, k).def().storage as usize;
    let mut slots = storage.slots_at((t, k), cap);
    if w.voxel(t, k + 1) != world::Voxel::new(world::COMPOST_BIN, BIN_READY) || storage::quick_move_to_box(&mut slots, compost).is_some() || !empty(w, (t, k + 1)) {
        return false;
    }
    storage.ensure((t, k), cap).slots = slots;
    true
}

impl realm::Realm {
    /// Use hotbar `slot` of `inv` on the bin at `cell` for a player at
    /// `body`: take out the compost of a ready bin, or put in one plant
    /// item. False if nothing happened. In Creative the item is not taken
    /// from the stack.
    pub(super) fn use_bin(&mut self, creative: bool, inv: &mut Inventory, slot: usize, body: &player::Body, cell: Cell) -> bool {
        let held = inv.hotbar_item(slot);
        if slot >= craft::HOTBAR_SLOTS || !farm::in_reach(&self.world, body, cell) || !takes(self.world.voxel(cell.0, cell.1), held) {
            return false;
        }
        if empty(&mut self.world, cell) {
            for _ in 0..inv.add(craft::COMPOST, BIN_GIVES.into()) {
                self.drops.mined(&self.world, cell, craft::COMPOST, body.dir);
            }
            return true;
        }
        feed(&mut self.world, cell, held) && (creative || inv.take_from_slot(slot, 1).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A survival game on flat ground with an empty bin beside the player,
    /// who holds `item`.
    fn bin_game(item: Item, n: u32) -> (Game, Cell) {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[3];
        g.realm.world.set_edit(t, 101, world::COMPOST_BIN);
        g.inv = Inventory::new();
        g.inv.add(item, n);
        g.hotbar = 0;
        g.target = Some(((t, 101), None));
        (g, (t, 101))
    }

    fn fill(g: &Game, at: Cell) -> u8 {
        g.realm.world.voxel(at.0, at.1).state()
    }

    /// Run block ticks for `secs` seconds.
    fn wait(g: &mut Game, secs: usize) {
        for _ in 0..secs * 60 {
            g.realm.world.tick_blocks(&[]);
        }
    }

    #[test]
    fn plant_matter_raises_the_fill_and_soft_matter_raises_it_more() {
        let (mut g, at) = bin_game(craft::LEAVES, 2);
        assert!(g.use_field());
        let leaf = fill(&g, at);
        assert!(leaf > 0);
        assert_eq!(g.inv.count(craft::LEAVES), 1, "one leaf goes in");
        g.inv.add(craft::SEEDS, 1);
        g.hotbar = g.inv.find_in_hotbar(craft::SEEDS).unwrap();
        assert!(g.use_field());
        let seed = fill(&g, at) - leaf;
        assert!(seed > 0 && seed < leaf, "a seed adds {seed}, a leaf {leaf}");
        assert_eq!(g.inv.count(craft::SEEDS), 0);
    }

    #[test]
    fn a_bin_refuses_what_is_not_plant_matter() {
        for item in [craft::STONE, craft::COMPOST, craft::LOG, craft::NOTHING] {
            let (mut g, at) = bin_game(item, 1);
            assert!(!g.realm.use_bin(false, &mut g.inv, 0, &g.player.body, at));
            assert_eq!(fill(&g, at), 0, "{} goes in", item.def().name);
        }
    }

    #[test]
    fn a_full_bin_turns_ready_and_gives_compost() {
        let (mut g, at) = bin_game(craft::LEAVES, 10);
        while fill(&g, at) < BIN_FULL {
            assert!(g.use_field());
        }
        let left = g.inv.count(craft::LEAVES);
        assert!(!g.use_field(), "a full bin takes no more");
        // Right-clicking a full bin with leaves must not place leaves on top of it.
        g.target = Some((at, Some((at.0, at.1 + 1))));
        g.pending_place = true;
        g.place_block();
        assert_eq!(g.realm.world.get(at.0, at.1 + 1), AIR, "a full bin does not place leaves on top");
        assert_eq!(g.inv.count(craft::LEAVES), left);
        wait(&mut g, 5);
        assert_eq!(fill(&g, at), BIN_FULL, "it is not ready at once");
        wait(&mut g, 15);
        assert_eq!(fill(&g, at), BIN_READY);
        assert!(g.use_field());
        assert_eq!(g.inv.count(craft::COMPOST), BIN_GIVES as u32);
        assert_eq!(g.inv.count(craft::LEAVES), left, "taking out compost keeps the held leaves");
        assert_eq!(fill(&g, at), 0, "the bin is empty again");
    }

    #[test]
    fn a_ready_bin_survives_save_and_load() {
        let dir = std::env::temp_dir().join(format!("hexorb-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut g, at) = bin_game(craft::NOTHING, 0);
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Bin", 40, g.world_seed), old_file: None });
        g.realm.world.set_edit(at.0, at.1, world::Voxel::new(world::COMPOST_BIN, BIN_READY));
        g.write_place().unwrap();
        let (mut back, _) = bin_game(craft::NOTHING, 0);
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(fill(&back, at), BIN_READY);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn breaking_a_compost_bin_drops_its_contents() {
        let (mut g, at) = bin_game(craft::NOTHING, 0);
        g.realm.world.set_edit(at.0, at.1, world::Voxel::new(world::COMPOST_BIN, BIN_READY));
        g.mouse_left = true;
        g.dig_block(60.0);
        assert_eq!(g.realm.world.get(at.0, at.1), AIR);
        let items: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert_eq!(items.iter().filter(|&&i| i == craft::COMPOST).count(), BIN_GIVES as usize);
        assert!(items.contains(&craft::COMPOST_BIN));

        let (mut g, _at) = bin_game(craft::LEAVES, 4);
        assert!(g.use_field() && g.use_field());
        g.mouse_left = true;
        g.dig_block(60.0);
        let items: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert!(items.contains(&craft::LEAVES), "partial bin drops plant matter");
        assert!(items.contains(&craft::COMPOST_BIN));
    }
}
