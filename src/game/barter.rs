//! The traveller sets a quantity. Only the host can exchange the stacks,
//! using the current court stock and the named resident's actual job.
use super::*;
use crate::defs::creatures::JOBS;
use court::{Court, Courts};
use craft::*;

/// Seconds the resident looks pleased and the goods glow after a trade.
pub(super) const DEAL_FLASH: f32 = 1.2;
/// Seconds a guest waits for the host to hand over the goods of a trade.
const DEAL_WAIT: f32 = 3.0;

/// How the resident looks at the offer on the table.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mood {
    /// the offer is enough, or a trade just went through
    Pleased,
    /// the offer is below the price
    Waiting,
    /// no trade can happen: nothing left to sell, or the player does not
    /// hold what they offer
    Refusing,
}

/// The resident's mood at an offer of `give` when the player holds `have`
/// of what is asked for and `flash` seconds of a past trade remain.
pub(super) fn mood(q: &Quote, give: u8, have: u32, flash: f32) -> Mood {
    if flash > 0.0 {
        Mood::Pleased
    } else if q.left == 0 || have < u32::from(give) {
        Mood::Refusing
    } else if q.fair(give) {
        Mood::Pleased
    } else {
        Mood::Waiting
    }
}

#[derive(Clone, Copy)]
pub(super) struct Deal {
    pub id: u32,
    pub row: u8,
    pub give: u8,
}
#[derive(Debug, PartialEq)]
pub(super) struct Quote {
    pub want: Item,
    pub need: u8,
    pub offer: Item,
    pub left: u8,
    /// how many of `offer` one trade gives
    pub count: u8,
}
impl Quote {
    pub fn fair(&self, n: u8) -> bool {
        self.left > 0 && n >= self.need && n <= 32
    }
}

/// The work material a resident of `kind` with entity id `id` takes and
/// what it gives for it.
fn wares(kind: Kind, id: u32) -> Option<(Item, Item)> {
    if kind == Kind::FlaskSteeper {
        return Some(STEEPED[id as usize % STEEPED.len()]);
    }
    GOODS.get(JOBS.iter().position(|&k| k == kind)?).copied()
}

impl Court {
    pub fn score(&self, name: &str) -> i8 {
        self.standing.get(name).copied().unwrap_or(0)
    }
    pub fn reward(&mut self, name: &str, delta: i8) {
        let score = (self.score(name) + delta).clamp(-12, 12);
        self.standing.insert(name.to_owned(), score);
    }

    /// The house of resident `id`, which keeps its stock. A grown child
    /// shares the first house.
    fn house(&self, id: u32) -> Option<usize> {
        self.people.iter().position(|&p| p != 0 && p == id).map(|slot| slot % 6)
    }

    /// The price of deal `d` with this court's resident of `kind`.
    pub fn quote(&self, d: Deal, kind: Kind, name: &str) -> Option<Quote> {
        let house = self.house(d.id)?;
        let (material, offer) = wares(kind, d.id)?;
        // once the lens is built, the lens makers cast bells for wells
        if d.row == 3 && self.lenses >= 3 {
            return Some(Quote { want: CORESTONE, need: 2, offer: DELVING_BELL, left: 1, count: 1 });
        }
        if d.row == 3 {
            return Some(Quote {
                want: GLIMMER,
                need: 2,
                offer: LANTERN,
                left: 3 - self.lenses,
                count: 1,
            });
        }
        let left = self.stock[house];
        let (want, base) = match d.row {
            0 => (material, 4),
            1 => (self.biome.def().fish, 3),
            2 => (LOAF, if self.food < 5 { 2 } else { 4 }),
            _ => return None,
        };
        let rep = self.score(name);
        let cost = base + (4 - left) + u8::from(rep < 0);
        let discount = u8::from(rep >= 5) + if self.favor_timer > 0.0 { 2 } else { 0 };
        let left = if rep <= -6 { 0 } else { left };
        Some(Quote {
            want,
            need: cost.saturating_sub(discount).max(1),
            offer,
            left,
            count: 1,
        })
    }

    fn exchange(&mut self, inv: &mut Inventory, d: Deal, kind: Kind, name: &str) -> bool {
        let Some(q) = self.quote(d, kind, name) else {
            return false;
        };
        if !q.fair(d.give) {
            return false;
        }
        let mut next = inv.clone();
        if !next.remove(q.want, d.give.into()) || next.add(q.offer, q.count.into()) != 0 {
            return false;
        }
        if q.offer == DELVING_BELL {
            self.reward(name, 2);
            *inv = next;
            return true;
        }
        if d.row == 3 {
            self.lenses += 1;
            self.reward(name, 3);
            *inv = next;
            return true;
        }
        let Some(house) = self.house(d.id) else {
            return false;
        };
        self.reward(
            name,
            if self.food < 5 && q.want.def().nutrition > 0 {
                3
            } else {
                1
            },
        );
        self.stock[house] -= 1;
        if q.want.def().nutrition > 0 {
            self.food = self.food.saturating_add(d.give)
        }
        *inv = next;
        true
    }
}

impl Courts {
    pub fn merchant(&self, id: u32) -> Option<u32> {
        self.records
            .iter()
            .find_map(|(&t, c)| (id != 0 && c.people.contains(&id)).then_some(t))
    }

}

/// Whether creatures of `kind` barter: Hexfolk residents and the wayfarer.
pub(super) fn sells(kind: Kind) -> bool {
    JOBS.contains(&kind) || kind == Kind::Wayfarer
}

impl realm::Realm {
    // A summoned seller has no village to restock it or build a lens.
    // Offer the job's goods at the starting price for creative practice.
    pub(super) fn practice_stall(&self, id: u32) -> Option<Court> {
        let actor = &self.mobs.list[self.mobs.index_of(id)?];
        let mut people = [0; 7];
        people[0] = id;
        Some(Court {
            people, biome: self.world.biome(actor.body.tile), lenses: 3, stock: [4; 6],
            standing: HashMap::new(), restock: 0., food: 3, growth: 0., alarm_timer: 0., favor_timer: 0.,
            rest_until: 0.,
        })
    }

    /// The wayfarer's stall when `id` is the wayfarer visiting now, or a
    /// practice stall for one called up in creative.
    pub(super) fn wayfarer_stall(&self, creative: bool, id: u32) -> Option<pedlar::Visit> {
        let actor = &self.mobs.list[self.mobs.index_of(id)?];
        if actor.state.kind != Kind::Wayfarer {
            None
        } else if self.pedlar.visitor == id {
            Some(pedlar::Visit { wares: self.pedlar.wares.clone(), visitor: id, ..Default::default() })
        } else {
            creative.then(|| pedlar::Visit::practice(self.world.seed, id, self.world.biome(actor.body.tile)))
        }
    }

    pub fn trade(
        &mut self,
        creative: bool,
        p: &player::Body,
        inv: &mut Inventory,
        d: Deal,
        name: &str,
    ) -> bool {
        let Some(i) = self.mobs.index_of(d.id) else {
            return false;
        };
        let actor = &self.mobs.list[i];
        if !sells(actor.state.kind)
            || actor.state.herd.young > 0.
            || actor.asleep()
            || actor.state.health <= 0.
            || self.world.spec().blocks_between(actor.body.dir, p.dir) > 5.
            || (actor.body.y - p.y).abs() > 3.
        {
            return false;
        }
        let kind = actor.state.kind;
        if kind == Kind::Wayfarer {
            if self.pedlar.visitor == d.id && self.pedlar.exchange(inv, d) {
                self.motes.give(p.world_at(self.world.spec(),0.7),experience::Source::Trade);
                return true;
            }
            return creative && self.wayfarer_stall(true, d.id).is_some_and(|mut v| v.exchange(inv, d));
        }
        let Some(t) = self.courts.merchant(d.id) else {
            return creative && self.practice_stall(d.id).is_some_and(|mut c| c.exchange(inv, d, kind, name));
        };
        let Some(c) = self.courts.records.get_mut(&t) else {
            return false;
        };
        let lenses = c.lenses;
        if !c.exchange(inv, d, kind, name) {
            return false;
        }
        self.motes.give(p.world_at(self.world.spec(),0.7),experience::Source::Trade);
        if lenses < 3 && c.lenses == 3 {
            raise_lens(&mut self.world, t);
        }
        true
    }
}

impl Game {
    pub(super) fn open_deal(&mut self) -> bool {
        let Some(m) = self.target_mob.and_then(|i| self.realm.mobs.list.get(i)) else {
            return false;
        };
        if !sells(m.state.kind) || m.state.herd.young > 0. || m.asleep() {
            return false;
        }
        let id = m.id;
        if !self.creative && self.realm.courts.merchant(id).is_none() && self.realm.pedlar.visitor != id {
            return false;
        }
        self.ungrab = true;
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.inv_ui.palette.open = false;
        self.inv_ui.deal = Some(Deal {
            id,
            row: 0,
            give: 1,
        });
        true
    }

    /// The quote of deal `d` at its court or the wayfarer's stall, or at a
    /// practice stall in creative.
    pub(super) fn deal_quote(&self, d: Deal) -> Option<Quote> {
        let courts = &self.realm.courts;
        let kind = self.realm.mobs.list[self.realm.mobs.index_of(d.id)?].state.kind;
        if kind == Kind::Wayfarer {
            return self.realm.wayfarer_stall(self.creative, d.id)?.quote(d);
        }
        match courts.merchant(d.id).and_then(|t| courts.records.get(&t)) {
            Some(c) => c.quote(d, kind, ""),
            None if self.creative => self.realm.practice_stall(d.id)?.quote(d, kind, ""),
            None => None,
        }
    }

    /// Watch for the goods of deal `d` to arrive in the inventory.
    fn watch_deal(&mut self, d: Deal) {
        if let Some(q) = self.deal_quote(d) {
            self.inv_ui.deal_watch = Some((q.offer, self.inv.count(q.offer), DEAL_WAIT));
        }
    }

    /// Each step: when the goods of a trade arrive (at once in single
    /// player, or when the host's inventory reaches a guest), the trade
    /// looks done for a moment.
    pub(super) fn step_deal(&mut self, dt: f32) {
        let ui = &mut self.inv_ui;
        ui.deal_flash = (ui.deal_flash - dt).max(0.0);
        let Some((item, before, left)) = ui.deal_watch else { return };
        if self.inv.count(item) > before {
            ui.deal_watch = None;
            ui.deal_flash = DEAL_FLASH;
        } else {
            ui.deal_watch = (left > dt).then_some((item, before, left - dt));
        }
    }

    pub(super) fn barter_click(&mut self, x: f32, y: f32, right: bool) {
        let Some(mut d) = self.inv_ui.deal else {
            return;
        };
        let x = x - self.screen.0 / 2.;
        let y = y - self.screen.1 / 2.;
        if (y + 100.).abs() < 38. && x.abs() < 200. {
            d.row = ((x + 200.) / 100.) as u8;
            d.give = 1;
            self.inv_ui.deal_flash = 0.0;
        } else if (y - 30.).abs() < 55. {
            if (x + 130.).abs() < 55. {
                d.give = if right {
                    d.give.saturating_sub(1).max(1)
                } else {
                    (d.give + 1).min(32)
                };
            } else if (x - 130.).abs() < 55. && !right {
                self.watch_deal(d);
                if self.role.is_guest() {
                    self.send_inv_action(crate::net::InvAction::Barter { id: d.id, row: d.row, give: d.give });
                    d.give = 1;
                } else if self.realm.trade(self.creative, &self.player.body, &mut self.inv, d, "") {
                    d.give = 1;
                    self.earn_goal(crate::defs::goals::COURT_TRADE);
                    self.audio.play(Sfx::Place);
                }
            }
        }
        self.inv_ui.deal = Some(d);
    }
}

/// The centre tile of a Hexfolk court site in the region of tile `t`
/// within `reach` blocks of it.
pub(super) fn court_site_near(w: &World, t: u32, reach: f32) -> Option<u32> {
    let dir = w.grid.center(t);
    w.region(Grid::region_of(t))?
        .sites
        .iter()
        .map(|s| s.tile(&w.grid.lat, (0, 0)))
        .find(|&id| w.spec().blocks_between(dir, w.grid.center(id)) < reach)
}

impl Courts {
    fn near(&mut self, w: &World, t: u32) -> Option<&mut Court> {
        let site = court_site_near(w, t, 11.)?;
        self.records.get_mut(&site)
    }

    pub fn broken(&mut self, w: &World, (t, k): (u32, i32), b: world::Block, name: &str) {
        if w.edits.contains_key(&w.cell_index(t, k)) || (k - w.height(t) as i32).abs() > 12 {
            return;
        }
        if let Some(c) = self.near(w, t) {
            if b == world::CACHE {
                c.food = c.food.saturating_sub(2);
                c.reward(name, -5);
            } else if matches!(
                b,
                world::BED
                    | world::SHUTTER
                    | world::LAMP
                    | world::PLANKS
                    | world::TIDE_TILE
                    | world::SUN_TILE
                    | world::BRICK
                    | world::WINDOW
                    | world::FURNACE
                    | world::LOOM
                    | world::PRESS
                    | world::LENS
                    | world::DYE
                    | world::RACK
                    | world::STEEPER
            ) {
                c.reward(name, -2);
            }
        }
    }
}
impl Game {
    pub(super) fn note_hit(&mut self, i: usize, player: u16) {
        let name = match (&self.role, player) {
            (_, 0) => String::new(),
            (Role::Host(h), id) => {
                let Some(c) = h.clients.iter().find(|c| c.id == id) else {
                    return;
                };
                c.name.to_lowercase()
            }
            _ => return,
        };
        self.realm.mobs.mark_foe(mobs::owner_key(&name), self.realm.mobs.list[i].id);
        let m = &self.realm.mobs.list[i];
        let kind = m.state.kind;
        let dead = m.state.health <= 0.;
        if dead { self.stats.add(&name,4,1); }
        if let Some(t) = self.realm.courts.merchant(m.id)
            && let Some(c) = self.realm.courts.records.get_mut(&t)
        {
            c.reward(&name, -6);
        } else if kind == Kind::RaidCaptain && dead {
            self.note_captain_killed(player, m.id);
            self.earn_goal_for(player, crate::defs::goals::CAPTAIN_DOWN);
            self.earn_goal_for(player, crate::defs::goals::FIRST_HUNT);
        } else if kind.hostile() && dead {
            if m.body.dir.dot(self.sun_dir()) < 0.
                && let Some(c) = self.realm.courts.near(&self.realm.world, m.body.tile)
            {
                c.reward(&name, 3);
            }
            self.earn_goal_for(player, crate::defs::goals::FIRST_HUNT);
        }
    }
}

pub(super) fn raise_lens(w: &mut World, t: u32) {
    let Some(h) = w.region(Grid::region_of(t)).and_then(|r| {
        r.sites
            .iter()
            .find(|s| s.tile(&w.grid.lat, (0, 0)) == t)
            .map(|s| s.floor)
    }) else {
        return;
    };
    for k in 4..=8 {
        if w.get(t, h + k) == AIR {
            w.set_edit(
                t,
                h + k,
                if k % 2 == 0 {
                    world::LAMP
                } else {
                    world::PRISM_CRYSTAL
                },
            );
        }
    }
    for n in w.grid.neighbors(t) {
        if w.get(n, h + 7) == AIR {
            w.set_edit(n, h + 7, world::LAMP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with a cord spinner of a court two tiles from the player,
    /// and the spinner's index.
    fn court_game() -> (Game, usize) {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let mut g = Game::new(world, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.body.dir, 51.0);
        let p = g.player.body.tile;
        let w = &g.realm.world;
        let between = w.grid.neighbors(p)[0];
        let away = |t: u32| w.grid.center(t).dot(w.grid.center(p));
        let far = w.grid.neighbors(between).into_iter().min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap();
        let dir = w.grid.center(far);
        let i = g.realm.mobs.spawn(&g.realm.world, crate::mobs::Kind::CordSpinner, dir, 51.0);
        let id = g.realm.mobs.list[i].id;
        g.realm.courts.records.insert(p, Court {
            people: [id, 100, 101, 102, 103, 104, 0],
            food: 3,
            lenses: 0,
            stock: [4; 6],
            restock: 0.,
            growth: 0.,
            standing: Default::default(),
            biome: world::biomes::MEADOW,
            alarm_timer: 0.,
            favor_timer: 0.,
            rest_until: 0.,
        });
        (g, i)
    }

    #[test]
    fn barter_needs_an_awake_resident_in_plain_sight() {
        let (mut g, i) = court_game();
        let p = g.player.body.tile;
        let w = &g.realm.world;
        let between = w.grid.neighbors(p)[0];
        let chest = g.realm.mobs.list[i].body.world_at(g.realm.world.spec(), 0.9);
        g.look_at(chest);
        let try_deal = |g: &mut Game| {
            g.inv_ui.deal = None;
            g.update_targets();
            g.open_deal()
        };
        assert!(try_deal(&mut g), "an awake resident in reach trades");
        g.realm.mobs.list[i].state.charge = 1.0;
        assert!(!try_deal(&mut g), "a sleeping resident does not");
        g.realm.mobs.list[i].state.charge = 0.0;
        for k in 51..=52 {
            g.realm.world.set_raw(between, k, world::WINDOW);
        }
        assert!(!try_deal(&mut g), "nor one seen through a window");
    }
    #[test]
    fn every_job_checks_the_offer_and_pays_from_finite_stock() {
        let mut c = Court {
            lenses: 0,
            standing: HashMap::new(),
            people: [1, 2, 3, 4, 5, 6, 0],
            food: 0,
            growth: 0.,
            restock: 0.,
            stock: [4; 6],
            biome: world::biomes::MEADOW,
            alarm_timer: 0.,
            favor_timer: 0.,
            rest_until: 0.,
        };
        let mut supplies = Inventory::new();
        supplies.add(GLIMMER, 8);
        let lens = Deal {
            id: 1,
            row: 3,
            give: 2,
        };
        for _ in 0..3 {
            assert!(c.exchange(&mut supplies, lens, JOBS[0], ""));
        }
        assert!(!c.exchange(&mut supplies, lens, JOBS[0], ""));
        assert_eq!(c.lenses, 3);
        assert_eq!(c.quote(lens, JOBS[0], "").unwrap().offer, DELVING_BELL, "a built lens turns the deal to bells");
        supplies.add(CORESTONE, 4);
        for _ in 0..2 {
            assert!(c.exchange(&mut supplies, lens, JOBS[0], ""));
        }
        assert_eq!((supplies.count(DELVING_BELL), supplies.count(CORESTONE), c.lenses), (2, 0, 3));
        for id in 1..=6 {
            let kind = JOBS[id as usize - 1];
            c.standing.clear();
            c.reward("visitor", -6);
            let sample = Deal {
                id,
                row: 0,
                give: 4,
            };
            assert!(!c.quote(sample, kind, "visitor").unwrap().fair(4));
            assert!(c.quote(sample, kind, "").unwrap().fair(4));
            c.reward("friend", 6);
            assert!(c.quote(sample, kind, "friend").unwrap().fair(3));
            let mut inv = Inventory::new();
            let mut d = Deal {
                id,
                row: 0,
                give: 1,
            };
            let q = c.quote(d, kind, "").unwrap();
            inv.add(q.want, 12);
            assert!(!c.exchange(&mut inv, d, kind, ""));
            assert_eq!(inv.count(q.want), 12);
            d.give = q.need;
            assert!(c.exchange(&mut inv, d, kind, ""));
            assert_eq!(inv.count(q.offer), 1);
            assert!(c.quote(d, kind, "").unwrap().need > q.need);
            d.row = 2;
            c.food = 0;
            let hungry = c.quote(d, kind, "").unwrap();
            c.food = 9;
            assert!(c.quote(d, kind, "").unwrap().need > hungry.need);
        }
    }

    #[test]
    fn a_flask_steeper_sells_a_plain_tonic_for_its_ingredient_fish_or_bread() {
        let mut c = Court {
            lenses: 0,
            standing: HashMap::new(),
            people: [1, 2, 3, 4, 5, 6, 0],
            food: 3,
            growth: 0.,
            restock: 0.,
            stock: [4; 6],
            biome: world::biomes::MEADOW,
            alarm_timer: 0.,
            favor_timer: 0.,
            rest_until: 0.,
        };
        let mut sold = Vec::new();
        for id in 20..23 {
            c.people[4] = id;
            c.stock = [4; 6];
            c.standing.clear();
            let (ingredient, tonic) = STEEPED[id as usize % STEEPED.len()];
            let d = Deal { id, row: 0, give: 4 };
            let q = c.quote(d, Kind::FlaskSteeper, "").unwrap();
            assert_eq!((q.want, q.need, q.offer, q.left), (ingredient, 4, tonic, 4));
            let mut inv = Inventory::new();
            inv.add(ingredient, 4);
            assert!(!c.exchange(&mut inv, Deal { give: 3, ..d }, Kind::FlaskSteeper, ""), "three is below the price");
            assert!(c.exchange(&mut inv, d, Kind::FlaskSteeper, ""));
            assert_eq!((inv.count(ingredient), inv.count(tonic)), (0, 1));
            assert_eq!(c.stock[4], 3, "one dot fewer under the tonic");
            assert!(c.quote(d, Kind::FlaskSteeper, "").unwrap().need > q.need, "scarcity raises the price");
            for row in [1, 2] {
                assert_eq!(c.quote(Deal { row, ..d }, Kind::FlaskSteeper, "").unwrap().offer, tonic, "fish and bread buy it too");
            }
            sold.push(tonic.name());
        }
        sold.sort();
        assert_eq!(sold, ["Force tonic", "Renewal tonic", "Stride tonic"]);
        assert!(STEEPED.iter().all(|&(ingredient, tonic)| tonic.def().tonic.is_some_and(|t| t.rank == 0 && !t.thrown)
            && crate::defs::items::tonics::BREWS.iter().any(|b| b.ingredient == ingredient && b.base == WATER_FLASK)),
            "each steeper takes the Steeper ingredient of a plain tonic it sells");
    }

    #[test]
    fn a_trade_that_went_through_looks_done_then_waits_without_a_frown() {
        let (mut g, i) = court_game();
        let chest = g.realm.mobs.list[i].body.world_at(g.realm.world.spec(), 0.9);
        g.look_at(chest);
        g.update_targets();
        assert!(g.open_deal());
        let mut d = g.inv_ui.deal.unwrap();
        let q = g.deal_quote(d).unwrap();
        g.inv.add(q.want, 20);
        d.give = q.need;
        g.inv_ui.deal = Some(d);
        let (cx, cy) = (g.screen.0 / 2., g.screen.1 / 2.);
        g.barter_click(cx + 130., cy + 30., false);
        assert_eq!(g.inv.count(q.offer), 1, "the trade went through");
        assert_eq!(g.realm.motes.snapshots(false).count(),1);
        let d = g.inv_ui.deal.unwrap();
        assert_eq!(d.give, 1, "the offer pile starts again at one");
        g.step_deal(crate::game::STEP);
        let look = |g: &Game| mood(&g.deal_quote(d).unwrap(), d.give, g.inv.count(q.want), g.inv_ui.deal_flash);
        assert_eq!(look(&g), Mood::Pleased, "right after the trade the resident is pleased");
        for _ in 0..((DEAL_FLASH / crate::game::STEP) as usize + 2) {
            g.step_deal(crate::game::STEP);
        }
        assert_eq!(look(&g), Mood::Waiting, "then waits for the next offer, without a frown");
        let none = Quote { left: 0, ..g.deal_quote(d).unwrap() };
        assert_eq!(mood(&none, 1, 20, 0.0), Mood::Refusing, "nothing left to sell is a refusal");
        assert_eq!(mood(&none, 1, 20, 0.5), Mood::Pleased);
        assert_eq!(mood(&g.deal_quote(d).unwrap(), 4, 2, 0.0), Mood::Refusing, "offering more than the player holds");
    }
}
