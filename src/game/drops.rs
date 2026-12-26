//! Ground stacks use the same collision and radial gravity as other bodies.
//! Only the authority steps physics, removes stacks or changes inventories.
use super::*;
use crate::craft::Stack;
use crate::mobs::Entity;
use crate::player::Body;

pub(super) const LIFETIME: f32 = 300.;
pub(super) type Drop = Entity<GroundStack>;
pub(super) struct GroundStack {
    pub stack: Stack,
    pub age: f32,
    pub delay: f32,
}

#[derive(Default)]
pub(super) struct Drops {
    pub list: Vec<Drop>,
    next: u32,
    merge_timer: f32,
}

impl Drops {
    pub fn restore(&mut self, d: Drop) {
        self.next = self.next.max(d.id & 0x7fff_ffff);
        self.list.push(d);
    }

    pub fn spawn(&mut self, w: &World, pos: Vec3, stack: Stack) -> &mut Drop {
        let mut body = Body::new(w, pos.normalize(), w.spec().layer_of_radius(pos.length()), 0.13, 0.30);
        body.step_up = false;
        // Keep the high bit for drops so creature and item ids never alias.
        self.next = self.next.wrapping_add(1);
        self.list.push(Entity {
            id: self.next | 1 << 31,
            body,
            state: GroundStack { stack, age: 0., delay: 0. },
        });
        self.list.last_mut().unwrap()
    }

    pub fn mined(&mut self, w: &World, (tile, k): Cell, item: Item, miner: Vec3) {
        let pos = w.grid.center(tile) * w.spec().radius(k as f32 + 0.62);
        // Fragments spring out of the hole towards the tool. The arc still
        // collides with walls and pickup requires a player within reach.
        let d = self.spawn(w, pos, Stack::new(item, 1).unwrap());
        d.body.vel = mobs::toward(d.body.dir, miner) * 5.;
        d.body.vy = 6.6;
    }

    pub fn toss(&mut self, w: &World, p: &Body, heading: Vec3, inv: &mut Inventory, slot: usize, all: bool) {
        if slot >= craft::HOTBAR_SLOTS {
            return;
        }
        let Some(stack) = inv.take_from_slot(slot, if all { u16::MAX } else { 1 }) else {
            return;
        };
        let d = self.spawn(w, p.world_at(w.spec(), 1.15), stack);
        d.body.vel = (heading - p.dir * heading.dot(p.dir)).normalize_or(planet::tangent_frame(p.dir).0) * 8.;
        d.body.vy = 2.;
        d.state.delay = 1.;
    }

    fn tick(&mut self, w: &World, dt: f32) {
        self.list.retain_mut(|d| {
            d.state.age += dt;
            d.state.delay = (d.state.delay - dt).max(0.);
            let b = &mut d.body;
            // Wake a resting stack if its floor changes.
            if !b.on_ground || b.vel.length_squared() > 0.0001 || !w.get(b.tile, b.y.floor() as i32 - 1).is_solid() {
                b.step(
                    w,
                    player::Move {
                        wish_vel: Vec3::ZERO,
                        accel: if b.on_ground { 11. } else { 1. },
                        gravity: if b.in_water { 5. } else { 22. },
                        jump_vy: None,
                        vy_override: None,
                    },
                    dt,
                );
            }
            d.state.age < LIFETIME && !world::fluid_at(w, b.tile, b.y).is_some_and(|(lava, _)| lava)
        });
        self.merge_timer -= dt;
        if self.merge_timer <= 0. && self.list.len() > 1 {
            self.merge_timer = 0.25;
            self.merge(w);
        }
    }

    fn merge(&mut self, w: &World) {
        let r_sea = w.spec().r_sea;
        // Only a stack in the same or an adjacent hex can be within reach.
        let mut buckets: HashMap<(u32, Item), Vec<usize>> = HashMap::new();
        for i in 0..self.list.len() {
            let (prev, rest) = self.list.split_at_mut(i);
            let d = &mut rest[0];
            let stack = &mut d.state.stack;
            let max = stack.item.def().max_stack;
            if stack.count == max || d.state.delay > 0. {
                continue;
            }
            let tile = d.body.tile;
            for t in std::iter::once(tile).chain(w.grid.neighbors(tile)) {
                let Some(ids) = buckets.get(&(t, stack.item)) else { continue };
                for &j in ids {
                    let other = &mut prev[j];
                    if distance2(r_sea, &d.body, &other.body) > 0.8 * 0.8 {
                        continue;
                    }
                    let n = stack.count.min(max - other.state.stack.count);
                    other.state.stack.count += n;
                    stack.count -= n;
                    if n > 0 {
                        other.state.age = other.state.age.min(d.state.age);
                    }
                    if stack.count == 0 {
                        break;
                    }
                }
                if stack.count == 0 {
                    break;
                }
            }
            if stack.count > 0 {
                buckets.entry((tile, stack.item)).or_default().push(i);
            }
        }
        self.list.retain(|d| d.state.stack.count > 0);
    }

    pub fn mesh(&self, spec: &PlanetSpec, time: f32, out: &mut Vec<mesh::Vertex>) {
        use crate::defs::looks::*;
        for d in &self.list {
            let b = &d.body;
            let r = spec.radius(b.y);
            let s = r * (spec.q - 1.0);
            let phase = time * 2. + (d.id & 255) as f32;
            let (a, z) = planet::tangent_frame(b.dir);
            let x = (a * phase.cos() + z * phase.sin()) * s;
            let y = b.dir * s;
            let z = x.cross(b.dir);
            let c = b.dir * r + y * (0.21 + 0.035 * phase.sin());
            let item = d.state.stack.item.def();
            let mut draw = |at: Vec3, h: [f32; 3], look| mesh::push_cube(out, at, [x * h[0], y * h[1], z * h[2]], look);
            if let Some(block) = item.places {
                draw(c, [0.15; 3], block.material());
            } else {
                let look = drop_material(d.state.stack.item);
                match item.icon {
                    Icon::Stick => draw(c, [0.027, 0.16, 0.027], look),
                    Icon::Sword(_) | Icon::Pick(_) | Icon::Shovel(_) | Icon::Axe(_) => {
                        draw(c - y * 0.04, [0.025, 0.15, 0.025], HOOF);
                        let shape = match item.icon {
                            Icon::Sword(_) => [0.039, 0.145, 0.025],
                            Icon::Axe(_) => [0.083, 0.077, 0.033],
                            Icon::Shovel(_) => [0.06, 0.062, 0.023],
                            _ => [0.135, 0.044, 0.033],
                        };
                        draw(c + y * 0.105, shape, look);
                    }
                    Icon::Ingot(_) => draw(c, [0.14, 0.063, 0.075], look),
                    Icon::Sling(_) => {
                        draw(c, [0.07, 0.03, 0.06], look);
                        draw(c + y * 0.1, [0.012, 0.1, 0.012], HOOF);
                    }
                    _ => draw(c, [0.117, 0.10, 0.077], look),
                }
            }
        }
    }
}

fn distance2(r_sea: f32, a: &Body, b: &Body) -> f32 {
    a.dir.distance_squared(b.dir) * r_sea * r_sea + (a.y - b.y).powi(2)
}

impl Game {
    pub(super) fn drop_held(&mut self, all: bool) {
        self.full_notice_shown = false;
        if self.role.is_guest() {
            self.send_inv_action(crate::net::InvAction::Drop { slot: self.hotbar as u8, all });
        } else {
            self.realm.drops
                .toss(&self.realm.world, &self.player.body, self.player.heading, &mut self.inv, self.hotbar, all);
        }
    }

    pub(super) fn update_drops(&mut self, dt: f32) {
        let r_sea = self.realm.world.spec().r_sea;
        if self.role.is_guest() || self.realm.drops.list.is_empty() {
            return;
        }
        self.realm.drops.tick(&self.realm.world, dt);
        if matches!(self.role, Role::Single) {
            let body = &self.player.body;
            let spec = self.realm.world.spec();
            let inv = &mut self.inv;
            let particles = &mut self.particles;
            let p_amt = self.settings.particles;
            self.realm.drops.list.retain_mut(|d| {
                if d.state.delay > 0. || distance2(r_sea, body, &d.body) > 2.55 * 2.55 {
                    return true;
                }
                let old = d.state.stack;
                let left = inv.add_stack(old);
                if left != Some(old) {
                    let pos = d.body.world_at(spec, 0.35);
                    particles.emit(crate::particles::ParticleKind::ItemPickup, pos, None, p_amt, d.body.tile);
                }
                let Some(left) = left else { return false };
                d.state.stack = left;
                true
            });
            return;
        }
        let mut players = Vec::new();
        if !self.visiting {
            players.push((0, &self.player.body, &mut self.inv, false));
        }
        let here = self.realm.id;
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == here) {
                if let Some(b) = &c.body {
                    players.push((c.id, b, &mut c.inv, false));
                }
            }
        }
        let multi = players.len() > 1;
        self.realm.drops.list.retain_mut(|d| {
            if d.state.delay > 0. {
                return true;
            }
            if multi {
                // Resolve a contested pickup once, closest first, stable id on ties.
                players.sort_unstable_by(|a, b| distance2(r_sea, a.1, &d.body).total_cmp(&distance2(r_sea, b.1, &d.body)).then(a.0.cmp(&b.0)));
            }
            for (_, p, inv, dirty) in &mut players {
                if distance2(r_sea, p, &d.body) > 2.55 * 2.55 {
                    break;
                }
                let old = d.state.stack;
                let left = inv.add_stack(old);
                *dirty |= left != Some(old);
                let Some(left) = left else { return false };
                d.state.stack = left;
            }
            true
        });
        let changed: Vec<_> = players.into_iter().filter(|p| p.3).map(|p| p.0).collect();
        if !changed.is_empty()
            && let Role::Host(h) = &mut self.role
        {
            for c in &mut h.clients {
                if changed.contains(&c.id) {
                    c.sync_inventory();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game() -> Game {
        let mut g = Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 100), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 101.01);
        g
    }

    #[test]
    fn merge_caps_pickup_keeps_overflow_and_despawns() {
        let mut g = game();
        let pos = g.player.body.world_at(g.realm.world.spec(), 0.6);
        g.inv = Inventory::new();
        g.inv.add(craft::STONE, 64 * craft::INV_SLOTS as u32);
        for count in [60, 12] {
            g.realm.drops.spawn(&g.realm.world, pos, Stack::new(craft::DIRT, count).unwrap());
        }
        for _ in 0..30 {
            g.update_drops(STEP);
        }
        assert_eq!(g.realm.drops.list.len(), 2);
        assert_eq!(g.realm.drops.list[0].state.stack.count, 64);
        assert_eq!(g.realm.drops.list[1].state.stack.count, 8);
        assert!(g.realm.drops.list[0].body.on_ground);
        g.inv.take_from_slot(0, 64);
        g.update_drops(STEP);
        assert_eq!(g.inv.count(craft::DIRT), 64);
        assert_eq!(g.realm.drops.list.len(), 1);
        g.realm.drops.list[0].state.age = LIFETIME;
        g.update_drops(STEP);
        assert!(g.realm.drops.list.is_empty());
    }

    #[test]
    fn mined_blocks_arc_towards_the_tool_and_water_does_not_destroy_them() {
        let mut g = game();
        let t = g.realm.world.grid.locate(g.ahead(3.6, 0.));
        let y = g.player.body.y.floor() as i32;
        g.realm.world.set_edit(t, y - 1, AIR);
        g.realm.drops.mined(&g.realm.world, (t, y - 1), craft::DIRT, g.player.up());
        for _ in 0..30 {
            g.update_drops(STEP);
        }
        let r_sea = g.realm.world.spec().r_sea;
        assert_eq!(
            g.inv.count(craft::DIRT),
            1,
            "remaining distance {:?}",
            g.realm.drops.list.first().map(|d| (distance2(r_sea, &g.player.body, &d.body).sqrt(), d.body.y))
        );
        let dir = g.realm.world.grid.center(t);
        g.realm.world.set_edit(t, y - 1, world::WATER);
        let d = g
            .realm
            .drops
            .spawn(&g.realm.world, dir * g.realm.world.spec().radius(y as f32 + 0.5), Stack::new(craft::WOOL, 1).unwrap());
        d.state.delay = 1.;
        for _ in 0..55 {
            g.update_drops(STEP);
        }
        let b = &g.realm.drops.list[0].body;
        assert!(b.on_ground && b.in_water);
    }

    #[test]
    fn a_throw_lands_outside_pickup_range() {
        let mut g = game();
        g.inv.add(craft::BRICK, 1);
        g.drop_held(false);
        for _ in 0..100 {
            g.update_drops(STEP);
        }
        assert_eq!(g.realm.drops.list.len(), 1);
        assert!(g.realm.drops.list[0].body.on_ground);
    }

    #[test]
    fn toss_one_or_all_preserves_wear_and_lava_burns_items() {
        let mut g = game();
        g.inv.add(craft::DIRT, 5);
        g.drop_held(false);
        g.drop_held(true);
        assert_eq!(g.inv.count(craft::DIRT), 0);
        let tool = Stack::with_durability(craft::IRON_PICK, 1, 24).unwrap();
        g.inv.add_stack(tool);
        g.drop_held(false);
        g.update_drops(STEP);
        let d = &g.realm.drops.list;
        assert_eq!((d[0].state.stack.count, d[1].state.stack.count, d[2].state.stack), (1, 4, tool));
        g.realm.world.set_edit(d[0].body.tile, d[0].body.y.floor() as i32, world::LAVA);
        g.update_drops(STEP);
        assert!(g.realm.drops.list.is_empty());
    }

    #[test]
    fn death_rolls_once_per_row_and_honours_chances() {
        let mut g = game();
        let n = (0..1000).filter(|_| g.realm.mobs.loot(Kind::Gloomstalker).next().is_some()).count();
        assert!((190..310).contains(&n));
        let i = g.realm.mobs.spawn(&g.realm.world, Kind::Sheep, g.player.up(), g.player.body.y);
        g.realm.mobs.hit(i, 100., g.player.up());
        g.update(STEP);
        g.update(STEP);
        assert_eq!(g.inv.count(craft::WOOL), 2);
        assert_eq!(g.inv.count(craft::RAW_MEAT), 1);
    }
}
