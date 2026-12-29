//! Court raids: roaming raider captains drop marked banners and mark players
//! who defeat them. Entering a Hexfolk court while marked or carrying a banner
//! starts a multi-wave raid (three to five waves by difficulty). Residents run
//! indoors when warned by a court bell or an active raid, and resident deaths
//! stay permanent until new ones are raised. Winning grants rewards and better
//! trade prices for ten minutes. Works on LAN via `Courts` sync.

use super::*;
use crate::defs::creatures::Kind;
use crate::defs::realms::RealmId;

/// Distance in blocks at which a marked player triggers a raid on entering a court.
pub(super) const RAID_TRIGGER_DIST: f32 = 22.0;
/// Distance in blocks at which a court bell warns nearby courts.
pub(super) const BELL_WARN_DIST: f32 = 24.0;
/// Seconds residents stay indoors after a court bell rings.
pub(super) const BELL_ALARM_SECS: f32 = 20.0;
/// Seconds of discounted trade prices after winning a court raid.
pub(super) const FAVOR_SECS: f32 = 600.0;
/// Seconds between raid waves.
pub(super) const WAVE_PREP_SECS: f32 = 3.0;
/// Game seconds after a won raid before the same court can be raided again
/// (two days).
pub(super) const REST_SECS: f32 = 2.0 * DAY_LENGTH;
/// Seconds between roaming raider patrol spawn attempts.
const PATROL_INTERVAL: f32 = 240.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Raid {
    /// Court centre tile.
    pub court: u32,
    pub floor: i32,
    /// Current wave number (1..=total_waves), or 0 before wave 1 spawns.
    pub wave: u8,
    pub total_waves: u8,
    /// Raiders spawned in the current wave.
    pub wave_total: u8,
    /// Entity IDs of active raiders on host/solo.
    pub alive: Vec<u32>,
    /// Remaining count synced to LAN guests.
    pub guest_remaining: u8,
    /// Countdown before the next wave spawns.
    pub prep: f32,
    /// Defender names ("" for host/solo, lowercase guest name for LAN guests).
    pub defenders: Vec<String>,
    /// Seconds since the current wave came.
    pub elapsed: f32,
    /// What the host remembers about each raider's walk; not saved.
    pub steer: HashMap<u32, super::raid_ai::Steer>,
}

impl Raid {
    pub fn start(court: u32, floor: i32, total_waves: u8) -> Self {
        Self {
            court,
            floor,
            wave: 0,
            total_waves: total_waves.clamp(3, 5),
            wave_total: 0,
            alive: Vec::new(),
            guest_remaining: 0,
            prep: 0.5,
            defenders: Vec::new(),
            elapsed: 0.0,
            steer: HashMap::new(),
        }
    }

    pub fn remaining(&self) -> u8 {
        if self.alive.is_empty() {
            self.guest_remaining
        } else {
            self.alive.len().min(255) as u8
        }
    }
}

/// Number of waves (3 to 5) scaled by omen strength, court focus crown, and players.
pub(super) fn wave_count(omen: u8, lenses: u8, players: usize) -> u8 {
    let mut waves = 3u8;
    if omen >= 2 || lenses >= 3 || players >= 2 {
        waves += 1;
    }
    if omen >= 3 || (lenses >= 3 && players >= 2) || players >= 4 {
        waves += 1;
    }
    waves.clamp(3, 5)
}

/// Raider kinds spawned for `wave` (1-indexed) of `total_waves`.
pub(super) fn wave_roster(wave: u8, total_waves: u8) -> Vec<Kind> {
    let reavers = (2 + wave / 2) as usize;
    let slingers = (1 + wave.saturating_sub(1) / 2) as usize;
    let mut out = Vec::with_capacity(reavers + slingers + 1);
    for _ in 0..reavers {
        out.push(Kind::Hexreaver);
    }
    for _ in 0..slingers {
        out.push(Kind::Slingraider);
    }
    if wave == total_waves {
        out.push(Kind::RaidCaptain);
    }
    out
}

/// Find a dry, open spawn tile `min_d..=max_d` steps around `origin`.
pub(super) fn spawn_spot(w: &World, origin: u32, min_d: usize, max_d: usize, seed: u64) -> Option<(u32, i32)> {
    let ring = w.grid.ring(origin, max_d);
    let inner: HashSet<u32> = w.grid.ring(origin, min_d.saturating_sub(1)).into_iter().collect();
    let mut cands: Vec<(u32, i32)> = Vec::new();
    for t in ring {
        if inner.contains(&t) || !w.is_loaded(t) {
            continue;
        }
        let h = w.surface_height(t);
        let top = w.get(t, h);
        if top.def().spawn_on
            && top.def().scalds == 0.0
            && h + 3 < w.spec().layers
            && !w.get(t, h + 1).is_solid()
            && !w.get(t, h + 2).is_solid()
            && !is_fluid(w.get(t, h + 1))
        {
            cands.push((t, h + 1));
        }
    }
    if cands.is_empty() {
        return None;
    }
    let idx = (crate::noise::splitmix(seed) as usize) % cands.len();
    Some(cands[idx])
}

/// Find a dry, open ground spawn tile `min_d..=max_d` steps around `origin`,
/// preferring solid ground level with `floor` over a house roof.
pub(super) fn spawn_spot_floor(w: &World, origin: u32, floor: i32, min_d: usize, max_d: usize, seed: u64) -> Option<(u32, i32)> {
    let ring = w.grid.ring(origin, max_d);
    let inner: HashSet<u32> = w.grid.ring(origin, min_d.saturating_sub(1)).into_iter().collect();
    // solid ground level with the floor, then ground near it that is not
    // a thin roof, then anywhere dry
    let mut tiers: [Vec<(u32, i32)>; 3] = Default::default();
    for t in ring {
        if inner.contains(&t) || !w.is_loaded(t) {
            continue;
        }
        let h = w.surface_height(t);
        let top = w.get(t, h);
        if top.def().spawn_on
            && top.def().scalds == 0.0
            && h + 3 < w.spec().layers
            && !w.get(t, h + 1).is_solid()
            && !w.get(t, h + 2).is_solid()
            && !is_fluid(w.get(t, h + 1))
        {
            // a house roof has a room under it, one or a few layers down
            let open_below = |d: i32| h > d && !w.get(t, h - d).is_solid();
            let solid = !(1..=3).any(open_below);
            let tier = if solid && (h - floor).abs() <= 1 { 0 } else if !open_below(1) && (h - floor).abs() <= 2 { 1 } else { 2 };
            tiers[tier].push((t, h + 1));
        }
    }
    let cands = tiers.into_iter().find(|c| !c.is_empty())?;
    let idx = (crate::noise::splitmix(seed) as usize) % cands.len();
    Some(cands[idx])
}

/// Take one `RAID_BANNER` from `inv` if present.
fn consume_banner(inv: &mut Inventory) -> bool {
    if inv.count(craft::RAID_BANNER) == 0 {
        return false;
    }
    for i in 0..craft::INV_SLOTS {
        if inv.slot(i).is_some_and(|s| s.item == craft::RAID_BANNER) {
            return inv.take_from_slot(i, 1).is_some();
        }
    }
    false
}

impl Game {
    /// Ring a court bell at `cell`: play sound, emit particles, and warn
    /// residents of nearby courts to run indoors.
    pub(super) fn ring_court_bell(&mut self, cell: Cell) {
        let w = &self.realm.world;
        let dir = w.grid.center(cell.0);
        if self.here() {
            let d = w.spec().blocks_between(dir, self.player.body.dir);
            if d < 40.0 {
                self.audio.play(Sfx::WellBell);
                let pos = dir * w.spec().radius(cell.1 as f32 + 0.5);
                self.particles.emit(crate::particles::ParticleKind::WellGlow, pos, None, self.settings.particles, cell.0);
            }
        }
        if self.role.is_guest() {
            return;
        }
        for (&court_tile, town) in &mut self.realm.courts.records {
            if w.spec().blocks_between(dir, w.grid.center(court_tile)) <= BELL_WARN_DIST {
                town.alarm_timer = town.alarm_timer.max(BELL_ALARM_SECS);
            }
        }
    }

    /// Note that player `player_id` (0 = host/solo) defeated the `RaidCaptain`
    /// with id `captain`. Only a roaming captain gives the raid mark; one that
    /// leads a raid wave gives none.
    pub(super) fn note_captain_killed(&mut self, player_id: u16, captain: u32) {
        if self.realm.courts.in_raid(captain) {
            return;
        }
        if player_id == 0 {
            self.raid_omen = (self.raid_omen + 1).min(3);
            self.say("Raid mark");
        } else if let Role::Host(h) = &mut self.role
            && let Some(c) = h.clients.iter_mut().find(|c| c.id == player_id)
        {
            c.raid_omen = (c.raid_omen + 1).min(3);
            c.conn.send(&crate::net::Msg::Notice { text: "Raid mark".into() });
        }
    }

    /// What creature `id` of `kind` drops when it dies. A raid wave's captain
    /// drops no banner, so a won raid does not start another.
    pub(super) fn death_loot(&mut self, kind: Kind, id: u32) -> Vec<craft::Stack> {
        let in_raid = self.realm.courts.in_raid(id);
        self.realm.mobs.loot(kind).filter(|s| !(in_raid && s.item == craft::RAID_BANNER)).collect()
    }

    /// Host/solo per-step update for court raids and roaming raider patrols.
    pub(super) fn step_raids(&mut self, dt: f32) {
        if self.role.is_guest() || self.realm.id != RealmId::SURFACE {
            return;
        }
        self.try_start_raid();
        self.step_active_raid(dt);
        self.step_raider_patrol(dt);
    }

    fn try_start_raid(&mut self) {
        if !self.rules.hostiles() || self.realm.courts.raid.is_some() || self.realm.courts.records.is_empty() {
            return;
        }
        // Check host/solo first, then LAN guests.
        let mut trigger: Option<(u32, i32, u8, String, Option<u16>)> = None;
        let players_count = 1 + match &self.role {
            Role::Host(h) => h.clients.iter().filter(|c| c.realm == RealmId::SURFACE).count(),
            _ => 0,
        };
        let now = self.time;
        let find_court = |dir: Vec3| -> Option<(u32, i32, u8)> {
            let w = &self.realm.world;
            for (&cid, town) in &self.realm.courts.records {
                if !w.is_loaded(cid) || town.rest_until > now {
                    continue;
                }
                let alive_res = town.people.iter().any(|&pid| pid != 0 && self.realm.mobs.index_of(pid).is_some());
                if !alive_res {
                    continue;
                }
                if w.spec().blocks_between(dir, w.grid.center(cid)) <= RAID_TRIGGER_DIST {
                    return Some((cid, w.surface_height(cid), town.lenses));
                }
            }
            None
        };
        if self.here()
            && (self.raid_omen > 0 || self.inv.count(craft::RAID_BANNER) > 0)
            && let Some((cid, floor, lenses)) = find_court(self.player.body.dir)
        {
            let omen = if self.raid_omen > 0 {
                let o = self.raid_omen;
                self.raid_omen = 0;
                o
            } else {
                consume_banner(&mut self.inv);
                1
            };
            trigger = Some((cid, floor, wave_count(omen, lenses, players_count), String::new(), None));
        } else if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                if c.realm != RealmId::SURFACE {
                    continue;
                }
                let Some(body) = &c.body else { continue };
                if c.raid_omen == 0 && c.inv.count(craft::RAID_BANNER) == 0 {
                    continue;
                }
                if let Some((cid, floor, lenses)) = find_court(body.dir) {
                    let omen = if c.raid_omen > 0 {
                        let o = c.raid_omen;
                        c.raid_omen = 0;
                        o
                    } else {
                        consume_banner(&mut c.inv);
                        c.sync_inventory();
                        1
                    };
                    trigger = Some((cid, floor, wave_count(omen, lenses, players_count), c.name.to_lowercase(), Some(c.id)));
                    break;
                }
            }
        }
        let Some((cid, floor, waves, starter, _)) = trigger else { return };
        let mut raid = Raid::start(cid, floor, waves);
        raid.defenders.push(starter);
        self.realm.courts.raid = Some(raid);
        if let Some(town) = self.realm.courts.records.get_mut(&cid) {
            town.alarm_timer = town.alarm_timer.max(BELL_ALARM_SECS);
        }
        self.audio.play(Sfx::WellBell);
        self.announce("Court raid".to_string());
    }

    fn step_active_raid(&mut self, dt: f32) {
        let Some(mut raid) = self.realm.courts.raid.take() else { return };
        if !self.rules.hostiles() {
            self.realm.mobs.list.retain(|m| !raid.alive.contains(&m.id));
            return;
        }
        let w = &self.realm.world;
        if !w.is_loaded(raid.court) {
            self.realm.courts.raid = Some(raid);
            return;
        }
        let centre = w.grid.center(raid.court);
        // Keep residents sheltered and record participating defenders.
        let mut alive_residents = 0usize;
        if let Some(town) = self.realm.courts.records.get_mut(&raid.court) {
            town.alarm_timer = town.alarm_timer.max(5.0);
            alive_residents = town.people.iter().filter(|&&pid| pid != 0 && self.realm.mobs.index_of(pid).is_some()).count();
        }
        if alive_residents == 0 {
            self.announce("Court lost".to_string());
            return;
        }
        // a Creative player is no target, so it earns nothing either
        if self.here() && !self.creative && w.spec().blocks_between(self.player.body.dir, centre) <= 36.0 && !raid.defenders.iter().any(|d| d.is_empty()) {
            raid.defenders.push(String::new());
        }
        if let Role::Host(h) = &self.role {
            for c in &h.clients {
                if c.realm == RealmId::SURFACE
                    && c.body.as_ref().is_some_and(|b| w.spec().blocks_between(b.dir, centre) <= 36.0)
                {
                    let key = c.name.to_lowercase();
                    if !raid.defenders.contains(&key) {
                        raid.defenders.push(key);
                    }
                }
            }
        }
        // Prune defeated raiders and steer the rest.
        raid.alive.retain(|&id| self.realm.mobs.index_of(id).is_some() || self.realm.parks_raider(id));
        self.steer_raiders(&mut raid, dt);
        raid.guest_remaining = raid.alive.len().min(255) as u8;
        if !raid.alive.is_empty() {
            self.realm.courts.raid = Some(raid);
            return;
        }
        // Wave cleared!
        if raid.wave >= raid.total_waves {
            self.finish_raid_victory(&raid);
            return;
        }
        raid.prep -= dt;
        if raid.prep <= 0.0 {
            raid.wave += 1;
            raid.prep = WAVE_PREP_SECS;
            raid.elapsed = 0.0;
            let roster = wave_roster(raid.wave, raid.total_waves);
            raid.wave_total = roster.len() as u8;
            for (idx, kind) in roster.into_iter().enumerate() {
                let seed = self.world_seed ^ (raid.court as u64).wrapping_mul(31) ^ ((raid.wave as u64) << 8) ^ (idx as u64);
                let (t, k) = spawn_spot(&self.realm.world, raid.court, 12, 18, seed)
                    .or_else(|| spawn_spot(&self.realm.world, raid.court, 6, 12, seed ^ 99))
                    .unwrap_or((raid.court, raid.floor + 1));
                let mi = self.realm.mobs.spawn(&self.realm.world, kind, self.realm.world.grid.center(t), k as f32 + 0.05);
                self.realm.mobs.list[mi].state.herd.kept = true;
                self.realm.mobs.list[mi].state.waypoint = Some(raid.court);
                raid.alive.push(self.realm.mobs.list[mi].id);
            }
            raid.guest_remaining = raid.alive.len().min(255) as u8;
            self.audio.play(Sfx::WellBell);
        }
        self.realm.courts.raid = Some(raid);
    }

    fn finish_raid_victory(&mut self, raid: &Raid) {
        let w=&self.realm.world;
        let residents:Vec<_>=self.realm.courts.records.get(&raid.court).into_iter()
            .flat_map(|town| &town.people).filter_map(|&id| self.realm.mobs.index_of(id))
            .take(4).map(|i| self.realm.mobs.list[i].body.world_at(w.spec(),1.5)).collect();
        for (i,pos) in residents.into_iter().enumerate() { self.launch(pos,i as u8*3); }
        if let Some(town) = self.realm.courts.records.get_mut(&raid.court) {
            town.favor_timer = FAVOR_SECS;
            town.rest_until = self.time + REST_SECS;
            for def in &raid.defenders {
                town.reward(def, 5);
            }
        }
        let rewards = [(craft::GLIMMER, 3u32), (craft::IRON_BAR, 4), (craft::SUN_CAKE, 2)];
        for def in &raid.defenders {
            self.earn_goal_named(def, crate::defs::goals::WIN_RAID);
            if def.is_empty() {
                for (item, n) in rewards {
                    let left = self.inv.add(item, n);
                    if left > 0 {
                        self.realm.drops.mined(&self.realm.world, (raid.court, raid.floor + 1), item, self.player.up());
                    }
                }
            } else if let Role::Host(h) = &mut self.role
                && let Some(c) = h.clients.iter_mut().find(|c| c.name.to_lowercase() == *def)
            {
                for (item, n) in rewards {
                    c.inv.add(item, n);
                }
                c.sync_inventory();
            }
        }
        self.audio.play(Sfx::WellBell);
        self.announce("Court saved".to_string());
    }

    /// Occasional roaming raider patrol (1 captain + 1 reaver) on dry surface land.
    fn step_raider_patrol(&mut self, dt: f32) {
        if self.creative || !self.here() || self.time < DAY_LENGTH * 0.5 {
            return;
        }
        self.realm.courts.patrol_timer -= dt;
        if self.realm.courts.patrol_timer > 0.0 {
            return;
        }
        self.realm.courts.patrol_timer = PATROL_INTERVAL;
        let w = &self.realm.world;
        let pdir = self.player.body.dir;
        if w.spec().blocks_between(pdir, self.spawn.0) < 32.0 {
            return;
        }
        let has_captain = self.realm.mobs.list.iter().any(|m| m.state.kind == Kind::RaidCaptain && w.spec().blocks_between(m.body.dir, pdir) < 64.0);
        if has_captain {
            return;
        }
        let seed = self.world_seed ^ self.sim_steps;
        let Some((t, k)) = spawn_spot(w, self.player.body.tile, 18, 28, seed) else { return };
        for kind in [Kind::RaidCaptain, Kind::Hexreaver] {
            let mi = self.realm.mobs.spawn(w, kind, w.grid.center(t), k as f32 + 0.05);
            self.realm.mobs.list[mi].state.herd.kept = false;
        }
    }

    /// Minimal visual raid wave counter (pips + progress bar, no verbose text).
    pub(super) fn draw_raid_bar(&self, hud: &mut Hud) {
        let Some(raid) = &self.realm.courts.raid else { return };
        if self.travel.is_some() || !self.realm.world.grid.is_tile(raid.court) {
            return;
        }
        let near = self.realm.world.spec().blocks_between(self.player.body.dir, self.realm.world.grid.center(raid.court)) < 56.0;
        if !near {
            return;
        }
        let s = hud.scale;
        let cx = hud.w * 0.5;
        let top = travel::wayglass_top(hud.w, s) + 22.0 * s;
        // Wave pips row: gold = cleared, crimson = active, dark = upcoming.
        let n = raid.total_waves.max(1) as f32;
        let pip = 8.0 * s;
        let gap = 5.0 * s;
        let row_w = n * pip + (n - 1.0) * gap;
        let x0 = cx - row_w * 0.5;
        for w_idx in 1..=raid.total_waves {
            let x = x0 + (w_idx - 1) as f32 * (pip + gap);
            hud.rect(x - 1.5 * s, top - 1.5 * s, x + pip + 1.5 * s, top + pip + 1.5 * s, [0.06, 0.04, 0.06, 0.85]);
            let col = if w_idx < raid.wave {
                [0.96, 0.80, 0.30, 0.95]
            } else if w_idx == raid.wave {
                [0.92, 0.22, 0.22, 0.98]
            } else {
                [0.24, 0.22, 0.26, 0.85]
            };
            hud.rect(x, top, x + pip, top + pip, col);
        }
        // Remaining raiders progress bar right beneath the pips.
        let bar_y = top + pip + 5.0 * s;
        let half = (hud.w * 0.22).min(170.0 * s);
        let h = 6.0 * s;
        hud.rect(cx - half - 2.0 * s, bar_y - 2.0 * s, cx + half + 2.0 * s, bar_y + h + 2.0 * s, [0.06, 0.04, 0.06, 0.82]);
        let rem = raid.remaining() as f32;
        let tot = raid.wave_total.max(1) as f32;
        let frac = (rem / tot).clamp(0.0, 1.0);
        if frac > 0.0 {
            hud.rect(cx - half, bar_y, cx - half + 2.0 * half * frac, bar_y + h, [0.88, 0.18, 0.20, 0.95]);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A Small world with the player standing in a court at noon.
    pub(in crate::game) fn court_game() -> (Game, u32) {
        let mut g = Game::new(World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4), GameOpts { smoke: true });
        let s = g.realm.world.loaded_regions().find_map(|r| g.realm.world.region(r)?.sites.first().copied()).unwrap();
        let t = s.tile(&g.realm.world.grid.lat, (0, 0));
        let dir = g.realm.world.grid.center(t);
        g.player = Player::new(&g.realm.world, dir, s.floor as f32 + 1.01);
        g.time = noon_at(dir);
        let sun = g.sun_dir();
        g.realm.courts.step(&mut g.realm.world, &mut g.realm.mobs, &mut g.realm.storage, &[&g.player.body], (sun, 0.0), 1.0);
        (g, t)
    }

    #[test]
    fn wave_count_scales_from_three_to_five_by_difficulty() {
        assert_eq!(wave_count(1, 0, 1), 3);
        assert_eq!(wave_count(2, 0, 1), 4);
        assert_eq!(wave_count(1, 3, 1), 4);
        assert_eq!(wave_count(3, 0, 1), 5);
        assert_eq!(wave_count(2, 3, 2), 5);
    }

    #[test]
    fn court_bell_warns_residents_indoors_and_raid_wins_rewards_and_better_prices() {
        let (mut g, t) = court_game();
        let s = g.realm.world.loaded_regions().find_map(|r| g.realm.world.region(r)?.sites.first().copied()).unwrap();
        // Quote before raid victory.
        let resident_id = g.realm.courts.records[&t].people[0];
        let resident_kind = g.realm.mobs.list[g.realm.mobs.index_of(resident_id).unwrap()].state.kind;
        let base_price = g.realm.courts.records[&t].quote(barter::Deal { id: resident_id, row: 0, give: 1 }, resident_kind, "").unwrap().need;

        // Ringing a court bell sets the court alarm so residents head indoors.
        let bell_cell = (t, s.floor + 1);
        g.ring_court_bell(bell_cell);
        assert!(g.realm.courts.records[&t].alarm_timer >= BELL_ALARM_SECS - 0.1);

        // Carrying a marked banner into a court triggers a 3-wave raid and consumes the banner.
        g.inv = Inventory::new();
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        assert_eq!(g.inv.count(craft::RAID_BANNER), 0, "entering court spends marked banner");
        assert!(g.realm.courts.raid.is_some(), "raid started");
        assert_eq!(g.realm.courts.raid.as_ref().unwrap().total_waves, 3);

        // Clear all 3 waves.
        for expected_wave in 1..=3u8 {
            g.step_raids(4.0);
            let raid = g.realm.courts.raid.as_ref().unwrap();
            assert_eq!(raid.wave, expected_wave);
            assert!(!raid.alive.is_empty(), "wave {expected_wave} spawned raiders");
            if expected_wave == 3 {
                assert!(raid.alive.iter().any(|&id| g.realm.mobs.index_of(id).is_some_and(|i| g.realm.mobs.list[i].state.kind == Kind::RaidCaptain)));
            }
            let ids = raid.alive.clone();
            for id in ids {
                if let Some(i) = g.realm.mobs.index_of(id) {
                    g.realm.mobs.list.remove(i);
                }
            }
        }
        g.step_raids(0.1);
        assert!(g.realm.courts.raid.is_none(), "raid won and cleared");
        assert!(g.inv.count(craft::GLIMMER) >= 3, "victory reward given");
        assert!(!g.fireworks.is_empty());
        assert!(g.realm.courts.records[&t].favor_timer > 500.0, "favor discount active");
        let disc_price = g.realm.courts.records[&t].quote(barter::Deal { id: resident_id, row: 0, give: 1 }, resident_kind, "").unwrap().need;
        assert!(disc_price < base_price, "trade price discounted from {base_price} to {disc_price}");
    }

    /// Save the courts and creatures of `g` and load them into a fresh game
    /// on the same world, as quitting and reopening does.
    fn reload(g: &mut Game) -> Game {
        g.save_courts();
        let entities = g.realm.entities(true);
        let mut back = Game::new(World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4), GameOpts { smoke: true });
        back.realm.world.kept_sections = g.realm.world.kept_sections.clone();
        back.realm.mobs.list.clear();
        back.realm.restore_entities(&entities);
        back.load_courts();
        back.player = Player::new(&back.realm.world, g.player.body.dir, g.player.body.y);
        back.time = g.time;
        back
    }

    #[test]
    fn a_reloaded_raid_stays_on_its_wave_with_the_same_raiders() {
        let (mut g, _) = court_game();
        g.inv = Inventory::new();
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        g.step_raids(4.0);
        let raid = g.realm.courts.raid.clone().unwrap();
        assert_eq!(raid.wave, 1);
        // One raider falls before the save.
        let gone = raid.alive[0];
        g.realm.mobs.list.remove(g.realm.mobs.index_of(gone).unwrap());
        g.step_raids(0.1);
        let before = g.realm.courts.raid.clone().unwrap();
        // Reload three times, stepping a few seconds after each.
        for _ in 0..3 {
            g = reload(&mut g);
            for _ in 0..20 {
                g.step_raids(0.5);
            }
            let raid = g.realm.courts.raid.as_ref().expect("raid survives the reload");
            assert_eq!(raid.wave, 1, "reload does not skip the wave");
            assert_eq!(raid.alive, before.alive, "the same raiders stay alive");
            assert_eq!(raid.defenders, before.defenders);
            assert!(!raid.alive.contains(&gone));
            assert!(raid.alive.iter().all(|&id| g.realm.mobs.index_of(id).is_some()));
        }
        assert_eq!(g.inv.count(craft::GLIMMER), 0, "no reward without a fight");
        // Defeating the saved raiders moves on to wave two.
        for id in before.alive {
            g.realm.mobs.list.remove(g.realm.mobs.index_of(id).unwrap());
        }
        g.step_raids(4.0);
        assert_eq!(g.realm.courts.raid.as_ref().unwrap().wave, 2);
    }

    #[test]
    fn a_wave_captain_gives_no_mark_or_banner_and_a_won_court_rests_two_days() {
        let (mut g, t) = court_game();
        // A roaming captain drops its banner and gives the mark.
        let i = g.realm.mobs.spawn(&g.realm.world, Kind::RaidCaptain, g.player.body.dir, g.player.body.y);
        let roamer = g.realm.mobs.list[i].id;
        assert!(g.death_loot(Kind::RaidCaptain, roamer).iter().any(|s| s.item == craft::RAID_BANNER));
        g.note_captain_killed(0, roamer);
        assert_eq!(g.raid_omen, 1);
        g.realm.mobs.list.remove(i);
        // The mark starts a raid. Fight to the last wave.
        g.step_raids(1.0);
        assert_eq!(g.raid_omen, 0);
        loop {
            g.step_raids(4.0);
            let raid = g.realm.courts.raid.as_ref().unwrap();
            if raid.wave == raid.total_waves {
                break;
            }
            for id in raid.alive.clone() {
                g.realm.mobs.list.remove(g.realm.mobs.index_of(id).unwrap());
            }
        }
        let raid = g.realm.courts.raid.clone().unwrap();
        let captain = *raid.alive.iter().find(|&&id| g.realm.mobs.list[g.realm.mobs.index_of(id).unwrap()].state.kind == Kind::RaidCaptain).unwrap();
        for _ in 0..50 {
            assert!(g.death_loot(Kind::RaidCaptain, captain).iter().all(|s| s.item != craft::RAID_BANNER), "wave captain drops no banner");
        }
        g.note_captain_killed(0, captain);
        assert_eq!(g.raid_omen, 0, "wave captain gives no mark");
        for id in raid.alive {
            g.realm.mobs.list.remove(g.realm.mobs.index_of(id).unwrap());
        }
        g.step_raids(0.1);
        assert!(g.realm.courts.raid.is_none(), "raid won");
        // A banner brought in straight after the win starts nothing.
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        assert!(g.realm.courts.raid.is_none(), "court rests after a win");
        assert_eq!(g.inv.count(craft::RAID_BANNER), 1, "banner kept");
        // The rest survives a save.
        let bytes = g.realm.courts.encode(None);
        let mut back = court::Courts::default();
        back.decode(&g.realm.world, &bytes).unwrap();
        assert!(back.records[&t].rest_until > g.time + REST_SECS - 1.0);
        // Two days later the court can be raided again.
        g.time += REST_SECS + 1.0;
        g.step_raids(1.0);
        assert!(g.realm.courts.raid.is_some());
    }

    #[test]
    fn a_raid_from_an_older_save_fights_its_saved_wave_again() {
        let w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let t = w.tiles().next().unwrap();
        // Format 2: no court records and a raid on wave 2 of 3 with 4 raiders left.
        let mut bytes = vec![2, 0, 0, 0, 0, 1];
        bytes.extend_from_slice(&t.to_le_bytes());
        bytes.extend_from_slice(&40u16.to_le_bytes());
        bytes.extend_from_slice(&[2, 3, 5, 4]);
        let mut c = court::Courts::default();
        c.decode(&w, &bytes).unwrap();
        let raid = c.raid.unwrap();
        assert_eq!((raid.wave, raid.total_waves), (1, 3));
        assert!(raid.alive.is_empty());
    }

    #[test]
    fn losing_a_resident_is_permanent_until_a_new_one_is_raised() {
        let (mut g, t) = court_game();
        let pid = g.realm.courts.records[&t].people[0];
        let idx = g.realm.mobs.index_of(pid).unwrap();
        g.realm.mobs.list.remove(idx);
        g.realm.courts.resident_died(pid);
        assert_eq!(g.realm.courts.records[&t].people[0], 0, "lost resident slot stays empty");
        // Surviving save/encode round-trip keeps the empty slot and raid state.
        let encoded = g.realm.courts.encode(None);
        let mut back = court::Courts::default();
        back.decode(&g.realm.world, &encoded).unwrap();
        assert_eq!(back.records[&t].people[0], 0);
    }

    #[test]
    fn switching_to_peaceful_cancels_active_raid_without_reward_or_cooldown() {
        let (mut g, t) = court_game();
        g.inv = Inventory::new();
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        g.step_raids(4.0);
        assert!(g.realm.courts.raid.is_some(), "raid started");
        assert!(!g.realm.courts.raid.as_ref().unwrap().alive.is_empty());
        // Switch to Peaceful mid-raid and step mobs + raids.
        assert!(g.admin("/difficulty peaceful"));
        assert!(!g.rules.hostiles());
        g.update_mobs(STEP, false);
        g.step_raids(STEP);
        assert!(g.realm.courts.raid.is_none(), "raid is cancelled in peaceful");
        assert_eq!(g.inv.count(craft::GLIMMER), 0, "no raid reward granted");
        assert_eq!(g.goals.bits & (1u64 << crate::defs::goals::WIN_RAID), 0, "no raid win goal granted");
        assert_eq!(g.realm.courts.records[&t].rest_until, 0.0, "no cooldown set");
        // Switching back to normal allows starting a raid again immediately.
        assert!(g.admin("/difficulty normal"));
        g.inv.add(craft::RAID_BANNER, 1);
        g.step_raids(1.0);
        assert!(g.realm.courts.raid.is_some(), "court can be raided again right away");
    }
}
