//! Creature simulation. Physical entities share position and stable identity,
//! while their typed payloads keep unrelated simulation loops independent.
pub use crate::defs::creatures::Kind;
use crate::combat::{Blow, Guard, RULES};
use crate::defs::creatures::{Behaviour, Habitat};
use crate::defs::looks::*;
use crate::mesh::Vertex;
use crate::noise::splitmix;
use crate::planet::{tangent_frame, PlanetSpec};
use crate::player::Body;
use crate::world::{self, World};
use glam::{Quat, Vec3};

mod bond;
pub use bond::{owner_key, Bond, Label, Lead, Name, OwnerKey, NAME_MAX};
pub mod construct;
mod herd;
pub use herd::Herd;
pub use spawn::Spawning;
use spawn::DESPAWN_DIST;

/// Seconds of respawn safety: no stalker spawns near the player.
pub const SAFE_TIME: f32 = 15.0;
/// For the first part of it, stalkers ignore the player and cannot hurt them.
pub const SAFE_HIDDEN: f32 = 5.0;
/// Stalkers this close to a player who just respawned are removed.
pub const SAFE_CLEAR: f32 = 32.0;

pub struct Entity<T> {
    pub id: u32,
    pub body: Body,
    pub state: T,
}

pub type Mob = Entity<Creature>;
pub struct Creature {
    pub effects: crate::effects::Effects,
    burrow: f32,
    pub waypoint:Option<u32>,
    pub herd:Herd,
    pub bond: Bond,
    pub ride: Ride,
    pub kind: Kind,
    pub heading: Vec3,
    pub health: f32,
    think: f32,
    idle: bool,
    flee: f32,
    attack_cd: f32,
    pub hurt_flash: f32,
    call_timer: f32,
    pub alive: bool,
    guard: Guard,
    /// progress of the current wind-up, 0 when not winding up, up to 1
    pub charge: f32,
    /// seconds a `Provoked` creature stays angry
    anger: f32,
    /// seconds until a nesting sea turtle can lay eggs again
    pub(super) egg_cd: f32,
    /// whether a fleeing squid has already released its ink cloud
    pub(super) inked: bool,
    /// where a bee is going and what it carries
    pub bee: bee::Trip,
    /// `(mob_id, seconds)` of a Driftling currently drawing this hostile away
    pub taunt: Option<(u32, f32)>,
}

/// Which of a creature's sounds an event plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cry {
    Call = 0,
    Warn = 1,
    Release = 2,
}

impl Cry {
    pub fn from_u8(v: u8) -> Option<Cry> {
        [Cry::Call, Cry::Warn, Cry::Release].into_iter().find(|c| *c as u8 == v)
    }
    /// The sound `kind` makes for this cry, `gain` 0 to 1.
    pub fn sound(self, kind: Kind, gain: f32) -> Option<crate::sound::Sfx> {
        let d = kind.def();
        match self {
            Cry::Call => d.call,
            Cry::Warn => d.warn,
            Cry::Release => d.release,
        }
        .map(|f| f(gain))
    }
}

/// Things that happened during a mob update, for the game to act on.
#[derive(Debug, PartialEq)]
pub enum MobEvent {
    /// `target` indexes the player list passed to `update`
    HitPlayer {
        target: usize,
        blow: Blow,
    },
    Call {
        kind: Kind,
        pos: Vec3,
        cry: Cry,
    },
    Died {
        id: u32,
        saddle: bool,
        pack: bool,
        kind: Kind,
        pos: Vec3,
    },
    /// a blast that hurts every player within `radius` blocks of `pos`,
    /// less with distance
    Burst {
        pos: Vec3,
        radius: f32,
        damage: f32,
        knockback: f32,
    },
    /// creature `owner` throws `shot` from `from` along `aim`; a flask
    /// carries the burst `tonic`
    Shoot {
        owner: u32,
        shot: crate::defs::shots::Shot,
        from: Vec3,
        aim: Vec3,
        tonic: Option<crate::defs::items::tonics::Tonic>,
    },
    /// a startled squid released an ink cloud at `pos`
    InkCloud {
        pos: Vec3,
    },
    /// a sea turtle laid eggs on sand at `(tile, layer)`
    LayEgg {
        tile: u32,
        layer: i32,
    },
    /// a bee took pollen from the flower at `(tile, layer)`
    Pollinate {
        tile: u32,
        layer: i32,
    },
    /// a bee went back into the hive at `hive`, with pollen or without
    Home {
        hive: (u32, i32),
        pollen: bool,
    },
    /// a Driftling laid a thin snow or silt trace at `(tile, layer)`
    Trail {
        tile: u32,
        layer: i32,
        block: crate::defs::blocks::Block,
    },
}

pub struct Mobs {
    pub vibrations: Vec<(Vec3, f32)>,
    pub ignore_players: bool,
    pub held:[crate::craft::Item;crate::net::MAX_PLAYERS],
    /// the bond key of each player passed to `update_safe`, in order
    pub keys: [OwnerKey; crate::net::MAX_PLAYERS],
    /// the player id of each player passed to `update_safe`, in order
    pub ids: [u16; crate::net::MAX_PLAYERS],
    /// the last creature each player fought, by bond key
    foes: Vec<(OwnerKey, u32)>,
    gathered: companion::Gathered,
    bites: Vec<(u32, Blow)>,
    pub list: Vec<Mob>,
    spawn_timer: f32,
    pub spawn_rate: f32,
    pub sleepless: [bool; crate::net::MAX_PLAYERS],
    pub hide_hook: bool,
    nest_timer: f32,
    rng: u64,
    next_id: u32,
    spawn_turn: usize,
    places: Vec<(Kind, Vec3)>,
    /// directions of active rafts on the planet, refreshed before each update
    pub rafts: Vec<Vec3>,
    /// the weather keeps bees in their hives
    pub foul: bool,
}

/// What a creature knows about its surroundings during one step.
struct Senses<'a> {
    world: &'a World,
    players: &'a [&'a Body],
    /// the nearest player it may attack, by index, and how far away
    prey: Option<(usize, f32)>,
    /// standing in daylight
    sunlit: bool,
    /// the middle of the others of its kind close by, if there are any
    kin: Option<Vec3>,
    r: [f32; 3],
    dt: f32,
}

/// Others of the same kind as creature `i` count as close within this
/// many blocks.
const KIN_RANGE: f32 = 10.0;

fn kin_near(spec: &PlanetSpec, places: &[(Kind, Vec3)], i: usize) -> Option<Vec3> {
    let (kind, dir) = places[i];
    let cos_lim = spec.angle(KIN_RANGE).cos();
    let near = places.iter().enumerate().filter(|&(j, p)| j != i && p.0 == kind && p.1.dot(dir) > cos_lim);
    let (sum, n) = near.fold((Vec3::ZERO, 0), |(s, n), (_, p)| (s + p.1, n + 1));
    (n > 0).then(|| sum.normalize())
}

struct StepCtx<'a> {
    sleepless: &'a [bool],
    vibrations: &'a [(Vec3, f32)],
    ignore_players: bool,
    keys: &'a [OwnerKey],
    gathered: &'a companion::Gathered,
    held:&'a [crate::craft::Item],
    world: &'a World,
    players: &'a [&'a Body],
    safe: &'a [f32],
    sun: Vec3,
    places: &'a [(Kind, Vec3)],
    rafts: &'a [Vec3],
    foul: bool,
    dt: f32,
}

fn step_mob(m: &mut Mob, ctx: &StepCtx<'_>, i: usize, r: [f32; 3], events: &mut Vec<MobEvent>, bites: &mut Vec<(u32, Blow)>) {
    let dt = ctx.dt;
    m.state.attack_cd = (m.state.attack_cd - dt).max(0.0);
    m.state.guard.tick(dt);
    m.state.hurt_flash = (m.state.hurt_flash - dt).max(0.0);
    m.state.flee = (m.state.flee - dt).max(0.0);
    if let Some((_, left)) = &mut m.state.taunt {
        *left -= dt;
        if *left <= 0.0 {
            m.state.taunt = None;
        }
    }
    m.state.think -= dt;
    m.state.call_timer -= dt;
    let hidden = |j: usize| ctx.safe.get(j).copied().unwrap_or(0.0) > SAFE_TIME - SAFE_HIDDEN;
    let (mut target, mut dist) = (0usize, f32::MAX);
    let mut prey: Option<(usize, f32)> = None;
    for (j, p) in ctx.players.iter().enumerate() {
        if m.state.kind==Kind::Veilhook && !ctx.sleepless[j] { continue; }
        let d = ctx.world.spec().blocks_between(m.body.dir, p.dir);
        if d < dist {
            target = j;
            dist = d;
        }
        let audible = m.state.kind != Kind::Stilljaw || ((p.y - m.body.y).abs() < 5.
            && (p.vel.length() > 2.1 || p.vy.abs() > 3.));
        if audible && !ctx.ignore_players && !hidden(j) && prey.is_none_or(|(_, pd)| d < pd) {
            prey = Some((j, d));
        }
    }
    let player = ctx.players[target];
    m.age(ctx.world,dt);
    if dist > DESPAWN_DIST && !m.state.herd.kept && !m.state.bond.keeps() && m.state.kind.def().behaviour != Behaviour::Construct {
        m.state.alive = false;
        return;
    }
    let def = m.state.kind.def();
    let sunlit = m.body.dir.dot(ctx.sun) > 0.1 && ctx.world.sky_light(m.body.tile, (m.body.y + 1.) as i32) >= world::light::SUN_HARM;
    if sunlit {
        m.state.health -= dt * def.sun_damage;
    }
    let kin = if def.behaviour == Behaviour::Plod { kin_near(ctx.world.spec(), ctx.places, i) } else { None };
    let s = Senses { world: ctx.world, players: ctx.players, prey, sunlit, kin, r, dt };
    let mut swim_vy: Option<f32> = None;
    let speed = if let Some(s) = m.ridden(dt, r[2]).or_else(|| m.leashed(ctx)).or_else(|| m.companion(ctx, bites)).or_else(|| m.warded(ctx)) {
        s
    } else if (m.state.kind.hostile() || m.state.kind.raider())
        && let Some(s) = construct::chase_taunt(m, ctx, bites)
    {
        s
    } else if (def.behaviour==Behaviour::Chase || m.state.kind.raider()) && let Some(t)=m.state.waypoint {
        m.state.heading=toward(m.body.dir,ctx.world.grid.center(t));
        def.speed
    } else {match def.behaviour {
        Behaviour::Resident => {
            if let Some(t)=m.state.waypoint.filter(|&t|t!=m.body.tile) {
                m.state.heading=toward(m.body.dir,ctx.world.grid.center(t));
                def.speed
            } else {0.}
        }
        Behaviour::Wander => m.follow(ctx).unwrap_or_else(||ai::wander(m,ctx.world,player,r)),
        Behaviour::Chase if m.state.kind == Kind::Stilljaw && ctx.vibrations.iter().any(|&(dir,y)| {
            if (m.body.y-y).abs() > 5. || ctx.world.spec().blocks_between(m.body.dir,dir) > 16. { return false; }
            m.state.heading = toward(m.body.dir,dir);
            m.state.charge = 0.;
            true
        }) => def.speed,
        Behaviour::Chase if m.state.kind == Kind::Stilljaw && prey.is_none() => {
            m.state.charge = 0.;
            0.
        }
        Behaviour::Chase => ai::chase(ctx.world.spec(), m, ctx.players, prey, r, dt, events),
        Behaviour::Plod => plod::step(m, &s, events),
        Behaviour::Ambush => ambush::step(m, &s, events),
        Behaviour::Lob => lob::step(m, &s, events),
        Behaviour::Provoked => deep::provoked(m, &s, player, events),
        Behaviour::Trade => deep::shy(m, ctx, player, r),
        Behaviour::Swim(role) => {
            let (sp, vy) = swim::step(m, ctx, i, role, prey, r, events);
            swim_vy = vy;
            sp
        }
        Behaviour::Hive => {
            let (sp, vy) = bee::step(m, ctx, prey, r, events);
            swim_vy = Some(vy);
            sp
        }
        Behaviour::Construct => construct::step(m, ctx, r, events, bites),
    }};
    if m.state.call_timer <= 0. {
        m.state.call_timer = if m.state.kind.hostile() { 3. + r[1] * 5. } else { 5. + r[0] * 8. };
        if m.state.kind.def().call.is_some() {
            events.push(m.cry(ctx.world.spec(), Cry::Call));
        }
    }
    let (speed,vy) = wildlife::motion(m,ctx.world,dist,speed,swim_vy,dt);
    if m.state.burrow==0. || m.state.burrow>=2.5 { ai::advance_with_vy(m, ctx.world, speed, vy, dt); }
    if !def.swims && def.behaviour != Behaviour::Construct && m.state.effects.level(crate::effects::Effect::Gills) == 0. && m.body.in_water && m.body.fluid_depth>=m.body.height {
        m.state.health-=dt*1.5;
    }
    if m.body.in_lava {
        m.state.health -= dt * 4.0 * (1. - 0.5 * m.state.effects.level(crate::effects::Effect::Cool));
    }
    let change = m.state.effects.tick(dt);
    m.state.health += change.min((def.health - m.state.health).max(0.));
    if m.state.health <= 0.0 {
        m.state.alive = false;
        events.push(MobEvent::Died {
            id: m.id,
            saddle: m.state.bond.saddle,
            pack: m.state.bond.pack,
            kind: m.state.kind,
            pos: m.body.world_at(ctx.world.spec(), 0.5),
        });
    }
}

/// Unit tangent at `from` pointing toward `to`.
pub fn toward(from: Vec3, to: Vec3) -> Vec3 {
    let d = to - from * to.dot(from);
    d.normalize_or(tangent_frame(from).0)
}

impl Mob {
    /// A court resident lying in bed for the night; the court sets its
    /// `charge` to 1 then.
    pub fn asleep(&self) -> bool {
        self.state.kind.def().behaviour == Behaviour::Resident && self.state.charge > 0.5
    }

    fn cry(&self, spec: &PlanetSpec, cry: Cry) -> MobEvent {
        MobEvent::Call { kind: self.state.kind, pos: self.body.world_at(spec, self.body.height * 0.7), cry }
    }

    /// Bytes `write_motion` writes.
    pub const MOTION_BYTES: usize = 33;

    pub fn write_motion(&self, w: &mut crate::net::W) {
        let a = &self.state;
        w.v3(self.body.vel.into());
        for f in [self.body.vy, a.think, a.flee, a.attack_cd, a.call_timer] {
            w.f32(f);
        }
        w.u8(a.idle as u8);
    }
    pub fn read_motion(&mut self, r: &mut crate::net::R) -> Result<(), String> {
        let a = &mut self.state;
        self.body.vel = r.v3()?.into();
        if !self.body.vel.is_finite() {
            return Err("invalid velocity".into());
        }
        for f in [&mut self.body.vy, &mut a.think, &mut a.flee, &mut a.attack_cd, &mut a.call_timer] {
            *f = r.f32()?;
            if !f.is_finite() {
                return Err("invalid creature state".into());
            }
        }
        a.idle = r.u8()? != 0;
        Ok(())
    }
}

/// Snapshot or saved fields needed to build a creature on a guest or on reload.
pub struct NetMob {
    pub id: u32,
    pub kind: Kind,
    pub dir: Vec3,
    pub y: f32,
    pub heading: Vec3,
    pub health: f32,
    pub hurt: f32,
    pub speed: f32,
    pub hint: u32,
}

impl Mobs {
    pub fn restore(&mut self, m: Mob) {
        self.next_id = self.next_id.max(m.id + 1);
        self.list.push(m);
    }

    pub fn new(seed: u64) -> Mobs {
        Mobs {
            ignore_players: false,
            vibrations: Vec::new(),
            held:[crate::craft::NOTHING;crate::net::MAX_PLAYERS],
            keys: [0; crate::net::MAX_PLAYERS],
            ids: [0; crate::net::MAX_PLAYERS],
            foes: Vec::new(),
            gathered: Default::default(),
            bites: Vec::new(),
            list: Vec::new(),
            spawn_timer: 0.0,
            spawn_rate: 1.,
            sleepless: [false; crate::net::MAX_PLAYERS], hide_hook:false,
            nest_timer: 0.0,
            rng: seed | 1,
            next_id: 1,
            spawn_turn: 0,
            places: Vec::new(),
            rafts: Vec::new(),
            foul: false,
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng = splitmix(self.rng);
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn loot(&mut self, kind: Kind) -> impl Iterator<Item = crate::craft::Stack> + '_ {
        kind.def()
            .drops
            .iter()
            .filter_map(|&(item, n, chance)| if self.rand() < chance { crate::craft::Stack::new(item, n) } else { None })
    }

    pub fn spawn(&mut self, world: &World, kind: Kind, dir: Vec3, y: f32) -> usize {
        let (hw, h) = (kind.def().half_width, kind.def().height);
        let body = Body::new(world, dir, y, hw, h);
        let heading = tangent_frame(body.dir).0;
        let think = self.rand() * 2.0;
        let id = self.next_id;
        self.next_id += 1;
        self.list.push(Mob {
            id,
            body,
            state: Creature {
                burrow: 0.,
                effects: Default::default(),
                herd:Default::default(),
                bond: Bond { gait: (splitmix(self.rng ^ id as u64) >> 56) as u8, ..Default::default() },
                waypoint:None,
                kind,
                heading,
                health: kind.def().health,
                think,
                idle: false,
                flee: 0.0,
                attack_cd: 0.0,
                hurt_flash: 0.0,
                call_timer: 2.0 + think * 3.0,
                alive: true,
                guard: Guard::default(),
                charge: 0.0,
                anger: 0.0,
                egg_cd: 15.0 + think * 15.0,
                inked: false,
                ride: Ride::default(),
                bee: Default::default(),
                taunt: None,
            },
        });
        self.list.len() - 1
    }

    /// A mob as a LAN guest sees it: position and look only, no behaviour.
    pub fn from_net(world: &World, m: NetMob) -> Mob {
        let (hw, h) = (m.kind.def().half_width, m.kind.def().height);
        let dir = m.dir.normalize_or(Vec3::Y);
        let mut body = Body::new_at(world, dir, m.y, hw, h, m.hint);
        body.vel = m.heading * m.speed;
        Mob {
            id: m.id,
            body,
            state: Creature {
                burrow: 0.,
                effects: Default::default(),
                herd:Default::default(),
                bond: Bond::default(),
                waypoint:None,
                kind: m.kind,
                heading: m.heading,
                health: m.health,
                think: 0.0,
                idle: false,
                flee: 0.0,
                attack_cd: 0.0,
                hurt_flash: m.hurt,
                call_timer: 0.0,
                alive: true,
                guard: Guard::default(),
                charge: 0.0,
                anger: 0.0,
                egg_cd: 30.0,
                inked: false,
                ride: Ride::default(),
                bee: Default::default(),
                taunt: None,
            },
        }
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.list.iter().position(|m| m.id == id)
    }

    #[cfg(test)]
    pub fn hostile_count(&self) -> usize {
        self.list.iter().filter(|m| m.state.kind.hostile()).count()
    }

    /// Remove every stalker within `SAFE_CLEAR` blocks of `dir`.
    pub fn clear_stalkers_near(&mut self, spec: &PlanetSpec, dir: Vec3) {
        self.list.retain(|m| !m.state.kind.hostile() || spec.blocks_between(m.body.dir, dir) > SAFE_CLEAR);
    }

    /// Advance each creature relative to its nearest player. Spawn attempts
    /// rotate between players and use the sun at the proposed location.
    /// `safe[j]` is the seconds of respawn safety player j
    /// has left (see `SAFE_TIME`). While more than `SAFE_TIME - SAFE_HIDDEN`
    /// remains, stalkers ignore the player and any within `SAFE_CLEAR`
    /// blocks are removed; until it runs out, no stalker spawns near them.
    pub fn update_safe(&mut self, world: &World, players: &[&Body], safe: &[f32], sun: Vec3, spawning: &Spawning, dt: f32) -> Vec<MobEvent> {
        let mut events = Vec::new();
        if players.is_empty() {
            return events;
        }
        let safe_at = |j: usize| safe.get(j).copied().unwrap_or(0.0);
        let hidden = |j: usize| safe_at(j) > SAFE_TIME - SAFE_HIDDEN;
        for (j, p) in players.iter().enumerate() {
            if hidden(j) {
                self.clear_stalkers_near(world.spec(), p.dir);
            }
        }
        self.spawn_timer -= dt * self.spawn_rate;
        if spawning.on && self.spawn_timer <= 0.0 {
            let j = self.spawn_turn % players.len();
            self.spawn_turn = self.spawn_turn.wrapping_add(1);
            let in_mine = world.in_mine(players[j].dir, players[j].y);
            // one attempt per second (faster inside abandoned mines), taking turns between players
            self.spawn_timer = (if in_mine { 0.55 } else { 1.0 }) / players.len() as f32;
            self.try_spawn(world, players[j], sun, spawning, safe_at(j) > 0., in_mine);
        }
        self.nest_timer -= dt;
        if spawning.on && spawning.hostile && self.nest_timer <= 0.0 {
            self.nest_timer = spawn::NEST_INTERVAL;
            self.try_spawn_nests(world, players, safe, sun);
        }
        let mut places = std::mem::take(&mut self.places);
        places.clear();
        if self.list.iter().any(|m| {
            matches!(
                m.state.kind.def().behaviour,
                Behaviour::Plod | Behaviour::Swim(crate::defs::creatures::SwimRole::School)
            )
        }) {
            places.extend(self.list.iter().map(|m| (m.state.kind, m.body.dir)));
        }
        let rafts = std::mem::take(&mut self.rafts);
        let mut gathered = std::mem::take(&mut self.gathered);
        self.gather(&mut gathered);
        let mut bites = std::mem::take(&mut self.bites);
        let (held, keys, ids) = (self.held, self.keys, self.ids);
        self.settle_mounts(&ids[..players.len()], &keys[..players.len()]);
        let vibrations = std::mem::take(&mut self.vibrations);
        let sleepless=self.sleepless;
        let ctx = StepCtx { sleepless:&sleepless, vibrations: &vibrations, ignore_players: self.ignore_players, keys: &keys, gathered: &gathered, held:&held,world, players, safe, sun, places: &places, rafts: &rafts, foul: self.foul, dt };
        for i in 0..self.list.len() {
            let r = [self.rand(), self.rand(), self.rand()];
            let before = events.len();
            step_mob(&mut self.list[i], &ctx, i, r, &mut events, &mut bites);
            let id = self.list[i].id;
            for e in &events[before..] {
                if let MobEvent::HitPlayer { target, .. } = e {
                    self.mark_foe(keys[*target], id);
                }
            }
        }
        self.vibrations = vibrations;
        for (id, blow) in bites.drain(..) {
            if let Some(j) = self.index_of(id) {
                self.strike(world.spec(), j, &blow);
            }
        }
        self.gathered = gathered;
        self.bites = bites;
        self.places = places;
        self.rafts = rafts;
        self.list.retain(|m| m.state.alive);
        events
    }

    /// Distance along the ray and perpendicular distance from the ray to mob
    /// i's vertical body axis, if the ray passes through its hit capsule.
    pub(super) fn ray_measure(&self, spec: &PlanetSpec, i: usize, origin: Vec3, dir: Vec3, max: f32) -> Option<(f32, f32, f32)> {
        let m = &self.list[i];
        let scale = spec.radius(m.body.y + 1.0) - spec.radius(m.body.y);
        let h = if m.asleep() { 0.62 } else { m.body.height };
        let cap = (m.body.half_w * 0.85).min(h * 0.5);
        let a = m.body.world_at(spec, cap);
        let b = m.body.world_at(spec, (h - cap).max(cap));
        let u = b - a;
        let w0 = origin - a;
        let b_dot = dir.dot(u);
        let c_dot = u.dot(u);
        let d_dot = dir.dot(w0);
        let e_dot = u.dot(w0);
        let denom = c_dot - b_dot * b_dot;
        let s = if c_dot <= 1e-8 {
            0.0
        } else if denom <= 1e-8 {
            (e_dot / c_dot).clamp(0.0, 1.0)
        } else {
            ((e_dot - b_dot * d_dot) / denom).clamp(0.0, 1.0)
        };
        let q = a + u * s;
        let t = (q - origin).dot(dir);
        let perp = (origin + dir * t - q).length();
        let rad = (m.body.half_w + 0.22) * scale;
        ((0.0..=max).contains(&t) && perp < rad).then_some((t, perp, scale))
    }

    /// How far along a ray mob i is, if the ray passes through it.
    pub fn ray_dist(&self, spec: &PlanetSpec, i: usize, origin: Vec3, dir: Vec3, max: f32) -> Option<f32> {
        self.ray_measure(spec, i, origin, dir, max).map(|(t, _, _)| t)
    }

    /// Damage mob i and knock it away from `from` (a direction).
    #[cfg(test)]
    pub fn hit(&mut self, i: usize, damage: f32, from: Vec3) -> bool {
        self.strike(&PlanetSpec::default_size(), i, &Blow { damage, knockback: 6.0, from })
    }

    /// Hit mob i unless it is still invulnerable from the last hit.
    /// Returns whether the blow landed.
    pub fn strike(&mut self, spec: &PlanetSpec, i: usize, blow: &Blow) -> bool {
        let m = &mut self.list[i];
        if !m.state.guard.admit(RULES.creature_invulnerable) {
            return false;
        }
        m.state.health -= blow.damage * m.state.effects.damage();
        m.state.hurt_flash = 0.3;
        let attack = m.state.kind.def().attack;
        if attack.interrupt && m.state.charge > 0.0 {
            m.state.charge = 0.0;
            m.state.attack_cd = attack.cooldown;
        }
        crate::combat::knock(&mut m.body, blow.from, blow.knockback);
        if matches!(m.state.kind.def().behaviour, Behaviour::Provoked | Behaviour::Hive) {
            self.provoke(spec, i);
        } else if !m.state.kind.hostile() {
            m.state.flee = 3.0;
        }
        true
    }
}
mod ai;
mod companion;
mod mount;
pub use mount::Ride;
mod tack;
mod figure;
mod pick;
mod ambush;
mod bee;
pub use bee::Trip;
mod deep;
mod lob;
mod plod;
mod spawn;
mod wildlife;
mod swim;
pub use figure::{mesh_player_into, mesh_rider_into, mesh_stand_into, ray_hits_figure, stance, stand_posture, Outfit, Posture, STAND_BASE};
#[cfg(test)]
mod tests;
