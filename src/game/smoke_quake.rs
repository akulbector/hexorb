//! The smoke run of the Quakeback (`--smoke-quake`). Flatten the land in
//! front of the spawn point and build a quake cairn there with one brick
//! missing, check that the cairn keeps the banner, then finish it and set
//! the banner as a player would. Fight the Quakeback as a scripted player
//! who shoots arrows from a distance, walks in close now and then so it
//! stomps, and swings a sword while it is winded. Pictures show the
//! build-up, it coming up, each of its three looks, the wind-up of each
//! attack, it winded, cracking and falling. Last, check what it dropped
//! and that a Quakepick digs three blocks high.

use super::quake::machine::{Attack, Phase};
use super::*;
use crate::defs::blocks::{CINDER_BRICK, QUAKESTONE, QUAKESTONE_LIT};
use crate::defs::shots::Shot;

/// Tiles out from the cairn that are flattened for the fight.
const PAD: usize = 16;
/// Layers of air cleared above the pad.
const CLEAR: i32 = 14;
/// The fight fails if it lasts longer than this many frames.
const FIGHT_FRAMES: u32 = 60 * 300;
/// Frames between the scripted player's arrows, and between its swings.
const SHOT_EVERY: u32 = 30;
const SWING_EVERY: u32 = 20;
/// Blocks from the Quakeback's middle where the player stands to shoot,
/// and where it stands to be stomped.
const FAR: f32 = 10.0;
const NEAR: f32 = 3.0;
/// Blocks from the Quakeback, and layers above its feet, of the camera
/// for a picture.
const VIEW_BACK: f32 = 13.0;
const VIEW_RISE: f32 = 5.0;
/// Radians the camera stands round from the line to the cairn, to see it
/// from the side.
const VIEW_TURN: f32 = 1.4;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Step {
    #[default]
    Start,
    /// the pad and a cairn short of one brick at `altar`
    Built { since: u32, altar: Cell },
    /// the cairn finished and the banner set
    Banner { since: u32 },
    /// `stage_since` is the frame the stage it is at began
    Fight { since: u32, stage: u8, stage_since: u32 },
    /// it fell; waiting for it to sink away and leave its drops
    Fallen { since: u32 },
    Done,
}

#[derive(Default)]
pub(super) struct QuakeRun {
    pub on: bool,
    step: Step,
    /// the names of pictures already taken
    taken: Vec<&'static str>,
    arrows: u32,
    /// a wall was put in the way of a charge
    walled: bool,
    /// the cells of that wall, until it is taken down
    wall: Vec<Cell>,
    swings: u32,
}

/// The pictures to take at each stage before the player shoots at it.
const WANTED: [&[&str]; 3] = [&["quake_tell_charge.png", "quake_winded.png"], &["quake_tell_stomp.png", "quake_tell_hurl.png"], &[]];
/// Seconds the player holds fire at a stage at most, waiting for them.
const HOLD_SECS: f32 = 40.0;

/// The name of the picture of phase `p` at stage `stage`, and how many
/// seconds into the phase it is taken.
fn phase_shot(p: Phase, stage: u8) -> Option<(&'static str, f32)> {
    Some(match (p, stage) {
        (Phase::Rousing, _) => ("quake_rousing.png", 2.2),
        (Phase::Emerging, _) => ("quake_emerging.png", 1.0),
        (Phase::Walk, 0) => ("quake_phase1.png", 0.4),
        (Phase::Walk, 1) => ("quake_phase2.png", 0.4),
        (Phase::Walk, _) => ("quake_phase3.png", 0.4),
        (Phase::Tell(Attack::Charge), _) => ("quake_tell_charge.png", 0.6),
        (Phase::Tell(Attack::Stomp), _) => ("quake_tell_stomp.png", 0.6),
        (Phase::Tell(Attack::Hurl), _) => ("quake_tell_hurl.png", 0.7),
        (Phase::Winded, _) => ("quake_winded.png", 0.8),
        (Phase::Crack, 1) => ("quake_crack2.png", 0.9),
        (Phase::Crack, _) => ("quake_crack3.png", 0.9),
        (Phase::Dying, _) => ("quake_dying.png", 1.2),
        _ => return None,
    })
}

impl Game {
    /// One frame of the Quakeback run.
    pub(super) fn quake_script(&mut self) {
        let n = self.frame_no;
        let step = self.smoke_state.realm.quake.step;
        let next = match step {
            Step::Start if self.settled(0, 120) => Some(self.build_cairn_pad()),
            Step::Built { since, altar } if self.settled(since, 30) => {
                self.shoot("quake_cairn.png");
                Some(self.finish_cairn(altar))
            }
            Step::Banner { since } => self.watch_rousing(since),
            Step::Fight { since, stage, stage_since } => self.quake_fight_step(since, stage, stage_since),
            Step::Fallen { .. } if self.realm.quake.is_some() => {
                self.quake_picture();
                None
            }
            Step::Fallen { since } if self.realm.quake.is_none() => {
                self.quake_after(since);
                Some(Step::Done)
            }
            Step::Fallen { since } if n > since + 60 * 10 => {
                self.heart_fail("the quakeback never sank away");
                Some(Step::Done)
            }
            Step::Done => {
                let failed = self.smoke_state.realm.failed;
                self.smoke_note(|| format!("quake run done: failed {failed}"));
                self.smoke_state.realm.done = true;
                None
            }
            _ => None,
        };
        if let Some(s) = next {
            self.smoke_state.realm.quake.step = s;
        }
    }

    /// Flatten the land a few blocks ahead and build a cairn there with
    /// one brick missing; a banner set on it now must stay in the hand.
    fn build_cairn_pad(&mut self) -> Step {
        self.realm.mobs.list.clear();
        let w = &self.realm.world;
        let t = w.grid.locate(self.ahead(5.0, 0.0));
        let t = if w.grid.is_pentagon(t) { w.grid.neighbors(t)[0] } else { t };
        let k = w.surface_height(t).max(w.spec().sea_level + 1);
        for c in self.realm.world.grid.ring(t, PAD) {
            for y in k - 4..=k + CLEAR {
                let b = match y {
                    y if y < k - 1 => world::STONE,
                    y if y < k => world::DIRT,
                    y if y == k => world::GRASS,
                    _ => AIR,
                };
                if self.realm.world.get(c, y) != b {
                    self.realm.world.set_edit(c, y, b);
                }
            }
        }
        let altar = (t, k + 1);
        let sides = self.realm.world.grid.neighbors(t);
        for &c in &sides[1..] {
            self.realm.world.set_edit(c, altar.1, CINDER_BRICK);
        }
        self.realm.world.set_edit(t, altar.1, QUAKESTONE);
        let kept = !self.set_raid_banner(altar) && self.inv.count(craft::RAID_BANNER) == 1;
        let quiet = self.realm.quake.is_none();
        self.smoke_note(|| format!("a cairn short of a brick kept the banner {kept}, no quakeback {quiet}"));
        if !kept || !quiet {
            self.heart_fail("a cairn short of a brick took the banner");
        }
        self.realm.world.set_edit(sides[0], altar.1, CINDER_BRICK);
        let centre = self.realm.world.grid.center(t);
        let spot = self.realm.world.spec().along(centre, 0.0, 4.0);
        self.player = Player::new(&self.realm.world, spot, altar.1 as f32 + 0.01);
        self.look_at(centre * self.realm.world.spec().radius(altar.1 as f32 + 0.5));
        Step::Built { since: self.frame_no, altar }
    }

    /// Right-click the quakestone at `altar` holding a raid banner; true
    /// if the stone was lit.
    fn set_raid_banner(&mut self, altar: Cell) -> bool {
        if self.inv.count(craft::RAID_BANNER) == 0 {
            self.inv.add(craft::RAID_BANNER, 1);
        }
        if let Some(slot) = (0..9).find(|&i| self.inv.hotbar_item(i) == craft::RAID_BANNER) {
            self.hotbar = slot;
        }
        self.target = Some((altar, Some((altar.0, altar.1 + 1))));
        self.pending_place = true;
        self.place_block();
        self.realm.world.get(altar.0, altar.1) == QUAKESTONE_LIT
    }

    /// Lay the last brick and set the banner.
    fn finish_cairn(&mut self, altar: Cell) -> Step {
        let lit = self.set_raid_banner(altar);
        let roused = self.realm.quake.as_ref().is_some_and(|q| q.k.phase == Phase::Rousing);
        self.smoke_note(|| format!("the whole cairn took the banner: lit {lit}, rousing {roused}"));
        if !lit || !roused {
            self.heart_fail("the whole cairn did not rouse the quakeback");
        }
        Step::Banner { since: self.frame_no }
    }

    /// The build-up: watch the cairn until it comes up.
    fn watch_rousing(&mut self, since: u32) -> Option<Step> {
        let Some(q) = self.realm.quake.as_ref() else {
            self.heart_fail("the quakeback went away while rousing");
            return Some(Step::Done);
        };
        let (phase, t, open) = (q.k.phase, q.k.t, q.k.open());
        self.quake_picture();
        if open {
            let secs = (self.frame_no - since) as f32 / 60.0;
            self.smoke_note(|| format!("it came up after {secs:.1} s"));
            let n = self.frame_no;
            return Some(Step::Fight { since: n, stage: 0, stage_since: n });
        }
        if phase == Phase::Emerging && t > 1.4 {
            self.view_quake();
        }
        None
    }

    /// Take the picture of the phase it is in, if one is due, from a
    /// spot that shows the whole of it.
    fn quake_picture(&mut self) {
        let Some(q) = self.realm.quake.as_ref() else { return };
        let Some((name, at)) = phase_shot(q.k.phase, q.k.stage()) else { return };
        if q.k.t < at || self.smoke_state.realm.quake.taken.contains(&name) {
            return;
        }
        self.smoke_state.realm.quake.taken.push(name);
        if q.k.phase != Phase::Rousing {
            self.view_quake();
        }
        self.shoot(name);
    }

    /// Put the camera `VIEW_BACK` blocks from the Quakeback, beside the
    /// line from it to the cairn, looking at its middle.
    fn view_quake(&mut self) {
        let Some(q) = self.realm.quake.as_ref() else { return };
        let spec = self.realm.world.spec().clone();
        let (at, y, middle) = (q.at, q.y, q.middle(&spec));
        let spot = self.spot_from(at, VIEW_TURN, VIEW_BACK);
        let ground = self.realm.world.surface_height(self.realm.world.grid.locate(spot)) as f32 + 1.01;
        self.player = Player::new(&self.realm.world, spot, ground.max(y + VIEW_RISE));
        self.look_at(middle);
    }

    /// A direction `blocks` from `at` along the ground, towards the cairn
    /// turned by `turn` radians.
    fn spot_from(&self, at: Vec3, turn: f32, blocks: f32) -> Vec3 {
        let spec = self.realm.world.spec();
        let (e1, e2) = planet::tangent_frame(at);
        let centre = self.realm.quake.as_ref().map(|q| self.realm.world.grid.center(q.altar.0)).unwrap_or(at);
        let v = centre - at;
        let a = v.dot(e2).atan2(v.dot(e1)) + turn;
        spec.along(at, a, blocks)
    }

    /// Stand `blocks` from the Quakeback towards the cairn, if not
    /// already about there, and face its middle.
    fn stand_off(&mut self, blocks: f32) {
        let Some(q) = self.realm.quake.as_ref() else { return };
        let spec = self.realm.world.spec().clone();
        let (at, middle) = (q.at, q.middle(&spec));
        let now = spec.blocks_between(self.player.body.dir, at);
        if (now - blocks).abs() > 2.0 || (!self.player.body.on_ground && self.player.body.y > q.y + 2.0) {
            let spot = self.spot_from(at, 0.0, blocks);
            let ground = self.realm.world.surface_height(self.realm.world.grid.locate(spot)) as f32 + 1.01;
            self.player = Player::new(&self.realm.world, spot, ground);
        }
        self.look_at(middle);
    }

    /// One frame of the scripted fight.
    fn quake_fight_step(&mut self, since: u32, was: u8, stage_since: u32) -> Option<Step> {
        let n = self.frame_no;
        self.player.health = MAX_HEALTH;
        self.realm.mobs.list.clear();
        let Some(q) = self.realm.quake.as_ref() else {
            self.heart_fail("the quakeback left in the middle of the fight");
            return Some(Step::Done);
        };
        let (phase, stage) = (q.k.phase, q.k.stage());
        if stage != was {
            self.quake_picture();
            return Some(Step::Fight { since, stage, stage_since: n });
        }
        if phase == Phase::Dying {
            self.quake_picture();
            let secs = (n - since) as f32 / 60.0;
            let r = &self.smoke_state.realm.quake;
            let (arrows, swings) = (r.arrows, r.swings);
            self.smoke_note(|| format!("the quakeback fell after {secs:.0} s, {arrows} arrows and {swings} swings"));
            return Some(Step::Fallen { since: n });
        }
        if n > since + FIGHT_FRAMES {
            self.heart_fail("the quakeback fight went on too long");
            return Some(Step::Done);
        }
        // walk in close for a stomp at the second stage, and hold fire
        // until the stage's pictures are taken
        let r = &self.smoke_state.realm.quake;
        let missing = |name: &'static str| !r.taken.contains(&name);
        let held = WANTED[stage as usize].iter().any(|w| missing(w)) && (n - stage_since) as f32 / 60.0 < HOLD_SECS;
        let want_stomp = stage == 1 && missing("quake_tell_stomp.png");
        let near = phase == Phase::Winded || (want_stomp && phase == Phase::Walk);
        if phase == Phase::Tell(Attack::Charge) && missing("quake_winded.png") && !r.walled {
            self.wall_in_the_way();
        } else if phase != Phase::Winded && !missing("quake_winded.png") && !r.wall.is_empty() {
            for (t, k) in std::mem::take(&mut self.smoke_state.realm.quake.wall) {
                self.realm.world.set_edit(t, k, AIR);
            }
        }
        self.stand_off(if near { NEAR } else { FAR });
        let spec = self.realm.world.spec().clone();
        let eye = self.player.body.world_at(&spec, player::EYE);
        let aim = self.realm.quake.as_ref().map(|q| (q.middle(&spec) - eye).normalize()).unwrap_or(self.player.heading);
        if phase == Phase::Winded && n.is_multiple_of(SWING_EVERY) {
            self.smoke_state.realm.quake.swings += 1;
            self.swing_at_quake(combat::Blow { damage: 7.0, knockback: 0.0, from: self.player.up() });
        } else if !near && !held && n.is_multiple_of(SHOT_EVERY) {
            self.smoke_state.realm.quake.arrows += 1;
            self.realm.shots.fire(&spec, Shot::Arrow, eye + aim * 0.6, aim, 1.0, shots::Owner::Player(0));
        }
        self.quake_picture();
        None
    }

    /// Put a low stone wall across the way of the charge it winds up, so
    /// that it runs into it and is winded.
    fn wall_in_the_way(&mut self) {
        let Some(q) = self.realm.quake.as_ref() else { return };
        let r_sea = self.realm.world.spec().r_sea;
        let (ahead, k) = ((q.at + q.heading * (5.0 / r_sea)).normalize(), q.y.floor() as i32);
        let t = self.realm.world.grid.locate(ahead);
        for c in self.realm.world.grid.ring(t, 1) {
            for y in k..k + 3 {
                self.realm.world.set_edit(c, y, world::STONE);
                self.smoke_state.realm.quake.wall.push((c, y));
            }
        }
        self.smoke_state.realm.quake.walled = true;
        self.smoke_note(|| format!("a stone wall stands in the way of the charge at {t}/{k}"));
    }

    /// After the fall: count what it dropped, and dig with a Quakepick.
    fn quake_after(&mut self, since: u32) {
        let count = |g: &Game, item: craft::Item| -> u32 { g.realm.drops.list.iter().filter(|d| d.state.stack.item == item).map(|d| d.state.stack.count as u32).sum() };
        let (tusk, crystal) = (count(self, craft::QUAKE_TUSK), count(self, craft::SEAM_CRYSTAL));
        let secs = (self.frame_no - since) as f32 / 60.0;
        self.smoke_note(|| format!("it sank away after {secs:.1} s and dropped {tusk} tusk and {crystal} seam crystals"));
        if tusk != 1 || crystal != 2 {
            self.heart_fail("the quakeback did not drop its tusk and crystals");
        }
        // dig a wall of stone with the pick it lets you make
        let t = self.realm.world.grid.locate(self.player.body.dir);
        let t = self.realm.world.grid.neighbors(t)[0];
        let k = self.player.body.y.floor() as i32 + 1;
        for y in k - 1..=k + 1 {
            self.realm.world.set_edit(t, y, world::STONE);
        }
        self.inv = craft::Inventory::new();
        self.inv.add(craft::QUAKEPICK, 1);
        self.hotbar = (0..9).find(|&i| self.inv.hotbar_item(i) == craft::QUAKEPICK).unwrap_or(0);
        self.target = Some(((t, k), None));
        self.mouse_left = true;
        self.dig = Some(((t, k), 0.99));
        self.dig_block(5.0);
        self.mouse_left = false;
        let open = (k - 1..=k + 1).filter(|&y| self.realm.world.get(t, y) == AIR).count();
        self.smoke_note(|| format!("one dig with the quakepick opened {open} of 3 blocks"));
        if open != 3 {
            self.heart_fail("the quakepick did not dig three blocks high");
        }
    }
}
