//! A court wakes only near a player. Its roster is keyed by stable entity id,
//! so streaming a resident out does not create an empty bed.
use super::*;
use crate::defs::creatures::JOBS;
use player::Body;
use world::structures::Site;

#[derive(Default)]
pub(super) struct Courts {
    pub records: HashMap<u32, Court>,
    timer: f32,
    nearby: Vec<Site>,
    route: Route,
    indices: HashMap<u32, usize>,
}
pub(super) struct Court {
    pub lenses: u8,
    pub standing: HashMap<String, i8>,
    pub stock: [u8; 6],
    pub restock: f32,
    pub biome: world::Biome,
    pub people: [u32; 7],
    pub food: u8,
    pub growth: f32,
}

impl Court {
    fn settle(w: &World, m: &mut Mobs, s: Site) -> Self {
        let mut town = Self {
            lenses: 0,
            standing: HashMap::new(),
            stock: [4; 6],
            restock: 0.,
            biome: s.biome,
            people: [0; 7],
            food: 3,
            growth: 0.,
        };
        for (i, &kind) in JOBS.iter().enumerate() {
            let t = s.spoke(&w.grid.lat, i as u8, 0, 0);
            town.people[i] = spawn(w, m, kind, t, floor(w, t, s.floor) + 1, false);
        }
        for p in [(4, 4), (5, 4)] {
            spawn(
                w,
                m,
                Kind::Sheep,
                s.tile(&w.grid.lat, p),
                s.floor + 1,
                false,
            );
        }
        town
    }

    fn grow(&mut self, w: &World, m: &mut Mobs, s: Site) {
        let bed = s.spoke(&w.grid.lat, 0, 0, -1);
        let k = floor(w, bed, s.floor);
        if self.people[6] != 0 || self.food < 6 || w.get(bed, k + 1) != world::BED {
            return;
        }
        self.growth += INTERVAL;
        if self.growth >= 30. {
            self.people[6] = spawn(w, m, JOBS[0], bed, k + 2, true);
            self.food -= 6;
            self.growth = 0.;
        }
    }
}

fn floor(w: &World, t: u32, h: i32) -> i32 {
    (h - 1..=h + 1)
        .find(|&k| w.get(t, k) == world::PLANKS)
        .unwrap_or(h)
}

fn spawn(w: &World, m: &mut Mobs, kind: Kind, t: u32, k: i32, young: bool) -> u32 {
    let i = m.spawn(w, kind, w.grid.center(t), k as f32);
    let mob = &mut m.list[i];
    let mut herd = mob.state.herd;
    herd.kept = true;
    if young {
        herd.young = 180.;
    }
    mob.set_herd(herd);
    mob.id
}

const INTERVAL: f32 = 0.24;
#[derive(Default)]
struct Route {
    queue: Vec<(u32, i32, u32)>,
    seen: HashSet<u32>,
}

fn landing(w: &World, t: u32, k: i32) -> Option<i32> {
    for y in [k, k + 1, k - 1] {
        let base = w.get(t, y - 1);
        let v = w.get(t, y);
        if base.is_solid()
            && !base.def().rail
            && (!v.is_solid() || v.def().gate)
            && !is_fluid(v)
            && !w.get(t, y + 1).is_solid()
        {
            return Some(y);
        }
    }
    None
}

impl Route {
    fn next(&mut self, w: &World, start: u32, y: i32, goal: u32) -> Option<u32> {
        if start == goal {
            return None;
        }
        self.queue.clear();
        self.seen.clear();
        self.queue.push((start, y, start));
        self.seen.insert(start);
        let mut i = 0;
        while i < self.queue.len() && i < 420 {
            let (t, k, first) = self.queue[i];
            i += 1;
            for n in w.grid.neighbors(t) {
                if self.seen.contains(&n) || !w.is_loaded(n) {
                    continue;
                }
                let Some(h) = landing(w, n, k) else { continue };
                let via = if t == start { n } else { first };
                if n == goal {
                    return Some(via);
                }
                self.seen.insert(n);
                self.queue.push((n, h, via));
            }
        }
        None
    }
}

fn destination(w: &World, s: Site, slot: usize, light: f32, shelter: bool) -> u32 {
    let arm = (slot % 6) as u8;
    if light < 0. || shelter {
        let (q, r) = if slot == 6 { (0, -1) } else { (1, 0) };
        s.spoke(&w.grid.lat, arm, q, r)
    } else if light < 0.35 || slot == 6 {
        s.meeting(&w.grid.lat, if slot == 6 { 3 } else { arm })
    } else {
        s.spoke(&w.grid.lat, arm, 0, 0)
    }
}

impl Courts {
    pub fn step(
        &mut self,
        w: &mut World,
        m: &mut Mobs,
        players: &[&Body],
        sun: Vec3,
        wet: f32,
        dt: f32,
    ) {
        self.timer -= dt;
        if self.timer > 0. {
            return;
        }
        self.timer = INTERVAL;
        self.nearby.clear();
        for p in players {
            let Some(region) = w.region(Grid::region_of(p.tile)) else {
                continue;
            };
            for &s in &region.sites {
                let id = s.tile(&w.grid.lat, (0, 0));
                if w.spec().blocks_between(w.grid.center(id), p.dir) > 28.
                    || self
                        .nearby
                        .iter()
                        .any(|a| a.tile(&w.grid.lat, (0, 0)) == id)
                {
                    continue;
                }
                if (0..6).all(|a| w.is_loaded(s.spoke(&w.grid.lat, a, 1, 0)))
                    && w.is_loaded(s.tile(&w.grid.lat, (4, 4)))
                {
                    self.nearby.push(s);
                }
            }
        }
        for m in &mut m.list {
            if m.state.kind.def().behaviour == crate::defs::creatures::Behaviour::Chase {
                m.state.waypoint = None;
            }
        }
        if self.nearby.is_empty() {
            return;
        }
        self.indices.clear();
        self.indices
            .extend(m.list.iter().enumerate().map(|(i, m)| (m.id, i)));
        for &s in &self.nearby {
            let id = s.tile(&w.grid.lat, (0, 0));
            let town = self
                .records
                .entry(id)
                .or_insert_with(|| Court::settle(w, m, s));
            let light = w.grid.center(id).dot(sun);
            let alarm = defend(w, m, s);
            town.restock += INTERVAL;
            if town.restock >= 90. {
                town.restock = 0.;
                for left in &mut town.stock {
                    *left = (*left + 1).min(4);
                }
                town.food = town.food.saturating_sub(1);
            }
            town.grow(w, m, s);
            for (slot, id) in town.people.iter().enumerate() {
                let Some(&i) = self.indices.get(id) else {
                    continue;
                };
                let mob = &mut m.list[i];
                let goal = destination(w, s, slot, light, wet > 0.3 || alarm);
                let y = mob.body.y.round() as i32;
                let next = self.route.next(w, mob.body.tile, y, goal);
                mob.state.waypoint = next;
                mob.state.charge = if light < 0. && mob.body.tile == goal {
                    1.
                } else {
                    0.
                };
                if let Some(t) = next
                    && let Some(k) = landing(w, t, y)
                    && w.get(t, k) == world::SHUTTER
                {
                    w.set_edit(t, k, world::Voxel::new(world::SHUTTER, 1));
                }
            }
        }
    }
}

// The court lamp draws the charge of nearby attackers. A single pulse per
// intruder also bounds the cost independently of the number of residents.
fn defend(w: &World, m: &mut Mobs, s: Site) -> bool {
    let t = s.tile(&w.grid.lat, (0, 0));
    let center = w.grid.center(t);
    let focused = w.get(t, s.floor + 8) == world::LAMP;
    let armed = w.get(t, s.floor + 3) == world::LAMP;
    let mut alarm = false;
    for intruder in m.list.iter_mut().filter(|m| m.state.kind.hostile()) {
        let d = w.spec().blocks_between(intruder.body.dir, center);
        if d > 13. || (intruder.body.y - s.floor as f32).abs() > 6. {
            continue;
        }
        alarm = true;
        intruder.state.waypoint = Some(s.meeting(&w.grid.lat, 0));
        if armed && (focused || d < 10.) {
            intruder.state.health -= if focused { 3.2 } else { 1.6 };
            intruder.state.hurt_flash = 0.14;
        }
    }
    alarm
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn court_routine_and_ward() {
        let w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let s = w
            .loaded_regions()
            .find_map(|r| w.region(r)?.sites.first().copied())
            .unwrap();
        let lat = &w.grid.lat;
        let work = destination(&w, s, 0, 0.8, false);
        let home = destination(&w, s, 0, -0.2, false);
        let meet = destination(&w, s, 0, 0.2, false);
        assert_eq!(home, destination(&w, s, 0, 0.8, true));
        assert_ne!(home, work);
        assert_ne!(work, meet);
        let start = s.spoke(lat, 0, -1, 0);
        assert_eq!(
            Route::default().next(&w, start, floor(&w, start, s.floor) + 1, meet),
            Some(s.spoke(lat, 0, -2, 0))
        );
        let mut m = Mobs::new(7);
        let mut town = Court::settle(&w, &mut m, s);
        town.growth = 30.;
        town.grow(&w, &mut m, s);
        assert_eq!(town.people[6], 0);
        town.food = 6;
        town.grow(&w, &mut m, s);
        assert_ne!(town.people[6], 0);
        assert_eq!(town.food, 0);
        let i = m.spawn(
            &w,
            Kind::Gloomstalker,
            w.grid.center(meet),
            (s.floor + 1) as f32,
        );
        for _ in 0..12 {
            assert!(defend(&w, &mut m, s));
        }
        assert!(m.list[i].state.health <= 0.);
    }
}
