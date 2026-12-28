//! What beating the Heartkeeper gives, and the ending shown after it.
//!
//! Every win drops a large lump of experience, skyquill and veil silk.
//! The first win also drops the keeper's crown (a trophy block) and the
//! sailwing, and opens the homeward light on the keep's floor, which leads
//! to the surface like a well. Each player who stands on the floor at the
//! first win they see is shown the ending once: the screen fills with
//! light and rings while the music comes in, and any key skips it.
//!
//! Who has seen the ending is kept in the `ending` section of players.bin:
//! u8 version (1), u32 count, then each player's lower-case name ("" for
//! the player of this computer).

use super::*;
use crate::defs::blocks::{HEART_ALTAR, HOME_LIGHT};
use crate::defs::items;
use std::collections::HashSet;

pub(in crate::game) const SECTION: &str = "ending";
/// Seconds the ending lasts unless skipped.
pub(in crate::game) const ENDING_SECS: f32 = 16.0;
/// How far up the view turns during the ending, in radians.
const ENDING_LOOK: f32 = 1.2;
/// Longest player name kept in the section.
const NAME_MAX: usize = 64;

pub(in crate::game) fn encode(seen: &HashSet<String>) -> Vec<u8> {
    let mut names: Vec<&String> = seen.iter().collect();
    names.sort();
    let mut w = W::default();
    w.u8(1);
    w.u32(names.len() as u32);
    for n in names {
        w.str(n);
    }
    w.0
}

pub(in crate::game) fn decode(data: &[u8]) -> Result<HashSet<String>, String> {
    let mut r = R::new(data);
    if r.u8()? != 1 {
        return Err("Unknown ending format".into());
    }
    let mut out = HashSet::new();
    for _ in 0..r.count(2)? {
        let name = r.str()?;
        if name.len() > NAME_MAX {
            return Err("Name too long".into());
        }
        out.insert(name.to_lowercase());
    }
    if !r.done() {
        return Err("Trailing bytes in ending".into());
    }
    Ok(out)
}

impl Game {
    /// The keeper died over the altar at `altar`: drop the rewards and
    /// show the ending to those who have not seen it.
    pub(super) fn keeper_died(&mut self, altar: (u32, i32)) {
        let spec = self.realm.world.spec().clone();
        // beside the altar, clear of where the keeper comes to rest
        let (_, loot) = heart::keep_rest(&self.realm.world.grid.lat, self.realm.world.seed);
        let pos = self.realm.world.grid.center(loot) * spec.radius(altar.1 as f32 + 1.5);
        self.realm.motes.give(pos, experience::Source::Keeper);
        let first = self.realm.boss.k.wins == 1;
        let unique: &[(Item, u16)] = if first { &[(items::KEEPER_TROPHY, 1), (items::SAILWING, 1)] } else { &[] };
        for &(item, n) in unique.iter().chain(&[(items::SKYQUILL, 3), (items::VEIL_SILK, 2)]) {
            if let Some(stack) = craft::Stack::new(item, n) {
                self.realm.drops.spawn(&self.realm.world, pos, stack);
            }
        }
        if self.realm.world.get(altar.0, altar.1) == HEART_ALTAR_SET {
            self.change_block(altar.0, altar.1, HEART_ALTAR);
        }
        if first {
            let home = heart::keep_plan(&self.realm.world.grid.lat, self.realm.world.seed).home;
            for up in 0..3 {
                self.change_block(home, altar.1 + up, HOME_LIGHT);
            }
            self.wells.record((RealmId::HOLLOW, home, altar.1));
        }
        self.show_ending(altar);
        let wins = self.realm.boss.k.wins;
        self.smoke_note(|| format!("the keeper fell (win {wins})"));
    }

    /// Start the ending for everyone on the keep's floor who has not seen it.
    /// Whether a player at `dir` is in or by the keep, at any height, so
    /// one thrown into the air by the last blow still sees the ending.
    fn near_keep(&self, altar: (u32, i32), dir: Vec3) -> bool {
        let w = &self.realm.world;
        w.spec().blocks_between(dir, w.grid.center(altar.0)) < heart::KEEP_FLOOR as f32 + 6.0
    }

    fn show_ending(&mut self, altar: (u32, i32)) {
        if self.here() && self.near_keep(altar, self.player.body.dir) {
            self.earn_goal(crate::defs::goals::DEFEAT_KEEPER);
            if self.seen_ending.insert(String::new()) {
                self.ending = Some(0.0);
            }
        }
        let fighters = std::mem::take(&mut self.realm.boss.fighters);
        let on: Vec<u16> = fighters.iter().filter(|f| f.id != 0 && self.near_keep(altar, f.dir)).map(|f| f.id).collect();
        self.realm.boss.fighters = fighters;
        for &cid in &on {
            self.earn_goal_for(cid, crate::defs::goals::DEFEAT_KEEPER);
        }
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| on.contains(&c.id)) {
                if self.seen_ending.insert(c.name.to_lowercase()) {
                    c.conn.send(&crate::net::Msg::Ending);
                }
            }
        }
    }

    /// Each frame of the ending; it ends by itself after `ENDING_SECS`.
    /// The view turns slowly up to the Heartlight while it plays.
    pub(in crate::game) fn step_ending(&mut self, dt: f32) {
        let Some(t) = &mut self.ending else { return };
        *t += dt;
        self.safe = self.safe.max(0.5);
        self.player.pitch += (ENDING_LOOK - self.player.pitch) * (dt * 0.5).min(1.0);
        if *t >= ENDING_SECS {
            self.ending = None;
        }
    }

    /// A key or click during the ending ends it; true when it did.
    pub(in crate::game) fn skip_ending(&mut self) -> bool {
        self.ending.take().is_some()
    }

    /// Light filling the screen with gold rings rising through it.
    pub(in crate::game) fn draw_ending(&self, hud: &mut Hud) {
        let Some(t) = self.ending else { return };
        let (w, h) = (hud.w, hud.h);
        let fade = (t / 3.0).min(1.0).min(((ENDING_SECS - t) / 3.0).max(0.0));
        hud.rect(0.0, 0.0, w, h, [1.0, 0.93, 0.78, fade * 0.4]);
        let (cx, cy) = (w * 0.5, h * 0.5);
        let reach = w.max(h) * 0.7;
        for j in 0..7 {
            let f = (j as f32 / 7.0 + t * 0.07).rem_euclid(1.0);
            let r = 12.0 + f * reach;
            let a = fade * (1.0 - f) * 0.8;
            let g = crate::defs::blocks::GATE_GLOW;
            for i in 0..6 {
                let ang = i as f32 / 6.0 * std::f32::consts::TAU + t * 0.1;
                hud.hex(cx + r * ang.cos(), cy + r * ang.sin(), (5.0 + 10.0 * (1.0 - f)) * hud.scale, [g[0], g[1], g[2], a]);
            }
        }
        hud.hex(cx, cy, (30.0 + 8.0 * (t * 1.3).sin()) * hud.scale * fade, [1.0, 0.98, 0.9, fade]);
    }

    /// Read who has seen the ending from the surface's kept sections.
    pub(in crate::game) fn load_ending(&mut self) {
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| decode(b));
        self.seen_ending = match saved {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                eprintln!("Skipped damaged ending: {e}");
                HashSet::new()
            }
            None => HashSet::new(),
        };
    }
}
