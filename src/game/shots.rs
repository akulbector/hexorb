//! Projectiles in flight. Only the host (or a single player) moves them
//! and decides what they hit; a guest draws the copies in each snapshot
//! and moves them on between snapshots. Speeds and damage come from the
//! projectile table in `defs::shots`.
use super::actions::trace;
use super::*;
use glam::Quat;
use crate::craft::Inventory;
use crate::defs::shots::Shot;
use crate::net::{NetEntity, R, W};

#[path = "arrows.rs"]
mod arrows;
use arrows::Impact;

pub(super) const SHOT_KIND: u16 = 254;
/// The oldest projectile goes when a new one would pass this.
const MAX_SHOTS: usize = 64;
/// Ids of projectiles have both top bits set, so they never match the id
/// of a creature (top bit clear) or a ground stack (top bit only).
const SHOT_ID_BITS: u32 = 3 << 30;
/// A release before this fraction of the full draw throws nothing.
pub(super) const MIN_POWER: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Owner {
    /// the host is player 0
    Player(u16),
    Creature(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flying {
    pub tonic: Option<craft::tonics::Tonic>,
    pub id: u32,
    pub kind: Shot,
    pub pos: Vec3,
    /// world units per second
    pub vel: Vec3,
    pub owner: Owner,
    pub damage: f32,
    pub age: f32,
    pub impact: Option<Impact>,
    pub pierce: u8,
    pub hit_mobs: Vec<u32>,
    pub no_stick: bool,
    pub spear: Option<craft::Stack>,
}

/// What a projectile ran into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Struck {
    Terrain,
    Catch(Item),
    Creature(usize),
    Player(u16),
    /// the Heartkeeper's core
    Keeper,
    /// the Quakeback's body
    Quake,
}

#[derive(Default)]
pub(super) struct Shots {
    pub list: Vec<Flying>,
    next: u32,
}

#[inline]
fn block_size(spec: &PlanetSpec, pos: Vec3) -> f32 {
    pos.length().max(1e-3) * (spec.q - 1.0)
}

/// Take one round of ammunition for the launcher in hotbar `slot` and wear
/// the launcher. Single player and the host (for a guest) both use this.
/// Returns the projectile and the launcher if it broke.
pub(super) fn load(inv: &mut Inventory, slot: usize, creative: bool) -> Option<(Shot, Option<Item>)> {
    if slot >= craft::HOTBAR_SLOTS || inv.hotbar_item(slot).def().draw <= 0.0 {
        return None;
    }
    if creative {
        let shot = inv.hotbar_item(slot).def().cast.or_else(|| inv.ammunition(inv.hotbar_item(slot).def().bow).map(|(_, shot)| shot))?;
        return Some((shot, None));
    }
    if inv.hotbar_item(slot).def().tonic.is_some_and(|t| t.thrown) {
        inv.take_from_slot(slot, 1)?;
        return Some((Shot::Flask, None));
    }
    if let Some(shot)=inv.hotbar_item(slot).def().cast {
        return Some((shot,inv.damage_slot(slot,1)));
    }
    let (ammo, shot) = inv.ammunition(inv.hotbar_item(slot).def().bow)?;
    inv.take_from_slot(ammo, 1)?;
    Some((shot, inv.damage_slot(slot, 1)))
}

impl Shots {
    /// Throw a `kind` projectile from `pos` along `aim` at `power` (0..1)
    /// of its full speed and damage.
    pub fn fire(&mut self, spec: &PlanetSpec, kind: Shot, pos: Vec3, aim: Vec3, power: f32, owner: Owner) -> &mut Flying {
        if kind.def().fishes {
            self.list.retain(|s| s.owner!=owner || !s.kind.def().fishes);
        }
        if self.list.len() >= MAX_SHOTS {
            self.list.remove(0);
        }
        let d = kind.def();
        let power = power.clamp(MIN_POWER, 1.0);
        self.next = (self.next + 1) & !SHOT_ID_BITS;
        self.list.push(Flying {
            id: SHOT_ID_BITS | self.next,
            kind,
            pos,
            vel: aim.normalize_or(pos.normalize()) * d.speed * power * block_size(spec, pos),
            owner,
            damage: d.damage * power,
            age: 0.0,
            tonic: None,
            impact: None,
            pierce: 0,
            hit_mobs: Vec::new(),
            no_stick: false,
            spear: None,
        });
        self.list.last_mut().unwrap()
    }

    pub fn restore(&mut self, s: Flying) {
        self.next = self.next.max(s.id & !SHOT_ID_BITS);
        self.list.push(s);
    }

    /// Gravity and age only, for a guest between snapshots.
    pub fn coast(&mut self, spec: &PlanetSpec, dt: f32) {
        for s in &mut self.list {
            if s.impact.is_some() { s.age += dt; continue; }
            fall(spec, s, dt);
            s.pos += s.vel * dt;
        }
        self.list.retain(|s| s.age < s.lifetime());
    }

    pub fn mesh(&self, spec: &PlanetSpec, out: &mut Vec<mesh::Vertex>) {
        // floats and their lines are drawn by `Game::mesh_floats`
        for s in self.list.iter().filter(|s| !s.kind.def().fishes) {
            let up = s.pos.normalize();
            let fwd = s.vel.normalize_or(planet::tangent_frame(up).0);
            let side = fwd.cross(up).normalize_or(planet::tangent_frame(up).1);
            let h = s.kind.def().size * block_size(spec, s.pos);
            if s.kind.def().arrow.is_some() {
                s.draw_arrow(out, fwd, side, h);
                continue;
            }
            if s.kind == Shot::Spear {
                s.draw_spear(out, fwd, side, h);
                continue;
            }
            mesh::push_cube(out, s.pos, [fwd * h * 1.3, side.cross(fwd) * h, side * h], s.kind.def().look);
        }
    }
}

/// A float falls until it lands in water and then rests on the surface;
/// its age from then on is the time it has waited for a bite. It sinks
/// away on solid ground or lava. A second cast replaces the first.
fn settle(w: &World, s: &mut Flying, dt: f32) {
    let t = w.grid.locate(s.pos.normalize());
    let y = w.spec().layer_of_radius(s.pos.length());
    if let Some((false, surface)) = world::fluid_at(w, t, y) {
        if s.vel != Vec3::ZERO {
            s.age = 0.;
        }
        s.vel = Vec3::ZERO;
        s.pos = s.pos.normalize() * w.spec().radius(surface - 0.04);
        s.age += dt;
    } else if w.get(t, y.floor() as i32).is_solid() || s.vel == Vec3::ZERO || world::is_lava(w.get(t, y.floor() as i32)) {
        s.age = s.kind.def().lifetime;
    } else {
        fall(w.spec(), s, dt);
        s.pos += s.vel * dt;
    }
}

fn fall(spec: &PlanetSpec, s: &mut Flying, dt: f32) {
    s.age += dt;
    if s.kind.def().fishes && s.vel==Vec3::ZERO {return;}
    s.vel -= s.pos.normalize() * player::GRAVITY * s.kind.def().gravity * block_size(spec, s.pos) * dt;
}

/// What a projectile can hit besides terrain and creatures.
struct Targets<'a> {
    /// players as `(id, feet, up)`
    players: &'a [(u16, Vec3, Vec3)],
    /// the Heartkeeper's core, `(centre, radius)`, while it fights
    keeper: Option<(Vec3, f32)>,
    /// the Quakeback's body, `(centre, radius)`, while it is out
    quake: Option<(Vec3, f32)>,
    /// whether a projectile a player threw can hit other players
    pvp: bool,
}

/// The first thing on the segment from `from` along `dir` for `len`, and
/// how far along it is. A projectile never hits its owner.
fn first_hit(world: &World, mobs: &Mobs, to: &Targets, s: &Flying, dir: Vec3, len: f32) -> Option<(f32, Struck)> {
    let mut best: Option<(f32, Struck)> = None;
    let mut keep = |d: f32, what: Struck| {
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, what));
        }
    };
    let hint = world.grid.locate(s.pos);
    if let Some((_, _, distance)) = trace(world, s.pos, dir, len, hint, false) {
        keep(distance, Struck::Terrain);
    }
    for (i, m) in mobs.list.iter().enumerate() {
        if s.owner == Owner::Creature(m.id) || s.hit_mobs.contains(&m.id) {
            continue;
        }
        if let Some(d) = mobs.ray_dist(world.spec(), i, s.pos, dir, len) {
            keep(d, Struck::Creature(i));
        }
    }
    if let Some((c, rad)) = to.keeper
        && s.owner != Owner::Creature(super::boss::KEEPER_ID)
    {
        let t = (c - s.pos).dot(dir);
        if (0.0..=len).contains(&t) && (s.pos + dir * t - c).length() < rad {
            keep(t, Struck::Keeper);
        }
    }
    if let Some((c, rad)) = to.quake {
        let t = (c - s.pos).dot(dir);
        if (0.0..=len).contains(&t) && (s.pos + dir * t - c).length() < rad {
            keep(t, Struck::Quake);
        }
    }
    for &(id, feet, up) in to.players {
        let thrower = matches!(s.owner, Owner::Player(_));
        if s.owner == Owner::Player(id) || thrower && !to.pvp {
            continue;
        }
        if let Some(d) = mobs::ray_hits_figure(world.spec(), s.pos, dir, len, feet, up) {
            keep(d, Struck::Player(id));
        }
    }
    best
}

impl Game {
    /// Everyone a projectile can hit, as `(id, feet, up)`.
    fn shot_targets(&self) -> Vec<(u16, Vec3, Vec3)> {
        let mut v = Vec::new();
        if self.here() {
            v.push((0, self.player.feet_world(self.realm.world.spec()), self.player.up()));
        }
        if let Role::Host(h) = &self.role {
            let here = self.realm.id;
            v.extend(h.clients.iter().filter(|c| c.realm == here).filter_map(|c| c.body.as_ref().map(|b| (c.id, b.feet_world(self.realm.world.spec()), b.dir))));
        }
        v
    }

    pub(super) fn update_shots(&mut self, dt: f32) {
        if self.realm.shots.list.is_empty() {
            return;
        }
        if self.role.is_guest() {
            self.realm.shots.coast(self.realm.world.spec(), dt);
            return;
        }
        self.step_impacts(dt);
        let single_target = [(0, self.player.feet_world(self.realm.world.spec()), self.player.up())];
        let host_targets;
        let targets: &[(u16, Vec3, Vec3)] = if matches!(self.role, Role::Single) {
            &single_target
        } else {
            host_targets = self.shot_targets();
            &host_targets
        };
        let mut hits = Vec::new();
        let mut recalled: Vec<(Owner, craft::Stack)> = Vec::new();
        let to = Targets { players: targets, keeper: self.keeper_ball().filter(|_| self.realm.boss.k.awake()), quake: self.quake_ball(), pvp: self.pvp };
        let (world, mobs) = (&self.realm.world, &self.realm.mobs);
        self.realm.shots.list.retain_mut(|s| {
            if s.impact.is_some() { return true; }
            if s.kind.def().fishes {
                settle(world, s, dt);
                return s.age < s.kind.def().lifetime;
            }
            let wt = world.grid.locate(s.pos.normalize());
            let wk = world.spec().layer_of_radius(s.pos.length()).floor() as i32;
            let in_water = world::is_water_like(world.get(wt, wk));
            if in_water && s.kind == Shot::Spear {
                s.age += dt;
                s.vel -= s.pos.normalize() * player::GRAVITY * s.kind.def().gravity * 0.35 * block_size(world.spec(), s.pos) * dt;
            } else {
                fall(world.spec(), s, dt);
                if in_water {
                    s.vel *= (1.0 - 2.4 * dt).clamp(0.2, 1.0);
                }
            }
            let step = s.vel * dt;
            let len = step.length();
            if let Some((d, what)) = first_hit(world, mobs, &to, s, step / len.max(1e-6), len) {
                let at = s.pos + step * (d / len.max(1e-6));
                if let Struck::Creature(ci) = what && s.pierce > 0 {
                    hits.push((what, s.clone(), at));
                    s.hit_mobs.push(mobs.list[ci].id);
                    s.pierce -= 1;
                    s.pos += step;
                    return s.age < s.kind.def().lifetime;
                }
                hits.push((what, s.clone(), at));
                return false;
            }
            s.pos += step;
            let alive = s.age < s.kind.def().lifetime;
            if !alive && let Some(st) = s.spear
                && st.mark.is_some_and(|m| m.boon == craft::boon::Boon::Recall)
            {
                recalled.push((s.owner, st));
            }
            alive
        });
        for (what, s, at) in hits {
            self.shot_landed(what, &s, at);
        }
        for (owner, st) in recalled {
            self.return_spear(owner, st);
        }
    }

    pub(super) fn shot_landed(&mut self, what: Struck, s: &Flying, at: Vec3) {
        if let Some(tonic) = s.tonic {
            self.burst_tonic(tonic, at);
            return;
        }
        let from = (at - s.vel.normalize_or(Vec3::ZERO) * 2.0).normalize();
        let blow = combat::Blow { damage: s.damage, knockback: s.kind.def().knockback, from };
        let kind = match what {
            Struck::Catch(_) => crate::particles::ParticleKind::Splash,
            Struck::Terrain => crate::particles::ParticleKind::DigChip,
            _ => crate::particles::ParticleKind::MobHit,
        };
        let col = (kind == crate::particles::ParticleKind::DigChip).then_some([0.62, 0.60, 0.64]);
        self.particles.emit(kind, at, col, self.settings.particles, self.player.body.tile);
        match what {
            Struck::Terrain => self.embed(s, at),
            Struck::Catch(item) => {
                let here=match (s.owner,&self.role) {
                    (Owner::Player(0),_)=>Some(self.player.body.world_at(self.realm.world.spec(), 0.7)),
                    (Owner::Player(id),Role::Host(h))=>h.clients.iter().find(|c|c.id==id).and_then(|c|c.body.as_ref()).map(|b|b.world_at(self.realm.world.spec(), 0.7)),
                    _=>None,
                };
                if let Some(pos)=here && pos.distance(at)<block_size(self.realm.world.spec(), at)*22. && let Some(stack)=craft::Stack::new(item,1){
                    self.realm.drops.spawn(&self.realm.world,pos,stack);
                    self.realm.motes.give(pos,experience::Source::Fish);
                    self.audio.play(Sfx::Splash);
                }
            }
            Struck::Creature(i) => {
                if s.kind == Shot::Pellet {
                    if let Some(m) = self.realm.mobs.list.get_mut(i) {
                        combat::knock(&mut m.body, from, s.kind.def().knockback);
                        if let Owner::Creature(oid) = s.owner
                            && (m.state.kind.hostile() || m.state.kind.raider())
                        {
                            m.state.taunt = Some((oid, crate::mobs::construct::TAUNT_SECS));
                        }
                    }
                    return;
                }
                let landed = self.realm.mobs.strike(self.realm.world.spec(), i, &blow);
                if landed {
                    let target = Owner::Creature(self.realm.mobs.list[i].id);
                    self.arrow_effect(s, at, target);
                }
                if landed && let Owner::Player(id)=s.owner {self.note_hit(i,id);}
                if landed && s.owner == Owner::Player(0) {
                    self.recovery.fought();
                    self.audio.play(Sfx::MobHurt);
                }
                if landed {
                    let (name, hp) = (self.realm.mobs.list[i].state.kind.name(), self.realm.mobs.list[i].state.health.max(0.0));
                    self.smoke_note(|| format!("projectile hit {name}: health {hp:.0}"));
                }
            }
            Struck::Keeper => {
                let by = match s.kind {
                    Shot::KeeperShard => super::boss::machine::Hit::Shard,
                    k if k.def().arrow.is_some() => super::boss::machine::Hit::Arrow,
                    _ => super::boss::machine::Hit::Sling,
                };
                self.hurt_keeper(s.damage, by);
            }
            Struck::Quake => self.hurt_quake(s.damage),
            Struck::Player(id) if s.kind == Shot::KeeperShard && self.shield_facing(id, from) => {
                // the shield sends the shard back the way it came, into the core
                let back = -s.vel.normalize_or(Vec3::ZERO);
                let spec = self.realm.world.spec().clone();
                self.realm.shots.fire(&spec, Shot::KeeperShard, at + back * block_size(&spec, at) * 0.6, back, 1.0, Owner::Player(id));
                self.audio.play(Sfx::KeeperClank);
                if id == 0 { self.receive_hit(blow, true); } else { self.guest_hit(id, blow, true); }
            }
            Struck::Player(id) => {
                let arrow = s.kind.def().arrow.is_some() || s.kind == Shot::KeeperShard;
                let hit = if id == 0 { self.receive_hit(blow, arrow) } else { self.guest_hit(id, blow, arrow) };
                if hit { self.arrow_effect(s, at, Owner::Player(id)); }
            }
        }
        if s.kind == Shot::Spear {
            self.spear_landed(s, at);
        }
    }

    fn return_spear(&mut self, owner: Owner, st: craft::Stack) {
        let spec = self.realm.world.spec().clone();
        match owner {
            Owner::Player(0) => {
                if self.inv.add_stack(st).is_some() {
                    let pos = self.player.body.world_at(&spec, 0.7);
                    self.realm.drops.spawn(&self.realm.world, pos, st);
                }
                self.audio.play(Sfx::Chime(0.8, 5));
            }
            Owner::Player(id) => {
                if let Role::Host(h) = &mut self.role
                    && let Some(c) = h.clients.iter_mut().find(|c| c.id == id && c.realm == self.realm.id)
                {
                    if c.inv.add_stack(st).is_some()
                        && let Some(b) = &c.body
                    {
                        self.realm.drops.spawn(&self.realm.world, b.world_at(&spec, 0.7), st);
                    }
                    c.sync_inventory();
                }
            }
            Owner::Creature(_) => {}
        }
    }

    fn spear_landed(&mut self, s: &Flying, at: Vec3) {
        let Some(st) = s.spear else { return };
        if st.mark.is_some_and(|m| m.boon == craft::boon::Boon::Stormcall)
            && self.realm.id.def().weather
        {
            let lw = self.local_weather();
            if lw.storm >= 0.35 && lw.precip == world::weather::Precip::Rain {
                let tile = self.realm.world.grid.locate(at.normalize());
                self.trigger_lightning(tile);
            }
        }
        if st.mark.is_some_and(|m| m.boon == craft::boon::Boon::Recall) {
            self.return_spear(s.owner, st);
        } else {
            let back = at - s.vel.normalize_or(Vec3::ZERO) * 0.25 * block_size(self.realm.world.spec(), at);
            self.realm.drops.spawn(&self.realm.world, back, st);
        }
    }

    pub(super) fn crank_load(&mut self, slot: usize) -> bool {
        let Some(mut st) = self.inv.slot(slot).filter(|s| s.item == craft::CRANK_BOW && s.charge == 0) else { return false };
        let Some((ammo, shot)) = self.inv.ammunition(true) else {
            if !self.creative { return false; }
            st.charge = Shot::Arrow as u8 + 1;
            let mut slots = *self.inv.slots();
            slots[slot] = Some(st);
            self.inv.set_slots(slots);
            return true;
        };
        if !self.creative {
            self.inv.take_from_slot(ammo, 1);
        }
        st.charge = shot as u8 + 1;
        let mut slots = *self.inv.slots();
        slots[slot] = Some(st);
        self.inv.set_slots(slots);
        true
    }

    pub(super) fn fire_crank(&mut self, slot: usize, eye: Vec3, look: Vec3, owner: Owner) -> Option<Option<Item>> {
        let st = self.inv.slot(slot).filter(|s| s.item == craft::CRANK_BOW && s.charge != 0)?;
        let shot = Shot::from_u8(st.charge - 1).filter(|s| s.def().arrow.is_some())?;
        let mut slots = *self.inv.slots();
        slots[slot].as_mut().unwrap().charge = 0;
        self.inv.set_slots(slots);
        let broken = if self.creative { None } else { self.inv.damage_slot(slot, 1) };
        let forked = st.mark.is_some_and(|m| m.boon == craft::boon::Boon::Forked);
        let pierce = st.mark.filter(|m| m.boon == craft::boon::Boon::Skewer).map_or(0, |m| m.rank);
        let up = eye.normalize();
        let angles: &[f32] = if forked { &[-0.12, 0.0, 0.12] } else { &[0.0] };
        let spec = self.realm.world.spec().clone();
        for (idx, &ang) in angles.iter().enumerate() {
            let aim = if ang == 0.0 { look } else { (Quat::from_axis_angle(up, ang) * look).normalize() };
            let f = self.realm.shots.fire(&spec, shot, eye, aim, 1.0, owner);
            f.vel *= 1.15;
            f.damage *= 1.35;
            f.pierce = pierce;
            if forked && idx != 1 {
                f.no_stick = true;
            }
        }
        Some(broken)
    }

    pub(super) fn throw_spear(&mut self, slot: usize, eye: Vec3, look: Vec3, power: f32, owner: Owner) -> Option<Option<Item>> {
        let st = self.inv.slot(slot).filter(|s| s.item == craft::TIDE_SPEAR)?;
        let (thrown, broken) = if self.creative {
            (Some(st), None)
        } else {
            let mut next = st;
            let mut slots = *self.inv.slots();
            slots[slot] = None;
            self.inv.set_slots(slots);
            if next.durability <= 1 {
                (None, Some(craft::TIDE_SPEAR))
            } else {
                next.durability -= 1;
                (Some(next), None)
            }
        };
        let spec = self.realm.world.spec().clone();
        let f = self.realm.shots.fire(&spec, Shot::Spear, eye, look, power, owner);
        f.spear = thrown;
        Some(broken)
    }

    /// Draw the held launcher while the right button is down and throw on
    /// release. A guest asks the host to throw.
    pub(super) fn aim(&mut self, dt: f32) {
        let held = self.held();
        let def = held.def();
        if def.draw <= 0.0 || self.craft_open || self.pause_open || self.settings_open || self.help || self.lost_reason().is_some() {
            self.drawn = 0.0;
            self.crank_lock = false;
            return;
        }
        if self.reel_click() {
            return;
        }
        if held == craft::CRANK_BOW {
            if !self.mouse_right {
                self.crank_lock = false;
                self.drawn = 0.0;
                return;
            }
            if self.crank_lock {
                return;
            }
            let (eye, look) = (self.player.eye_world(self.realm.world.spec()), self.player.look_dir());
            if self.inv.slot(self.hotbar).is_some_and(|s| s.charge != 0) {
                self.crank_lock = true;
                self.drawn = 0.0;
                self.audio.play(Sfx::Sling);
                if let Role::Guest(g) = &mut self.role {
                    g.conn.send(&crate::net::Msg::Shoot { slot: self.hotbar as u8, from: eye.into(), aim: look.into(), power: 1.0 });
                } else if let Some(Some(b)) = self.fire_crank(self.hotbar, eye, look, Owner::Player(0)) {
                    self.audio.play(Sfx::ToolBreak);
                    self.say(format!("{} broke", b.name()));
                }
                return;
            }
            if self.creative || self.inv.ammunition(true).is_some() {
                self.drawn = (self.drawn + dt).min(def.draw);
                if self.draw_fraction() >= 1.0 {
                    self.drawn = 0.0;
                    self.crank_lock = true;
                    self.audio.play(Sfx::Place);
                    if let Role::Guest(g) = &mut self.role {
                        g.conn.send(&crate::net::Msg::Shoot { slot: self.hotbar as u8, from: eye.into(), aim: look.into(), power: 1.0 });
                    } else {
                        self.crank_load(self.hotbar);
                    }
                }
            }
            return;
        }
        if self.mouse_right {
            if def.cast.is_some() || self.inv.ammunition(def.bow).is_some() {
                self.drawn = (self.drawn + dt).min(def.draw);
            }
            return;
        }
        let line = def.cast.is_some_and(|c| c.def().fishes) && self.drawn > 0.0;
        let power = if line { self.draw_fraction().max(super::fishing::CLICK_CAST) } else { self.draw_fraction() };
        self.drawn = 0.0;
        if power < MIN_POWER {
            return;
        }
        let (eye, look) = (self.player.eye_world(self.realm.world.spec()), self.player.look_dir());
        self.audio.play(Sfx::Sling);
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&crate::net::Msg::Shoot { slot: self.hotbar as u8, from: eye.into(), aim: look.into(), power });
            return;
        }
        if held == craft::TIDE_SPEAR {
            if let Some(Some(b)) = self.throw_spear(self.hotbar, eye, look, power, Owner::Player(0)) {
                self.audio.play(Sfx::ToolBreak);
                self.say(format!("{} broke", b.name()));
            }
            return;
        }
        if let Some((shot, broken)) = load(&mut self.inv, self.hotbar, self.creative) {
            self.realm.shots.fire(self.realm.world.spec(), shot, eye, look, power, Owner::Player(0)).tonic = def.tonic;
            if let Some(b) = broken {
                self.audio.play(Sfx::ToolBreak);
                self.say(format!("{} broke", b.name()));
            }
        }
    }

    /// The host checks a guest's throw: a launcher in that slot, ammunition,
    /// a full minimum draw since the last throw, and a start near the
    /// guest's eyes. The host then moves the projectile like its own.
    pub(super) fn guest_shoot(&mut self, id: u16, slot: usize, from: Vec3, aim: Vec3, power: f32) {
        let Role::Host(h) = &mut self.role else { return };
        let Some(c) = h.clients.iter_mut().find(|c| c.id == id) else { return };
        let Some(body) = &c.body else { return };
        let near = from.is_finite() && from.distance(body.world_at(self.realm.world.spec(), player::EYE)) < 3.0 * block_size(self.realm.world.spec(), from);
        if !near || !aim.is_finite() || !(MIN_POWER..=1.0).contains(&power) || c.attack_cd > 0.0 {
            return;
        }
        let item = c.inv.hotbar_item(slot);
        if item == craft::CRANK_BOW {
            let Some(mut st) = c.inv.slot(slot) else { return };
            if st.charge == 0 {
                if power < 0.99 { return; }
                let shot = if let Some((ammo, shot)) = c.inv.ammunition(true) {
                    if !self.creative { c.inv.take_from_slot(ammo, 1); }
                    shot
                } else if self.creative {
                    Shot::Arrow
                } else {
                    return;
                };
                st.charge = shot as u8 + 1;
                let mut slots = *c.inv.slots();
                slots[slot] = Some(st);
                c.inv.set_slots(slots);
                c.attack_cd = 0.2;
                c.sync_inventory();
                return;
            }
            let Some(shot) = Shot::from_u8(st.charge - 1).filter(|s| s.def().arrow.is_some()) else { return };
            let mut slots = *c.inv.slots();
            slots[slot].as_mut().unwrap().charge = 0;
            c.inv.set_slots(slots);
            let broken = if self.creative { None } else { c.inv.damage_slot(slot, 1) };
            c.attack_cd = 0.3;
            if let Some(b) = broken { c.notify_broken(b); }
            c.sync_inventory();
            let forked = st.mark.is_some_and(|m| m.boon == craft::boon::Boon::Forked);
            let pierce = st.mark.filter(|m| m.boon == craft::boon::Boon::Skewer).map_or(0, |m| m.rank);
            let up = from.normalize();
            let angles: &[f32] = if forked { &[-0.12, 0.0, 0.12] } else { &[0.0] };
            let spec = self.realm.world.spec().clone();
            for (idx, &ang) in angles.iter().enumerate() {
                let d = if ang == 0.0 { aim } else { (Quat::from_axis_angle(up, ang) * aim).normalize() };
                let f = self.realm.shots.fire(&spec, shot, from, d, 1.0, Owner::Player(id));
                f.vel *= 1.15;
                f.damage *= 1.35;
                f.pierce = pierce;
                if forked && idx != 1 { f.no_stick = true; }
            }
            return;
        }
        if item == craft::TIDE_SPEAR {
            let Some(st) = c.inv.slot(slot) else { return };
            let (thrown, broken) = if self.creative {
                (Some(st), None)
            } else {
                let mut next = st;
                let mut slots = *c.inv.slots();
                slots[slot] = None;
                c.inv.set_slots(slots);
                if next.durability <= 1 { (None, Some(craft::TIDE_SPEAR)) } else { next.durability -= 1; (Some(next), None) }
            };
            c.attack_cd = item.def().draw * MIN_POWER * 0.85;
            if let Some(b) = broken { c.notify_broken(b); }
            c.sync_inventory();
            let spec = self.realm.world.spec().clone();
            self.realm.shots.fire(&spec, Shot::Spear, from, aim, power, Owner::Player(id)).spear = thrown;
            return;
        }
        let tonic = item.def().tonic;
        let Some((shot, broken)) = load(&mut c.inv, slot, self.creative) else { return };
        c.attack_cd = item.def().draw.max(0.5) * MIN_POWER * 0.85;
        if let Some(b) = broken {
            c.notify_broken(b);
        }
        c.sync_inventory();
        self.realm.shots.fire(self.realm.world.spec(), shot, from, aim, power, Owner::Player(id)).tonic = tonic;
        if self.smoke {
            self.net_log(format!("guest {id} threw a {}", shot.def().name));
        }
    }

    /// How far the held launcher is drawn, 0..1, for the HUD.
    pub(super) fn draw_fraction(&self) -> f32 {
        let d = self.held().def().draw;
        if d <= 0. { return 0.; }
        let rank = self.inv.rank(self.hotbar, craft::boon::Boon::Draw);
        let t = (self.drawn * (1. + rank * 0.15) / d).clamp(0., 1.);
        if self.held().def().bow { t * (0.65 + 0.35 * t) } else { t }
    }
}

pub(super) fn shot_entity(s: &Flying) -> NetEntity {
    let mut w = W::default();
    w.u8(s.kind as u8);
    match s.owner {
        Owner::Player(id) => {
            w.u8(0);
            w.u32(id as u32);
        }
        Owner::Creature(id) => {
            w.u8(1);
            w.u32(id);
        }
    }
    w.f32(s.damage);
    w.f32(s.age);
    if let Some(t) = s.tonic { w.u16(t.item().0); }
    if let Some(impact) = s.impact { impact.write(&mut w); }
    NetEntity { id: s.id, kind: SHOT_KIND, pos: s.pos.into(), heading: s.vel.into(), body: w.0 }
}

pub(super) fn read_shot(spec: &PlanetSpec, e: &NetEntity) -> Option<Flying> {
    if e.kind != SHOT_KIND || e.id & SHOT_ID_BITS != SHOT_ID_BITS {
        return None;
    }
    let mut r = R::new(&e.body);
    let kind = Shot::from_u8(r.u8().ok()?)?;
    let owner = match (r.u8().ok()?, r.u32().ok()?) {
        (0, id) => Owner::Player(u16::try_from(id).ok()?),
        (1, id) => Owner::Creature(id),
        _ => return None,
    };
    let (damage, age) = (r.f32().ok()?, r.f32().ok()?);
    let (pos, vel) = (Vec3::from(e.pos), Vec3::from(e.heading));
    let tonic = if kind == Shot::Flask {
        let t = Item::known(r.u16().ok()?)?.def().tonic?;
        if !t.thrown || !r.done() { return None; }
        Some(t)
    } else { None };
    let impact = if r.done() { None } else { Some(Impact::read(&mut r, kind)?) };
    let sane = pos.is_finite() && vel.is_finite() && age.is_finite() && r.done();
    let y = spec.layer_of_radius(pos.length());
    if !sane || !(0.0..=spec.fly_ceiling() + 4.).contains(&y) || !(0.0..=kind.def().damage * 1.5).contains(&damage) {
        return None;
    }
    let s = Flying { tonic, id: e.id, kind, pos, vel, owner, damage, age, impact, pierce: 0, hit_mobs: Vec::new(), no_stick: false, spear: None };
    (0.0..s.lifetime()).contains(&age).then_some(s)
}

#[cfg(test)]
#[path = "shots_tests.rs"]
mod tests;
