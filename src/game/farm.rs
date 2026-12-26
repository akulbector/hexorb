use super::*;
use world::{Tick, ToolClass};

fn hoe(i: Item) -> bool {
    i.def().tool.is_some_and(|t| t.class == ToolClass::Hoe)
}

impl Game {
    pub(super) fn use_field(&mut self) -> bool {
        if let Some(m) = self.target_mob.and_then(|i| self.mobs.list.get(i))
            && let Some(f) = &m.state.kind.def().farm
            && (f.feed == self.held() || f.collect.is_some_and(|(need, _)| need == self.held()))
        {
            let id = m.id;
            if self.role.is_guest() {
                self.send_inv_action(crate::net::InvAction::Tend {
                    slot: self.hotbar as u8,
                    id,
                });
            } else if self.mobs.tend(
                &self.world,
                &mut self.inv,
                self.hotbar,
                &self.player.body,
                id,
            ) {
                self.audio.play(Sfx::Place);
            }
            return true;
        }
        let Some((cell, _)) = self.target else {
            return false;
        };
        if !self.world.get(cell.0, cell.1).def().gate
            && !hoe(self.held())
            && self.held().def().sows.is_none()
        {
            return false;
        }
        if self.role.is_guest() {
            self.send_inv_action(crate::net::InvAction::Use {
                slot: self.hotbar as u8,
                cell: world::cell_index(cell.0, cell.1) as u32,
            });
        } else if use_cell(
            &mut self.world,
            &mut self.inv,
            self.hotbar,
            &self.player.body,
            cell,
        ) {
            self.audio.play(Sfx::Place);
        }
        true
    }
}

pub(super) fn use_cell(
    w: &mut World,
    inv: &mut Inventory,
    slot: usize,
    body: &player::Body,
    (t, k): Cell,
) -> bool {
    if slot >= craft::HOTBAR_SLOTS
        || t as usize >= planet::TILE_COUNT
        || !(0..planet::LAYERS - 1).contains(&k)
    {
        return false;
    }
    let target = w.grid.centers[t as usize] * planet::radius(k as f32 + 0.5);
    if target.distance(body.world_at(1.5))
        > 7. * (planet::radius(body.y + 1.) - planet::radius(body.y))
    {
        return false;
    }
    let item = inv.hotbar_item(slot);
    let soil = w.get(t, k);
    if soil.def().gate {
        return w.set_edit(t, k, world::Voxel::new(soil, 1 - w.voxel(t, k).state()));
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
