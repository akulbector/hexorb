//! The journey through a lit well. The player steps into the light and
//! sinks for `DOWN` seconds while rings close in over the screen. Meanwhile
//! the far realm loads the land round the arrival (`player_dirs` asks for
//! it), and the journey holds in the dark until that land is there. Then
//! the player arrives standing in the partner well, which is built if it
//! is new or was damaged, and the rings open again over `OUT` seconds once
//! the land round them is drawn. In a LAN game the host decides a guest's
//! journey (lan/wells_net.rs); the guest holds in the dark until the host
//! says where it arrived.

use super::*;
use crate::defs::realms::RealmId;
use crate::net::Msg;
use wells::Spot;

/// Seconds of sinking before the player can arrive.
const DOWN: f32 = 1.1;
/// Seconds of the rings opening after arrival.
const OUT: f32 = 1.1;
/// Longest wait after arrival for the land round the player to be drawn.
const DRAW_WAIT: f32 = 3.0;
/// Longest wait in the dark for the host to move a guest; after it the
/// guest stays where it was.
const GUEST_WAIT: f32 = 15.0;

pub(super) struct Travel {
    /// seconds of sinking, up to `DOWN`
    pub t: f32,
    pub from: Spot,
    pub to: RealmId,
    /// direction of the arrival in both realms: the partner well's, or the
    /// well left
    pub dir: Vec3,
    pub partner: Option<Spot>,
    /// seconds of the way out, once arrived
    pub out: Option<f32>,
    /// seconds spent waiting for the arrival to be drawn
    pub wait: f32,
    /// simulated seconds since stepping in, and of them the seconds held
    /// in the dark for the far land to load
    pub elapsed: f32,
    pub held: f32,
}

impl Travel {
    /// How dark the screen is, 0 to 1.
    pub fn dark(&self) -> f32 {
        match self.out {
            None => (self.t / DOWN).clamp(0.0, 1.0),
            Some(o) => 1.0 - (o / OUT).clamp(0.0, 1.0),
        }
    }
}

impl Game {
    /// Each step: a player who steps into well light sets off, unless they
    /// arrived in it and have not stepped out since.
    pub(super) fn check_well(&mut self) {
        if self.travel.is_some() || !self.here() {
            return;
        }
        // a joining guest does not know what it stands in until the host
        // has answered about its regions
        if let Role::Guest(g) = &self.role
            && g.in_world_at.is_none()
        {
            return;
        }
        let b = &self.player.body;
        let t = b.tile;
        let k0 = b.y.floor() as i32;
        let k = if gates::leads_away(self.realm.world.get(t, k0)) {
            k0
        } else if b.y - k0 as f32 >= 0.45 && gates::leads_away(self.realm.world.get(t, k0 + 1)) {
            k0 + 1
        } else {
            self.well_lock = false;
            return;
        };
        if self.well_lock {
            return;
        }
        let from = (self.realm.id, t, k);
        if let Role::Guest(g) = &mut self.role {
            g.conn.send(&Msg::EnterWell { cell: self.realm.world.cell_index(t, k) });
        }
        let (to, dir, partner) = self.journey_from(from);
        self.audio.play(Sfx::WellDescend);
        self.player.flying = false;
        self.travel = Some(Travel { t: 0.0, from, to, dir, partner, out: None, wait: 0.0, elapsed: 0.0, held: 0.0 });
        self.smoke_note(|| format!("stepped into the well at {t}/{k}"));
    }

    /// Where a journey from the well at `from` goes: the realm, the
    /// direction of the arrival, and the partner well if it has one.
    pub(super) fn journey_from(&mut self, from: Spot) -> (RealmId, Vec3, Option<Spot>) {
        let partner = self.wells.get(from).and_then(|w| w.partner);
        let light = self.in_realm(from.0, |g| g.realm.world.get(from.1, from.2).def().leads).flatten();
        let to = partner.map(|p| p.0).or(light).unwrap_or(from.0.def().wells_to);
        self.ensure_realm(to);
        let here = self.in_realm(from.0, |g| g.realm.world.grid.center(from.1)).unwrap_or(Vec3::Y);
        let dir = partner.and_then(|p| self.in_realm(to, |g| g.realm.world.grid.center(p.1))).unwrap_or(here);
        (to, dir, partner)
    }

    /// Each step of a journey. The player cannot move or be hurt.
    pub(super) fn step_travel(&mut self, dt: f32) {
        let Some(tr) = &mut self.travel else { return };
        self.safe = self.safe.max(0.5);
        tr.elapsed += dt;
        match tr.out {
            None => {
                if tr.t >= DOWN {
                    tr.held += dt;
                }
                tr.t = (tr.t + dt).min(DOWN);
                if tr.t >= DOWN && !self.role.is_guest() {
                    self.arrive();
                } else if tr.held > GUEST_WAIT {
                    self.travel = None;
                    self.well_lock = true;
                }
            }
            Some(o) => {
                // the region the player stands in is on screen
                let drawn = self.region_meshed.get(Grid::region_of(self.player.body.tile)).copied().unwrap_or(true);
                if o == 0.0 && !drawn && tr.wait < DRAW_WAIT {
                    tr.wait += dt;
                } else {
                    tr.out = Some(o + dt);
                }
                if o + dt >= OUT {
                    let (secs, held, drawn) = (tr.elapsed, tr.held, tr.wait);
                    let realm = tr.to.def().name;
                    self.travel = None;
                    self.smoke_note(|| format!("arrived in {realm}: {secs:.2} s after stepping in, {held:.2} s of it waiting for the land to load and {drawn:.2} s for it to be drawn"));
                }
            }
        }
    }

    /// Where a journey to realm `to` arrives, as a direction and a layer,
    /// once the land round `dir` is loaded there: in or beside the partner
    /// well, clear of the players already in that realm. The well is
    /// built, or repaired, and paired with the one at `from`.
    pub(super) fn land(&mut self, from: Spot, to: RealmId, dir: Vec3, partner: Option<Spot>) -> Option<(Vec3, f32)> {
        let others = self.players_in(to);
        let found = self.in_realm(to, |g| {
            let w = &g.realm.world;
            let t = w.grid.locate(dir);
            if !(w.is_loaded(t) && w.grid.neighbors(t).into_iter().all(|n| w.is_loaded(n))) {
                return None;
            }
            let c = match partner {
                Some(p) => (p.1, p.2),
                None => wells::site_near(w, dir),
            };
            g.build_well(c);
            Some((c, wells::arrival_spot(&g.realm.world, c, &others)))
        });
        let (c, spot) = found.flatten()?;
        self.wells.link(from, (to, c.0, c.1));
        Some(spot)
    }

    /// The directions of the players standing in realm `id`: this one if
    /// it is there and, on a host, the guests there who are not on a
    /// journey.
    fn players_in(&self, id: RealmId) -> Vec<Vec3> {
        let mut out = Vec::new();
        if self.realm.id == id && self.here() {
            out.push(self.player.body.dir);
        }
        if let Role::Host(h) = &self.role {
            out.extend(h.guests_standing_in(id));
        }
        out
    }

    /// Arrive in the far realm if the land round the arrival is loaded.
    fn arrive(&mut self) {
        let Some(tr) = &self.travel else { return };
        let (to, dir, partner, from) = (tr.to, tr.dir, tr.partner, tr.from);
        let Some((at, y)) = self.land(from, to, dir, partner) else { return };
        self.bring_followers(from, mobs::owner_key(""), to, at, y);
        self.arrived(to, at, y);
    }

    /// The player stands in the arrival well in realm `to`; the rings open.
    pub(super) fn arrived(&mut self, to: RealmId, at: Vec3, y: f32) {
        self.enter_realm(to, at, y);
        self.player.flying = false;
        self.well_lock = true;
        self.audio.play(Sfx::WellBell);
        if let Some(tr) = &mut self.travel {
            tr.out = Some(0.0);
        }
    }

    /// Rings closing in over the screen on the way down and opening on the
    /// way out.
    pub(super) fn draw_travel(&self, hud: &mut Hud) {
        let Some(tr) = &self.travel else { return };
        let (w, h) = (hud.w, hud.h);
        let dark = tr.dark();
        let g = crate::defs::blocks::WELL_GLOW;
        hud.rect(0.0, 0.0, w, h, [0.01, 0.04, 0.035, dark * 0.94]);
        let (cx, cy) = (w * 0.5, h * 0.5);
        let reach = w.max(h) * 0.75;
        // rings fall inward on the way down and spread out on the way out
        let phase = match tr.out {
            None => -tr.t * 0.9,
            Some(o) => o * 0.9,
        };
        for j in 0..6 {
            let f = (j as f32 / 6.0 + phase).rem_euclid(1.0);
            let r = 8.0 + f * reach;
            let a = dark * (1.0 - f) * 0.9;
            let n = 72;
            for i in 0..n {
                let ang = i as f32 / n as f32 * std::f32::consts::TAU;
                let (x, y) = (cx + r * ang.cos(), cy + r * ang.sin());
                let s = 2.0 + 3.0 * (1.0 - f);
                hud.rect(x - s, y - s, x + s, y + s, [g[0], g[1], g[2], a]);
            }
        }
    }

    /// The nearest well, lit or ruined, in the loaded land of this realm;
    /// in Cinderdeep the ember hearth until it is kindled.
    pub(super) fn nearest_well(&self) -> Option<Vec3> {
        if let Some(h) = self.hearth_goal() {
            return Some(h);
        }
        let w = &self.realm.world;
        let me = self.player.body.dir;
        let lit = self.wells.list.iter().filter(|x| x.at.0 == self.realm.id).map(|x| x.at.1);
        let ruins = w.loaded_regions().flat_map(|r| w.region(r).into_iter().flat_map(|reg| reg.ruins.iter().map(|c| c.0)));
        lit.chain(ruins).map(|t| w.grid.center(t)).min_by(|a, b| w.spec().blocks_between(*a, me).total_cmp(&w.spec().blocks_between(*b, me)))
    }

    /// With a wayglass held: a mark on a strip at the top of the screen,
    /// left or right of centre as the nearest well lies, plus small coloured
    /// marks for nearby dyed marker posts (no text).
    pub(super) fn draw_wayglass(&self, hud: &mut Hud) {
        if self.held() != craft::WAYGLASS || self.travel.is_some() {
            return;
        }
        let s = hud.scale;
        let (cx, top) = (hud.w * 0.5, wayglass_top(hud.w, s));
        let half = 120.0 * s;
        hud.rect(cx - half, top + 5.0 * s, cx + half, top + 7.0 * s, [0.0, 0.0, 0.0, 0.45]);
        let up = self.player.up();
        let fwd = self.player.heading;
        let project_x = |to: Vec3| {
            let flat = (to - up * to.dot(up)).normalize_or_zero();
            let angle = fwd.cross(flat).dot(up).atan2(fwd.dot(flat));
            cx - (angle / std::f32::consts::PI).clamp(-1.0, 1.0) * half
        };
        if let Some(to) = self.nearest_well() {
            let x = project_x(to);
            let d = self.realm.world.spec().blocks_between(to, up);
            let g = crate::defs::blocks::WELL_GLOW;
            let a = if d < 6.0 { 1.0 } else { 0.85 };
            hud.hex(x, top + 6.0 * s, 7.0 * s, [g[0], g[1], g[2], a]);
        }
        // Warm golden marks for every discovered Hexfolk court on the surface.
        let spec = self.realm.world.spec();
        if self.realm.id == crate::defs::realms::RealmId::SURFACE {
            for &t in &self.known_courts {
                if !self.realm.world.grid.is_tile(t) {
                    continue;
                }
                let to = self.realm.world.grid.center(t);
                let d = spec.blocks_between(to, up);
                let x = project_x(to);
                let r = (6.5 - (d / 400.0).min(1.0) * 2.0) * s;
                hud.hex(x, top + 6.0 * s, r + 1.4 * s, [0.06, 0.04, 0.02, 0.90]);
                hud.hex(x, top + 6.0 * s, r, [1.0, 0.80, 0.22, 0.95]);
                hud.hex(x, top + 6.0 * s, r * 0.42, [1.0, 0.96, 0.82, 0.95]);
            }
        }
        // Small coloured marks for every placed marker post within 250 blocks.
        const MARKER_RANGE: f32 = 250.0;
        for (&(t, _), &color) in &self.realm.world.markers {
            let to = self.realm.world.grid.center(t);
            let d = spec.blocks_between(to, up);
            if d > MARKER_RANGE {
                continue;
            }
            let x = project_x(to);
            let c = crate::defs::blocks::MARKER_COLORS[(color as usize) % crate::defs::blocks::MARKER_COLORS.len()];
            let r = (6.0 - d / MARKER_RANGE * 2.0).clamp(4.0, 6.0) * s;
            hud.hex(x, top + 6.0 * s, r + 1.2 * s, [0.04, 0.05, 0.08, 0.85]);
            hud.hex(x, top + 6.0 * s, r, [c[0], c[1], c[2], 0.95]);
        }
    }
}

pub(super) fn wayglass_top(width: f32, scale: f32) -> f32 {
    // Allow room for the air row as well as food and health.
    if width * 0.5 - 128. * scale < 530. * scale { 39. * scale } else { 14. * scale }
}

#[test]
fn narrow_wayglass_clears_the_vitals() {
    for (w, h) in [(706., 720.), (800., 600.)] {
        let s = text::ui_scale(w, h);
        assert!(wayglass_top(w, s) - 2. * s > 27. * s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::blocks::{WELLSTONE, WELL_LIGHT};

    fn game() -> Game {
        Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true })
    }

    /// Run steps of the journey, streaming the realms as frames would and
    /// giving the region workers time to run.
    fn travel(g: &mut Game, steps: usize) {
        for _ in 0..steps {
            std::thread::sleep(Duration::from_millis(2));
            g.stream_step();
            g.check_well();
            g.step_travel(STEP);
            if g.travel.is_none() {
                break;
            }
        }
    }

    #[test]
    fn a_lit_well_takes_the_player_to_a_paired_well_and_back() {
        let mut g = game();
        let t = g.player.body.tile;
        for n in g.realm.world.grid.neighbors(t).into_iter().collect::<Vec<_>>() {
            g.realm.world.set_edit(n, 51, WELLSTONE);
        }
        g.realm.world.set_edit(t, 51, WELL_LIGHT);
        g.wells.record((RealmId::SURFACE, t, 51));
        g.player.body.y = 51.0;
        let hp = g.player.health;
        travel(&mut g, 900);
        assert_eq!(g.realm.id, RealmId::CORE);
        assert!(g.travel.is_none(), "the journey ends");
        let b = &g.player.body;
        let (c, k) = (b.tile, b.y.floor() as i32);
        assert_eq!(g.realm.world.get(c, k), WELL_LIGHT, "arrived in the partner well");
        assert!(g.realm.world.get(c, k - 1).is_solid(), "standing on ground");
        assert_eq!(wells::missing_stones(&g.realm.world, c, k), Some(0));
        let partner = g.wells.get((RealmId::SURFACE, t, 51)).and_then(|w| w.partner);
        assert_eq!(partner, Some((RealmId::CORE, c, k)));
        assert_eq!(g.player.health, hp);
        travel(&mut g, 30);
        assert_eq!(g.realm.id, RealmId::CORE, "standing in the light one arrived in does not send the player back");
        // step out and back in
        g.player.body.y = 60.0;
        g.check_well();
        g.player.body.y = k as f32;
        travel(&mut g, 900);
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert_eq!((g.player.body.tile, g.player.body.y.floor() as i32), (t, 51), "back in the first well");
    }

    #[test]
    fn companions_go_through_a_well_with_their_owner_and_back() {
        let mut g = game();
        let t = g.player.body.tile;
        for n in g.realm.world.grid.neighbors(t).into_iter().collect::<Vec<_>>() {
            g.realm.world.set_edit(n, 51, WELLSTONE);
        }
        g.realm.world.set_edit(t, 51, WELL_LIGHT);
        g.wells.record((RealmId::SURFACE, t, 51));
        g.player.body.y = 51.0;
        let me = mobs::owner_key("");
        let near = g.realm.world.grid.center(g.realm.world.grid.neighbors(t)[0]);
        let add = |g: &mut Game, kind, bond| {
            let i = g.realm.mobs.spawn(&g.realm.world, kind, near, 52.01);
            g.realm.mobs.list[i].state.bond = bond;
        };
        add(&mut g, mobs::Kind::Dog, mobs::Bond { owner: Some(me), ..Default::default() });
        add(&mut g, mobs::Kind::Cat, mobs::Bond { owner: Some(me), sitting: true, ..Default::default() });
        add(&mut g, mobs::Kind::Dog, mobs::Bond { owner: Some(mobs::owner_key("Ana")), ..Default::default() });
        add(&mut g, mobs::Kind::Cow, mobs::Bond { lead: mobs::Lead::Held(me), ..Default::default() });
        add(&mut g, mobs::Kind::Horse, mobs::Bond { owner: Some(me), pack: true, ..Default::default() });
        let bag = |g: &Game| crate::net::StoreKey::Creature(g.realm.mobs.list.iter().find(|m| m.state.bond.pack).unwrap().id);
        let food = craft::Stack::new(craft::LOAF, 2);
        g.realm.storage.ensure(bag(&g), 9).slots[3] = food;
        let kinds = |g: &Game| g.realm.mobs.list.iter().filter(|m| m.state.bond.keeps()).map(|m| m.state.kind).collect::<Vec<_>>();
        travel(&mut g, 900);
        assert_eq!(g.realm.id, RealmId::CORE);
        assert_eq!(kinds(&g), [mobs::Kind::Dog, mobs::Kind::Cow, mobs::Kind::Horse]);
        assert_eq!(g.realm.storage.slots_at(bag(&g), 9)[3], food);
        assert!(g.realm.mobs.list.iter().all(|m| g.realm.world.spec().blocks_between(m.body.dir, g.player.body.dir) < 2.));
        let k = g.player.body.y.floor() as i32;
        g.player.body.y = 60.0;
        g.check_well();
        g.player.body.y = k as f32;
        travel(&mut g, 900);
        assert_eq!(g.realm.id, RealmId::SURFACE);
        assert_eq!(kinds(&g), [mobs::Kind::Cat, mobs::Kind::Dog, mobs::Kind::Dog, mobs::Kind::Cow, mobs::Kind::Horse], "all are home again");
        assert_eq!(g.realm.storage.slots_at(bag(&g), 9)[3], food);
    }

    #[test]
    fn waking_in_a_well_on_the_spawn_point_does_not_start_a_journey() {
        let mut g = game();
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 51, WELL_LIGHT);
        g.wells.record((RealmId::SURFACE, t, 51));
        g.respawn();
        g.player.body.y = 51.0;
        g.check_well();
        assert!(g.travel.is_none(), "the player wakes at home and stays there");
        // step out and back in
        g.player.body.y = 60.0;
        g.check_well();
        g.player.body.y = 51.0;
        g.check_well();
        assert!(g.travel.is_some(), "the well still works after stepping out");
    }

    #[test]
    fn arrival_waits_in_the_dark_until_the_far_land_is_loaded() {
        let mut g = game();
        let t = g.player.body.tile;
        g.realm.world.set_edit(t, 51, WELL_LIGHT);
        g.player.body.y = 51.0;
        g.check_well();
        for _ in 0..120 {
            g.step_travel(STEP);
        }
        assert_eq!(g.realm.id, RealmId::SURFACE, "nothing of the core is loaded without streaming");
        assert_eq!(g.travel.as_ref().map(Travel::dark), Some(1.0));
        travel(&mut g, 900);
        assert_eq!(g.realm.id, RealmId::CORE);
    }

    #[test]
    fn the_wayglass_points_at_the_nearest_well_of_this_realm() {
        let mut g = game();
        let me = g.player.body.tile;
        let near = g.realm.world.grid.neighbors(me).into_iter().next().unwrap();
        let far = g.realm.world.grid.locate(-g.player.up());
        g.wells.record((RealmId::SURFACE, far, 51));
        g.wells.record((RealmId::CORE, me, 51));
        let to = g.nearest_well().unwrap();
        assert!(to.dot(g.realm.world.grid.center(far)) > 0.999, "the only well of this realm");
        g.wells.record((RealmId::SURFACE, near, 51));
        let to = g.nearest_well().unwrap();
        assert!(to.dot(g.realm.world.grid.center(near)) > 0.999999, "the nearer of two");
    }

    #[test]
    fn marker_posts_dye_track_and_draw_coloured_wayglass_marks_without_text() {
        let mut g = game();
        let t = g.realm.world.grid.neighbors(g.player.body.tile)[0];
        g.player.body.y = 51.01;
        assert!(g.realm.world.can_place(t, 51, world::Voxel::new(world::MARKER, 0)));
        g.realm.world.set_edit(t, 51, world::MARKER);
        assert_eq!(g.realm.world.markers.get(&(t, 51)), Some(&0));
        // Dye it Rose (colour 3) using Rose dye.
        g.inv.add(craft::ROSE_DYE, 2);
        let dye_slot = g.inv.find_in_hotbar(craft::ROSE_DYE).unwrap();
        assert!(farm::use_cell(&mut g.realm.world, &mut g.inv, dye_slot, &g.player.body, (t, 51)));
        assert_eq!(g.realm.world.markers.get(&(t, 51)), Some(&3));
        assert_eq!(g.inv.count(craft::ROSE_DYE), 1);
        // Holding wayglass draws the coloured mark with zero text labels.
        g.inv.add(craft::WAYGLASS, 1);
        g.hotbar = g.inv.find_in_hotbar(craft::WAYGLASS).unwrap();
        let mut hud = Hud::from_buf(Vec::new(), 1280.0, 720.0);
        hud.labels = Some(Vec::new());
        g.draw_wayglass(&mut hud);
        assert!(hud.labels.as_ref().unwrap().is_empty(), "marker wayglass must draw no text");
        assert!(hud.v.len() > 12, "marker post must add a coloured mark on the wayglass");
        // Breaking the floor removes the marker post and clears it from the map.
        g.realm.world.set_edit(t, 50, AIR);
        assert_eq!(g.realm.world.get(t, 51), AIR);
        assert!(g.realm.world.markers.is_empty());
    }
}
