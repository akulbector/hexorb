//! The Quakeback in the game: where it walks, what its attacks do to
//! players, how blows reach it, how guests see it, and what it leaves.
//! Its rules are in machine.rs, how it crosses the land in walk.rs and
//! the cairn that calls it in cairn.rs. Only a host or a lone player runs
//! it; it travels to guests in every snapshot as one entity
//! (`QUAKE_KIND`) and is saved the same way with the rest of its realm's
//! entities, so a fight goes on after a reload.
//!
//! It leaves when nobody is near: with no player within `machine::LEASH`
//! blocks for `machine::ALONE_SECS` it burrows back into the ground, and
//! when everyone leaves its realm it is gone at once. Either way the raid
//! banner that called it drops on its cairn, so it can be called again.

mod cairn;
mod draw;
pub(super) mod machine;
mod walk;

use super::*;
use super::boss::Fighter;
use crate::defs::blocks::{QUAKESTONE, QUAKESTONE_LIT};
use crate::net::{NetEntity, R, W};
use machine::{Attack, Event, Phase, Quake, Sense};
use walk::{flat, forward, Way};

pub(super) const QUAKE_KIND: u16 = 249;
/// Its entity id. Creature ids count up from 1 and the Heartkeeper has
/// `boss::KEEPER_ID`, so neither reaches it.
pub(super) const QUAKE_ID: u32 = 0x7FFF_FF01;
/// Blocks from its middle that a blow reaches, and the ball that blows hit.
const BODY_RADIUS: f32 = 2.0;
/// Blocks from a player at which the Quakeback stops walking so it attacks from a clear gap.
pub(super) const STAND_OFF: f32 = 4.2;
/// Blocks from a player at which it stops walking, when it stands `rise`
/// layers above the player: farther when it is higher, as on a slope down
/// to the player, so its head does not hang over the player's view.
pub(super) fn stand_off(rise: f32) -> f32 {
    STAND_OFF + rise.clamp(0.0, 4.0)
}

/// Layers above its feet of the middle of that ball.
const BODY_MIDDLE: f32 = 1.6;
/// Blocks ahead of its middle where it feels for the way on.
const FRONT: f32 = 1.8;
/// Radians a second it turns while walking.
const TURN_RATE: f32 = 2.4;
const CHARGE_SPEED: f32 = 10.0;
/// Blocks from its middle that a charge throws players aside.
const CHARGE_REACH: f32 = 3.1;
const CHARGE_DAMAGE: f32 = 8.0;
/// Blocks a stomp reaches at each stage.
pub(super) const STOMP_REACH: [f32; 3] = [4.5, 4.5, 5.5];
const STOMP_DAMAGE: f32 = 7.0;
/// Blocks from where a boulder lands that it hurts.
pub(super) const HURL_REACH: f32 = 2.0;
const HURL_DAMAGE: f32 = 9.0;
/// Layers above or below it that its attacks still reach.
const DEPTH_REACH: f32 = 3.0;
/// Seconds between the columns it breaks through.
const CRUSH_EVERY: f32 = 0.15;
/// Blocks from its cairn where it comes up.
const RISE_FROM_CAIRN: f32 = 7.0;
/// Layers a second its feet move up onto a step or down a drop.
const CLIMB_RATE: f32 = 6.0;
const FALL_RATE: f32 = 12.0;

/// Which boss a swing under the crosshair is aimed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BossAim {
    Keeper,
    Quake,
}

/// The Quakeback and where it is, as the host runs it and guests draw it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Quakeback {
    pub k: Quake,
    /// the direction of its middle
    pub at: Vec3,
    /// the layer its feet are at
    pub y: f32,
    /// the way it faces, along the ground
    pub heading: Vec3,
    /// where a charge ends or a boulder lands
    pub mark: Vec3,
    /// its cairn's quakestone
    pub altar: Cell,
    /// blocks it has broken since it was called up
    pub crushed: u16,
    crush_cd: f32,
    /// players this charge has already thrown aside
    hit: Vec<u16>,
    /// which way it turns from a wall it cannot pass
    dodge: f32,
}

impl Quakeback {
    /// A Quakeback rousing at cairn `altar` for `n` players, to come up at
    /// `at` on layer `y` facing `heading`.
    fn new(altar: Cell, at: Vec3, y: f32, heading: Vec3, n: usize) -> Quakeback {
        Quakeback { k: Quake::new(n), at, y, heading, mark: at, altar, crushed: 0, crush_cd: 0.0, hit: Vec::new(), dodge: 1.0 }
    }

    /// The middle of its body in world space.
    pub fn middle(&self, spec: &PlanetSpec) -> Vec3 {
        self.at * spec.radius(self.y + BODY_MIDDLE)
    }

    /// Blocks a second it moves now, for guests to carry it on between
    /// snapshots the way the host moves it.
    fn speed(&self) -> f32 {
        match self.k.phase {
            Phase::Walk => machine::WALK_SPEED[self.k.stage() as usize],
            Phase::Strike(Attack::Charge) => CHARGE_SPEED,
            _ => 0.0,
        }
    }

    /// Turn towards `goal` by at most `rate` radians.
    fn turn_to(&mut self, goal: Vec3, rate: f32) {
        let want = flat(self.at, goal - self.at, self.heading);
        let angle = self.heading.angle_between(want);
        if angle <= rate {
            self.heading = want;
            return;
        }
        let axis = if self.heading.cross(want).dot(self.at) >= 0.0 { self.at } else { -self.at };
        self.heading = flat(self.at, glam::Quat::from_axis_angle(axis, rate) * self.heading, self.heading);
    }
}

/// The Quakeback as an entity for a snapshot or a save.
pub(super) fn quake_entity(spec: &PlanetSpec, q: &Quakeback) -> NetEntity {
    let mut w = W::default();
    let (tag, attack) = phase_code(q.k.phase);
    w.u8(tag);
    w.u8(attack);
    for v in [q.k.t, q.k.health, q.k.max_health, q.k.alone, q.y] {
        w.f32(v);
    }
    w.u8(q.k.fighters);
    w.u32(q.k.turn);
    w.u8(q.k.shown);
    w.u16(q.crushed);
    w.v3(q.mark.into());
    w.u32(q.altar.0);
    w.u32(q.altar.1 as u32);
    NetEntity { id: QUAKE_ID, kind: QUAKE_KIND, pos: (q.at * spec.r_sea).into(), heading: q.heading.into(), body: w.0 }
}

fn phase_code(p: Phase) -> (u8, u8) {
    match p {
        Phase::Rousing => (0, 0),
        Phase::Emerging => (1, 0),
        Phase::Walk => (2, 0),
        Phase::Tell(a) => (3, a as u8),
        Phase::Strike(a) => (4, a as u8),
        Phase::Winded => (5, 0),
        Phase::Crack => (6, 0),
        Phase::Dying => (7, 0),
        Phase::Burrow => (8, 0),
    }
}

fn phase_of(tag: u8, attack: u8) -> Option<Phase> {
    let a = *machine::ATTACKS.get(attack as usize)?;
    Some(match tag {
        0 => Phase::Rousing,
        1 => Phase::Emerging,
        2 => Phase::Walk,
        3 => Phase::Tell(a),
        4 => Phase::Strike(a),
        5 => Phase::Winded,
        6 => Phase::Crack,
        7 => Phase::Dying,
        8 => Phase::Burrow,
        _ => return None,
    })
}

/// The Quakeback from an entity, if it is one and every value makes sense
/// on sphere `spec`.
pub(super) fn read_quake(spec: &PlanetSpec, e: &NetEntity) -> Option<Quakeback> {
    if e.kind != QUAKE_KIND || e.id != QUAKE_ID {
        return None;
    }
    let mut r = R::new(&e.body);
    let phase = phase_of(r.u8().ok()?, r.u8().ok()?)?;
    let mut f = [0.0f32; 5];
    for v in &mut f {
        *v = r.f32().ok()?;
    }
    let [t, health, max_health, alone, y] = f;
    let (fighters, turn, shown, crushed) = (r.u8().ok()?, r.u32().ok()?, r.u8().ok()?, r.u16().ok()?);
    let mark = Vec3::from(r.v3().ok()?);
    let altar = (r.u32().ok()?, r.u32().ok()? as i32);
    let at = Vec3::from(e.pos);
    let heading = Vec3::from(e.heading);
    let sane = r.done()
        && f.iter().all(|v| v.is_finite() && *v >= 0.0)
        && (1.0..=Quake::scaled(255) + 1.0).contains(&max_health)
        && health <= max_health
        && y < spec.layers as f32
        && (0..spec.layers).contains(&altar.1)
        && shown <= 2
        && mark.is_finite()
        && at.is_finite()
        && at.length() > 1.0
        && heading.is_finite();
    if !sane {
        return None;
    }
    let at = at.normalize();
    let k = Quake { phase, t, health, max_health, fighters: fighters.max(1), turn, alone, shown };
    Some(Quakeback { k, at, y, heading: flat(at, heading, planet::tangent_frame(at).0), mark: mark.normalize_or(at), altar, crushed, crush_cd: 0.0, hit: Vec::new(), dodge: 1.0 })
}

impl realm::Realm {
    /// The Quakeback of this realm is gone, beaten (`beaten`) or not. A
    /// beaten one leaves its prizes where it fell; otherwise the raid
    /// banner that called it drops on its cairn and the cairn goes dark.
    fn quake_ends(&mut self, q: &Quakeback, beaten: bool) {
        let spec = self.world.spec().clone();
        if beaten {
            let pos = q.at * spec.radius(q.y + 1.0);
            self.motes.give(pos, experience::Source::Keeper);
            for (item, n) in [(craft::QUAKE_TUSK, 1), (craft::SEAM_CRYSTAL, 2)] {
                if let Some(stack) = craft::Stack::new(item, n) {
                    self.drops.spawn(&self.world, pos, stack);
                }
            }
            return;
        }
        let (t, k) = q.altar;
        if self.world.grid.is_tile(t) && self.world.get(t, k) == QUAKESTONE_LIT {
            self.world.set_edit(t, k, QUAKESTONE);
        }
        if let Some(stack) = craft::Stack::new(craft::RAID_BANNER, 1) {
            self.drops.spawn(&self.world, self.world.grid.center(t) * spec.radius(k as f32 + 1.5), stack);
        }
    }

    /// Everyone left this realm: a Quakeback here is gone at once. One
    /// already falling still leaves its prizes.
    pub(super) fn quake_away(&mut self) {
        if let Some(q) = self.quake.take() {
            let beaten = q.k.phase == Phase::Dying;
            self.quake_ends(&q, beaten);
        }
    }
}

impl Game {
    /// Each step, on a host or alone: run the Quakeback.
    pub(super) fn step_quake(&mut self, dt: f32) {
        if self.role.is_guest() {
            return;
        }
        let Some(mut q) = self.realm.quake.take() else { return };
        let mut fighters = Vec::new();
        self.fighters_into(&mut fighters);
        let spec = self.realm.world.spec().clone();
        let near: Vec<Fighter> = fighters.iter().copied().filter(|f| spec.blocks_between(f.dir, q.at) < machine::LEASH).collect();
        let target = near.iter().copied().min_by(|a, b| spec.blocks_between(a.dir, q.at).total_cmp(&spec.blocks_between(b.dir, q.at)));
        let sense = Sense { near: near.len(), dist: target.map(|f| spec.blocks_between(f.dir, q.at)) };
        let before = q.k.phase;
        let mut events: Vec<Event> = q.k.step(dt, sense).into_iter().collect();
        events.extend(self.move_quake(&mut q, target, dt));
        for e in events {
            if !self.quake_event(&mut q, e, target, &near) {
                return;
            }
        }
        if q.k.phase == Phase::Strike(Attack::Charge) {
            self.charge_hits(&mut q, &near);
        }
        if q.k.phase != before {
            self.quake_sound(before, q.k.phase);
        }
        self.realm.quake = Some(q);
    }

    /// Act on event `e`; false once the Quakeback is gone.
    fn quake_event(&mut self, q: &mut Quakeback, e: Event, target: Option<Fighter>, near: &[Fighter]) -> bool {
        let stage = q.k.stage();
        self.smoke_note(|| format!("quakeback: {e:?} at stage {}", stage + 1));
        let spec = self.realm.world.spec().clone();
        match e {
            Event::Roused => {
                let (t, k) = q.altar;
                if self.realm.world.get(t, k) == QUAKESTONE_LIT {
                    self.change_block(t, k, QUAKESTONE);
                }
                let tile = self.realm.world.grid.locate(q.at);
                self.particles.emit(crate::particles::ParticleKind::BlockBreak, q.at * spec.radius(q.y + 0.5), Some([0.47, 0.33, 0.22]), self.settings.particles, tile);
            }
            Event::Told(Attack::Charge) | Event::Told(Attack::Hurl) | Event::Told(Attack::Stomp) => self.aim_quake(q, target),
            Event::Rushed => q.hit.clear(),
            Event::Landed(Attack::Stomp) => {
                let reach = STOMP_REACH[stage as usize];
                self.ground_blow(q.at, q.y, reach, STOMP_DAMAGE, near, true);
            }
            Event::Landed(Attack::Hurl) => self.ground_blow(q.mark, q.y, HURL_REACH, HURL_DAMAGE, near, false),
            Event::Died => {
                self.realm.quake_ends(q, true);
                self.smoke_note(|| "the quakeback fell".to_string());
                return false;
            }
            Event::Gone => {
                self.realm.quake_ends(q, false);
                return false;
            }
            _ => {}
        }
        true
    }

    /// At the start of a warning: face the target and mark where the
    /// attack will go.
    fn aim_quake(&mut self, q: &mut Quakeback, target: Option<Fighter>) {
        let spec = self.realm.world.spec().clone();
        let goal = target.map_or(forward(&spec, q.at, q.heading, 4.0), |f| f.dir);
        q.turn_to(goal, std::f32::consts::PI);
        q.mark = match q.k.phase {
            Phase::Tell(Attack::Charge) => forward(&spec, q.at, q.heading, CHARGE_SPEED * machine::length(Phase::Strike(Attack::Charge), 0)),
            Phase::Tell(Attack::Hurl) => goal,
            _ => q.at,
        };
    }

    /// Move it for one step as its phase says; an event if a charge ran
    /// into a wall.
    fn move_quake(&mut self, q: &mut Quakeback, target: Option<Fighter>, dt: f32) -> Option<Event> {
        q.crush_cd = (q.crush_cd - dt).max(0.0);
        let mut stopped = None;
        let phase = q.k.phase;
        match phase {
            Phase::Walk => {
                let spec = self.realm.world.spec().clone();
                let gap = target.map(|f| {
                    q.turn_to(f.dir, TURN_RATE * dt);
                    (spec.blocks_between(f.dir, q.at), stand_off(q.y - f.y))
                });
                let step = match gap {
                    Some((d, off)) if d <= off => 0.0,
                    Some((d, off)) => (q.speed() * dt).min(d - off),
                    None => q.speed() * dt,
                };
                if step > 1e-4 && !self.quake_advance(q, step) {
                    // turn aside from a wall it cannot pass
                    q.heading = flat(q.at, glam::Quat::from_axis_angle(q.at, q.dodge * 1.0) * q.heading, q.heading);
                    q.dodge = -q.dodge;
                }
            }
            Phase::Strike(Attack::Charge) if !self.quake_advance(q, CHARGE_SPEED * dt) => {
                stopped = q.k.stopped();
            }
            _ => {}
        }
        self.settle_quake(q, dt);
        stopped
    }

    /// Walk `blocks` on, breaking a soft wall if it must; false if the
    /// way on is shut.
    fn quake_advance(&mut self, q: &mut Quakeback, blocks: f32) -> bool {
        let spec = self.realm.world.spec().clone();
        let probe = forward(&spec, q.at, q.heading, blocks + FRONT);
        let t = self.realm.world.grid.locate(probe);
        let base = q.y.round() as i32;
        match walk::way(&self.realm.world, t, base) {
            Way::Clear { .. } => {}
            Way::Crush { cells, .. } => {
                if !self.rules.on(1) { return false; }
                if q.crush_cd > 0.0 || q.crushed as usize + cells.len() > walk::CRUSH_LIMIT as usize {
                    return false;
                }
                for &k in &cells {
                    self.crush_cell((t, k), q.at);
                }
                q.crushed += cells.len() as u16;
                q.crush_cd = CRUSH_EVERY;
            }
            Way::Blocked => return false,
        }
        q.at = forward(&spec, q.at, q.heading, blocks);
        q.heading = flat(q.at, q.heading, q.heading);
        true
    }

    /// Break the block at `cell` in the Quakeback's way, dropping what
    /// bare hands would get from it.
    fn crush_cell(&mut self, cell @ (t, k): Cell, from: Vec3) {
        let b = self.realm.world.get(t, k);
        let roll = crate::noise::hash01(t as i64, k as i64, self.sim_steps as i64, self.realm.world.seed ^ 0xC0FFEE);
        if let Some(item) = craft::block_drop_rolled(b, craft::NOTHING, roll) {
            self.realm.drops.mined(&self.realm.world, cell, item, from);
        }
        self.change_block(t, k, AIR);
        self.burst(cell, b);
        self.audio.play(Sfx::Break(b.def().sound.brightness()));
    }

    /// Move its feet up onto a step or down a drop.
    fn settle_quake(&mut self, q: &mut Quakeback, dt: f32) {
        let w = &self.realm.world;
        let t = w.grid.locate(q.at);
        if !w.is_loaded(t) {
            return;
        }
        let goal = walk::rest(w, t, q.y.round() as i32) as f32;
        let d = goal - q.y;
        q.y += d.clamp(-FALL_RATE * dt, CLIMB_RATE * dt);
    }

    /// Players in a charge's way are thrown aside, each once a charge.
    fn charge_hits(&mut self, q: &mut Quakeback, near: &[Fighter]) {
        let spec = self.realm.world.spec().clone();
        for f in near {
            if spec.blocks_between(f.dir, q.at) < CHARGE_REACH && (f.y - q.y).abs() < DEPTH_REACH && !q.hit.contains(&f.id) {
                q.hit.push(f.id);
                self.boss_blow(f.id, CHARGE_DAMAGE, q.at);
            }
        }
    }

    /// A blow along the ground within `reach` blocks of `centre` near
    /// layer `y`. A stomp (`grounded`) misses players in the air.
    fn ground_blow(&mut self, centre: Vec3, y: f32, reach: f32, damage: f32, near: &[Fighter], grounded: bool) {
        let spec = self.realm.world.spec().clone();
        let tile = self.realm.world.grid.locate(centre);
        self.particles.emit(crate::particles::ParticleKind::DigChip, centre * spec.radius(y + 0.2), Some([0.55, 0.48, 0.42]), self.settings.particles, tile);
        for f in near {
            if spec.blocks_between(f.dir, centre) < reach && (f.y - y).abs() < DEPTH_REACH && (f.on_ground || !grounded) {
                self.boss_blow(f.id, damage, centre);
            }
        }
    }

    /// The sound of the Quakeback going from phase `from` to `to`, on
    /// hosts and guests.
    pub(super) fn quake_sound(&mut self, from: Phase, to: Phase) {
        match to {
            Phase::Emerging => self.audio.play(Sfx::Thunder(0.5)),
            Phase::Tell(Attack::Charge) => self.audio.play(Sfx::RamStamp(1.0)),
            Phase::Tell(Attack::Stomp) => self.audio.play(Sfx::MireHeave(1.0)),
            Phase::Tell(Attack::Hurl) => self.audio.play(Sfx::MireHeave(0.7)),
            Phase::Crack | Phase::Dying => self.audio.play(Sfx::KeeperCry),
            Phase::Burrow => self.audio.play(Sfx::Thunder(0.3)),
            Phase::Walk if matches!(from, Phase::Strike(Attack::Hurl) | Phase::Strike(Attack::Stomp)) => self.audio.play(Sfx::KeeperBoom),
            _ => {}
        }
    }

    /// The Quakeback's body as a ball, `(centre, radius)`, while it is out.
    pub(super) fn quake_ball(&self) -> Option<(Vec3, f32)> {
        let q = self.realm.quake.as_ref().filter(|q| q.k.up())?;
        let spec = self.realm.world.spec();
        let c = q.middle(spec);
        Some((c, BODY_RADIUS * c.length() * (spec.q - 1.0)))
    }

    /// A blow of `damage` reached the Quakeback.
    pub(super) fn hurt_quake(&mut self, damage: f32) {
        let Some(q) = self.realm.quake.as_mut() else { return };
        let before = q.k.phase;
        let e = q.k.hurt(damage);
        let (after, health) = (q.k.phase, q.k.health);
        let pos = q.middle(self.realm.world.spec());
        if e == Event::Glanced {
            self.audio.play(Sfx::KeeperClank);
        } else {
            self.audio.play(Sfx::MobHurt);
            let tile = self.realm.world.grid.locate(pos);
            self.particles.emit(crate::particles::ParticleKind::MobHit, pos, None, self.settings.particles, tile);
        }
        self.smoke_note(|| format!("quakeback hit: {e:?}, health {health:.0}"));
        if after != before {
            self.quake_sound(before, after);
        }
    }

    /// This player's swing reached the Quakeback.
    pub(in crate::game) fn swing_at_quake(&mut self, blow: combat::Blow) {
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&crate::net::Msg::HitEntity { id: QUAKE_ID, slot: self.hotbar as u8, from: blow.from.into() });
            return;
        }
        self.hurt_quake(blow.damage);
    }

    /// Host: guest `id` swung with hotbar `slot`, giving `blow` if the
    /// swing was allowed; it lands if the guest is in reach of the body.
    pub(in crate::game) fn guest_hit_quake(&mut self, id: u16, blow: Option<combat::Blow>, slot: usize) {
        let (Some(blow), Some((middle, rad))) = (blow, self.quake_ball()) else { return };
        let spec = self.realm.world.spec().clone();
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        let Some(body) = &c.body else { return };
        let eye = body.world_at(&spec, player::EYE);
        if eye.distance(middle) > rad + 5.0 * (spec.q - 1.0) * eye.length() {
            return;
        }
        if !self.creative {
            c.wear_tool(slot, 1);
        }
        c.sync_inventory();
        self.hurt_quake(blow.damage);
    }

    /// Guest: the Quakeback from a snapshot, sounding its new phase.
    pub(super) fn receive_quake(&mut self, entities: &[NetEntity]) {
        let before = self.realm.quake.as_ref().map(|q| q.k.phase);
        self.realm.quake = entities.iter().find_map(|e| read_quake(self.realm.world.spec(), e));
        let after = self.realm.quake.as_ref().map(|q| q.k.phase);
        if let (Some(from), Some(to)) = (before, after)
            && from != to
        {
            self.quake_sound(from, to);
        }
    }

    /// Guest, each frame: carry the Quakeback on between snapshots.
    pub(super) fn coast_quake(&mut self, dt: f32) {
        let spec = self.realm.world.spec().clone();
        let Some(q) = self.realm.quake.as_mut() else { return };
        q.k.t += dt;
        let step = q.speed() * dt;
        q.at = forward(&spec, q.at, q.heading, step);
        q.heading = flat(q.at, q.heading, q.heading);
    }
}

#[cfg(test)]
mod tests;
