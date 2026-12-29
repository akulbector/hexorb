use super::*;
use world::{Tick, ToolClass};

fn hoe(i: Item) -> bool {
    i.def().tool.is_some_and(|t| t.class == ToolClass::Hoe)
}

/// Most solid blocks under something that kindles that still count as its
/// stand, such as a brazier's plinth.
const STAND_MAX: i32 = 16;

/// The cell that a click on `(t, k)` with `item` kindles: that cell, or the
/// block that kindles on top of the solid stand that was clicked; None if
/// neither kindles with `item`.
pub(super) fn kindle_target(w: &World, (t, k): Cell, item: Item) -> Option<Cell> {
    let lights = |j: i32| w.get(t, j).def().kindle.is_some_and(|(fuel, _)| fuel == item);
    (k..k + STAND_MAX).take_while(|&j| j == k || w.get(t, j - 1).is_solid()).find(|&j| lights(j)).map(|j| (t, j))
}

impl Game {
    /// True if any player or creature in this realm stands inside the tree
    /// volume of the sapling at `cell`.
    pub(super) fn sapling_blocked(&self, (t, k): Cell) -> bool {
        let w = &self.realm.world;
        if self.here() && w.sapling_blocks_body(t, k, &self.player.body) {
            return true;
        }
        if let Role::Host(h) = &self.role {
            let id = self.realm.id;
            if h.clients.iter().filter(|c| c.realm == id).filter_map(|c| c.body.as_ref()).any(|b| w.sapling_blocks_body(t, k, b)) {
                return true;
            }
        }
        self.realm.mobs.list.iter().any(|m| w.sapling_blocks_body(t, k, &m.body))
    }

    pub(super) fn use_field(&mut self) -> bool {
        let held = self.held();
        if let Some(m) = self.target_mob.and_then(|i| self.realm.mobs.list.get(i))
            && held.def().fitting == Some(crate::craft::Fitting::NameTag)
        {
            let id = m.id;
            self.start_naming(id);
            return true;
        }
        if let Some(m) = self.target_mob.and_then(|i| self.realm.mobs.list.get(i))
            && m.tended_with(held)
        {
            let id = m.id;
            if self.role.is_guest() {
                self.send_inv_action(crate::net::InvAction::Tend {
                    slot: self.hotbar as u8,
                    id,
                });
            } else if self.realm.tend(
                &mut self.inv,
                self.hotbar,
                &self.player.body,
                id,
                mobs::owner_key(""),
            ) {
                self.audio.play(Sfx::Place);
            }
            return true;
        }
        let cell = match self.held().def().bucket {
            Some(AIR) | None if held == craft::FLASK_EMPTY || held == craft::BUCKET => {
                let b = &self.player.body;
                let reach = 6. * (self.realm.world.spec().radius(b.y + 1.) - self.realm.world.spec().radius(b.y));
                actions::trace(
                    &self.realm.world,
                    self.player.eye_world(self.realm.world.spec()),
                    self.player.look_dir(),
                    reach,
                    b.tile,
                    true,
                )
                .map(|v| v.0)
            }
            Some(_) => self.target.and_then(|v| v.1),
            None => self.target.map(|v| kindle_target(&self.realm.world, v.0, held).unwrap_or(v.0)),
        };
        let Some(cell) = cell else {
            return false;
        };
        let block = self.realm.world.get(cell.0, cell.1).def();
        // a guest does not know its own key, so the host decides
        let tie = block.rail && (self.role.is_guest() || self.realm.mobs.leads(mobs::owner_key("")));
        let hive = bees::full_hive(self.realm.world.voxel(cell.0, cell.1));
        let bin = compost::takes(self.realm.world.voxel(cell.0, cell.1), held);
        let field_use = tie
            || hive
            || bin
            || (block.gate && !block.signal_only)
            || block.canvas > 0
            || world::candle_lit_by(self.realm.world.voxel(cell.0, cell.1), held).is_some()
            || signal::clicks(self.realm.world.get(cell.0, cell.1))
            || (block.marker && self.held().def().dye.is_some())
            || block.kindle.is_some_and(|(fuel, _)| fuel == self.held())
            || block.forge.is_some_and(|(fuel, _)| fuel == self.held())
            || self.realm.world.get(cell.0, cell.1) == crate::defs::blocks::TETHER_STONE
            || held == craft::FLASK_EMPTY
            || self.held().def().bucket.is_some()
            || self.held().def().compost
            || hoe(self.held())
            || self.held().def().sows.is_some();
        if !field_use {
            return false;
        }
        if let Some(why) = self.realm.cairn_refusal(cell, held) {
            self.say_failed(why);
            return true;
        }
        let sowing = held.def().sows.is_some()
            && matches!(self.realm.world.get(cell.0, cell.1), world::WET | world::TILLED)
            && self.realm.world.get(cell.0, cell.1 + 1) == AIR;
        if self.role.is_guest() {
            self.send_inv_action(crate::net::InvAction::Use {
                slot: self.hotbar as u8,
                cell: self.realm.world.cell_index(cell.0, cell.1),
            });
            if sowing {
                self.note_sowed();
            }
        } else if tie {
            self.realm.mobs.tie(&self.realm.world, &self.player.body, mobs::owner_key(""), cell);
            self.audio.play(Sfx::Place);
        } else if hive {
            if self.realm.collect_hive(self.creative, &mut self.inv, self.hotbar, &self.player.body, cell) {
                self.audio.play(Sfx::Place);
            }
        } else if bin {
            if self.realm.use_bin(self.creative, &mut self.inv, self.hotbar, &self.player.body, cell) {
                self.audio.play(Sfx::Place);
            }
        } else if self.held().def().compost
            && matches!(self.realm.world.get(cell.0, cell.1).def().tick, Some((_, _, Tick::Tree(_))))
            && self.sapling_blocked(cell)
        {
            return true;
        } else if use_in_mode(self.creative,
            &mut self.realm.world,
            &mut self.inv,
            self.hotbar,
            &self.player.body,
            cell,
        ) {
            self.audio.play(Sfx::Place);
            if sowing {
                self.note_sowed();
            }
            let v = self.realm.world.voxel(cell.0, cell.1);
            if v.block() == world::CHIME {
                self.hear_chime(self.realm.world.cell_index(cell.0, cell.1), v.state() & 7);
            } else if v.block() == world::COURT_BELL {
                self.ring_court_bell(cell);
            } else if v.block() == world::QUAKESTONE_LIT {
                self.cairn_lit(cell, self.player.body.dir);
            }
            if self.held().def().compost {
                let pos = self.realm.world.grid.center(cell.0) * self.realm.world.spec().radius(cell.1 as f32 + 0.65);
                self.particles.emit(
                    crate::particles::ParticleKind::CropGrow,
                    pos,
                    None,
                    self.settings.particles,
                    cell.0,
                );
            }
        }
        true
    }
}

pub(super) fn use_in_mode(creative: bool, w: &mut World, inv: &mut Inventory, slot: usize, body: &player::Body, cell: Cell) -> bool {
    // Field actions may spend seeds, swap buckets or wear a hoe.
    if creative {
        use_cell(w, &mut inv.clone(), slot, body, cell)
    } else {
        use_cell(w, inv, slot, body, cell)
    }
}

/// True if cell `(t, k)` is near enough to `body` to be used.
pub(super) fn in_reach(w: &World, body: &player::Body, (t, k): Cell) -> bool {
    let target = w.grid.center(t) * w.spec().radius(k as f32 + 0.5);
    target.distance(body.world_at(w.spec(), 1.5)) <= 7. * (w.spec().radius(body.y + 1.) - w.spec().radius(body.y))
}

pub(super) fn use_cell(
    w: &mut World,
    inv: &mut Inventory,
    slot: usize,
    body: &player::Body,
    (t, k): Cell,
) -> bool {
    if slot >= craft::HOTBAR_SLOTS
        || !w.grid.is_tile(t) || !w.is_loaded(t)
        || !(0..w.spec().layers - 1).contains(&k)
    {
        return false;
    }
    if !in_reach(w, body, (t, k)) {
        return false;
    }
    let item = inv.hotbar_item(slot);
    let soil = w.get(t, k);
    if item == craft::FLASK_EMPTY && soil == world::WATER {
        inv.replace_single(slot, craft::WATER_FLASK);
        return true;
    }
    if let Some(contents) = item.def().bucket {
        let old = w.voxel(t, k);
        let fill = if contents == AIR && world::is_source(old) {
            soil
        } else if contents != AIR && (soil == AIR || (is_fluid(soil) && !world::is_source(old))) {
            AIR
        } else {
            return false;
        };
        let Some(i) = craft::ITEMS.iter().position(|d| d.bucket == Some(fill)) else {
            return false;
        };
        inv.replace_single(slot, Item(i as u16));
        return w.set_edit(t, k, contents);
    }
    if item.def().compost {
        if let Some((_, _, Tick::Tree(_))) = soil.def().tick {
            return !w.sapling_blocks_body(t, k, body) && w.grow_sapling(t, k) && inv.take_from_slot(slot, 1).is_some();
        }
        let stage = w.voxel(t, k).state();
        if let Some((_, _, Tick::Grow { aquatic, .. })) = soil.def().tick
            && stage < 3
            && (!aquatic || w.get(t, k - 1) == world::WET)
            && w.lit(t, k)
        {
            inv.take_from_slot(slot, 1);
            return w.set_edit(t, k, world::Voxel::new(soil, stage + 1));
        }
        return false;
    }
    if soil.def().gate && !soil.def().signal_only {
        return w.set_edit(t, k, world::Voxel::new(soil, 1 - w.voxel(t, k).state()));
    }
    if let Some(lit) = world::candle_lit_by(w.voxel(t, k), item) {
        return w.set_edit(t, k, lit);
    }
    if let Some(next) = w.canvas_cycled(t, k) {
        return w.set_edit(t, k, next);
    }
    if signal::clicks(soil) {
        return signal::click(w, (t, k));
    }
    if soil.def().marker
        && let Some(color) = item.def().dye
    {
        return w.voxel(t, k).state() != color
            && inv.take_from_slot(slot, 1).is_some()
            && w.set_edit(t, k, world::Voxel::new(soil, color));
    }
    if soil == crate::defs::blocks::TETHER_STONE {
        // the keeper notices the stone go dark and is dragged down (boss)
        return w.set_edit(t, k, crate::defs::blocks::TETHER_SPENT);
    }
    if let Some((fuel, made)) = soil.def().forge {
        // the item is changed in place, so a full pack never loses it
        if item != fuel || inv.take_from_slot(slot, 1).is_none() {
            return false;
        }
        if inv.add(made, 1) > 0 {
            inv.add(fuel, 1);
            return false;
        }
        return true;
    }
    if let Some((fuel, lit)) = soil.def().kindle {
        return item == fuel && inv.take_from_slot(slot, 1).is_some() && w.set_edit(t, k, lit);
    }
    if w.get(t, k + 1) != AIR {
        return false;
    }
    if hoe(item) && soil.def().soil {
        let block = if w.irrigated(t, k) {
            world::WET
        } else {
            world::TILLED
        };
        w.set_edit(t, k, block);
        inv.damage_slot(slot, 1);
        return true;
    }
    if let Some(plant) = item.def().sows {
        let ok = match plant.def().tick {
            Some((_, _, Tick::Grow { .. })) => matches!(soil, world::WET | world::TILLED),
            Some((_, _, Tick::Tree(_))) => soil.def().soil,
            _ => false,
        };
        if ok && inv.take_from_slot(slot, 1).is_some() {
            return w.set_edit(t, k + 1, plant);
        }
    }
    false
}

impl drops::Drops {
    pub(super) fn bonus(&mut self, w: &World, cell: Cell, roll: f32, dir: Vec3) {
        if let Some(item) = world::farm::bonus(w.voxel(cell.0, cell.1), roll) {
            self.mined(w, cell, item, dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fold_door_toggles_even_in_the_last_sparse_region() {
        let mut w=World::flat(Grid::new(crate::planet::SIZES[0].spec()),50);
        let t=w.tiles().max().unwrap();
        let body=player::Body::new(&w,w.grid.center(t),51.,0.3,1.8);
        w.set_edit(t,51,world::SHUTTER);
        for closed in [false,true] {
            assert!(use_cell(&mut w,&mut Inventory::new(),0,&body,(t,51)));
            assert_eq!(w.voxel(t,51).closed_rail(),closed);
        }
    }
    #[test]
    fn a_vault_shutter_does_not_open_by_hand() {
        let mut w = World::flat(Grid::new(crate::planet::SIZES[0].spec()), 50);
        let t = 100;
        let body = player::Body::new(&w, w.grid.center(w.grid.neighbors(t)[0]), 51., 0.3, 1.8);
        w.set_edit(t, 51, world::VAULT_SHUTTER);
        use_cell(&mut w, &mut Inventory::new(), 0, &body, (t, 51));
        assert_eq!(w.voxel(t, 51).state(), 0, "still shut");
    }
    #[test]
    fn compost_needs_wet_ground_for_pool_pods_and_stops_at_maturity() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let p = player::Body::new(&w, w.grid.center(100), 51., 0.3, 1.8);
        let mut inv = Inventory::new();
        inv.add(craft::COMPOST, 4);
        w.set_edit(100, 50, world::TILLED);
        w.set_edit(100, 51, world::POD);
        assert!(!use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
        w.set_edit(100, 50, world::WET);
        for _ in 0..3 {
            assert!(use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
        }
        assert!(!use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
        assert_eq!(inv.count(craft::COMPOST), 1);
    }
    #[test]
    fn compost_grows_a_sapling_with_room_into_a_tree() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let p = player::Body::new(&w, w.grid.center(100), 51., 0.3, 1.8);
        let mut inv = Inventory::new();
        inv.add(craft::COMPOST, 2);
        let t = w.grid.neighbors(100)[0];
        w.set_edit(t, 50, world::DIRT);
        w.set_edit(t, 51, world::BROAD_SAPLING);
        w.set_edit(t, 53, world::STONE);
        assert!(!use_cell(&mut w, &mut inv, 0, &p, (t, 51)), "a sapling with no room stays");
        assert_eq!(inv.count(craft::COMPOST), 2, "and the compost is kept");
        w.set_edit(t, 53, AIR);
        assert!(use_cell(&mut w, &mut inv, 0, &p, (t, 51)));
        assert_eq!(w.get(t, 51), world::LOG, "the sapling is a trunk now");
        assert_eq!(inv.count(craft::COMPOST), 1);
    }
    #[test]
    fn buckets_exchange_sources_in_place_and_leave_flow_alone() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let p = player::Body::new(&w, w.grid.center(100), 51., 0.3, 1.8);
        let mut inv = Inventory::new();
        inv.add(craft::BUCKET, 1);
        w.set_edit(100, 51, world::water_flow(4));
        assert!(!use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
        for b in [world::WATER, world::LAVA] {
            w.set_edit(100, 51, b);
            assert!(use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
            assert_eq!(w.get(100, 51), AIR);
            assert_eq!(inv.hotbar_item(0).def().bucket, Some(b));
            assert!(use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
            assert!(world::is_source(w.voxel(100, 51)));
            assert_eq!(inv.hotbar_item(0), craft::BUCKET);
        }
    }
    #[test]
    fn a_cinder_held_to_the_lit_hearth_becomes_a_hearth_ember() {
        use crate::defs::{blocks, items};
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let p = player::Body::new(&w, w.grid.center(100), 51., 0.3, 1.8);
        let mut inv = Inventory::new();
        inv.add(items::CINDER, 2);
        w.set_edit(100, 51, blocks::HEARTH);
        assert!(!use_cell(&mut w, &mut inv, 0, &p, (100, 51)), "a cold hearth forges nothing");
        w.set_edit(100, 51, blocks::HEARTH_LIT);
        assert!(use_cell(&mut w, &mut inv, 0, &p, (100, 51)));
        assert_eq!((inv.count(items::CINDER), inv.count(items::HEARTH_EMBER)), (1, 1));
        assert_eq!(w.get(100, 51), blocks::HEARTH_LIT, "the hearth burns on");
    }

    #[test]
    fn sapling_refuses_to_grow_into_a_player_or_creature() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 50, world::DIRT);
        g.realm.world.set_edit(t, 51, world::BROAD_SAPLING);
        g.inv = Inventory::new();
        g.inv.add(craft::COMPOST, 2);
        g.hotbar = 0;
        g.target = Some(((t, 51), None));

        // Player hovering directly above the sapling in its trunk column: compost is refused.
        g.player.flying = true;
        g.player.body.y = 53.2;
        assert!(g.use_field());
        assert_eq!(g.realm.world.get(t, 51), world::BROAD_SAPLING, "sapling must not grow into hovering player");
        assert_eq!(g.inv.count(craft::COMPOST), 2, "refused compost is kept");

        // Move player clear, place a creature in the sapling column: still refused.
        let away = g.realm.world.grid.ring(t, 3).into_iter().last().unwrap();
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(away), 51.01);
        let mi = g.realm.mobs.spawn(&g.realm.world, Kind::Pig, g.realm.world.grid.center(t), 51.01);
        assert!(g.use_field());
        assert_eq!(g.realm.world.get(t, 51), world::BROAD_SAPLING, "sapling must not grow into a creature");

        // Natural tick also waits while creature occupies the column.
        let cell = g.realm.world.cell_index(t, 51);
        for _ in 0..5000 {
            g.tick_realm(STEP);
            if g.realm.world.get(t, 51) != world::BROAD_SAPLING {
                break;
            }
        }
        assert_eq!(g.realm.world.get(t, 51), world::BROAD_SAPLING, "natural growth waits while occupied");
        assert!(g.realm.world.tick_due(cell).is_some(), "waiting sapling remains scheduled");

        // Once the creature moves clear, compost grows the tree cleanly.
        g.realm.mobs.list.remove(mi);
        let near = g.realm.world.grid.neighbors(t)[0];
        let far = g.realm.world.grid.neighbors(near).into_iter().find(|&n| n != t && !g.realm.world.grid.neighbors(t).contains(&n)).unwrap();
        let edge = g.realm.world.grid.neighbors(far).into_iter().find(|&n| !g.realm.world.grid.ring(t, 2).contains(&n)).unwrap();
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(edge), 51.01);
        assert!(g.use_field());
        assert_eq!(g.realm.world.get(t, 51), world::LOG);
        assert_eq!(g.inv.count(craft::COMPOST), 1);
    }
}
