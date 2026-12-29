//! The first-day tutorial and one-time hints (tables in `defs::tutorial`).
//! Each player's progress is a `Record`: done steps, seen hints and the
//! guide pages they opened. The checks run on the player's own machine,
//! a LAN guest included, and a guest sends its record to the host, which
//! saves every record in the `"guide"` world section.
use super::*;
use crate::defs::tutorial::{self as td, BlockMatch, Chain, Done, MobMatch, Point, Ready, Step, Trigger, HINTS, STEPS};
use crate::net::{Msg, R, W};
use std::collections::BTreeMap;

pub(super) const SECTION: &str = "guide";
/// Seconds between two rounds of checks.
const CHECK_SECS: f32 = 1.0;
/// Seconds with nothing done before the panel pulses and the marker shows.
pub(super) const IDLE_SECS: f32 = 40.0;
/// Seconds a done step stays on the panel with its tick.
pub(super) const FLASH_SECS: f32 = 1.2;
/// Seconds the next step takes to slide in.
pub(super) const SLIDE_SECS: f32 = 0.35;
/// Seconds a one-time hint stays on the panel.
pub(super) const HINT_SECS: f32 = 9.0;
/// Blocks within which a hint's creature or block counts as near.
const NEAR_BLOCKS: f32 = 6.0;
/// Tile rings searched for near blocks, and layers below and above the feet.
const NEAR_RINGS: usize = 5;
const NEAR_LAYERS: (i32, i32) = (3, 4);
/// Tiles searched for the marker's example block, and layers below and above.
const MARK_TILES: usize = 1800;
const MARK_LAYERS: (i32, i32) = (8, 14);
/// Sky light at the head at or below which the player is under cover.
const SHELTER_SKY: u8 = 6;
/// Food below which the eating step can be done.
const HUNGRY: f32 = 92.0;
/// Walking and turning that complete the first step.
const WALK_BLOCKS: f32 = 4.0;
const TURN_RADIANS: f32 = 1.0;

/// The record has the tutorial and hints switched on for this player.
pub(super) const ON: u8 = 1;
/// The player hid the panel.
pub(super) const HIDDEN: u8 = 2;

/// One player's tutorial and guide progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Record {
    pub steps: u32,
    pub hints: u64,
    pub pages: u64,
    /// pages opened since the player last looked at them in the guide
    pub unread: u64,
    pub flags: u8,
}

impl Record {
    /// The record a player new to the guide starts with.
    pub fn fresh() -> Self {
        Self { flags: ON, ..Self::default() }
    }

    pub fn on(&self) -> bool {
        self.flags & ON != 0
    }

    fn clean(self) -> Self {
        Self {
            steps: self.steps & td::ALL_STEPS,
            hints: self.hints & td::ALL_HINTS,
            pages: self.pages & crate::defs::guide::ALL_PAGES,
            unread: self.unread & self.pages & crate::defs::guide::ALL_PAGES,
            flags: self.flags & (ON | HIDDEN),
        }
    }

    pub fn message(&self) -> Msg {
        Msg::Guide { steps: self.steps, hints: self.hints, pages: self.pages, unread: self.unread, flags: self.flags }
    }

    pub fn from_message(steps: u32, hints: u64, pages: u64, unread: u64, flags: u8) -> Self {
        Self { steps, hints, pages, unread, flags }.clean()
    }

    fn write(&self, w: &mut W) {
        w.u32(self.steps);
        w.u64(self.hints);
        w.u64(self.pages);
        w.u64(self.unread);
        w.u8(self.flags);
    }

    fn read(r: &mut R) -> Result<Self, String> {
        Ok(Self { steps: r.u32()?, hints: r.u64()?, pages: r.u64()?, unread: r.u64()?, flags: r.u8()? }.clean())
    }
}

/// Encode the records by lower-case player name ("" for host or solo).
pub(super) fn encode(own: Record, saved: &HashMap<String, Record>, guests: &[(&str, Record)]) -> Vec<u8> {
    let mut merged: BTreeMap<String, Record> = saved.iter().map(|(k, v)| (k.clone(), *v)).collect();
    merged.insert(String::new(), own);
    for &(name, rec) in guests {
        merged.insert(name.to_lowercase(), rec);
    }
    let mut w = W::default();
    w.u8(1);
    w.u32(merged.len() as u32);
    for (name, rec) in merged {
        w.str(&name);
        rec.write(&mut w);
    }
    w.0
}

pub(super) fn decode(data: &[u8]) -> Result<HashMap<String, Record>, String> {
    let mut r = R::new(data);
    if r.u8()? != 1 {
        return Err("Unknown guide format".into());
    }
    let n = r.count(31)?;
    if n > 4096 {
        return Err("Too many guide records".into());
    }
    let mut out = HashMap::with_capacity(n);
    for _ in 0..n {
        let name = r.str()?;
        let rec = Record::read(&mut r)?;
        if name.len() > 256 || out.insert(name, rec).is_some() {
            return Err("Invalid guide record".into());
        }
    }
    if !r.done() {
        return Err("Extra guide bytes".into());
    }
    Ok(out)
}

/// The local player's tutorial state. Everything but `rec` and `saved`
/// lasts for one session.
#[derive(Default)]
pub(super) struct Tutorial {
    pub rec: Record,
    /// records of players not in the game, by lower-case name (host only)
    pub saved: HashMap<String, Record>,
    /// the record changed and a guest has not sent it yet
    dirty: bool,
    check_cd: f32,
    walked: f32,
    turned: f32,
    last_up: Vec3,
    last_heading: Vec3,
    last_food: f32,
    ate: bool,
    sowed: bool,
    /// the step that was just done and its seconds left on the panel
    pub flash: Option<(u8, f32)>,
    pub slide: f32,
    pub idle: f32,
    inv_sum: u64,
    /// the hint on the panel and its seconds left
    pub hint: Option<(u8, f32)>,
    /// where the marker points, while the player is stuck
    pub marker: Option<Vec3>,
    marker_cd: f32,
    tiles: Vec<u32>,
    seen: HashSet<u32>,
}

impl Tutorial {
    /// The record changed outside the checks, so a guest sends it.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }
}

/// A cheap sum that changes when the inventory does.
fn inventory_sum(inv: &Inventory) -> u64 {
    inv.slots().iter().enumerate().fold(0u64, |acc, (i, s)| {
        let v = s.map_or(0, |s| (s.item.0 as u64) << 16 | s.count as u64);
        acc.wrapping_mul(31).wrapping_add(v ^ i as u64)
    })
}

/// Whether `item` goes into a furnace and comes out as food.
fn raw_food(item: Item) -> bool {
    RECIPES.iter().any(|r| r.station == Some(world::FURNACE) && r.cells[0] == item && r.output.0.def().nutrition > 0)
}

/// Whether `item` is food that a furnace makes.
fn cooked_food(item: Item) -> bool {
    item.def().nutrition > 0 && RECIPES.iter().any(|r| r.station == Some(world::FURNACE) && r.output.0 == item)
}

/// Whether carrying `inv` completes step check `done`, for the checks
/// that only look at the inventory.
pub(super) fn carried(inv: &Inventory, done: Done) -> bool {
    let mut stacks = inv.slots().iter().flatten();
    match done {
        Done::Has(items) => stacks.any(|s| items.contains(&s.item)),
        Done::Tool(class, tier) => stacks.any(|s| s.item.def().tool.is_some_and(|t| t.class == class && t.tier >= tier)),
        Done::RawFood => stacks.any(|s| raw_food(s.item)),
        Done::CookedFood => stacks.any(|s| cooked_food(s.item)),
        _ => false,
    }
}

impl Game {
    /// Whether the tutorial and hints run for this player. A game that
    /// did not load a world (tests and smoke runs) starts with them off.
    pub(super) fn tutorial_on(&self) -> bool {
        self.tutorial.rec.on()
    }

    /// Start the tutorial for a player who has no record yet.
    pub(super) fn start_tutorial(&mut self) {
        self.tutorial.rec = Record::fresh();
        self.tutorial.dirty = true;
    }

    /// Settings: start the chain again from the first step.
    pub(super) fn restart_tutorial(&mut self) {
        let rec = &mut self.tutorial.rec;
        rec.steps = 0;
        rec.flags = (rec.flags | ON) & !HIDDEN;
        self.tutorial.flash = None;
        self.tutorial.idle = 0.;
        self.tutorial.walked = 0.;
        self.tutorial.turned = 0.;
        self.tutorial.dirty = true;
    }

    pub(super) fn toggle_tutorial_panel(&mut self) {
        self.tutorial.rec.flags ^= HIDDEN;
        self.tutorial.dirty = true;
    }

    /// The local player sowed seeds on tilled soil (`farm.rs`).
    pub(super) fn note_sowed(&mut self) {
        self.tutorial.sowed = true;
    }

    fn step_done(&self, step: &Step, near: &Near) -> bool {
        let t = &self.tutorial;
        match step.done {
            Done::Moved => t.walked >= WALK_BLOCKS && t.turned >= TURN_RADIANS,
            Done::Has(_) | Done::Tool(..) | Done::RawFood | Done::CookedFood => carried(&self.inv, step.done),
            Done::Near(m) => near.blocks.contains(&m),
            Done::Ate => t.ate,
            Done::Slept => self.sleeping,
            Done::Sowed => t.sowed,
            Done::Sheltered => self.sheltered(),
            Done::Goal(id) => self.goals.bits & (1u64 << id) != 0,
        }
    }

    /// Standing on the surface where the sky does not reach the head.
    pub(super) fn sheltered(&self) -> bool {
        let b = &self.player.body;
        self.realm.id == crate::defs::realms::RealmId::SURFACE
            && self.realm.world.is_loaded(b.tile)
            && self.realm.world.sky_light(b.tile, (b.y + 1.5).floor() as i32) <= SHELTER_SKY
    }

    fn step_ready(&self, step: &Step) -> bool {
        let chain_open = match step.chain {
            Chain::FirstDay => true,
            Chain::Outward => STEPS.iter().filter(|s| s.chain == Chain::FirstDay).all(|s| self.tutorial.rec.steps & (1 << s.id) != 0),
        };
        chain_open && match step.ready {
            Ready::Always => true,
            Ready::Hungry => self.needs.vitals.food < HUNGRY,
        }
    }

    /// The step the panel should show: the first one not done that can be
    /// done now. None in Creative or once every step is done.
    pub(super) fn current_step(&self) -> Option<&'static Step> {
        if self.creative || !self.settings.tutorial {
            return None;
        }
        STEPS.iter().find(|s| self.tutorial.rec.steps & (1 << s.id) == 0 && self.step_ready(s))
    }

    /// Dusk or night on the surface while the player has neither a shelter nor a bed.
    pub(super) fn night_guidance(&self) -> bool {
        let rec = self.tutorial.rec.steps;
        !self.creative
            && self.settings.tutorial
            && self.realm.id.def().sky.has_sun()
            && self.player.up().dot(self.sun_dir()) < 0.08
            && rec & (1 << td::SHELTER) == 0
            && rec & (1 << td::SLEEP) == 0
            && STEPS.iter().any(|s| s.chain == Chain::FirstDay && rec & (1 << s.id) == 0)
    }

    /// Follow walking and turning every step; run the checks once a second.
    pub(super) fn step_tutorial(&mut self, dt: f32) {
        if !self.tutorial_on() {
            return;
        }
        self.track_moves();
        let t = &mut self.tutorial;
        t.slide = (t.slide - dt).max(0.);
        if let Some((_, left)) = &mut t.flash {
            *left -= dt;
            if *left <= 0. {
                t.flash = None;
                t.slide = SLIDE_SECS;
            }
        }
        if let Some((_, left)) = &mut t.hint {
            *left -= dt;
            if *left <= 0. {
                t.hint = None;
            }
        }
        t.idle += dt;
        t.check_cd -= dt;
        if t.check_cd > 0. {
            return;
        }
        t.check_cd = CHECK_SECS;
        self.check_tutorial();
    }

    fn track_moves(&mut self) {
        let spec = self.realm.world.spec();
        let up = self.player.up();
        let heading = self.player.heading;
        let t = &mut self.tutorial;
        if t.last_up != Vec3::ZERO && !self.player.flying {
            t.walked += spec.blocks_between(t.last_up, up).min(1.);
        }
        if t.last_heading != Vec3::ZERO {
            t.turned += t.last_heading.angle_between(heading).min(1.);
        }
        t.last_up = up;
        t.last_heading = heading;
    }

    fn check_tutorial(&mut self) {
        let food = self.needs.vitals.food;
        if food > self.tutorial.last_food + 0.5 && self.tutorial.last_food > 0. {
            self.tutorial.ate = true;
        }
        self.tutorial.last_food = food;
        let sum = inventory_sum(&self.inv);
        if sum != self.tutorial.inv_sum {
            self.tutorial.inv_sum = sum;
            self.tutorial.idle = 0.;
        }
        let near = self.look_near();
        let before = self.tutorial.rec;
        let shown = self.current_step().map(|s| s.id);
        let mut done = 0u32;
        for s in &STEPS {
            if self.tutorial.rec.steps & (1 << s.id) == 0 && self.step_done(s, &near) {
                done |= 1 << s.id;
            }
        }
        self.tutorial.rec.steps |= done;
        if let Some(id) = shown.filter(|id| done & (1 << id) != 0) {
            self.tutorial.flash = Some((id, FLASH_SECS));
            self.tutorial.idle = 0.;
            self.audio.play(Sfx::Craft);
        }
        if done != 0 {
            self.tutorial.idle = 0.;
            self.tutorial.marker = None;
        }
        self.check_hints(&near);
        self.unlock_pages(&near);
        if self.tutorial.rec != before {
            self.tutorial.dirty = true;
        }
        self.update_marker();
        self.send_tutorial();
    }

    fn check_hints(&mut self, near: &Near) {
        if !self.settings.hints || self.tutorial.hint.is_some() {
            return;
        }
        let held = self.held();
        let off_free = self.inv.slot(craft::OFF_HAND).is_none();
        let found = HINTS.iter().find(|h| {
            self.tutorial.rec.hints & (1u64 << h.id) == 0 && match h.when {
                Trigger::NearMob(m) => near.mobs.contains(&m),
                Trigger::NearBlock(b) => near.blocks.contains(&b),
                Trigger::Holding(items) => items.contains(&held),
                Trigger::NearOrHolding(b, items) => near.blocks.contains(&b) || items.contains(&held),
                Trigger::Raft => near.raft || held == craft::RAFT,
                Trigger::Cart => near.cart || held == craft::RIDE_CART,
                Trigger::OffHand => off_free && held.def().off_hand,
            }
        });
        if let Some(h) = found {
            self.tutorial.rec.hints |= 1u64 << h.id;
            self.tutorial.hint = Some((h.id, HINT_SECS));
        }
    }

    /// Open each guide page whose thing the player has met, marked unread.
    fn unlock_pages(&mut self, near: &Near) {
        for (i, p) in crate::defs::guide::PAGES.iter().enumerate() {
            let bit = 1u64 << i;
            if self.tutorial.rec.pages & bit == 0 && super::guide::unlocked(self, p.unlock, near) {
                self.tutorial.rec.pages |= bit;
                self.tutorial.rec.unread |= bit;
            }
        }
    }

    /// The blocks, creatures and vehicles near the player that the step,
    /// hint and guide tables ask about.
    fn look_near(&mut self) -> Near {
        let mut near = Near::default();
        let w = &self.realm.world;
        let spec = w.spec();
        let up = self.player.up();
        let (wanted, wanted_mobs) = wanted();
        let base = self.player.body.y.floor() as i32;
        for t in w.grid.ring(self.player.body.tile, NEAR_RINGS) {
            if !w.is_loaded(t) {
                continue;
            }
            for k in base - NEAR_LAYERS.0..=base + NEAR_LAYERS.1 {
                if !(1..spec.layers - 1).contains(&k) {
                    continue;
                }
                let b = w.get(t, k);
                if b == AIR {
                    continue;
                }
                for &m in &wanted {
                    if !near.blocks.contains(&m) && m.matches(b, open_beside(w, t, k)) {
                        near.blocks.push(m);
                    }
                }
            }
        }
        for m in &self.realm.mobs.list {
            if spec.blocks_between(m.body.dir, up) < NEAR_BLOCKS {
                for &want in &wanted_mobs {
                    if !near.mobs.contains(&want) && want.matches(m.state.kind) {
                        near.mobs.push(want);
                    }
                }
            }
        }
        near.raft = self.realm.rafts.list.iter().any(|r| spec.blocks_between(r.body.dir, up) < NEAR_BLOCKS);
        near.cart = self.realm.carts.list.iter().any(|c| spec.blocks_between(c.body.dir, up) < NEAR_BLOCKS);
        near
    }

    /// While the player is stuck on a step that points at something, find
    /// the nearest example every few seconds.
    fn update_marker(&mut self) {
        let point = match self.current_step() {
            Some(s) if self.tutorial.idle >= IDLE_SECS && self.tutorial.hint.is_none() => s.point,
            _ => Point::Nothing,
        };
        if point == Point::Nothing {
            self.tutorial.marker = None;
            return;
        }
        self.tutorial.marker_cd -= CHECK_SECS;
        if self.tutorial.marker.is_some() && self.tutorial.marker_cd > 0. {
            return;
        }
        self.tutorial.marker_cd = 5.;
        self.tutorial.marker = match point {
            Point::Block(m) => self.nearest_block(m),
            Point::Mob(m) => self.nearest_mob(m),
            Point::Nothing => None,
        };
    }

    fn nearest_block(&mut self, m: BlockMatch) -> Option<Vec3> {
        let w = &self.realm.world;
        let spec = w.spec();
        let base = self.player.body.y.floor() as i32;
        let t = &mut self.tutorial;
        t.seen.clear();
        t.tiles.clear();
        t.tiles.push(self.player.body.tile);
        t.seen.insert(self.player.body.tile);
        let mut i = 0;
        while i < t.tiles.len() && i < MARK_TILES {
            let tile = t.tiles[i];
            i += 1;
            if w.is_loaded(tile) {
                for k in (base - MARK_LAYERS.0).max(1)..=(base + MARK_LAYERS.1).min(spec.layers - 2) {
                    if m.matches(w.get(tile, k), open_beside(w, tile, k)) {
                        // a little above the block, so the mark does not hide it
                        return Some(w.grid.center(tile) * spec.radius(k as f32 + 1.6));
                    }
                }
            }
            for n in w.grid.neighbors(tile) {
                if t.seen.insert(n) {
                    t.tiles.push(n);
                }
            }
        }
        None
    }

    fn nearest_mob(&self, want: MobMatch) -> Option<Vec3> {
        let spec = self.realm.world.spec();
        let up = self.player.up();
        self.realm.mobs.list.iter()
            .filter(|m| want.matches(m.state.kind))
            .min_by(|a, b| spec.blocks_between(a.body.dir, up).total_cmp(&spec.blocks_between(b.body.dir, up)))
            .map(|m| m.body.world_at(spec, m.body.height + 0.5))
    }

    /// A guest sends its record to the host when it changes.
    fn send_tutorial(&mut self) {
        if !std::mem::take(&mut self.tutorial.dirty) {
            return;
        }
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&self.tutorial.rec.message());
        }
    }

    /// The host received a guest's record.
    pub(super) fn host_guide(&mut self, id: u16, rec: Record) {
        if let Role::Host(h) = &mut self.role
            && let Some(c) = h.clients.iter_mut().find(|c| c.id == id)
        {
            c.guide = rec;
        }
    }

    /// A guest received its saved record from the host when it joined.
    pub(super) fn apply_guest_guide(&mut self, rec: Record) {
        self.tutorial.rec = rec;
    }

    /// The record the host keeps for a guest called `name`, made fresh
    /// for a player the world has not seen.
    pub(super) fn guest_guide(&self, name: &str) -> (Record, bool) {
        match self.tutorial.saved.get(&name.to_lowercase()) {
            Some(&rec) => (rec, false),
            None => (Record::fresh(), true),
        }
    }

    pub(super) fn encode_tutorial(&self) -> Vec<u8> {
        let guests: Vec<(&str, Record)> = match &self.role {
            Role::Host(h) => h.clients.iter().map(|c| (c.name.as_str(), c.guide)).collect(),
            _ => Vec::new(),
        };
        encode(self.tutorial.rec, &self.tutorial.saved, &guests)
    }

    /// Load the records. A world with no record for this player starts
    /// the tutorial, so an old world gets it too.
    pub(super) fn load_tutorial(&mut self) {
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| decode(b));
        let map = match saved {
            Some(Ok(map)) => map,
            Some(Err(e)) => {
                eprintln!("Skipped damaged guide progress: {e}");
                HashMap::new()
            }
            None => HashMap::new(),
        };
        match map.get("") {
            Some(&rec) => self.tutorial.rec = rec,
            None => {
                self.start_tutorial();
                give_guide_book(&mut self.inv);
            }
        }
        self.tutorial.saved = map;
    }
}

/// What is near the player at one round of checks.
#[derive(Default)]
pub(super) struct Near {
    pub blocks: Vec<BlockMatch>,
    pub mobs: Vec<MobMatch>,
    pub raft: bool,
    pub cart: bool,
}

/// Every block and creature match the step, hint and guide tables ask
/// about. Built once per round of checks.
fn wanted() -> (Vec<BlockMatch>, Vec<MobMatch>) {
    let mut blocks = Vec::with_capacity(32);
    let mut mobs = Vec::with_capacity(16);
    for s in &STEPS {
        if let Done::Near(m) = s.done {
            blocks.push(m);
        }
    }
    for h in &HINTS {
        match h.when {
            Trigger::NearBlock(m) | Trigger::NearOrHolding(m, _) => blocks.push(m),
            Trigger::NearMob(m) => mobs.push(m),
            _ => {}
        }
    }
    super::guide::wanted(&mut blocks, &mut mobs);
    (blocks, mobs)
}

/// Whether cell `(t, k)` has air above it or beside it.
fn open_beside(w: &World, t: u32, k: i32) -> bool {
    w.get(t, k + 1) == AIR || w.grid.neighbors(t).into_iter().any(|n| w.is_loaded(n) && w.get(n, k) == AIR)
}

/// Give a new player the guide book, in the last hotbar slot if it is
/// free so the first slots stay free for tools.
pub(super) fn give_guide_book(inv: &mut craft::Inventory) {
    if inv.count(craft::GUIDE_BOOK) > 0 {
        return;
    }
    let last = craft::HOTBAR_SLOTS - 1;
    if inv.slot(last).is_none() {
        inv.set_slot(last, craft::Stack::new(craft::GUIDE_BOOK, 1));
    } else {
        inv.add(craft::GUIDE_BOOK, 1);
    }
}

#[cfg(test)]
#[path = "tutorial_tests.rs"]
mod tests;
