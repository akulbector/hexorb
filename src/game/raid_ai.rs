//! How raiders move during a court raid, on the host or in solo play.
//!
//! Every half second each raider picks a target: a player near it, else the
//! nearest resident (who is usually indoors, so the raider walks to that
//! house's door), else the court's centre with its bell and lamp. It walks
//! the court route there, which goes round walls and up and down steps, and
//! beats on a closed door until it opens. A raider that strays past the
//! leash walks back to the centre. A slingraider stops to throw while a
//! player is inside its throwing range and walks closer when not.
//!
//! When a wave has gone on for `MARK_SECS` the raiders left are marked on
//! every player's screen, and any that are far from the court or have not
//! moved for a while are put back near it.

use super::raid::{Raid, spawn_spot_floor};
use super::*;
use crate::defs::creatures::Behaviour;

/// Seconds between route choices for one raider.
const THINK_SECS: f32 = 0.5;
/// A raider goes for a player within this many blocks of it.
const NOTICE: f32 = 14.0;
/// Raiders farther than this many blocks from the court's centre walk back.
const LEASH: f32 = 22.0;
/// Seconds into a wave before the raiders left are marked.
pub(super) const MARK_SECS: f32 = 45.0;
/// Seconds a raider may stand still while trying to walk before it is put
/// back near the court.
const STUCK_SECS: f32 = 8.0;
/// Seconds a raider beats on a closed door before it opens.
const BASH_SECS: f32 = 2.0;
/// After marking, raiders farther than this many blocks are put back.
const FAR: f32 = 26.0;
/// A melee raider this close to a player fights instead of walking.
const CLOSE: f32 = 2.2;

/// Height above the court floor at which a raider is treated as perched on a roof or ledge.
const ROOF_HEIGHT: f32 = 2.5;

/// A raider within `OVER` blocks of a resident, sideways, and more than
/// `OVER_RISE` layers above it stands on a roof over the resident's head.
const OVER: f32 = 1.5;
const OVER_RISE: f32 = 2.5;

/// A court resident a raider may go for.
struct Resident {
    id: u32,
    dir: Vec3,
    tile: u32,
    y: f32,
}

/// What the host remembers about one raider between steps. It is not saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Steer {
    /// where it was when it last made headway
    last: Vec3,
    /// seconds without headway while trying to walk
    still: f32,
    /// seconds spent perched on a roof, an unreachable ledge or a roof
    /// over a resident
    stranded: f32,
    /// residents it stood over without reaching, which it no longer seeks
    skip: Vec<u32>,
    /// whether its last choice was to stand and fight
    fighting: bool,
    /// seconds spent beating on the door in front of it
    bash: f32,
    /// seconds until it chooses its route again
    think: f32,
}

/// Where a raider is going this half second.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    /// stand and fight the player where it is
    Fight,
    /// walk to this tile
    Walk(u32),
}

/// The player nearest a raider.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Foe {
    tile: u32,
    /// blocks away
    dist: f32,
    /// layers above the raider
    rise: f32,
    /// nothing solid lies between the raider's eyes and the player's chest
    sees: bool,
}

/// Choose the goal of a raider that is `from_centre` blocks from the court
/// tile `court`, given the nearest player and the tile of the nearest
/// resident.
fn choose(ranged: bool, reach: f32, from_centre: f32, foe: Option<Foe>, resident: Option<u32>, court: u32) -> Goal {
    if from_centre > LEASH {
        return Goal::Walk(court);
    }
    if let Some(f) = foe {
        // A slingraider throws from inside its range and backs off on its
        // own when the player is too close.
        let fight = if ranged { f.sees && f.dist <= reach * 0.9 } else { f.dist < CLOSE && f.rise.abs() < 1.6 };
        return if fight { Goal::Fight } else { Goal::Walk(f.tile) };
    }
    Goal::Walk(resident.unwrap_or(court))
}

impl Game {
    /// Steer the raiders of `raid` for one step of `dt` seconds.
    pub(super) fn steer_raiders(&mut self, raid: &mut Raid, dt: f32) {
        raid.elapsed += dt;
        raid.steer.retain(|id, _| raid.alive.contains(id));
        let spec = self.realm.world.spec().clone();
        let centre = self.realm.world.grid.center(raid.court);
        let mut players: Vec<(Vec3, u32, f32)> = Vec::new();
        if self.here() {
            let b = &self.player.body;
            players.push((b.dir, b.tile, b.y));
        }
        if let Role::Host(h) = &self.role {
            for c in h.clients.iter().filter(|c| c.realm == crate::defs::realms::RealmId::SURFACE) {
                if let Some(b) = &c.body {
                    players.push((b.dir, b.tile, b.y));
                }
            }
        }
        if self.creative { players.clear(); }
        players.retain(|p| spec.blocks_between(p.0, centre) <= LEASH + NOTICE);
        let residents: Vec<Resident> = self.realm.courts.records.get(&raid.court).map_or(Vec::new(), |town| {
            town.people
                .iter()
                .filter_map(|&id| Some((id, self.realm.mobs.index_of(id)?)))
                .map(|(id, i)| {
                    let b = &self.realm.mobs.list[i].body;
                    Resident { id, dir: b.dir, tile: b.tile, y: b.y }
                })
                .collect()
        });
        let marked = raid.elapsed > MARK_SECS;
        for (n, &id) in raid.alive.iter().enumerate() {
            let Some(i) = self.realm.mobs.index_of(id) else { continue };
            let (dir, tile, y, kind) = {
                let m = &self.realm.mobs.list[i];
                (m.body.dir, m.body.tile, m.body.y, m.state.kind)
            };
            let st = raid.steer.entry(id).or_insert_with(|| Steer { last: dir, ..Default::default() });
            if st.fighting || spec.blocks_between(st.last, dir) > 0.6 {
                st.last = dir;
                st.still = 0.0;
            } else {
                st.still += dt;
            }
            let high = y > raid.floor as f32 + ROOF_HEIGHT;
            let on_roof = {
                let fy = y.floor() as i32;
                high && fy >= 3 && !self.realm.world.get(tile, fy - 2).is_solid()
            };
            let from_centre = spec.blocks_between(dir, centre);
            // standing on the roof over a resident it cannot get at
            let over = residents.iter().find(|r| spec.blocks_between(dir, r.dir) < OVER && y - r.y > OVER_RISE).map(|r| r.id);
            if !st.fighting && (on_roof || over.is_some()) {
                st.stranded += dt;
            } else {
                st.stranded = 0.0;
            }
            if (marked && (from_centre > FAR || on_roof || high)) || st.still > STUCK_SECS || st.stranded > STUCK_SECS {
                let seed = self.world_seed ^ u64::from(id).wrapping_mul(0x9E37) ^ self.sim_steps ^ n as u64;
                if let Some((t, k)) = spawn_spot_floor(&self.realm.world, raid.court, raid.floor, 5, 9, seed)
                    .or_else(|| spawn_spot_floor(&self.realm.world, raid.court, raid.floor, 3, 12, seed ^ 71))
                {
                    let m = &mut self.realm.mobs.list[i];
                    m.body = player::Body::new(&self.realm.world, self.realm.world.grid.center(t), k as f32 + 0.05, m.body.half_w, m.body.height);
                    m.state.waypoint = Some(raid.court);
                    let mut skip = std::mem::take(&mut st.skip);
                    if st.stranded > STUCK_SECS && let Some(r) = over {
                        skip.push(r);
                    }
                    *st = Steer { last: m.body.dir, skip, ..Default::default() };
                }
                continue;
            }
            st.think -= dt;
            if st.think > 0.0 {
                continue;
            }
            st.think = THINK_SECS;
            let def = kind.def();
            let foe = players
                .iter()
                .filter(|p| spec.blocks_between(dir, p.0) < NOTICE)
                .min_by(|a, b| spec.blocks_between(dir, a.0).total_cmp(&spec.blocks_between(dir, b.0)))
                .map(|&(pd, pt, py)| {
                    let eye = spec.radius(y + def.height * 0.85) * dir;
                    let chest = spec.radius(py + 1.0) * pd;
                    let gap = chest - eye;
                    let sees = super::actions::solid_distance(&self.realm.world, eye, gap.normalize_or_zero(), gap.length(), tile).is_none();
                    Foe { tile: pt, dist: spec.blocks_between(dir, pd), rise: py - y, sees }
                });
            let resident = residents
                .iter()
                .filter(|r| !st.skip.contains(&r.id))
                .min_by(|a, b| spec.blocks_between(dir, a.dir).total_cmp(&spec.blocks_between(dir, b.dir)))
                .map(|r| r.tile);
            let goal = choose(def.behaviour == Behaviour::Lob, def.attack.reach, from_centre, foe, resident, raid.court);
            let (next, fighting) = match goal {
                Goal::Fight => (None, true),
                Goal::Walk(t) => {
                    let step = self.realm.courts.route_step(&self.realm.world, tile, y.round() as i32, t);
                    // No route found: head straight for it and jump at walls.
                    (Some(step.unwrap_or(t)).filter(|&s| s != tile), false)
                }
            };
            st.fighting = fighting;
            self.realm.mobs.list[i].state.waypoint = next;
            st.bash = match next.and_then(|t| closed_door(&self.realm.world, tile, y.round() as i32, t)) {
                Some(k) if st.bash + THINK_SECS >= BASH_SECS => {
                    let t = next.unwrap_or(tile);
                    self.realm.world.set_edit(t, k, world::Voxel::new(world::SHUTTER, 1));
                    0.0
                }
                Some(_) => st.bash + THINK_SECS,
                None => 0.0,
            };
        }
    }

    /// Draw a mark over each raider left once a wave has gone on long enough,
    /// so the last ones can be found through walls. Marks for raiders off
    /// screen sit at the screen's edge on their side.
    pub(super) fn draw_raider_marks(&self, hud: &mut Hud) {
        let Some(raid) = &self.realm.courts.raid else { return };
        if raid.elapsed <= MARK_SECS || self.travel.is_some() {
            return;
        }
        let spec = self.realm.world.spec();
        let (vp, ..) = self.camera(hud.w / hud.h.max(1.0));
        let s = hud.scale;
        let r = 6.0 * s;
        for &id in &raid.alive {
            let Some(i) = self.realm.mobs.index_of(id) else { continue };
            let m = &self.realm.mobs.list[i];
            let head = m.body.world_at(spec, m.body.height + 0.4);
            let (x, y, edge) = hud::screen_mark(hud, vp, head, r * 2.0);
            let alpha = if edge { 0.7 } else { 0.95 };
            hud::diamond(hud, x, y, r + 2.0 * s, [0.08, 0.02, 0.03, alpha]);
            hud::diamond(hud, x, y, r, [0.95, 0.20, 0.22, alpha]);
        }
    }
}

/// The layer of a closed door in column `to` that a raider at layer `k` of
/// column `from` walks into, if `to` is beside `from` and holds one.
fn closed_door(w: &World, from: u32, k: i32, to: u32) -> Option<i32> {
    if !w.grid.neighbors(from).contains(&to) {
        return None;
    }
    let closed = world::Voxel::new(world::SHUTTER, 0);
    [k, k + 1, k - 1].into_iter().find(|&y| w.voxel(to, y) == closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raiders_choose_players_then_residents_then_the_court_and_stay_on_the_leash() {
        let (court, res, foe) = (1, 2, 3);
        let at = |dist: f32, rise: f32, sees: bool| Some(Foe { tile: foe, dist, rise, sees });
        // Past the leash it walks home whatever is near.
        assert_eq!(choose(false, 1.5, LEASH + 1.0, at(1.0, 0.0, true), Some(res), court), Goal::Walk(court));
        // A melee raider fights a player beside it and walks to one farther off.
        assert_eq!(choose(false, 1.5, 5.0, at(1.5, 0.0, true), Some(res), court), Goal::Fight);
        assert_eq!(choose(false, 1.5, 5.0, at(8.0, 0.0, true), Some(res), court), Goal::Walk(foe));
        // A player on a roof above is walked toward, not fought.
        assert_eq!(choose(false, 1.5, 5.0, at(1.5, 3.0, true), Some(res), court), Goal::Walk(foe));
        // A slingraider throws inside its range when it can see the player,
        // and walks closer from outside its range or round a wall.
        assert_eq!(choose(true, 12.0, 5.0, at(8.0, 0.0, true), Some(res), court), Goal::Fight);
        assert_eq!(choose(true, 12.0, 5.0, at(3.0, 0.0, true), Some(res), court), Goal::Fight);
        assert_eq!(choose(true, 12.0, 5.0, at(8.0, 0.0, false), Some(res), court), Goal::Walk(foe));
        assert_eq!(choose(true, 12.0, 5.0, at(13.5, 0.0, true), Some(res), court), Goal::Walk(foe));
        // With nobody near it goes for a resident, then the court.
        assert_eq!(choose(false, 1.5, 5.0, None, Some(res), court), Goal::Walk(res));
        assert_eq!(choose(true, 12.0, 5.0, None, None, court), Goal::Walk(court));
    }

    /// Play a whole raid with a scripted player in iron armour and an iron
    /// sword. It walks to the nearest raider and swings whenever the sword is
    /// ready, and does nothing cleverer. Returns the lowest health it had,
    /// or the wave it died on.
    fn fight_a_raid(g: &mut Game) -> Result<f32, u8> {
        g.inv = Inventory::new();
        for item in [craft::IRON_HELM, craft::IRON_CUIRASS, craft::IRON_GREAVES, craft::IRON_BOOTS] {
            g.inv.add(item, 1);
            let idx = (0..craft::INV_SLOTS).find(|&i| g.inv.slot(i).is_some_and(|s| s.item == item)).unwrap();
            g.inv.equip(idx);
        }
        g.inv.add(craft::IRON_SWORD, 1);
        g.hotbar = g.inv.find_in_hotbar(craft::IRON_SWORD).unwrap();
        g.inv.add(craft::RAID_BANNER, 1);
        let dt = STEP;
        let mut lowest = MAX_HEALTH;
        let mut ready = 0.0f32;
        let mut started = false;
        for _ in 0..(900.0 / dt) as usize {
            let sun = g.sun_dir();
            g.realm.courts.step(&mut g.realm.world, &mut g.realm.mobs, &mut g.realm.storage, &[&g.player.body], (sun, 0.0), dt);
            g.update_mobs(dt, false);
            g.update_shots(dt);
            g.step_raids(dt);
            g.player.health += g.recovery.step(dt, g.player.health, MAX_HEALTH, g.needs.vitals.food);
            lowest = lowest.min(g.player.health);
            g.sim_steps += 1;
            let Some(raid) = &g.realm.courts.raid else {
                if started {
                    return Ok(lowest);
                }
                continue;
            };
            started = true;
            if g.player.health <= 0.0 {
                return Err(raid.wave);
            }
            let spec = g.realm.world.spec();
            let me = g.player.body.dir;
            let nearest = raid
                .alive
                .iter()
                .filter_map(|&id| g.realm.mobs.index_of(id))
                .min_by(|&a, &b| spec.blocks_between(me, g.realm.mobs.list[a].body.dir).total_cmp(&spec.blocks_between(me, g.realm.mobs.list[b].body.dir)));
            ready -= dt;
            let mut input = player::Input::none();
            if let Some(i) = nearest {
                let there = g.realm.mobs.list[i].body.dir;
                let d = spec.blocks_between(me, there);
                let (tile, y) = (g.player.body.tile, g.player.body.y.round() as i32);
                let step = g.realm.courts.route_step(&g.realm.world, tile, y, g.realm.mobs.list[i].body.tile);
                g.player.heading = mobs::toward(me, step.map_or(there, |t| g.realm.world.grid.center(t)));
                if d < 2.4 && (g.realm.mobs.list[i].body.y - g.player.body.y).abs() < 1.6 {
                    if ready <= 0.0 {
                        let blow = combat::armed(&g.inv, g.hotbar, false, me);
                        g.strike_mob(i, blow);
                        g.recovery.fought();
                        ready = g.inv.cooldown(g.hotbar);
                    }
                } else {
                    input.forward = 1.0;
                    input.jump = g.player.body.blocked;
                }
            }
            g.move_player(&input, dt, false);
        }
        Err(0)
    }

    #[test]
    fn watching_a_raid_costs_residents_and_earns_no_reward() {
        for waves in [3, 4] {
            let (mut g, t) = super::super::raid::tests::court_game();
            let people = g.realm.courts.records[&t].people;
            let initial = people.iter().filter(|&&id| id != 0).count();
            g.creative = true;
            g.inv = Inventory::new();
            g.realm.courts.raid = Some(Raid::start(t, g.player.body.y.floor() as i32 - 1, waves));
            for _ in 0..(180. / STEP) as usize {
                let sun = g.sun_dir();
                g.realm.courts.step(&mut g.realm.world, &mut g.realm.mobs, &mut g.realm.storage, &[&g.player.body], (sun, 0.), STEP);
                g.update_mobs(STEP, false);
                g.update_shots(STEP);
                g.step_raids(STEP);
                g.sim_steps += 1;
                if g.realm.courts.raid.is_none() { break; }
            }
            let left = people.iter().filter(|&&id| id != 0 && g.realm.mobs.index_of(id).is_some()).count();
            assert!(left < initial, "{left} of {initial} survived");
            assert_eq!(g.inv.count(craft::GLIMMER), 0);
        }
    }

    #[test]
    fn a_careful_player_in_iron_gear_wins_a_three_wave_raid() {
        let (mut g, _) = super::super::raid::tests::court_game();
        let lowest = fight_a_raid(&mut g).unwrap_or_else(|wave| panic!("the player died on wave {wave}"));
        assert!(lowest > 2.0, "the raid was won with {lowest} health at the lowest");
        assert!(g.inv.count(craft::GLIMMER) >= 3, "reward given");
    }

    #[test]
    fn a_long_wave_marks_its_raiders_and_brings_far_ones_back() {
        let (mut g, _) = super::super::raid::tests::court_game();
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        g.step_raids(4.0);
        let mut raid = g.realm.courts.raid.take().unwrap();
        let id = raid.alive[0];
        let i = g.realm.mobs.index_of(id).unwrap();
        // Put one raider far out on the other side of the planet's face.
        let centre = g.realm.world.grid.center(raid.court);
        let spec = g.realm.world.spec().clone();
        let far = glam::Quat::from_axis_angle(planet::tangent_frame(centre).0, spec.angle(40.0)) * centre;
        let k = g.realm.world.surface_height(g.realm.world.grid.locate(far)) as f32 + 1.05;
        let m = &mut g.realm.mobs.list[i];
        m.body = player::Body::new(&g.realm.world, far, k, m.body.half_w, m.body.height);
        g.steer_raiders(&mut raid, 1.0);
        let m = &g.realm.mobs.list[i];
        assert!(spec.blocks_between(m.body.dir, centre) > 30.0, "not moved before the mark time");
        assert_eq!(m.state.waypoint.map(|t| t == raid.court), Some(true), "it walks back on its leash");
        raid.elapsed = MARK_SECS + 1.0;
        g.steer_raiders(&mut raid, 0.1);
        let m = &g.realm.mobs.list[g.realm.mobs.index_of(id).unwrap()];
        assert!(spec.blocks_between(m.body.dir, centre) < 12.0, "a far raider is put back near the court");
    }

    #[test]
    fn a_raider_beats_a_closed_door_open() {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::default_size()), 50);
        let from = 400;
        let to = w.grid.neighbors(from)[0];
        w.set_edit(to, 51, world::Voxel::new(world::SHUTTER, 0));
        assert_eq!(closed_door(&w, from, 51, to), Some(51));
        assert_eq!(closed_door(&w, from, 51, from), None);
        w.set_edit(to, 51, world::Voxel::new(world::SHUTTER, 1));
        assert_eq!(closed_door(&w, from, 51, to), None, "an open door needs no beating");
    }

    #[test]
    fn a_raider_stuck_on_a_house_roof_recovers_to_the_court_ground() {
        let (mut g, court) = super::super::raid::tests::court_game();
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        g.step_raids(4.0);
        let mut raid = g.realm.courts.raid.take().unwrap();
        let id = raid.alive[0];
        // Build a small house roof near the court (hollow inside, roof 4 blocks above floor).
        let roof_t = g.realm.world.grid.ring(court, 6).into_iter().find(|&t| t != court).unwrap();
        let floor = raid.floor;
        for k in (floor + 1)..=(floor + 3) {
            g.realm.world.set_edit(roof_t, k, world::AIR);
        }
        g.realm.world.set_edit(roof_t, floor + 4, world::PLANKS);
        for k in (floor + 5)..=(floor + 7) {
            g.realm.world.set_edit(roof_t, k, world::AIR);
        }
        let i = g.realm.mobs.index_of(id).unwrap();
        let m = &mut g.realm.mobs.list[i];
        m.body = player::Body::new(&g.realm.world, g.realm.world.grid.center(roof_t), (floor + 5) as f32 + 0.05, m.body.half_w, m.body.height);
        // Step past STUCK_SECS even while the raider paces or sits directly on the roof.
        for _ in 0..100 {
            g.steer_raiders(&mut raid, 0.1);
        }
        let m = &g.realm.mobs.list[g.realm.mobs.index_of(id).unwrap()];
        assert!(
            m.body.y <= floor as f32 + 2.5,
            "raider on roof (floor={floor}) must recover down to court ground, still at y={}",
            m.body.y
        );
        let d = g.realm.world.spec().blocks_between(m.body.dir, g.realm.world.grid.center(court));
        assert!(d <= 14.0, "recovered raider must be near the court edge, dist={d}");
    }

    /// The resident a raider stands on the roof over, if any.
    fn over_resident(g: &Game, court: u32, m: &mobs::Mob) -> Option<u32> {
        let spec = g.realm.world.spec();
        g.realm.courts.records[&court].people.iter().copied().find(|&id| {
            g.realm.mobs.index_of(id).is_some_and(|i| {
                let r = &g.realm.mobs.list[i].body;
                spec.blocks_between(m.body.dir, r.dir) < OVER && m.body.y - r.y > OVER_RISE
            })
        })
    }

    #[test]
    fn raiders_on_a_generated_roof_over_residents_climb_down_and_the_raid_ends() {
        // The court nearest the start of Small 42, built on a slope: its houses
        // sit low, so their two-block roofs are level with the court floor.
        let mut g = Game::new(World::generate(Grid::new(planet::SIZES[0].spec()), 42, 4), GameOpts { smoke: true });
        let start = g.player.body.dir;
        let spec = g.realm.world.spec().clone();
        let grid = &g.realm.world.grid;
        let (court, floor) = g.realm.world.loaded_regions()
            .filter_map(|r| g.realm.world.region(r))
            .flat_map(|r| r.sites.iter().map(|s| (s.tile(&grid.lat, (0, 0)), s.floor)))
            .min_by(|a, b| spec.blocks_between(start, grid.center(a.0)).total_cmp(&spec.blocks_between(start, grid.center(b.0))))
            .unwrap();
        let centre = grid.center(court);
        // A Creative player flies above the court, as in the hand test.
        g.player = Player::new(&g.realm.world, centre, floor as f32 + 12.0);
        g.player.flying = true;
        g.creative = true;
        let sun = g.sun_dir();
        g.realm.courts.step(&mut g.realm.world, &mut g.realm.mobs, &mut g.realm.storage, &[&g.player.body], (sun, 0.0), 1.0);
        g.realm.courts.raid = Some(Raid::start(court, g.realm.world.surface_height(court), 3));
        let mut over: std::collections::HashMap<u32, f32> = Default::default();
        let (mut longest, mut perched) = (0.0f32, 0);
        let mut ended = false;
        for _ in 0..(240. / STEP) as usize {
            let sun = g.sun_dir();
            g.realm.courts.step(&mut g.realm.world, &mut g.realm.mobs, &mut g.realm.storage, &[&g.player.body], (sun, 0.), STEP);
            g.update_mobs(STEP, false);
            g.update_shots(STEP);
            g.step_raids(STEP);
            g.sim_steps += 1;
            let Some(raid) = &g.realm.courts.raid else {
                ended = true;
                break;
            };
            for &id in &raid.alive {
                let Some(i) = g.realm.mobs.index_of(id) else { continue };
                let time = over.entry(id).or_default();
                if over_resident(&g, court, &g.realm.mobs.list[i]).is_some() {
                    perched += 1;
                    *time += STEP;
                    longest = longest.max(*time);
                } else {
                    *time = 0.0;
                }
            }
        }
        assert!(perched > 0, "the raiders climb onto a roof over a resident, so this tests the case");
        assert!(longest <= STUCK_SECS + 1.0, "a raider stood {longest} s over a resident");
        assert!(ended, "the raid moves on and ends");
    }
}
