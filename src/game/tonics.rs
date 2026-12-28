//! The steeper has a permanent cinder bed. Ingredients stay in the pack
//! until the heat cycle finishes so walking away cannot lose a flask.
use super::*;
use craft::tonics::Tonic;

const SECONDS: f32 = 2.5;
const RADIUS: f32 = 3.25;

#[derive(Default)]
pub(super) struct Steeping {
    batch: Option<(usize, f32)>,
}

impl Steeping {
    pub fn start(&mut self, id: usize, inv: &Inventory, w: &World, b: &player::Body) -> bool {
        let Some(recipe) = RECIPES.get(id) else { return false };
        if self.batch.is_some() || recipe.station != Some(world::STEEPER)
            || !inv.can_craft_with(recipe, |st| craft::has_station_near(w, b.tile, b.y, st)) {
            return false;
        }
        self.batch = Some((id, 0.));
        true
    }

    pub fn progress(&self) -> f32 {
        self.batch.map_or(0., |(_, elapsed)| elapsed / SECONDS)
    }

    fn step(&mut self, dt: f32, inv: &mut Inventory, w: &World, b: &player::Body, authority: bool) -> bool {
        let Some((id, elapsed)) = &mut self.batch else { return false };
        *elapsed += dt;
        if *elapsed < SECONDS { return false; }
        let recipe = &RECIPES[*id];
        self.batch = None;
        authority && inv.craft_with(recipe, |st| craft::has_station_near(w, b.tile, b.y, st)).is_ok()
    }
}

impl Game {
    pub(super) fn step_steepers(&mut self, dt: f32) {
        let w = &self.realm.world;
        if self.here() && self.needs.steep.step(dt, &mut self.inv, w, &self.player.body, !self.role.is_guest()) {
            self.audio.play(Sfx::Craft);
        }
        if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                if c.realm == self.realm.id && let Some(body) = &c.body
                    && c.needs.steep.step(dt, &mut c.inv, w, body, true) {
                    c.sync_inventory();
                }
            }
        }
    }

    pub(super) fn burst_tonic(&mut self, tonic: Tonic, at: Vec3) {
        let spec = self.realm.world.spec();
        let radius = RADIUS * at.length() * (spec.q - 1.);
        let near = |body: &player::Body| body.world_at(spec, body.height * 0.5).distance(at) <= radius;
        if self.here() && near(&self.player.body) {
            tonic.give(&mut self.needs.vitals.effects);
        }
        if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                if c.realm == self.realm.id && c.body.as_ref().is_some_and(near) {
                    tonic.give(&mut c.needs.vitals.effects);
                }
            }
        }
        for m in &mut self.realm.mobs.list {
            if near(&m.body) { tonic.give(&mut m.state.effects); }
        }
        let tint = crate::particles::item_color(tonic.item());
        let tile = self.realm.world.grid.locate(at.normalize());
        for _ in 0..3 {
            self.particles.emit(crate::particles::ParticleKind::ShardBurst, at, Some(tint), self.settings.particles, tile);
        }
    }

    pub(super) fn effect_symbol(hud: &mut Hud, x: f32, y: f32, size: f32, kind: crate::effects::Effect) {
        let mut pixels = [[None; 16]; 16];
        crate::defs::sprites::effects::badge(kind, &mut pixels, 2);
        super::hud::draw_pixels(hud, x, y, size, &pixels);
    }

    pub(super) fn draw_effects(&self, hud: &mut Hud) {
        let s = hud.scale;
        let mut x = 14. * s;
        for kind in crate::effects::ALL {
            let dose = self.needs.vitals.effects.dose(kind);
            if dose.power == 0 { continue; }
            let item = Tonic { kind, rank: if dose.long { 2 } else { dose.power - 1 }, thrown: false }.item();
            Self::effect_symbol(hud, x, 36.*s, 23.*s, kind);
            hud.rect(x, 60.*s, x + 23.*s, 63.*s, [0.06, 0.08, 0.11, 0.9]);
            hud.rect(x, 60.*s, x + 23.*s * dose.left / dose.duration(), 63.*s, [0.7, 1., 0.9, 1.]);
            let (cx, cy) = self.cursor;
            if self.craft_open && (x..x+23.*s).contains(&cx) && (36.*s..63.*s).contains(&cy) {
                let label = format!("{}  {}s", item.name(), dose.left.ceil() as u32);
                let end = x + Hud::text_width(&label, 2.*s);
                hud.rect(x-4.*s, 67.*s, end+4.*s, 89.*s, [0.03, 0.05, 0.08, 0.95]);
                hud.text(x, 71.*s, &label, 2.*s, [1.; 4]);
            }
            x += 27.*s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Effect::*;
    use crate::planet::Grid;

    #[test]
    fn heat_and_darkness_respond_to_the_dose() {
        let w = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.player.body.in_lava = true;
        g.needs.vitals.effects.apply(Cool, 2, false);
        g.needs.vitals.effects.apply(Sight, 1, false);
        g.burn(1.);
        assert_eq!(g.player.health, MAX_HEALTH);
        assert_eq!(g.held_light(), 10.);
        g.needs.vitals.effects.tick(40.);
        g.burn(1.);
        assert!(g.player.health < MAX_HEALTH);
        assert_eq!(g.held_light(), 0.);
    }

    #[test]
    fn the_steeper_checks_both_ends_of_the_heat_cycle() {
        let mut w = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        let b = player::Body::new(&w, w.grid.center(100), 51., 0.3, 1.8);
        let mut inv = Inventory::new();
        inv.add(craft::FLASK_EMPTY, 1);
        w.set_edit(100, 51, world::LAVA);
        assert!(!farm::use_cell(&mut w, &mut inv, 0, &b, (100, 51)));
        w.set_edit(100, 51, world::WATER);
        assert!(farm::use_cell(&mut w, &mut inv, 0, &b, (100, 51)));
        assert_eq!(w.get(100, 51), world::WATER);
        inv.add(craft::ROOT, 1);
        let mut batch = Steeping::default();
        let id = RECIPES.iter().position(|r| r.output.0 == craft::tonics::plain(Mend)).unwrap();
        assert!(!batch.start(id, &inv, &w, &b));
        w.set_edit(100, 51, world::STEEPER);
        assert!(batch.start(id, &inv, &w, &b));
        assert!(!batch.start(id, &inv, &w, &b));
        assert!(!batch.step(2., &mut inv, &w, &b, true));
        assert_eq!(inv.count(craft::WATER_FLASK), 1);
        w.set_edit(100, 51, world::AIR);
        assert!(!batch.step(1., &mut inv, &w, &b, true));
        w.set_edit(100, 51, world::STEEPER);
        assert!(batch.start(id, &inv, &w, &b));
        assert!(batch.step(SECONDS, &mut inv, &w, &b, true));
        assert_eq!(inv.count(craft::tonics::plain(Mend)), 1);
        assert_eq!(inv.count(craft::ROOT), 0);
    }

    #[test]
    fn all_brews_take_one_modifier_and_each_form_can_burst() {
        for row in craft::tonics::BREWS {
            let make = |a, b| RECIPES.iter().find(|r| r.station == Some(world::STEEPER)
                && r.cells[..2] == [a,b]).map(|r| r.output.0);
            let plain = make(row.base, row.ingredient).unwrap();
            assert_eq!(plain, craft::tonics::plain(row.kind));
            for (rank, item) in [plain, make(plain, craft::STAR_GRIT).unwrap(), make(plain, craft::SEAM_CRYSTAL).unwrap()].into_iter().enumerate() {
                let t = Tonic { kind: row.kind, rank: rank as u8, thrown: false };
                assert_eq!(item.def().tonic, Some(t));
                assert_eq!(make(item, craft::PITCHCOAL).unwrap().def().tonic, Some(Tonic { thrown: true, ..t }));
                if rank != 0 { assert_eq!(make(item, craft::STAR_GRIT), None); }
            }
        }
    }

    #[test]
    fn the_steeper_opens_only_where_its_batch_can_start() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        let t = g.realm.world.grid.locate(Vec3::Y);
        g.realm.world.set_edit(t, 51, world::STEEPER);
        g.inv.add(craft::WATER_FLASK, 1);
        g.inv.add(craft::ROOT, 1);
        let id = RECIPES.iter().position(|r| r.output.0 == craft::tonics::plain(Mend)).unwrap();
        // hovering straight above at every height
        for up in 1..12 {
            let y = 51.0 + up as f32;
            g.player = Player::new(&g.realm.world, g.realm.world.grid.center(t), y);
            let open = craft::station_in_reach(&g.realm.world, t, y, (t, 51));
            let mut batch = Steeping::default();
            assert_eq!(batch.start(id, &g.inv, &g.realm.world, &g.player.body), open, "{up} layers up");
        }
        assert!(craft::station_in_reach(&g.realm.world, t, 52.0, (t, 51)));
        assert!(!craft::station_in_reach(&g.realm.world, t, 60.0, (t, 51)));
    }
}
