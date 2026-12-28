//! The Heartkeeper in the game: where it floats, what its attacks do to
//! players, how blows reach it, and how guests see it. Its rules are in
//! machine.rs. Only a host or a lone player runs it; it travels to guests
//! in every snapshot as one entity (`KEEPER_KIND`), and is saved the same
//! way with the rest of Hollowheart's entities, so a fight picks up where
//! it was after a reload and a guest who joins mid-fight sees the stage
//! and the warning as they are.

pub(super) mod machine;
pub(in crate::game) mod draw;
pub(super) mod reward;

use super::*;
use crate::defs::blocks::{HEART_ALTAR_SET, TETHER_STONE};
use crate::defs::realms::RealmId;
use crate::defs::shots::Shot;
use crate::net::{NetEntity, R, W};
use machine::{Attack, Event, Hit, Keeper, Phase, Sense};
use world::heart;

pub(super) const KEEPER_KIND: u16 = 251;
/// The keeper's entity id; also the owner of its shards. Creature ids
/// count up from 1, so they never reach it.
pub(super) const KEEPER_ID: u32 = 0x7FFF_FF00;
/// Layers above the altar's cell where the keeper hovers.
const HOVER_HEIGHT: f32 = 7.0;
/// Layers it rises to before a slam.
const SLAM_HEIGHT: f32 = 10.5;
/// Layers above the altar's cell when it is down.
const LOW_HEIGHT: f32 = 0.9;
/// Layers above the floor where it rests once beaten.
const REST_HEIGHT: f32 = 0.1;
/// Radius of the core that blows reach, in blocks.
const CORE_RADIUS: f32 = 1.5;
/// Blocks from the slam's mark that it hits.
const SLAM_REACH: f32 = 2.6;
const SLAM_DAMAGE: f32 = 8.0;
/// Blocks per second the wave runs out, and how wide it is.
const WAVE_SPEED: f32 = 7.5;
const WAVE_WIDTH: f32 = 0.8;
const WAVE_DAMAGE: f32 = 5.0;

/// A player a boss can reach: id (0 for the host), direction, layer,
/// and whether they stand on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) struct Fighter {
    pub id: u16,
    pub dir: Vec3,
    pub y: f32,
    pub on_ground: bool,
}

/// The keeper and where it is, as the host runs it and guests draw it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Boss {
    pub k: Keeper,
    /// the direction it floats over
    pub at: Vec3,
    /// layers above the altar's cell
    pub height: f32,
    /// where the slam will land
    pub mark: Vec3,
    /// which tether stones were charged at the last step
    charged: [bool; 3],
    /// players the wave has hit, so it hits each once
    waved: Vec<u16>,
    /// the shard to aim next, round the players in turn
    aim: usize,
    fighters: Vec<Fighter>,
}

impl Default for Boss {
    fn default() -> Boss {
        Boss { k: Keeper::default(), at: Vec3::ZERO, height: LOW_HEIGHT, mark: Vec3::ZERO, charged: [true; 3], waved: Vec::new(), aim: 0, fighters: Vec::new() }
    }
}

impl Boss {
    /// Move towards where the phase puts it. Hosts and guests both do this
    /// each frame, so guests see it move smoothly between snapshots. Once
    /// beaten it settles on the floor at `rest`, away from the altar.
    pub fn drift(&mut self, centre: Vec3, rest: Vec3, dt: f32) {
        let (goal_h, goal_at, rate) = match self.k.phase {
            Phase::Dormant if self.beaten() => (REST_HEIGHT, rest, 1.0),
            Phase::Dormant => (LOW_HEIGHT, centre, 2.0),
            Phase::Waking | Phase::Hover | Phase::Shed | Phase::Tell(Attack::Volley) | Phase::Strike(Attack::Volley) => (HOVER_HEIGHT, centre, 2.5),
            Phase::Tell(Attack::Slam) => (SLAM_HEIGHT, self.mark, 5.0),
            Phase::Strike(Attack::Slam) => (LOW_HEIGHT, self.mark, 40.0),
            Phase::Tell(Attack::Wave) | Phase::Strike(Attack::Wave) => (2.0, centre, 6.0),
            Phase::Stunned | Phase::Dying => (LOW_HEIGHT, self.at, 12.0),
        };
        // a keeper read before its keep was loaded starts over its altar
        if self.at.dot(centre) < 0.8 {
            self.at = centre;
        }
        let step = (rate * dt).min(1.0);
        self.height += (goal_h - self.height).clamp(-rate * dt * 3.0, rate * dt * 3.0);
        self.at = self.at.lerp(goal_at, step * 0.5).normalize_or(centre);
    }

    /// Whether it rests beaten, until a key wakes it again.
    pub fn beaten(&self) -> bool {
        self.k.phase == Phase::Dormant && self.k.wins > 0
    }

    /// Where its core is, for an altar cell `altar` on sphere `spec`.
    pub fn core(&self, spec: &PlanetSpec, altar: (u32, i32)) -> Vec3 {
        self.at * spec.radius(altar.1 as f32 + self.height + 0.5)
    }

    /// How far out the wave has run, in blocks, while it runs.
    pub fn wave(&self) -> Option<f32> {
        matches!(self.k.phase, Phase::Strike(Attack::Wave)).then_some(self.k.t * WAVE_SPEED)
    }
}

/// The keeper as an entity for a snapshot or a save.
pub(super) fn keeper_entity(spec: &PlanetSpec, b: &Boss) -> NetEntity {
    let mut w = W::default();
    let (tag, attack) = phase_code(b.k.phase);
    w.u8(tag);
    w.u8(attack);
    for v in [b.k.t, b.k.health, b.k.max_health, b.k.alone, b.height] {
        w.f32(v);
    }
    w.u8(b.k.fighters);
    w.u16(b.k.wins);
    w.u32(b.k.turn);
    w.u32(b.k.fired);
    w.u8(b.k.shed);
    w.f32(b.mark.x);
    w.f32(b.mark.y);
    w.f32(b.mark.z);
    // a keeper that has not been placed yet keeps no direction
    let pos = b.at.normalize_or(Vec3::Y) * spec.r_sea;
    NetEntity { id: KEEPER_ID, kind: KEEPER_KIND, pos: pos.into(), heading: [0.0, 0.0, 1.0], body: w.0 }
}

fn phase_code(p: Phase) -> (u8, u8) {
    match p {
        Phase::Dormant => (0, 0),
        Phase::Waking => (1, 0),
        Phase::Hover => (2, 0),
        Phase::Tell(a) => (3, a as u8),
        Phase::Strike(a) => (4, a as u8),
        Phase::Stunned => (5, 0),
        Phase::Shed => (6, 0),
        Phase::Dying => (7, 0),
    }
}

fn phase_of(tag: u8, attack: u8) -> Option<Phase> {
    let a = match attack {
        0 => Attack::Volley,
        1 => Attack::Slam,
        2 => Attack::Wave,
        _ => return None,
    };
    Some(match tag {
        0 => Phase::Dormant,
        1 => Phase::Waking,
        2 => Phase::Hover,
        3 => Phase::Tell(a),
        4 => Phase::Strike(a),
        5 => Phase::Stunned,
        6 => Phase::Shed,
        7 => Phase::Dying,
        _ => return None,
    })
}

/// The keeper from an entity, if it is one and every value makes sense.
pub(super) fn read_keeper(e: &NetEntity) -> Option<Boss> {
    if e.kind != KEEPER_KIND || e.id != KEEPER_ID {
        return None;
    }
    let mut r = R::new(&e.body);
    let phase = phase_of(r.u8().ok()?, r.u8().ok()?)?;
    let mut f = [0.0f32; 5];
    for v in &mut f {
        *v = r.f32().ok()?;
    }
    let [t, health, max_health, alone, height] = f;
    let (fighters, wins, turn, fired, shed) = (r.u8().ok()?, r.u16().ok()?, r.u32().ok()?, r.u32().ok()?, r.u8().ok()?);
    let mark = Vec3::new(r.f32().ok()?, r.f32().ok()?, r.f32().ok()?);
    let at = Vec3::from(e.pos);
    let sane = r.done()
        && f.iter().all(|v| v.is_finite() && *v >= 0.0)
        && (1.0..=Keeper::scaled(255) + 1.0).contains(&max_health)
        && health <= max_health
        && height <= 40.0
        && mark.is_finite()
        && at.is_finite()
        && at.length() > 1.0
        && shed <= 2;
    let k = Keeper { phase, t, health, max_health, fighters: fighters.max(1), wins, turn, alone, fired, shed };
    sane.then(|| Boss { k, at: at.normalize(), height, mark: mark.normalize_or_zero(), ..Boss::default() })
}

impl Game {
    /// The altar's cell, the keeper's home, when it is loaded.
    pub(super) fn keep_altar(&self) -> Option<(u32, i32)> {
        if self.realm.id != RealmId::HOLLOW {
            return None;
        }
        let w = &self.realm.world;
        let centre = heart::keep_centre(&w.grid.lat, w.seed);
        self.heart_cells().find(|c| c.0 == centre)
    }

    /// The players in this realm who are standing, into `list`.
    pub(in crate::game) fn fighters_into(&self, list: &mut Vec<Fighter>) {
        list.clear();
        if self.here() {
            let b = &self.player.body;
            list.push(Fighter { id: 0, dir: b.dir, y: b.y, on_ground: b.on_ground });
        }
        if let Role::Host(h) = &self.role {
            let here = self.realm.id;
            list.extend(h.clients.iter().filter(|c| c.realm == here).filter_map(|c| c.body.as_ref().map(|b| Fighter { id: c.id, dir: b.dir, y: b.y, on_ground: b.on_ground })));
        }
    }

    /// The players in this realm who are standing, into the keeper's list.
    fn gather_fighters(&mut self) {
        let mut list = std::mem::take(&mut self.realm.boss.fighters);
        self.fighters_into(&mut list);
        self.realm.boss.fighters = list;
    }

    /// Whether a player at `dir` on layer `y` is inside the keep's wall,
    /// on any tile of its floor or in the air above it.
    fn on_floor(&self, altar: (u32, i32), dir: Vec3, y: f32) -> bool {
        let w = &self.realm.world;
        let tile = w.grid.locate_from(dir, altar.0);
        heart::keep_holds(&w.grid.lat, w.seed, tile) && (altar.1 as f32 - 1.5..altar.1 as f32 + 14.0).contains(&y)
    }

    /// Whether the block at `cell` is part of the keep while the keeper is
    /// awake, when Survival players cannot dig it.
    pub(in crate::game) fn keep_guarded(&self, (t, k): (u32, i32)) -> bool {
        let Some(altar) = self.keep_altar().filter(|_| self.realm.boss.k.awake()) else { return false };
        let w = &self.realm.world;
        (altar.1 - 2..=altar.1 + 4).contains(&k) && heart::keep_covers(&w.grid.lat, w.seed, t)
    }

    /// Each step in Hollowheart, on a host or alone: run the keeper.
    pub(super) fn step_keeper(&mut self, dt: f32) {
        if self.role.is_guest() {
            return;
        }
        let Some(altar) = self.keep_altar() else { return };
        self.gather_fighters();
        // a copy, since the death event reads the list to show the ending
        let fighters = self.realm.boss.fighters.clone();
        let in_keep = fighters.iter().filter(|f| self.on_floor(altar, f.dir, f.y)).count();
        let tethers = heart::keep_tethers(&self.realm.world.grid.lat, self.realm.world.seed);
        let now = tethers.map(|t| self.realm.world.get(t, altar.1) == TETHER_STONE);
        let b = &mut self.realm.boss;
        let tethered = (0..3).any(|i| b.charged[i] && !now[i]);
        b.charged = now;
        let sense = Sense { in_keep, summoned: self.realm.world.get(altar.0, altar.1) == HEART_ALTAR_SET, tethered };
        let before = b.k.phase;
        let event = b.k.step(dt, sense);
        let (centre, rest) = self.keeper_home(altar);
        self.realm.boss.drift(centre, rest, dt);
        if let Some(e) = event {
            self.keeper_event(e, altar, &fighters);
        }
        self.wave_hits(altar, &fighters);
        let after = self.realm.boss.k.phase;
        if after != before {
            self.keeper_sound(after);
        }
    }

    /// The sound of the keeper entering phase `p`, on hosts and guests.
    pub(super) fn keeper_sound(&mut self, p: Phase) {
        match p {
            Phase::Tell(a) => self.audio.play(Sfx::KeeperTell(a as u8)),
            Phase::Waking | Phase::Shed | Phase::Dying => self.audio.play(Sfx::KeeperCry),
            Phase::Stunned => self.audio.play(Sfx::KeeperBoom),
            Phase::Strike(Attack::Wave) => self.audio.play(Sfx::KeeperBoom),
            _ => {}
        }
    }

    fn keeper_event(&mut self, e: Event, altar: (u32, i32), fighters: &[Fighter]) {
        let note = format!("{e:?}");
        let stage = self.realm.boss.k.stage();
        self.smoke_note(|| format!("keeper: {note} at stage {}", stage + 1));
        match e {
            Event::Told(Attack::Slam) => {
                let centre = self.realm.world.grid.center(altar.0);
                let target = fighters.iter().filter(|f| self.on_floor(altar, f.dir, f.y)).map(|f| f.dir).min_by(|a, b| a.dot(centre).total_cmp(&b.dot(centre)).reverse());
                self.realm.boss.mark = target.unwrap_or(centre);
            }
            Event::Shard => self.loose_shard(altar, fighters),
            Event::Landed => self.slam_hits(altar, fighters),
            Event::WaveOut => self.realm.boss.waved.clear(),
            Event::Died => self.keeper_died(altar),
            _ => {}
        }
    }

    fn loose_shard(&mut self, altar: (u32, i32), fighters: &[Fighter]) {
        let targets: Vec<Vec3> = fighters.iter().filter(|f| self.on_floor(altar, f.dir, f.y)).map(|f| f.dir).collect();
        if targets.is_empty() {
            return;
        }
        let spec = self.realm.world.spec().clone();
        let b = &mut self.realm.boss;
        b.aim = (b.aim + 1) % targets.len();
        let from = b.core(&spec, altar);
        let to_dir = targets[b.aim];
        let to = to_dir * spec.radius(altar.1 as f32 + 1.0);
        let aim = (to - from).normalize_or(-from.normalize());
        let shot = self.realm.shots.fire(&spec, Shot::KeeperShard, from + aim * 1.6, aim, 1.0, shots::Owner::Creature(KEEPER_ID));
        let pos = shot.pos;
        self.particles.emit(crate::particles::ParticleKind::WellGlow, pos, None, self.settings.particles, altar.0);
    }

    /// The slam landed: everyone near the mark is hurt and thrown back.
    fn slam_hits(&mut self, altar: (u32, i32), fighters: &[Fighter]) {
        let spec = self.realm.world.spec().clone();
        let mark = self.realm.boss.mark;
        let pos = mark * spec.radius(altar.1 as f32);
        self.particles.emit(crate::particles::ParticleKind::DigChip, pos, Some([0.86, 0.82, 0.92]), self.settings.particles, altar.0);
        for f in fighters {
            if spec.blocks_between(f.dir, mark) < SLAM_REACH && (f.y - altar.1 as f32).abs() < 3.0 {
                self.boss_blow(f.id, SLAM_DAMAGE, mark);
            }
        }
    }

    /// Each step of a wave: a player on the ground where it runs is hit.
    fn wave_hits(&mut self, altar: (u32, i32), fighters: &[Fighter]) {
        let Some(r) = self.realm.boss.wave() else { return };
        let spec = self.realm.world.spec().clone();
        let centre = self.realm.world.grid.center(altar.0);
        for f in fighters {
            let d = spec.blocks_between(f.dir, centre);
            if f.on_ground && (d - r).abs() < WAVE_WIDTH && !self.realm.boss.waved.contains(&f.id) {
                self.realm.boss.waved.push(f.id);
                self.boss_blow(f.id, WAVE_DAMAGE, centre);
            }
        }
    }

    /// A boss's blow of `damage` from direction `from` to player `id` (0
    /// for this computer's player).
    pub(in crate::game) fn boss_blow(&mut self, id: u16, damage: f32, from: Vec3) {
        let blow = combat::Blow { damage, knockback: 9.0, from };
        if id == 0 {
            self.strike(blow);
        } else {
            self.hurt_guest(id, blow);
        }
    }

    /// A blow of `damage` from `by` reached the keeper's core.
    pub(super) fn hurt_keeper(&mut self, damage: f32, by: Hit) {
        let Some(altar) = self.keep_altar() else { return };
        let before = self.realm.boss.k.phase;
        let e = self.realm.boss.k.hurt(damage, by);
        let pos = self.realm.boss.core(self.realm.world.spec(), altar);
        match e {
            Event::Glanced => self.audio.play(Sfx::KeeperClank),
            _ => {
                self.audio.play(Sfx::MobHurt);
                self.particles.emit(crate::particles::ParticleKind::MobHit, pos, None, self.settings.particles, altar.0);
            }
        }
        let health = self.realm.boss.k.health;
        self.smoke_note(|| format!("keeper hit by {by:?}: {e:?}, health {health:.0}"));
        if self.realm.boss.k.phase != before {
            let p = self.realm.boss.k.phase;
            self.keeper_sound(p);
        }
    }

    /// This player's swing reached the keeper's core.
    pub(in crate::game) fn swing_at_keeper(&mut self, blow: combat::Blow) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&crate::net::Msg::HitEntity { id: KEEPER_ID, slot: self.hotbar as u8, from: blow.from.into() });
            let sound = if self.realm.boss.k.open() && self.realm.boss.k.low() { Sfx::MobHurt } else { Sfx::KeeperClank };
            self.audio.play(sound);
            return;
        }
        self.hurt_keeper(blow.damage, Hit::Sword);
    }

    /// Host: guest `id` swung with hotbar `slot`, giving `blow` if the
    /// swing was allowed; it lands if the guest is in reach of the core.
    pub(in crate::game) fn guest_hit_keeper(&mut self, id: u16, blow: Option<combat::Blow>, slot: usize) {
        let (Some(blow), Some((core, rad))) = (blow, self.keeper_ball()) else { return };
        let spec = self.realm.world.spec().clone();
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        let Some(body) = &c.body else { return };
        let eye = body.world_at(&spec, player::EYE);
        if eye.distance(core) > rad + 5.0 * (spec.q - 1.0) * eye.length() {
            return;
        }
        if !self.creative {
            c.wear_tool(slot, 1);
        }
        c.sync_inventory();
        self.hurt_keeper(blow.damage, Hit::Sword);
    }

    /// The keeper's core as a ball, `(centre, radius)`, while it is here.
    pub(super) fn keeper_ball(&self) -> Option<(Vec3, f32)> {
        let altar = self.keep_altar()?;
        let spec = self.realm.world.spec();
        let c = self.realm.boss.core(spec, altar);
        Some((c, CORE_RADIUS * c.length() * (spec.q - 1.0)))
    }

    /// Guest: the keeper from a snapshot, sounding its new phase.
    pub(super) fn receive_keeper(&mut self, entities: &[NetEntity]) {
        let Some(mut b) = entities.iter().find_map(read_keeper) else { return };
        let before = self.realm.boss.k.phase;
        // keep the smooth position, take the state
        b.height = self.realm.boss.height;
        if self.realm.boss.at != Vec3::ZERO {
            b.at = self.realm.boss.at;
        }
        self.realm.boss = b;
        if self.realm.boss.k.phase != before {
            let p = self.realm.boss.k.phase;
            self.keeper_sound(p);
        }
    }

    /// Guest, each frame: move the keeper on between snapshots.
    pub(super) fn coast_keeper(&mut self, dt: f32) {
        let Some(altar) = self.keep_altar() else { return };
        let (centre, rest) = self.keeper_home(altar);
        self.realm.boss.k.t += dt;
        self.realm.boss.drift(centre, rest, dt);
    }

    /// The directions of the altar and of where a beaten keeper rests.
    fn keeper_home(&self, altar: (u32, i32)) -> (Vec3, Vec3) {
        let w = &self.realm.world;
        let (rest, _) = heart::keep_rest(&w.grid.lat, w.seed);
        (w.grid.center(altar.0), w.grid.center(rest))
    }
}

#[cfg(test)]
mod tests;
