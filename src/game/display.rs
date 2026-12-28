//! Blocks that show things. A Hex frame on a wall shows one item; a
//! right-click puts one item from the held stack in and then turns it a
//! sixth of a circle, and a hit takes it out. A gear stand wears armour
//! and holds a tool: a right-click with a piece of armour or a tool puts
//! it on, and Shift with a right-click swaps the player's armour and held
//! tool with the stand's. A right-click with a flower or a sapling
//! plants it in a bloom pot, and a hit gives the plant back.
//!
//! What a frame or a stand holds is a container in the realm's storage,
//! so it is saved in `storage.bin` and spills when the block breaks
//! (`storage::drop_storage`). How far a frame is turned, and whether a
//! stand is dressed, is in the block state. A pot's plant is in its block
//! state alone, so the cell itself carries it to guests.
//! On a LAN the host decides. A guest asks with the use request to put
//! something in or turn it, with `InvAction::Take` to take it out and
//! with `InvAction::Dress` to swap gear. The host sends the contents with
//! `Msg::StoreContents` after the cell itself, and the guest keeps them in
//! its own copy of the storage to draw them.

use super::*;
use crate::craft::Stack;
use crate::defs::blocks::{frame_side, frame_state, frame_turn, pot_plant, pot_state, Display, DRESSED, FRAME_TURNS, STAND_HAND, STAND_SLOTS};
use crate::net::{Msg, StoreKey};

/// Display blocks this many blocks away or nearer are drawn with what
/// they hold.
const SHOW_REACH: f32 = 48.0;
/// Simulation steps between two looks through the storage for display
/// blocks near the player.
const LOOK_EVERY: u64 = 30;
/// How far a player may be from a display block to use it, in blocks.
const USE_REACH: f32 = 7.0;

/// The display blocks near the player that hold something. They are
/// found in the realm's storage every half second, or sooner after a
/// change, so drawing them does not search the storage every frame.
#[derive(Default)]
pub(super) struct Shown {
    cells: Vec<Cell>,
    /// the simulation step of the last look, None to look again now
    at: Option<u64>,
}

impl Shown {
    pub(super) fn stale(&mut self) {
        self.at = None;
    }
}

/// What display cell `at` shows in its storage slots, if it has any.
fn slots(realm: &realm::Realm, at: Cell) -> Option<Vec<Option<Stack>>> {
    let d = realm.world.get(at.0, at.1).def();
    ((d.display.is_some() || d.cooks) && d.storage > 0).then(|| realm.storage.slots_at(at, d.storage as usize))
}

/// The message that tells a guest what display cell `i` holds, if it
/// holds things in storage.
pub(super) fn contents_message(realm: &realm::Realm, i: world::Cell) -> Option<Msg> {
    let at = realm.world.cell_of(i);
    slots(realm, at).map(|slots| Msg::StoreContents { cell: at.into(), slots })
}

/// The messages that tell a guest what the display cells of region `r`
/// hold.
pub(super) fn region_contents(realm: &realm::Realm, r: u32) -> Vec<Msg> {
    let mut cells: Vec<Cell> = realm.storage.boxes.keys()
        .filter_map(|k| match *k { StoreKey::Block(at) if Grid::region_of(at.0) as u32 == r => Some(at), _ => None })
        .collect();
    cells.sort_unstable();
    cells.into_iter().filter_map(|at| slots(realm, at).map(|slots| Msg::StoreContents { cell: at.into(), slots })).collect()
}

impl realm::Realm {
    /// Whether `body` is near enough to display cell `at` to use it.
    fn can_use_display(&self, body: &player::Body, at: Cell) -> Option<Display> {
        let w = &self.world;
        if !storage::in_reach(w, body, at, USE_REACH) { return None; }
        w.get(at.0, at.1).def().display
    }

    /// Tell the guests what display cell `at` holds now.
    pub(super) fn shown_changed(&mut self, at: Cell) {
        let i = self.world.cell_index(at.0, at.1);
        if let Some(d) = &mut self.world.net_dirty { d.push(i); }
    }

    /// Use hotbar `slot` of `inv` on display cell `at` for a player at
    /// `body`: put one item into an empty frame or turn the item in a
    /// full one, put a piece of armour or a tool on a stand, or plant an
    /// empty pot. False if nothing happened. In Creative the item is not
    /// taken from the stack.
    pub(super) fn use_display(&mut self, creative: bool, inv: &mut Inventory, slot: usize, body: &player::Body, at: Cell) -> bool {
        if slot >= craft::HOTBAR_SLOTS { return false; }
        let Some(display) = self.can_use_display(body, at) else { return false };
        let v = self.world.voxel(at.0, at.1);
        match display {
            Display::Frame => {
                if self.storage.slots_at(at, 1)[0].is_some() {
                    let turn = (frame_turn(v.state()) + 1) % FRAME_TURNS;
                    return self.world.set_edit(at.0, at.1, world::Voxel::new(v.block(), frame_state(frame_side(v.state()), turn)));
                }
                let one = if creative { inv.slot(slot).map(|s| Stack { count: 1, ..s }) } else { inv.take_from_slot(slot, 1) };
                let Some(one) = one else { return false };
                self.storage.ensure(at, 1).slots[0] = Some(one);
            }
            Display::Stand => {
                let Some(held) = inv.slot(slot) else { return false };
                let d = held.item.def();
                let to = match d.wear {
                    Some(w) => w.slot as usize,
                    None if d.max_stack == 1 => STAND_HAND,
                    None => return false,
                };
                let mut gear = self.storage.slots_at(at, STAND_SLOTS);
                if gear[to].is_some() { return false; }
                gear[to] = if creative { Some(held) } else { inv.take_from_slot(slot, 1) };
                self.set_gear(at, gear);
                return true;
            }
            Display::Pot => {
                let Some(state) = inv.slot(slot).and_then(|s| pot_state(s.item)) else { return false };
                if v.state() != 0 || (!creative && inv.take_from_slot(slot, 1).is_none()) { return false; }
                self.world.set_edit(at.0, at.1, world::Voxel::new(v.block(), state));
            }
        }
        self.shown_changed(at);
        true
    }

    /// Swap the armour worn in `inv` and the tool in hotbar `slot` with
    /// what the gear stand at `at` wears and holds. A stack of more than
    /// one is not swapped into the stand's hand. False if nothing moved.
    pub(super) fn dress_stand(&mut self, inv: &mut Inventory, slot: usize, body: &player::Body, at: Cell) -> bool {
        if slot >= craft::HOTBAR_SLOTS || self.can_use_display(body, at) != Some(Display::Stand) { return false; }
        let mut gear = self.storage.slots_at(at, STAND_SLOTS);
        let mut all = *inv.slots();
        let held = all[slot];
        let mut moved = false;
        for (i, g) in gear.iter_mut().enumerate() {
            let mine = if i == STAND_HAND { &mut all[slot] } else { &mut all[craft::INV_SLOTS + i] };
            if i == STAND_HAND && held.is_some_and(|s| s.item.def().max_stack > 1) { continue; }
            moved |= mine.is_some() || g.is_some();
            std::mem::swap(mine, g);
        }
        if !moved { return false; }
        inv.set_slots(all);
        self.set_gear(at, gear);
        true
    }

    /// Give the gear stand at `at` its new `gear`, and mark it dressed if
    /// it holds anything.
    fn set_gear(&mut self, at: Cell, gear: Vec<Option<Stack>>) {
        let dressed = gear.iter().any(Option::is_some);
        if dressed { self.storage.ensure(at, STAND_SLOTS).slots = gear; } else { self.storage.remove(at); }
        let v = self.world.voxel(at.0, at.1);
        let state = (v.state() & !DRESSED) | if dressed { DRESSED } else { 0 };
        if state != v.state() { self.world.set_edit(at.0, at.1, world::Voxel::new(v.block(), state)); }
        self.shown_changed(at);
    }

    /// Take what display cell `at` shows into `inv`, or onto the ground
    /// beside it if `inv` is full. False if it showed nothing or `body`
    /// is too far away.
    pub(super) fn take_shown(&mut self, inv: &mut Inventory, body: &player::Body, at: Cell) -> bool {
        let Some(display) = self.can_use_display(body, at) else { return false };
        let taken = match display {
            Display::Frame => self.storage.remove(at).and_then(|c| c.slots[0]),
            Display::Stand => None,
            Display::Pot => {
                let v = self.world.voxel(at.0, at.1);
                let plant = pot_plant(v.state()).and_then(|item| Stack::new(item, 1));
                if plant.is_some() { self.world.set_edit(at.0, at.1, world::Voxel::new(v.block(), 0)); }
                plant
            }
        };
        let Some(stack) = taken else { return false };
        if let Some(left) = inv.add_stack(stack) {
            let pos = self.world.grid.center(at.0) * self.world.spec().radius(at.1 as f32 + 0.5);
            self.drops.spawn(&self.world, pos, left);
        }
        self.shown_changed(at);
        true
    }

    /// Drop items held inside a block's state (hive honey, compost bin fill,
    /// or a bloom pot's plant) when that block is broken or detached.
    pub(super) fn drop_block_contents(&mut self, cell: Cell, old: world::Voxel, toward: Vec3) {
        let b = old.block();
        let s = old.state();
        if bees::is_hive(b) {
            if s >= crate::defs::creatures::HONEY_FULL {
                for _ in 0..2 {
                    self.drops.mined(&self.world, cell, craft::HONEY, toward);
                }
                self.drops.mined(&self.world, cell, craft::HONEYCOMB, toward);
            } else if s > 0 {
                self.drops.mined(&self.world, cell, craft::HONEY, toward);
            }
        } else if b == world::COMPOST_BIN {
            if s >= crate::defs::blocks::BIN_READY {
                for _ in 0..crate::defs::blocks::BIN_GIVES {
                    self.drops.mined(&self.world, cell, craft::COMPOST, toward);
                }
            } else if s >= crate::defs::blocks::BIN_FULL {
                self.drops.mined(&self.world, cell, craft::COMPOST, toward);
            } else if s > 0 {
                for _ in 0..s.div_ceil(2) {
                    self.drops.mined(&self.world, cell, craft::LEAVES, toward);
                }
            }
        } else if b == world::BLOOM_POT
            && let Some(plant) = pot_plant(s)
        {
            self.drops.mined(&self.world, cell, plant, toward);
        } else if b == world::REEL_BOX
            && s > 0
            && let Some(reel) = crate::defs::items::piece_reel(s - 1)
        {
            self.drops.mined(&self.world, cell, reel, toward);
        }
    }

    /// Insert a held music reel into an empty Reel box, or eject the reel
    /// currently playing inside it.
    pub(super) fn use_reel_box(&mut self, creative: bool, inv: &mut Inventory, slot: usize, body: &player::Body, at: Cell) -> bool {
        if slot >= craft::HOTBAR_SLOTS || !storage::in_reach(&self.world, body, at, USE_REACH) {
            return false;
        }
        let v = self.world.voxel(at.0, at.1);
        if v.block() != world::REEL_BOX {
            return false;
        }
        if v.state() > 0 {
            let piece = v.state() - 1;
            self.world.set_edit(at.0, at.1, world::Voxel::new(world::REEL_BOX, 0));
            if let Some(reel) = crate::defs::items::piece_reel(piece)
                && !creative
                && inv.add(reel, 1) > 0
            {
                self.drops.mined(&self.world, at, reel, body.dir);
            }
            return true;
        }
        let item = inv.hotbar_item(slot);
        let Some(piece) = crate::defs::items::reel_piece(item) else { return false };
        if !creative && inv.take_from_slot(slot, 1).is_none() {
            return false;
        }
        self.world.set_edit(at.0, at.1, world::Voxel::new(world::REEL_BOX, piece + 1));
        true
    }
}

impl Game {
    /// True if display cell `at` shows something that a hit takes out.
    pub(super) fn shows(&self, at: Cell) -> bool {
        match self.realm.world.get(at.0, at.1).def().display {
            Some(Display::Frame) => self.realm.storage.slots_at(at, 1)[0].is_some(),
            Some(Display::Pot) => self.realm.world.voxel(at.0, at.1).state() != 0,
            Some(Display::Stand) | None => false,
        }
    }

    pub(super) fn use_reel_block(&mut self, shift: bool) -> bool {
        if shift { return false; }
        let Some((at, _)) = self.target else { return false };
        if self.realm.world.get(at.0, at.1) != world::REEL_BOX { return false; }
        let (slot, cell) = (self.hotbar, self.realm.world.cell_index(at.0, at.1));
        if self.role.is_guest() {
            self.send_inv_action(crate::net::InvAction::Use { slot: slot as u8, cell });
            return true;
        }
        if self.realm.use_reel_box(self.creative, &mut self.inv, slot, &self.player.body, at) {
            self.audio.play(Sfx::Place);
        }
        true
    }

    /// The right button on a display block, with Shift held or not. True
    /// if the click went to it.
    pub(super) fn use_display_block(&mut self, shift: bool) -> bool {
        let Some((at, _)) = self.target else { return false };
        let Some(display) = self.realm.world.get(at.0, at.1).def().display else { return false };
        let dress = shift && display == Display::Stand;
        if shift && !dress { return false; }
        let (slot, cell) = (self.hotbar, self.realm.world.cell_index(at.0, at.1));
        let done = if self.role.is_guest() {
            let action = if dress { crate::net::InvAction::Dress { slot: slot as u8, cell } } else { crate::net::InvAction::Use { slot: slot as u8, cell } };
            self.send_inv_action(action);
            false
        } else if dress {
            self.realm.dress_stand(&mut self.inv, slot, &self.player.body, at)
        } else {
            self.realm.use_display(self.creative, &mut self.inv, slot, &self.player.body, at)
        };
        if done {
            self.audio.play(Sfx::Place);
            self.shown.stale();
        }
        true
    }

    /// A click of the left button on display cell `at`: take out what it
    /// shows. True if it showed something.
    pub(super) fn hit_display(&mut self, at: Cell) -> bool {
        if !self.shows(at) { return false; }
        if self.role.is_guest() {
            let cell = self.realm.world.cell_index(at.0, at.1);
            self.send_inv_action(crate::net::InvAction::Take { cell });
        } else if self.realm.take_shown(&mut self.inv, &self.player.body, at) {
            self.audio.play(Sfx::Place);
            self.shown.stale();
        }
        true
    }

    /// Guest: keep what a display cell holds, as the host sent it. False
    /// if `cell` is not a display cell, so the message is about an open
    /// container.
    pub(super) fn guest_shown(&mut self, cell: StoreKey, slots: &[Option<Stack>]) -> bool {
        let StoreKey::Block(at) = cell else { return false };
        let w = &self.realm.world;
        if !w.grid.is_tile(at.0) || !w.is_loaded(at.0) || !(0..w.spec().layers).contains(&at.1) { return false; }
        let d = w.get(at.0, at.1).def();
        if (d.display.is_none() && !d.cooks) || d.storage == 0 { return false; }
        if slots.iter().all(Option::is_none) {
            self.realm.storage.remove(at);
        } else {
            let mut held = storage::Container::empty(d.storage as usize);
            for (to, from) in held.slots.iter_mut().zip(slots) { *to = *from; }
            self.realm.storage.boxes.insert(cell, held);
        }
        self.shown.stale();
        true
    }

    /// Find the display blocks near the player that hold something.
    fn look_for_shown(&mut self) {
        let w = &self.realm.world;
        let (dir, y) = (self.player.body.dir, self.player.body.y);
        self.shown.cells = self.realm.storage.boxes.keys().filter_map(|k| match *k {
            StoreKey::Block(at) if w.grid.is_tile(at.0) && w.is_loaded(at.0) && { let d = w.get(at.0, at.1).def(); d.display.is_some() || d.cooks }
                && w.spec().blocks_between(w.grid.center(at.0), dir) + (at.1 as f32 - y).abs() <= SHOW_REACH => Some(at),
            _ => None,
        }).collect();
        self.shown.at = Some(self.sim_steps);
    }

    /// Draw what the display blocks near the player hold.
    pub(super) fn mesh_shown(&mut self) {
        if self.shown.at.is_none_or(|at| self.sim_steps >= at + LOOK_EVERY) {
            self.look_for_shown();
        }
        let w = &self.realm.world;
        for &(t, k) in &self.shown.cells {
            let v = w.voxel(t, k);
            if v.block().def().display == Some(Display::Stand) {
                let gear = self.realm.storage.slots_at((t, k), STAND_SLOTS);
                let item = |i: usize| gear[i].map_or(NOTHING, |s| s.item);
                let at = mobs::stand_posture(w, t, k, v.state() & 7);
                mobs::mesh_stand_into(w.spec(), &mut self.mob_buf, at, [item(0), item(1), item(2), item(3)], item(STAND_HAND));
                continue;
            }
            if v.block().def().cooks {
                // the food lies round the middle of the fire
                let up = w.grid.center(t);
                let (x, z) = planet::tangent_frame(up);
                let (rb, s) = (w.spec().layer_radius(k), w.spec().layer_radius(k + 1) - w.spec().layer_radius(k));
                for (i, food) in self.realm.storage.slots_at((t, k), crate::defs::blocks::FIRE_SLOTS as usize).iter().enumerate() {
                    let Some(food) = food else { continue };
                    let (sin, cos) = (std::f32::consts::TAU * (i as f32 + 0.5) / 4.).sin_cos();
                    let dir = x * cos + z * sin;
                    hand::push_item_3d(&mut self.mob_buf, up * (rb + 0.3 * s) + dir * (0.17 * s), [dir.cross(up), dir, up], food.item, s * 0.8, 0.);
                }
                continue;
            }
            if v.block().def().display != Some(Display::Frame) { continue; }
            let Some(stack) = self.realm.storage.slots_at((t, k), 1)[0] else { continue };
            let board = mesh::frame_board(w, t, k, frame_side(v.state()));
            let (sin, cos) = (std::f32::consts::TAU * f32::from(frame_turn(v.state())) / f32::from(FRAME_TURNS)).sin_cos();
            let size = board.front.length();
            let front = board.front / size;
            let right = (board.right * cos + board.up * sin) / size;
            let up = (board.up * cos - board.right * sin) / size;
            hand::push_item_3d(&mut self.mob_buf, board.mid + board.front * 0.07, [right, up, front], stack.item, size * 1.5, 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::blocks::{BLOOM_POT, GEAR_STAND, HEX_FRAME};
    use crate::defs::items::ArmourSlot;

    pub(in crate::game) fn game() -> Game {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        g
    }

    /// A frame hung on a stone wall beside the player, at the player's feet.
    pub(in crate::game) fn hang_frame(g: &mut Game) -> Cell {
        let t = g.player.body.tile;
        let n = g.realm.world.grid.neighbors(t);
        let (wall, at) = (n[0], n[1]);
        g.realm.world.set_edit(wall, 51, world::STONE);
        let side = g.realm.world.grid.neighbors(at).iter().position(|&x| x == wall).unwrap() as u8 + 1;
        let state = g.realm.world.frame_state_at((at, 51), (wall, 51)).unwrap();
        assert_eq!(frame_side(state), side);
        assert!(g.realm.world.can_place(at, 51, world::Voxel::new(HEX_FRAME, state)));
        g.realm.world.set_edit(at, 51, world::Voxel::new(HEX_FRAME, state));
        (at, 51)
    }

    #[test]
    fn a_frame_takes_one_item_turns_it_and_gives_it_back() {
        let mut g = game();
        let at = hang_frame(&mut g);
        g.inv.add(craft::IRON_PICK, 1);
        g.inv.add(craft::STONE, 5);
        let pick = g.inv.slot(0).unwrap();
        g.target = Some((at, None));
        assert!(g.use_display_block(false));
        assert_eq!(g.realm.storage.slots_at(at, 1)[0], Some(pick), "the pick goes in with its wear");
        assert!(g.inv.slot(0).is_none());
        for turn in 1..=FRAME_TURNS {
            g.hotbar = 1;
            assert!(g.use_display_block(false));
            assert_eq!(frame_turn(g.realm.world.voxel(at.0, at.1).state()), turn % FRAME_TURNS);
        }
        assert_eq!(g.inv.count(craft::STONE), 5, "turning spends nothing");
        assert!(g.shows(at));
        g.pending_attack = true;
        g.mouse_left = true;
        g.attack(STEP);
        assert_eq!(g.inv.count(craft::IRON_PICK), 1);
        assert!(!g.shows(at) && !g.mouse_left, "the hit took it out and does not go on digging");
        assert_eq!(g.realm.world.get(at.0, at.1), HEX_FRAME, "the frame stays");
        g.hotbar = 1;
        assert!(g.use_display_block(false));
        assert_eq!(g.inv.count(craft::STONE), 4, "one item from a stack goes in");
        assert_eq!(g.realm.storage.slots_at(at, 1)[0], Stack::new(craft::STONE, 1));
    }

    #[test]
    fn a_frame_hangs_only_on_a_solid_side_and_spills_when_broken() {
        let mut g = game();
        let at = hang_frame(&mut g);
        let below = (at.0, at.1 - 1);
        assert_eq!(g.realm.world.frame_state_at(at, below), None, "a frame hangs on a wall, not the floor");
        g.inv.add(craft::GLIMMER, 1);
        g.target = Some((at, None));
        assert!(g.use_display_block(false));
        g.drop_storage(at, g.realm.world.get(at.0, at.1), g.player.up());
        g.realm.world.set_edit(at.0, at.1, AIR);
        assert_eq!(g.realm.drops.list.len(), 1);
        assert_eq!(g.realm.drops.list[0].state.stack.item, craft::GLIMMER);
    }

    #[test]
    fn a_frame_is_not_opened_as_a_container() {
        let mut g = game();
        let at = hang_frame(&mut g);
        g.open_storage(at);
        assert!(g.inv_ui.store.is_none());
    }

    #[test]
    fn a_frame_and_its_turned_item_survive_save_and_load() {
        let dir = std::env::temp_dir().join(format!("hexorb-frame-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Frame", 40, g.world_seed), old_file: None });
        let at = hang_frame(&mut g);
        g.inv.add(craft::HONEY, 3);
        g.target = Some((at, None));
        assert!(g.use_display_block(false) && g.use_display_block(false));
        let state = g.realm.world.voxel(at.0, at.1).state();
        g.write_place().unwrap();
        let mut back = game();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(back.realm.world.voxel(at.0, at.1), world::Voxel::new(HEX_FRAME, state));
        assert_eq!(frame_turn(state), 1);
        assert_eq!(back.realm.storage.slots_at(at, 1)[0], Stack::new(craft::HONEY, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_frame_item_is_drawn_near_the_player() {
        let mut g = game();
        let at = hang_frame(&mut g);
        g.inv.add(craft::STONE, 1);
        g.target = Some((at, None));
        g.mob_buf.clear();
        g.mesh_shown();
        let empty = g.mob_buf.len();
        assert!(g.use_display_block(false));
        g.mesh_shown();
        assert!(g.mob_buf.len() > empty, "a frame with an item draws it");
    }

    /// A gear stand on the ground beside the player, facing the player.
    fn set_stand(g: &mut Game) -> Cell {
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[2];
        let facing = g.realm.world.facing_edge(t, g.player.body.dir);
        assert!(g.realm.world.can_place(t, 51, world::Voxel::new(GEAR_STAND, facing)));
        assert!(!g.realm.world.can_place(t, 51, world::Voxel::new(GEAR_STAND, facing | DRESSED)), "a stand is placed bare");
        g.realm.world.set_edit(t, 51, world::Voxel::new(GEAR_STAND, facing));
        g.target = Some(((t, 51), None));
        (t, 51)
    }

    #[test]
    fn shift_click_swaps_armour_and_the_tool_with_a_stand_both_ways() {
        let mut g = game();
        let at = set_stand(&mut g);
        let iron = [craft::IRON_HELM, craft::IRON_CUIRASS, craft::IRON_GREAVES, craft::IRON_BOOTS];
        let leather = [craft::LEATHER_HOOD, craft::LEATHER_JERKIN, craft::LEATHER_LEGGINGS, craft::LEATHER_BOOTS];
        let mut all = *g.inv.slots();
        for (i, item) in iron.into_iter().enumerate() { all[craft::INV_SLOTS + i] = Stack::new(item, 1); }
        all[0] = Stack::with_durability(craft::IRON_PICK, 1, 99);
        g.inv.set_slots(all);
        for (i, item) in leather.into_iter().enumerate() {
            g.realm.storage.ensure(at, STAND_SLOTS).slots[i] = Stack::new(item, 1);
        }
        g.realm.storage.ensure(at, STAND_SLOTS).slots[STAND_HAND] = Stack::new(craft::WOOD_SWORD, 1);
        g.hotbar = 0;
        assert!(g.use_display_block(true));
        assert_eq!(g.inv.worn(), leather);
        assert_eq!(g.inv.hotbar_item(0), craft::WOOD_SWORD);
        let gear = g.realm.storage.slots_at(at, STAND_SLOTS);
        assert_eq!(gear[..4].iter().map(|s| s.unwrap().item).collect::<Vec<_>>(), iron);
        assert_eq!(gear[STAND_HAND], Stack::with_durability(craft::IRON_PICK, 1, 99), "the pick keeps its wear");
        assert_ne!(g.realm.world.voxel(at.0, at.1).state() & DRESSED, 0);
        assert!(g.use_display_block(true));
        assert_eq!(g.inv.worn(), iron);
        assert_eq!(g.inv.hotbar_item(0), craft::IRON_PICK);
        // a player with nothing on takes everything off the stand
        assert!(g.use_display_block(true));
        g.inv.set_slots([None; craft::SLOTS]);
        assert!(g.use_display_block(true));
        assert_eq!(g.inv.worn(), iron);
        assert!(g.realm.storage.boxes.is_empty());
        assert_eq!(g.realm.world.voxel(at.0, at.1).state() & DRESSED, 0, "an empty stand is bare again");
    }

    #[test]
    fn a_right_click_puts_armour_or_a_tool_on_a_stand_but_not_a_stack() {
        let mut g = game();
        let at = set_stand(&mut g);
        g.inv.add(craft::GLIMMER_HELM, 1);
        g.inv.add(craft::STONE_AXE, 1);
        g.inv.add(craft::STONE, 9);
        for slot in 0..3 {
            g.hotbar = slot;
            assert!(g.use_display_block(false));
        }
        let gear = g.realm.storage.slots_at(at, STAND_SLOTS);
        assert_eq!(gear[ArmourSlot::Head as usize].map(|s| s.item), Some(craft::GLIMMER_HELM));
        assert_eq!(gear[STAND_HAND].map(|s| s.item), Some(craft::STONE_AXE));
        assert_eq!(g.inv.count(craft::STONE), 9);
    }

    #[test]
    fn breaking_a_stand_drops_the_stand_and_its_gear() {
        let mut g = game();
        let at = set_stand(&mut g);
        g.inv.add(craft::IRON_CUIRASS, 1);
        g.inv.add(craft::IRON_SWORD, 1);
        for slot in 0..2 {
            g.hotbar = slot;
            assert!(g.use_display_block(false));
        }
        g.inv = Inventory::new();
        g.mouse_left = true;
        g.dig_block(60.);
        assert_eq!(g.realm.world.get(at.0, at.1), AIR);
        let dropped: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        for item in [craft::IRON_SWORD, craft::IRON_CUIRASS, craft::GEAR_STAND] {
            assert!(dropped.contains(&item), "{item:?} was not dropped");
        }
    }

    #[test]
    fn a_dressed_stand_is_drawn_with_its_gear() {
        let mut g = game();
        let at = set_stand(&mut g);
        g.inv.add(craft::IRON_HELM, 1);
        g.mob_buf.clear();
        assert!(g.use_display_block(false));
        g.mesh_shown();
        assert!(g.mob_buf.iter().any(|v| crate::defs::looks::unpack_material(v.data) == crate::defs::looks::IRON_WORN));
        assert_eq!(g.realm.storage.slots_at(at, STAND_SLOTS)[0].map(|s| s.item), Some(craft::IRON_HELM));
    }

    /// An empty bloom pot on stone beside the player.
    fn set_pot(g: &mut Game) -> Cell {
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[3];
        g.realm.world.set_edit(t, 50, world::STONE);
        assert!(g.realm.world.can_place(t, 51, world::Voxel::new(BLOOM_POT, 0)));
        assert!(!g.realm.world.can_place(t, 51, world::Voxel::new(BLOOM_POT, 1)), "a pot is placed empty");
        g.realm.world.set_edit(t, 51, world::Voxel::new(BLOOM_POT, 0));
        g.target = Some(((t, 51), None));
        (t, 51)
    }

    #[test]
    fn a_pot_takes_a_flower_and_gives_it_back() {
        let mut g = game();
        let at = set_pot(&mut g);
        g.inv.add(craft::SUNPETAL, 2);
        g.inv.add(craft::STONE, 1);
        g.hotbar = 1;
        g.use_display_block(false);
        assert_eq!(g.realm.world.voxel(at.0, at.1).state(), 0, "stone is not planted");
        g.hotbar = 0;
        assert!(g.use_display_block(false) && g.use_display_block(false));
        assert_eq!(pot_plant(g.realm.world.voxel(at.0, at.1).state()), Some(craft::SUNPETAL));
        assert_eq!(g.inv.count(craft::SUNPETAL), 1, "a planted pot takes nothing more");
        assert!(g.shows(at));
        assert!(g.hit_display(at));
        assert_eq!(g.inv.count(craft::SUNPETAL), 2);
        assert_eq!(g.realm.world.voxel(at.0, at.1), world::Voxel::new(BLOOM_POT, 0));
        assert!(!g.hit_display(at), "a hit on an empty pot breaks it");
    }

    #[test]
    fn a_planted_pot_survives_save_and_load() {
        let dir = std::env::temp_dir().join(format!("hexorb-pot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut g = game();
        g.place = Some(Place { dir: dir.clone(), about: world::About::new("Pot", 40, g.world_seed), old_file: None });
        let at = set_pot(&mut g);
        g.inv.add(craft::FEN_SAPLING, 1);
        assert!(g.use_display_block(false));
        g.write_place().unwrap();
        let mut back = game();
        back.open_place(Place::at(dir.clone()).unwrap());
        assert_eq!(pot_plant(back.realm.world.voxel(at.0, at.1).state()), Some(craft::FEN_SAPLING));
        back.target = Some((at, None));
        assert!(back.hit_display(at));
        assert_eq!(back.inv.count(craft::FEN_SAPLING), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removing_a_frames_wall_drops_the_frame_and_its_item() {
        let mut g = game();
        let at = hang_frame(&mut g);
        let wall = g.realm.world.grid.neighbors(g.player.body.tile)[0];
        g.inv.add(craft::GLIMMER, 1);
        g.target = Some((at, None));
        assert!(g.use_display_block(false));
        g.change_block(wall, 51, AIR);
        assert_eq!(g.realm.world.get(at.0, at.1), AIR, "frame detaches when its wall goes");
        let dropped: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert!(dropped.contains(&craft::HEX_FRAME), "dropped items: {dropped:?}");
        assert!(dropped.contains(&craft::GLIMMER), "dropped items: {dropped:?}");
    }

    #[test]
    fn breaking_a_planted_pot_by_anything_drops_its_plant() {
        // 1. Removing the block supporting the pot drops the pot and its plant.
        let mut g = game();
        let at = set_pot(&mut g);
        g.inv.add(craft::SUNPETAL, 1);
        assert!(g.use_display_block(false));
        g.change_block(at.0, at.1 - 1, AIR);
        assert_eq!(g.realm.world.get(at.0, at.1), AIR);
        let dropped: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert!(dropped.contains(&craft::BLOOM_POT), "dropped: {dropped:?}");
        assert!(dropped.contains(&craft::SUNPETAL), "dropped: {dropped:?}");

        // 2. Breaking the pot directly (for example in Creative) still drops its plant.
        let mut g = game();
        let at = set_pot(&mut g);
        g.inv.add(craft::FEN_SAPLING, 1);
        assert!(g.use_display_block(false));
        g.creative = true;
        g.break_cell(at);
        let dropped: Vec<Item> = g.realm.drops.list.iter().map(|d| d.state.stack.item).collect();
        assert!(dropped.contains(&craft::FEN_SAPLING), "dropped: {dropped:?}");
    }
}
