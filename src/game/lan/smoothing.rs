//! Smoothing for remote entities: clock offset, timed poses and the view
//! of another player drawn each frame.

use super::{flag_set, FLY_BIT, GUARD_BIT, HURT_BIT, SLEEP_BIT, WATER_BIT};
use crate::craft;
use crate::game::MAX_HEALTH;
use crate::mobs;
use crate::net::NetPlayer;
use crate::planet;
use crate::player::{Body, PLAYER_HALF_W, PLAYER_HEIGHT};
use crate::world::World;
use glam::Vec3;
use std::collections::VecDeque;

/// Maps a remote clock to ours. Keeps the smallest observed offset (the
/// least delayed packet), creeping up slowly so it follows clock drift.
#[derive(Default)]
pub struct Clock {
    offset: Option<f64>,
}

impl Clock {
    pub fn observe(&mut self, remote_t: f64, now: f64) {
        let off = now - remote_t;
        self.offset = Some(match self.offset {
            None => off,
            Some(o) if off < o => off,
            Some(o) => o + (off - o).min(0.002),
        });
    }
    pub fn remote_now(&self, now: f64) -> Option<f64> {
        self.offset.map(|o| now - o)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub effects: crate::effects::Effects,
    pub herd:mobs::Herd,
    pub bond: mobs::Bond,
    pub pos: Vec3,
    pub heading: Vec3,
    pub pitch: f32,
    pub health: f32,
    pub hurt: f32,
    pub speed: f32,
    pub flags: u8,
    /// creature wind-up progress, 0 to 1
    pub charge: f32,
    /// the player riding a creature
    pub rider: Option<u16>,
    /// armour a player wears, in `ArmourSlot` order
    pub armour: [craft::Item; craft::ARMOUR_SLOTS],
    /// item held in the selected hotbar slot
    pub held: craft::Item,
    pub off_hand: craft::Item,
    pub draw: f32,
    pub look: u32,
    /// a player gliding on a sailwing
    pub glide: bool,
}

impl Pose {
    pub(super) fn lerp(&self, b: &Pose, f: f32) -> Pose {
        Pose {
            effects: b.effects,
            herd:b.herd,
            bond: b.bond,
            pos: self.pos.lerp(b.pos, f),
            heading: self.heading.lerp(b.heading, f).normalize_or(b.heading),
            pitch: self.pitch + (b.pitch - self.pitch) * f,
            health: b.health,
            hurt: self.hurt + (b.hurt - self.hurt) * f,
            speed: self.speed + (b.speed - self.speed) * f,
            flags: b.flags,
            charge: self.charge + (b.charge - self.charge) * f,
            rider: b.rider,
            armour: b.armour,
            held: b.held,
            off_hand: b.off_hand,
            draw: self.draw + (b.draw - self.draw) * f,
            look: b.look,
            glide: b.glide,
        }
    }
    pub(super) fn of_player(p: &NetPlayer) -> Pose {
        Pose {
            effects: p.vitals.effects,
            herd:Default::default(),
            bond: Default::default(),
            pos: Vec3::from(p.pos),
            heading: Vec3::from(p.heading),
            pitch: p.pitch,
            health: p.health,
            hurt: if flag_set(p.flags, HURT_BIT) { 0.3 } else { 0.0 },
            speed: 0.0,
            flags: p.flags,
            charge: 0.0,
            rider: None,
            armour: p.armour.map(|id| craft::Item::known(id).unwrap_or(craft::NOTHING)),
            off_hand: craft::Item::known(p.off_hand).unwrap_or(craft::NOTHING),
            draw: f32::from(p.draw) / 255.,
            held: craft::Item::known(p.held).unwrap_or(craft::NOTHING),
            look: p.look,
            glide: p.activity & crate::game::survival::GLIDE != 0,
        }
    }
}

/// Recent timed poses of one remote entity.
#[derive(Default)]
pub struct Track {
    buf: VecDeque<(f64, Pose)>,
}

impl Track {
    pub fn clear(&mut self) {
        self.buf.clear();
    }
    pub fn push(&mut self, t: f64, p: Pose) {
        if self.buf.back().is_some_and(|b| t <= b.0) {
            return;
        }
        self.buf.push_back((t, p));
        while self.buf.len() > 40 {
            self.buf.pop_front();
        }
    }
    pub fn at(&self, t: f64) -> Option<Pose> {
        let first = self.buf.front()?;
        if t <= first.0 {
            return Some(first.1);
        }
        for w in self.buf.iter().zip(self.buf.iter().skip(1)) {
            let (a, b) = w;
            if t >= a.0 && t < b.0 {
                let f = ((t - a.0) / (b.0 - a.0)) as f32;
                return Some(a.1.lerp(&b.1, f));
            }
        }
        self.buf.back().map(|b| b.1)
    }
}

/// Another player, as drawn this frame.
#[derive(Clone, Debug)]
pub struct RemoteView {
    pub id: u16,
    pub name: String,
    pub feet: Vec3,
    pub up: Vec3,
    pub y: f32,
    pub heading: Vec3,
    pub pitch: f32,
    pub walk: f32,
    pub hurt: bool,
    pub tile: u32,
    pub health: f32,
    pub armour: [craft::Item; craft::ARMOUR_SLOTS],
    pub held: craft::Item,
    pub off_hand: craft::Item,
    pub draw: f32,
    pub guarding: bool,
    pub sleeping: bool,
    /// 0 upright to 1 swimming, eased so a pause in the stroke does not
    /// snap the figure upright
    pub swim: f32,
    /// 0 upright to 1 gliding with the sailwing spread, eased the same way
    pub glide: f32,
    pub look: u32,
}

impl RemoteView {
    pub(super) fn update(&mut self, world: &World, p: &Pose) {
        let moved = (p.pos - self.feet).reject_from_normalized(self.up).length();
        if moved < 0.0001 {
            self.walk = 0.0;
        } else if moved < 3.0 {
            self.walk += moved * 2.2;
        }
        self.feet = p.pos;
        self.up = p.pos.normalize_or(Vec3::Y);
        self.y = world.spec().layer_of_radius(p.pos.length());
        self.heading = p.heading;
        self.pitch = p.pitch;
        self.hurt = p.hurt > 0.05;
        self.health = p.health;
        self.armour = p.armour;
        self.held = p.held;
        self.off_hand = p.off_hand;
        self.draw = p.draw;
        self.guarding = flag_set(p.flags, GUARD_BIT);
        self.sleeping = flag_set(p.flags, SLEEP_BIT);
        let swimming = flag_set(p.flags, WATER_BIT) && !flag_set(p.flags, FLY_BIT) && moved > 0.0001;
        self.swim += (f32::from(u8::from(swimming)) - self.swim) * 0.12;
        self.glide += (f32::from(u8::from(p.glide)) - self.glide) * 0.12;
        self.look = p.look;
        self.tile = world.grid.locate_from(self.up, if self.tile == planet::NONE { world.grid.locate(self.up) } else { self.tile });
    }
    pub(super) fn new(id: u16, name: &str) -> RemoteView {
        RemoteView { id, name: name.to_string(), feet: Vec3::ZERO, up: Vec3::Y, y: 0.0, heading: Vec3::X, pitch: 0.0, walk: 0.0, hurt: false, tile: planet::NONE, health: MAX_HEALTH, armour: [craft::NOTHING; craft::ARMOUR_SLOTS], held: craft::NOTHING, off_hand: craft::NOTHING, draw: 0., guarding: false, sleeping: false, swim: 0.0, glide: 0.0, look: 0 }
    }
    pub fn body(&self, world: &World) -> Body {
        Body::new_at(world, self.up, self.y, PLAYER_HALF_W, PLAYER_HEIGHT, self.tile)
    }
}
