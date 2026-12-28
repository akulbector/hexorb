//! The Quakeback's rules, apart from the world so tests can drive them.
//!
//! A player who sets a raid banner on a whole quake cairn rouses it: the
//! cairn glows for `ROUSE_SECS`, then the Quakeback climbs out of the
//! ground beside it. It walks after the nearest player and loops: it
//! walks a while, warns of an attack, makes it, and walks again. Every
//! attack has its own warning, at least 0.75 s long:
//!
//! - Charge: it lowers its head and scrapes the ground, and a line of red
//!   marks shows its path; then it runs along the line, throwing aside
//!   anyone in the way. After a charge it stands winded, and a wall it
//!   cannot break stops it early.
//! - Stomp (when a player is close): it rears up on its back legs and a
//!   red ring marks how far the shock reaches; anyone on the ground
//!   inside the ring when it lands is hurt. Jumping is enough.
//! - Hurl (from the second stage): it tears a boulder out of the ground
//!   and holds it up while a red ring marks where it will land.
//!
//! Its stone plates take half of every blow at the first stage and a
//! quarter at the second; at the third its back is bare. While winded it
//! takes twice the damage. At each third of its health it cracks: it
//! rears, roars and sheds plates, and cannot be hurt while it does. If no
//! player is within `LEASH` blocks for `ALONE_SECS`, it burrows away.

/// Health against one player.
pub const BASE_HEALTH: f32 = 300.0;
/// Seconds the cairn glows before the Quakeback comes up.
pub const ROUSE_SECS: f32 = 3.0;
/// Blocks within which a player keeps it from burrowing away.
pub const LEASH: f32 = 48.0;
/// Seconds with nobody within `LEASH` before it burrows away.
pub const ALONE_SECS: f32 = 15.0;
/// Blocks from it within which a target is close enough to stomp.
pub const STOMP_NEAR: f32 = 5.0;
/// Seconds of walking between attacks at each stage.
const WALK: [f32; 3] = [2.4, 1.8, 1.2];
/// Blocks a second it walks at each stage.
pub const WALK_SPEED: [f32; 3] = [2.0, 2.6, 3.2];
/// Share of a blow that its plates let through at each stage.
const PLATES: [f32; 3] = [0.5, 0.75, 1.0];
/// How much harder blows land while it is winded.
const WINDED_BONUS: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Attack {
    Charge = 0,
    Stomp = 1,
    Hurl = 2,
}

pub const ATTACKS: [Attack; 3] = [Attack::Charge, Attack::Stomp, Attack::Hurl];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// the cairn glows; it is still under the ground
    Rousing,
    /// climbing out of the ground
    Emerging,
    Walk,
    Tell(Attack),
    Strike(Attack),
    /// standing still, out of breath after a charge
    Winded,
    /// shedding plates at a new stage
    Crack,
    Dying,
    /// sinking back into the ground with nobody near
    Burrow,
}

/// What a step or a blow made happen, for the game to show and act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// out of the ground: the cairn goes dark
    Roused,
    Walking,
    Told(Attack),
    /// a charge sets off
    Rushed,
    /// a stomp or a boulder reaches the ground
    Landed(Attack),
    Winded,
    /// a new stage: its health fell under another third
    Cracked(u8),
    Hurt,
    /// the blow did nothing
    Glanced,
    /// a blow brought it down; it dies over `Dying`
    Fell,
    /// it died: the prizes come now
    Died,
    /// it starts to burrow away
    Burrowing,
    /// it is gone back into the ground
    Gone,
}

/// What the Quakeback knows of the world in one step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sense {
    /// players within `LEASH`
    pub near: usize,
    /// blocks to the nearest player, if any is within `LEASH`
    pub dist: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quake {
    pub phase: Phase,
    /// seconds in this phase
    pub t: f32,
    pub health: f32,
    pub max_health: f32,
    /// players its health was scaled for
    pub fighters: u8,
    /// attacks made since it came up, which picks the next
    pub turn: u32,
    /// seconds with nobody within `LEASH`
    pub alone: f32,
    /// the stage it last cracked for
    pub shown: u8,
}

impl Default for Quake {
    fn default() -> Quake {
        Quake { phase: Phase::Rousing, t: 0.0, health: BASE_HEALTH, max_health: BASE_HEALTH, fighters: 1, turn: 0, alone: 0.0, shown: 0 }
    }
}

/// How long each phase lasts before the next; the walk depends on the
/// stage, and a charge may end early (`Quake::stopped`).
pub fn length(p: Phase, stage: u8) -> f32 {
    match p {
        Phase::Rousing => ROUSE_SECS,
        Phase::Emerging => 1.6,
        Phase::Walk => WALK[stage.min(2) as usize],
        Phase::Tell(a) => tell(a, stage),
        Phase::Strike(Attack::Charge) => 1.3,
        Phase::Strike(Attack::Stomp) => 0.3,
        Phase::Strike(Attack::Hurl) => 0.8,
        Phase::Winded => 2.6,
        Phase::Crack => 1.8,
        Phase::Dying => 3.0,
        Phase::Burrow => 2.0,
    }
}

/// The warning before attack `a` at `stage`: a little shorter at the last
/// stage, and never under 0.75 s.
pub fn tell(a: Attack, stage: u8) -> f32 {
    let base = match a {
        Attack::Charge => 1.0,
        Attack::Stomp => 0.9,
        Attack::Hurl => 1.1,
    };
    if stage >= 2 { (base * 0.85f32).max(0.75) } else { base }
}

impl Quake {
    /// A Quakeback rousing for `n` players.
    pub fn new(n: usize) -> Quake {
        let max = Quake::scaled(n);
        Quake { max_health: max, health: max, fighters: n.clamp(1, u8::MAX as usize) as u8, ..Quake::default() }
    }

    /// Its health against `n` players: half as much again for each one
    /// after the first.
    pub fn scaled(n: usize) -> f32 {
        BASE_HEALTH * (1.0 + 0.5 * (n.max(1) - 1) as f32)
    }

    /// The stage, 0 to 2, from its health.
    pub fn stage(&self) -> u8 {
        let f = self.health / self.max_health.max(1.0);
        if f > 2.0 / 3.0 {
            0
        } else if f > 1.0 / 3.0 {
            1
        } else {
            2
        }
    }

    /// Whether it stands out of the ground, so it can be seen and hit.
    pub fn up(&self) -> bool {
        !matches!(self.phase, Phase::Rousing)
    }

    /// Whether it is fighting, so its bar shows.
    pub fn fighting(&self) -> bool {
        !matches!(self.phase, Phase::Rousing | Phase::Burrow)
    }

    /// Whether blows can hurt it now.
    pub fn open(&self) -> bool {
        !matches!(self.phase, Phase::Rousing | Phase::Emerging | Phase::Crack | Phase::Dying | Phase::Burrow)
    }

    /// The attack after `turn` attacks at `stage`, with the nearest player
    /// `dist` blocks away: a stomp for one close by, and otherwise a
    /// charge, with every other one a hurl from the second stage.
    pub fn pick(turn: u32, stage: u8, dist: f32) -> Attack {
        if dist < STOMP_NEAR {
            Attack::Stomp
        } else if stage >= 1 && turn % 2 == 1 {
            Attack::Hurl
        } else {
            Attack::Charge
        }
    }

    fn enter(&mut self, p: Phase) {
        self.phase = p;
        self.t = 0.0;
    }

    /// The charge ran into something it cannot break: it stops, winded.
    pub fn stopped(&mut self) -> Option<Event> {
        if self.phase != Phase::Strike(Attack::Charge) {
            return None;
        }
        self.enter(Phase::Winded);
        Some(Event::Winded)
    }

    /// One step of `dt` seconds.
    pub fn step(&mut self, dt: f32, s: Sense) -> Option<Event> {
        self.t += dt;
        if !matches!(self.phase, Phase::Dying | Phase::Burrow) {
            self.alone = if s.near == 0 { self.alone + dt } else { 0.0 };
            if self.alone > ALONE_SECS {
                self.enter(Phase::Burrow);
                return Some(Event::Burrowing);
            }
        }
        let stage = self.stage();
        if self.t < length(self.phase, stage) {
            return None;
        }
        match self.phase {
            Phase::Rousing => {
                self.enter(Phase::Emerging);
                Some(Event::Roused)
            }
            Phase::Walk => {
                // with nobody to go for it walks on
                let dist = s.dist?;
                let a = Quake::pick(self.turn, stage, dist);
                self.turn += 1;
                self.enter(Phase::Tell(a));
                Some(Event::Told(a))
            }
            Phase::Tell(a) => {
                self.enter(Phase::Strike(a));
                (a == Attack::Charge).then_some(Event::Rushed)
            }
            Phase::Strike(Attack::Charge) => {
                self.enter(Phase::Winded);
                Some(Event::Winded)
            }
            Phase::Strike(a) => {
                self.enter(Phase::Walk);
                Some(Event::Landed(a))
            }
            Phase::Dying => Some(Event::Died),
            Phase::Burrow => Some(Event::Gone),
            Phase::Emerging | Phase::Winded | Phase::Crack => {
                self.enter(Phase::Walk);
                Some(Event::Walking)
            }
        }
    }

    /// A blow of `damage`. Its plates take a share of it; while winded it
    /// takes twice as much.
    pub fn hurt(&mut self, damage: f32) -> Event {
        if !damage.is_finite() || damage <= 0.0 || !self.open() {
            return Event::Glanced;
        }
        let bonus = if self.phase == Phase::Winded { WINDED_BONUS } else { 1.0 };
        self.health -= damage * PLATES[self.stage() as usize] * bonus;
        if self.health <= 0.0 {
            self.health = 0.0;
            self.enter(Phase::Dying);
            return Event::Fell;
        }
        let stage = self.stage();
        if stage > self.shown {
            self.shown = stage;
            self.enter(Phase::Crack);
            return Event::Cracked(stage);
        }
        Event::Hurt
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
