//! A court wakes only near a player. Its roster is keyed by stable entity id,
//! so streaming a resident out does not create an empty bed.
use super::*;
use crate::defs::creatures::JOBS;
use player::Body;
use world::structures::Site;

#[derive(Default)]
pub(super) struct Courts {
    pub records: HashMap<u32, Court>,
    pub raid: Option<super::raid::Raid>,
    pub patrol_timer: f32,
    reserved: HashSet<u32>,
    timer: f32,
    nearby: Vec<Site>,
    route: Route,
    indices: HashMap<u32, usize>,
    guard_cd: HashMap<u32, f32>,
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
    /// seconds remaining that residents shelter indoors (court bell or raid)
    pub alarm_timer: f32,
    /// seconds remaining of discounted trade prices after winning a court raid
    pub favor_timer: f32,
    /// game time before which the court cannot be raided again
    pub rest_until: f32,
}

impl Court {
    fn settle(w: &mut World, m: &mut Mobs, storage: &mut storage::Storage, s: Site) -> Self {
        let mut town = Self {
            lenses: 0,
            standing: HashMap::new(),
            stock: [4; 6],
            restock: 0.,
            biome: s.biome,
            people: [0; 7],
            food: 3,
            growth: 0.,
            alarm_timer: 0.,
            favor_timer: 0.,
            rest_until: 0.,
        };
        let steeper = s.steeper_arm(w.seed, w.gen_version);
        for arm in 0..6 {
            let kind = if steeper == Some(arm) { Kind::FlaskSteeper } else { JOBS[arm as usize] };
            let t = s.spoke(&w.grid.lat, arm, 0, 0);
            town.people[arm as usize] = spawn(w, m, kind, t, floor(w, t, s.floor) + 1, false);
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
        // Stock one crate in the arm-3 storehouse with local goods.
        let store = s.tile(&w.grid.lat, (-4, -4));
        if w.is_loaded(store) && w.get(store, s.floor) == world::BRICK && w.get(store, s.floor + 1) == AIR {
            w.set_edit(store, s.floor + 1, world::CRATE);
            let bx = storage.ensure((store, s.floor + 1), world::CRATE.def().storage as usize);
            bx.slots[0] = craft::Stack::new(craft::LOAF, 4);
            bx.slots[1] = craft::Stack::new(craft::WOOL, 6);
            bx.slots[2] = craft::Stack::new(craft::PLANKS, 12);
            bx.slots[3] = craft::Stack::new(craft::IRON_BAR, 2);
        }
        // Hang a warning bell beside the square focus post.
        let bell = s.tile(&w.grid.lat, (1, 0));
        if w.is_loaded(bell) && w.get(bell, s.floor) == world::BRICK && w.get(bell, s.floor + 1) == AIR {
            w.set_edit(bell, s.floor + 1, world::COURT_BELL);
        }
        town
    }

    fn grow(&mut self, w: &World, m: &mut Mobs, s: Site) {
        let Some(slot) = self.people.iter().position(|&p| p == 0) else { return };
        let arm = (slot % 6) as u8;
        let bed = if slot == 6 { s.spoke(&w.grid.lat, 0, 0, -1) } else { s.spoke(&w.grid.lat, arm, 1, 0) };
        let k = floor(w, bed, s.floor);
        if self.food < 6 || w.get(bed, k + 1) != world::BED {
            return;
        }
        self.growth += INTERVAL;
        if self.growth >= 30. {
            let kind = if slot == 6 { JOBS[0] } else { JOBS[slot] };
            self.people[slot] = spawn(w, m, kind, bed, k + 2, true);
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
/// Distance in blocks at which a Hexfolk court comes into sight and is marked on the wayglass.
pub(super) const COURT_SIGHT_RANGE: f32 = 96.0;

impl Game {
    /// Record any loaded surface Hexfolk court within sight of any surface player
    /// and sync newly discovered courts to connected LAN guests.
    pub(super) fn update_known_courts(&mut self) {
        if self.realm.id != crate::defs::realms::RealmId::SURFACE {
            return;
        }
        let mut dirs = Vec::new();
        if self.here() {
            dirs.push(self.player.body.dir);
        }
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                if c.realm == crate::defs::realms::RealmId::SURFACE
                    && let Some(b) = &c.body
                {
                    dirs.push(b.dir);
                }
            }
        }
        if dirs.is_empty() {
            return;
        }
        let w = &self.realm.world;
        let spec = w.spec();
        let mut added = false;
        for r in w.loaded_regions() {
            let Some(reg) = w.region(r) else { continue };
            for &site in &reg.sites {
                let centre = site.tile(&w.grid.lat, (0, 0));
                if self.known_courts.contains(&centre) {
                    continue;
                }
                let cdir = w.grid.center(centre);
                if dirs.iter().any(|&d| spec.blocks_between(d, cdir) <= COURT_SIGHT_RANGE) {
                    self.known_courts.insert(centre);
                    added = true;
                }
            }
        }
        if added && let Role::Host(h) = &mut self.role {
            let msg = crate::net::Msg::KnownCourts { courts: self.known_courts.iter().copied().collect() };
            for c in &mut h.clients {
                c.conn.send(&msg);
            }
        }
    }
}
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

/// The layer a creature lands on when it walks from layer `k` of column
/// `from` into column `to`. It walks in at its old height before it steps
/// up or down, so a step down needs headroom in `to` at the old height
/// and a step up needs headroom over `from` at the new one; a lamp over a
/// doorway beside higher ground blocks the way in from that side.
fn passage(w: &World, from: u32, k: i32, to: u32) -> Option<i32> {
    let h = landing(w, to, k)?;
    let head = if h < k { w.get(to, k + 1) } else { w.get(from, h + 1) };
    (!head.is_solid() || head.def().gate).then_some(h)
}

impl Route {
    fn next(&mut self, w: &World, start: u32, y: i32, goal: u32) -> Option<u32> {
        if start == goal {
            return None;
        }
        self.queue.clear();
        self.seen.clear();
        // A creature on the edge of a higher neighbour stands above its own
        // column's floor; plan from the floor it will drop to.
        let y = landing(w, start, y).unwrap_or(y);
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
                let Some(h) = passage(w, t, k, n) else { continue };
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

/// The tile of the bed that belongs to resident `slot`; it is also where
/// that resident goes at night.
fn bed_tile(w: &World, s: Site, slot: usize) -> u32 {
    destination(w, s, slot, -1., false)
}

fn has_bed(w: &World, s: Site, t: u32) -> bool {
    w.get(t, floor(w, t, s.floor) + 1) == world::BED
}

/// A bed for resident `slot` tonight: their own, or else one whose owner is
/// not in the court. `None` means they stay awake at home.
fn free_bed(w: &World, s: Site, slot: usize, present: [bool; 7], taken: (&HashSet<u32>, &[Option<u32>; 7])) -> Option<u32> {
    std::iter::once(slot)
        .chain((0..7).filter(|&o| o != slot && !present[o]))
        .map(|o| bed_tile(w, s, o))
        .find(|&t| has_bed(w, s, t) && !taken.0.contains(&t) && !taken.1.contains(&Some(t)))
}

impl Courts {
    /// The first tile on a walk from layer `y` of `start` to `goal`, if a
    /// walk is found.
    pub fn route_step(&mut self, w: &World, start: u32, y: i32, goal: u32) -> Option<u32> {
        self.route.next(w, start, y, goal)
    }

    /// Whether creature `id` fights in the current raid.
    pub fn in_raid(&self, id: u32) -> bool {
        self.raid.as_ref().is_some_and(|r| r.alive.contains(&id))
    }

    pub(super) fn reserve(&mut self, tile: u32) { self.reserved.insert(tile); }

    /// Permanently clear a dead resident's slot until a new one is raised.
    pub(super) fn resident_died(&mut self, mob_id: u32) {
        for town in self.records.values_mut() {
            for slot in &mut town.people {
                if *slot == mob_id {
                    *slot = 0;
                }
            }
        }
    }

    fn find_courts(&mut self, w: &World, players: &[&Body]) {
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
    }

    pub fn step(
        &mut self,
        w: &mut World,
        m: &mut Mobs,
        storage: &mut storage::Storage,
        players: &[&Body],
        (sun, wet): (Vec3, f32),
        dt: f32,
    ) {
        self.timer -= dt;
        if self.timer > 0. {
            return;
        }
        self.timer = INTERVAL;
        self.reserved.retain(|&tile| w.grid.center(tile).dot(sun) < 0.06);
        self.find_courts(w, players);
        // Raiders in a raid are steered by `raid_ai`.
        let raiding: Vec<u32> = self.raid.as_ref().map_or(Vec::new(), |r| r.alive.clone());
        for m in &mut m.list {
            let chases = m.state.kind.def().behaviour == crate::defs::creatures::Behaviour::Chase || m.state.kind.raider();
            if chases && !raiding.contains(&m.id) {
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
                .or_insert_with(|| Court::settle(w, m, storage, s));
            let light = w.grid.center(id).dot(sun);
            // Raiders head for the nearest resident. Protect the resident
            // in immediate reach even when someone else is closer to the bell.
            let exposure = |i: usize| {
                let dir = m.list[i].body.dir;
                raiding.iter().filter_map(|id| self.indices.get(id))
                    .map(|&j| dir.dot(m.list[j].body.dir))
                    .reduce(f32::max).unwrap_or_else(|| dir.dot(w.grid.center(id)))
            };
            let target = town
                .people
                .iter()
                .filter_map(|id| self.indices.get(id).copied())
                .max_by(|&a, &b| exposure(a).total_cmp(&exposure(b)));
            let alarm = defend(w, m, s, target);
            town.alarm_timer = (town.alarm_timer - INTERVAL).max(0.0);
            town.favor_timer = (town.favor_timer - INTERVAL).max(0.0);
            let raid_here = self.raid.as_ref().is_some_and(|r| r.court == id);
            let shelter = wet > 0.3 || alarm || town.alarm_timer > 0.0 || raid_here;
            town.restock += INTERVAL;
            if town.restock >= 90. {
                town.restock = 0.;
                for left in &mut town.stock {
                    *left = (*left + 1).min(4);
                }
                town.food = town.food.saturating_sub(1);
            }
            town.grow(w, m, s);
            let present = town.people.map(|id| self.indices.contains_key(&id));
            let living = present.iter().filter(|&&p| p).count();
            if living >= super::construct::COURT_WARDEN_MIN_RESIDENTS {
                let cdir = w.grid.center(id);
                let has_warden = m.list.iter().any(|mob| {
                    mob.state.kind == Kind::IronWarden
                        && w.spec().blocks_between(mob.body.dir, cdir) < super::construct::COURT_WARDEN_RADIUS
                });
                let cd = self.guard_cd.entry(id).or_insert(0.0);
                if has_warden {
                    *cd = super::construct::COURT_WARDEN_CD;
                } else {
                    *cd = (*cd - INTERVAL).max(0.0);
                    if *cd <= 0.0 {
                        let spot = s.tile(&w.grid.lat, (0, 1));
                        if w.is_loaded(spot) {
                            let y = floor(w, spot, s.floor) + 1;
                            if w.get(spot, y) == AIR && w.get(spot, y + 1) == AIR {
                                spawn(w, m, Kind::IronWarden, spot, y, false);
                                *cd = super::construct::COURT_WARDEN_CD;
                            }
                        }
                    }
                }
            }
            let mut claimed = [None; 7];
            for (slot, id) in town.people.iter().enumerate() {
                let Some(&i) = self.indices.get(id) else {
                    continue;
                };
                let mob = &mut m.list[i];
                let mut goal = destination(w, s, slot, light, shelter);
                if self.reserved.contains(&goal) {
                    mob.state.waypoint = None;
                    mob.state.charge = 0.;
                    continue;
                }
                let bed = (light < 0.).then(|| free_bed(w, s, slot, present, (&self.reserved, &claimed))).flatten();
                claimed[slot] = bed;
                goal = bed.unwrap_or(goal);
                let y = mob.body.y.round() as i32;
                let next = self.route.next(w, mob.body.tile, y, goal);
                mob.state.waypoint = next;
                // The sun is read at the bed itself, so a resident gets up as
                // soon as it is light there, even if the court's centre is not.
                let dark = w.grid.center(goal).dot(sun) < 0.;
                mob.state.charge = if dark && bed == Some(mob.body.tile) { 1. } else { 0. };
                if let Some(t) = next
                    && let Some(k) = landing(w, t, y)
                    && w.get(t, k) == world::SHUTTER
                {
                    w.set_edit(t, k, world::Voxel::new(world::SHUTTER, 1));
                } else if shelter && next.is_none() && (alarm || town.alarm_timer > 0.0 || raid_here) {
                    // Sheltered indoors during an alarm: close any open doorway shutter nearby.
                    for n in w.grid.neighbors(mob.body.tile) {
                        if w.is_loaded(n) && w.voxel(n, y) == world::Voxel::new(world::SHUTTER, 1) {
                            w.set_edit(n, y, world::Voxel::new(world::SHUTTER, 0));
                        }
                    }
                }
            }
        }
    }
}

// Pick one exposed resident per court. Threat handling is linear in the
// intruders, with no per-attacker search through the population.
fn defend(w: &World, m: &mut Mobs, s: Site, target: Option<usize>) -> bool {
    let t = s.tile(&w.grid.lat, (0, 0));
    let center = w.grid.center(t);
    let focused = w.get(t, s.floor + 8) == world::LAMP;
    let armed = w.get(t, s.floor + 3) == world::LAMP;
    let victim = target
        .and_then(|i| m.list.get(i))
        .map(|m| (m.body.tile, m.body.dir, m.body.y));
    let mut alarm = false;
    let mut hit = None;
    for intruder in m.list.iter_mut().filter(|m| m.state.kind.hostile()) {
        let d = w.spec().blocks_between(intruder.body.dir, center);
        if d > 13. || (intruder.body.y - s.floor as f32).abs() > 6. {
            continue;
        }
        alarm = true;
        if let Some((tile, dir, y)) = victim {
            let reach = w.spec().blocks_between(intruder.body.dir, dir);
            if !intruder.state.kind.raider() {
                intruder.state.waypoint = Some(tile);
            }
            if reach < 1.3 && (y - intruder.body.y).abs() < 1.4 {
                hit = Some(combat::Blow {
                    damage: intruder.state.kind.def().attack.damage,
                    knockback: 2.,
                    from: intruder.body.dir,
                });
            }
        }
        if armed && (focused || d < 10.) {
            // The ward scorches raid armour until the metal shields
            // the wearer. A player can finish the fight.
            let raider = intruder.state.kind.raider();
            let damage = if focused { 3.2 } else { 1.6 };
            if raider {
                let remaining = (intruder.state.health - 4.).max(0.);
                if remaining == 0. { continue; }
                intruder.state.health -= remaining.min(damage * 0.25);
            } else {
                intruder.state.health -= damage;
            }
            intruder.state.hurt_flash = 0.14;
        }
    }
    if let (Some(i), Some(blow)) = (target, hit) {
        m.strike(w.spec(), i, &blow);
    }
    alarm
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn families_leave_through_the_door_and_return_in_rain() {
        let mut w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let s = w
            .loaded_regions()
            .find_map(|r| w.region(r)?.sites.first().copied())
            .unwrap();
        let t = s.tile(&w.grid.lat, (0, 0));
        let dir = w.grid.center(t);
        let mut courts = Courts::default();
        let p = Body::new(&w, dir, s.floor as f32 + 4., 0.3, 1.8);
        let mut mobs = Mobs::new(17);
        let mut storage = storage::Storage::default();
        for wet in [0., 1.] {
            let sun = planet::tangent_frame(dir).0 * 0.98 + dir * 0.2;
            for _ in 0..720 {
                courts.step(&mut w, &mut mobs, &mut storage, &[&p], (sun, wet), 1. / 60.);
                mobs.update_safe(&w, &[&p], &[0.], sun, &mobs::Spawning::OFF, 1. / 60.);
            }
            for (arm, &id) in courts.records[&t].people[..6].iter().enumerate() {
                let m = &mobs.list[mobs.index_of(id).unwrap()];
                let goal = destination(&w, s, arm, 0.2, wet > 0.);
                assert_eq!(
                    m.body.tile, goal,
                    "spoke {arm}, wet {wet}, layer {}, target floor {}",
                    m.body.y, s.floor
                );
            }
        }
    }
    #[test]
    fn residents_leave_a_claimed_bed_alone_until_the_next_night() {
        let mut w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let s = w.loaded_regions().find_map(|r| w.region(r)?.sites.first().copied()).unwrap();
        let t = s.tile(&w.grid.lat, (0, 0));
        let home = destination(&w, s, 0, -1., false);
        let up = w.grid.center(t);
        let p = Body::new(&w, up, s.floor as f32 + 4., 0.3, 1.8);
        let mut courts = Courts::default();
        let mut mobs = Mobs::new(17);
        let mut storage = storage::Storage::default();
        courts.reserve(home);
        for (sun, asleep) in [(-up, false), (up, false), (-up, true)] {
            for _ in 0..300 {
                courts.step(&mut w, &mut mobs, &mut storage, &[&p], (sun, 0.), STEP);
                mobs.update_safe(&w, &[&p], &[0.], sun, &mobs::Spawning::OFF, STEP);
            }
            let resident = &mobs.list[mobs.index_of(courts.records[&t].people[0]).unwrap()];
            assert_eq!(resident.asleep(), asleep);
        }
        assert!(courts.reserved.is_empty());
    }

    fn night_court() -> (World, Site, Courts, Mobs, Body) {
        let w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let s = w.loaded_regions().find_map(|r| w.region(r)?.sites.first().copied()).unwrap();
        let up = w.grid.center(s.tile(&w.grid.lat, (0, 0)));
        let p = Body::new(&w, up, s.floor as f32 + 4., 0.3, 1.8);
        (w, s, Courts::default(), Mobs::new(17), p)
    }

    fn run(w: &mut World, courts: &mut Courts, mobs: &mut Mobs, p: &Body, sun: Vec3, steps: usize) {
        let mut storage = storage::Storage::default();
        for _ in 0..steps {
            courts.step(w, mobs, &mut storage, &[p], (sun, 0.), STEP);
            mobs.update_safe(w, &[p], &[0.], sun, &mobs::Spawning::OFF, STEP);
        }
    }

    fn remove_bed(w: &mut World, s: Site, slot: usize) {
        let t = bed_tile(w, s, slot);
        let k = floor(w, t, s.floor) + 1;
        assert_eq!(w.get(t, k), world::BED);
        w.set_edit(t, k, AIR);
    }

    #[test]
    fn a_resident_without_a_bed_takes_a_spare_one_or_stays_awake() {
        let (mut w, s, mut courts, mut mobs, p) = night_court();
        let t = s.tile(&w.grid.lat, (0, 0));
        let night = -w.grid.center(t);
        remove_bed(&mut w, s, 0);
        run(&mut w, &mut courts, &mut mobs, &p, night, 900);
        let people = courts.records[&t].people;
        let asleep = |mobs: &Mobs, slot: usize| mobs.list[mobs.index_of(people[slot]).unwrap()].asleep();
        assert!(asleep(&mobs, 0), "the child's bed is free while there is no child");
        assert_eq!(mobs.list[mobs.index_of(people[0]).unwrap()].body.tile, bed_tile(&w, s, 6));
        remove_bed(&mut w, s, 6);
        run(&mut w, &mut courts, &mut mobs, &p, night, 60);
        assert!(!asleep(&mobs, 0), "no bed is left, so nobody lies on the floor");
        assert!(asleep(&mobs, 2));
    }

    #[test]
    fn a_resident_walks_to_a_spare_bed_in_another_house() {
        for gone in 1..6 {
            let (mut w, s, mut courts, mut mobs, p) = night_court();
            let t = s.tile(&w.grid.lat, (0, 0));
            let night = -w.grid.center(t);
            remove_bed(&mut w, s, 0);
            remove_bed(&mut w, s, 6);
            run(&mut w, &mut courts, &mut mobs, &p, night, 1);
            let people = courts.records[&t].people;
            let i = mobs.index_of(people[gone]).unwrap();
            mobs.list.remove(i);
            run(&mut w, &mut courts, &mut mobs, &p, night, 1800);
            let m = &mobs.list[mobs.index_of(people[0]).unwrap()];
            assert_eq!(m.body.tile, bed_tile(&w, s, gone), "resident 0 reached the bed of house {gone}, at {} {}", m.body.tile, m.body.y);
            assert!(m.asleep());
        }
    }

    #[test]
    fn residents_get_up_when_it_is_light_at_their_bed() {
        let (mut w, s, mut courts, mut mobs, p) = night_court();
        let t = s.tile(&w.grid.lat, (0, 0));
        let centre = w.grid.center(t);
        let bed = w.grid.center(bed_tile(&w, s, 0));
        run(&mut w, &mut courts, &mut mobs, &p, -centre, 900);
        let id = courts.records[&t].people[0];
        assert!(mobs.list[mobs.index_of(id).unwrap()].asleep());
        // Dawn reaches the bed before the middle of the court.
        let sideways = (bed - centre).normalize();
        let sun = (sideways - centre * 0.02).normalize();
        assert!(sun.dot(centre) < 0. && sun.dot(bed) > 0.);
        run(&mut w, &mut courts, &mut mobs, &p, sun, 30);
        assert!(!mobs.list[mobs.index_of(id).unwrap()].asleep());
    }

    #[test]
    fn half_the_new_courts_house_a_flask_steeper_beside_a_steeper() {
        let mut w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let sites: Vec<Site> = w.loaded_regions().flat_map(|r| w.region(r).unwrap().sites.clone()).collect();
        let mut m = Mobs::new(7);
        let mut st = storage::Storage::default();
        let mut seen = [0; 2];
        for s in sites {
            assert_eq!(s.steeper_arm(w.seed, 13), None, "older worlds keep their dye vats");
            let steeper = s.steeper_arm(w.seed, w.gen_version);
            let town = Court::settle(&mut w, &mut m, &mut st, s);
            let kind = |slot: usize| m.list[m.index_of(town.people[slot]).unwrap()].state.kind;
            let t = s.spoke(&w.grid.lat, 4, 0, 1);
            let station = w.get(t, floor(&w, t, s.floor) + 1);
            if steeper == Some(4) {
                assert_eq!((kind(4), station), (Kind::FlaskSteeper, world::STEEPER));
            } else {
                assert_eq!((kind(4), station), (Kind::BloomDyer, world::DYE));
            }
            assert!((0..6).filter(|&slot| slot != 4).all(|slot| kind(slot) == JOBS[slot]));
            seen[usize::from(steeper.is_some())] += 1;
        }
        assert!(seen[0] > 0 && seen[1] > 0, "courts with and without a steeper: {seen:?}");
    }

    #[test]
    fn court_routine_and_ward() {
        let mut w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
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
        let mut st = storage::Storage::default();
        let mut town = Court::settle(&mut w, &mut m, &mut st, s);
        let store = s.tile(&w.grid.lat, (-4, -4));
        assert_eq!(w.get(store, s.floor + 1), world::CRATE);
        assert!(st.slots_at((store, s.floor + 1), 18)[0].is_some());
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
        let exposed = m.index_of(town.people[0]).unwrap();
        m.list[exposed].body = Body::new(&w,w.grid.center(meet),(s.floor+1) as f32,0.24,1.63);
        let full = m.list[exposed].state.health;
        assert!(defend(&w, &mut m, s, Some(exposed)));
        assert!(m.list[exposed].state.health < full);
        assert_eq!(m.list[i].state.waypoint, Some(meet));
        for _ in 0..12 {
            assert!(defend(&w, &mut m, s, None));
        }
        assert!(m.list[i].state.health <= 0.);
    }
}
