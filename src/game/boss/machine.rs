//! The Heartkeeper's rules, apart from the world so tests can drive them.
//!
//! The keeper floats over the keep. It rests until a player comes onto
//! the keep's floor (or, once beaten, until a heartkey is set in the
//! altar), wakes, and then loops: it hovers, warns of an attack, makes
//! it, and hovers again. Every attack has its own warning that lasts long
//! enough to answer:
//!
//! - Volley: its core brightens and whines, then it looses shards. A sling
//!   stone to the bright core breaks the volley off and stuns it, arrows
//!   hurt it, and a shield held up to a shard sends it back into its core.
//! - Slam: it rises with its plates folded over a mark on the ground,
//!   then drops on the mark and sticks there, open to blows for a while.
//! - Wave (from the second stage): it sinks low and pulses three times
//!   while rings run out a little way over the floor, then a ring runs out
//!   along the whole floor; jumping over it is enough.
//!
//! Its plates turn every other blow aside: blows land only while its core
//! is open (during a volley, stuck after a slam, or stunned). Swords hurt
//! most, but reach it only when it is low. Pulling a charged tether stone
//! drags it down and stuns it. It sheds two plates at each third of its
//! health, and grows quicker. If nobody is on the keep's floor for a while
//! it heals and rests again.

/// Health of the keeper against one player.
pub const BASE_HEALTH: f32 = 260.0;
/// Seconds with nobody on the keep's floor before the keeper recovers.
pub const RECOVER_AFTER: f32 = 10.0;
/// Shards in a volley at each stage.
const VOLLEY: [u32; 3] = [3, 5, 7];
/// Seconds of hovering between attacks at each stage.
const HOVER: [f32; 3] = [2.6, 1.9, 1.3];
/// Damage a blow does to an open core, by what dealt it.
const SWORD_BONUS: f32 = 1.5;
const SLING_SHARE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Attack {
    Volley = 0,
    Slam = 1,
    Wave = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// resting on the altar
    Dormant,
    Waking,
    Hover,
    Tell(Attack),
    Strike(Attack),
    /// low and open, after a slam, a broken volley or a tether's pull
    Stunned,
    /// shedding plates at a new stage
    Shed,
    Dying,
}

/// What dealt a blow to the keeper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Sword,
    Arrow,
    Sling,
    /// one of its own shards, sent back off a shield
    Shard,
}

/// What a step or a blow made happen, for the game to show and act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Woke,
    Told(Attack),
    /// loose one shard of a volley
    Shard,
    /// the slam reached the ground
    Landed,
    /// the wave starts out from the keep's centre
    WaveOut,
    Stunned,
    /// a new stage: its health is under another third
    Shed(u8),
    Hurt,
    /// the blow glanced off its plates
    Glanced,
    /// a blow brought it down; it dies over `Dying`
    Fell,
    /// it died: the rewards come now
    Died,
    Recovered,
}

/// What the keeper knows of the world in one step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sense {
    /// players on the keep's floor
    pub in_keep: usize,
    /// a key is set in the heart altar
    pub summoned: bool,
    /// a tether stone was pulled since the last step
    pub tethered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keeper {
    pub phase: Phase,
    /// seconds in this phase
    pub t: f32,
    pub health: f32,
    pub max_health: f32,
    /// players its health was scaled for
    pub fighters: u8,
    /// times it has been beaten
    pub wins: u16,
    /// attacks made since waking, which picks the next
    pub turn: u32,
    /// seconds with nobody on the keep's floor
    pub alone: f32,
    /// shards loosed in this volley
    pub fired: u32,
    /// the stage it last shed plates for
    pub shed: u8,
}

impl Default for Keeper {
    fn default() -> Keeper {
        Keeper { phase: Phase::Dormant, t: 0.0, health: BASE_HEALTH, max_health: BASE_HEALTH, fighters: 1, wins: 0, turn: 0, alone: 0.0, fired: 0, shed: 0 }
    }
}

/// Warning duration in seconds for attack `a`.
pub fn tell(a: Attack) -> f32 {
    length(Phase::Tell(a))
}

/// How long each phase lasts before the next.
fn length(p: Phase) -> f32 {
    match p {
        Phase::Dormant => f32::INFINITY,
        Phase::Waking => 3.0,
        // the hover length depends on the stage; see `step`
        Phase::Hover => f32::INFINITY,
        Phase::Tell(Attack::Volley) => 1.3,
        Phase::Tell(Attack::Slam) => 1.5,
        // long enough to see the floor rings and get ready to jump
        Phase::Tell(Attack::Wave) => 1.8,
        Phase::Strike(Attack::Volley) => 1.2,
        Phase::Strike(Attack::Slam) => 0.45,
        Phase::Strike(Attack::Wave) => 1.6,
        Phase::Stunned => 4.0,
        Phase::Shed => 2.2,
        Phase::Dying => 3.5,
    }
}

impl Keeper {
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

    /// Plates still on it.
    pub fn plates(&self) -> u8 {
        6 - 2 * self.stage()
    }

    /// Whether it is fighting, so the bar shows and it can recover.
    pub fn awake(&self) -> bool {
        !matches!(self.phase, Phase::Dormant)
    }

    /// Whether its core is open to blows.
    pub fn open(&self) -> bool {
        matches!(self.phase, Phase::Tell(Attack::Volley) | Phase::Strike(Attack::Volley) | Phase::Stunned)
    }

    /// Whether it is low enough for a sword.
    pub fn low(&self) -> bool {
        matches!(self.phase, Phase::Stunned | Phase::Tell(Attack::Wave) | Phase::Strike(Attack::Wave))
    }

    /// Its health against `n` players: half as much again for each one
    /// after the first.
    pub fn scaled(n: usize) -> f32 {
        BASE_HEALTH * (1.0 + 0.5 * (n.max(1) - 1) as f32)
    }

    /// The attack after `turn` attacks at `stage`: every third is a slam,
    /// so the player can count on a chance to strike, and the wave joins
    /// in from the second stage.
    pub fn pick(turn: u32, stage: u8) -> Attack {
        match (turn % 3, stage) {
            (2, _) => Attack::Slam,
            (1, s) if s > 0 => Attack::Wave,
            _ => Attack::Volley,
        }
    }

    fn enter(&mut self, p: Phase) {
        self.phase = p;
        self.t = 0.0;
        self.fired = 0;
    }

    /// More players came onto the floor mid-fight: it grows to match,
    /// keeping its share of health.
    fn rescale(&mut self, n: usize) {
        if n > self.fighters as usize {
            let share = self.health / self.max_health;
            self.max_health = Keeper::scaled(n);
            self.health = share * self.max_health;
            self.fighters = n.min(u8::MAX as usize) as u8;
        }
    }

    /// One step of `dt` seconds.
    pub fn step(&mut self, dt: f32, s: Sense) -> Option<Event> {
        self.t += dt;
        if self.phase == Phase::Dormant {
            if s.in_keep > 0 && (self.wins == 0 || s.summoned) {
                self.max_health = Keeper::scaled(s.in_keep);
                self.health = self.max_health;
                self.fighters = s.in_keep.min(u8::MAX as usize) as u8;
                self.turn = 0;
                self.shed = 0;
                self.alone = 0.0;
                self.enter(Phase::Waking);
                return Some(Event::Woke);
            }
            return None;
        }
        if self.phase != Phase::Dying {
            self.alone = if s.in_keep == 0 { self.alone + dt } else { 0.0 };
            if self.alone > RECOVER_AFTER {
                self.health = self.max_health;
                self.enter(Phase::Dormant);
                return Some(Event::Recovered);
            }
            self.rescale(s.in_keep);
        }
        if s.tethered && matches!(self.phase, Phase::Hover | Phase::Tell(_) | Phase::Strike(Attack::Volley)) {
            self.enter(Phase::Stunned);
            return Some(Event::Stunned);
        }
        let stage = self.stage() as usize;
        match self.phase {
            Phase::Hover if self.t < HOVER[stage] => None,
            Phase::Hover => {
                let a = Keeper::pick(self.turn, stage as u8);
                self.turn += 1;
                self.enter(Phase::Tell(a));
                Some(Event::Told(a))
            }
            Phase::Strike(Attack::Volley) => {
                let n = VOLLEY[stage];
                let due = ((self.t / length(self.phase)) * n as f32).ceil() as u32;
                if self.fired < due.min(n) {
                    self.fired += 1;
                    return Some(Event::Shard);
                }
                self.next_after_length()
            }
            _ => self.next_after_length(),
        }
    }

    /// Leave the phase once it has lasted its length.
    fn next_after_length(&mut self) -> Option<Event> {
        if self.t < length(self.phase) {
            return None;
        }
        match self.phase {
            Phase::Tell(a) => {
                self.enter(Phase::Strike(a));
                match a {
                    Attack::Volley => {
                        self.fired = 1;
                        Some(Event::Shard)
                    }
                    Attack::Slam => None,
                    Attack::Wave => Some(Event::WaveOut),
                }
            }
            Phase::Strike(Attack::Slam) => {
                self.enter(Phase::Stunned);
                Some(Event::Landed)
            }
            Phase::Dying => {
                self.wins = self.wins.saturating_add(1);
                self.enter(Phase::Dormant);
                Some(Event::Died)
            }
            _ => {
                self.enter(Phase::Hover);
                None
            }
        }
    }

    /// Everyone left its realm: it heals and rests at once. One already
    /// falling goes on falling when someone comes back.
    pub fn rest(&mut self) {
        if self.awake() && self.phase != Phase::Dying {
            self.health = self.max_health;
            self.enter(Phase::Dormant);
        }
    }

    /// A blow of `damage` dealt by `by`.
    pub fn hurt(&mut self, damage: f32, by: Hit) -> Event {
        if !damage.is_finite() || matches!(self.phase, Phase::Dormant | Phase::Waking | Phase::Shed | Phase::Dying) {
            return Event::Glanced;
        }
        if by == Hit::Sling && self.phase == Phase::Tell(Attack::Volley) {
            self.health -= damage * SLING_SHARE;
            self.enter(Phase::Stunned);
            return self.after_damage().unwrap_or(Event::Stunned);
        }
        let lands = match by {
            Hit::Shard => true,
            Hit::Sword => self.open() && self.low(),
            Hit::Arrow => self.open(),
            Hit::Sling => self.phase == Phase::Stunned,
        };
        if !lands {
            return Event::Glanced;
        }
        let share = match by {
            Hit::Sword => SWORD_BONUS,
            Hit::Sling => SLING_SHARE,
            _ => 1.0,
        };
        self.health -= damage.max(0.0) * share;
        self.after_damage().unwrap_or(Event::Hurt)
    }

    /// Fall at no health; shed plates on crossing into a new stage.
    fn after_damage(&mut self) -> Option<Event> {
        if self.health <= 0.0 {
            self.health = 0.0;
            self.enter(Phase::Dying);
            return Some(Event::Fell);
        }
        let stage = self.stage();
        if stage <= self.shed {
            return None;
        }
        self.shed = stage;
        self.turn = 0;
        self.enter(Phase::Shed);
        Some(Event::Shed(stage))
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
