use super::*;
use world::Vitals;

pub(super) const EAT: u8 = 1;
pub(super) const RUN: u8 = 2;
const DIG: u8 = 4;
const FIGHT: u8 = 8;
/// gliding on a sailwing
pub(super) const GLIDE: u8 = 16;

#[derive(Default)]
pub(super) struct Needs {
    pub steep: super::tonics::Steeping,
    pub vitals: Vitals,
    pub bite: f32,
    chewing: Option<(usize, Item)>,
    starvation: f32,
    drowning: f32,
}

impl Needs {
    pub fn new(vitals: Vitals) -> Self {
        Self {
            vitals,
            ..Default::default()
        }
    }
    fn breathe(&mut self, dt: f32, w: &World, b: &player::Body) -> f32 {
        let under = world::eye_fluid(w, b.tile, b.y + player::EYE, None) == Some(false);
        let gills = self.vitals.effects.level(crate::effects::Effect::Gills);
        if !under || gills > 0. {
            self.vitals.air = (self.vitals.air + dt * 6. * (1. + gills)).min(16.);
            self.drowning = 0.;
            return 0.;
        }
        self.vitals.air = (self.vitals.air - dt).max(0.);
        if self.vitals.air > 0. {
            return 0.;
        }
        self.drowning -= dt;
        if self.drowning <= 0. {
            self.drowning = 1.25;
            return 2.;
        }
        0.
    }
    fn drain(&mut self, dt: f32, activity: u8, swimming: bool, hp: f32) -> f32 {
        let mut rate = 0.055;
        if swimming {
            rate += 0.16;
        }
        for (flag, cost) in [(RUN, 0.18), (DIG, 0.13), (FIGHT, 0.32)] {
            if activity & flag != 0 {
                rate += cost;
            }
        }
        self.vitals.food = (self.vitals.food - rate * dt).max(0.);
        if self.vitals.food > 0. {
            self.starvation = 0.;
            return 0.;
        }
        self.starvation += dt;
        if self.starvation >= 5. {
            self.starvation -= 5.;
            return (hp - 3.).clamp(0., 1.);
        }
        0.
    }

    fn chew(
        &mut self,
        dt: f32,
        activity: u8,
        slot: usize,
        inv: &mut Inventory,
        authority: bool,
    ) -> bool {
        let item = inv.hotbar_item(slot);
        let food = item.def().nutrition;
        let drink = item.def().tonic.filter(|t| !t.thrown);
        let edible = drink.is_some() || (food > 0 && self.vitals.food < 99.5);
        let next = (activity & EAT != 0 && edible).then_some((slot, item));
        if next != self.chewing {
            self.bite = 0.;
            self.chewing = next;
        }
        if next.is_none() {
            return false;
        }
        self.bite += dt / 0.86;
        if self.bite < 1. {
            return false;
        }
        self.bite = 0.;
        if !authority {
            return false;
        }
        if let Some(t) = drink { t.give(&mut self.vitals.effects); }
        self.vitals.food = (self.vitals.food + food as f32).min(100.);
        if let Some(ret) = item.def().returns {
            inv.replace_single(slot, ret);
        } else {
            inv.take_from_slot(slot, 1);
        }
        true
    }
}

impl Game {
    pub(super) fn activity(&self) -> u8 {
        let mut a = 0;
        if self.mouse_right && !self.help && !self.craft_open && !self.pause_open && !self.settings_open && self.target_mob.is_none() {
            a |= EAT;
        }

        if self.sprint.active {
            a |= RUN;
        }
        if self.dig.is_some() {
            a |= DIG;
        }
        if self.attack_cd > 0. || self.drawn > 0. {
            a |= FIGHT;
        }
        if self.player.gliding {
            a |= GLIDE;
        }
        a
    }

    pub(super) fn survive(&mut self, dt: f32) {
        if self.creative { return; }
        let a = self.activity();
        let guest = self.role.is_guest();
        let change = self.needs.vitals.effects.tick(dt);
        self.player.health = (self.player.health + change).min(MAX_HEALTH);
        let before = self.needs.bite;
        self.needs.chew(dt, a, self.hotbar, &mut self.inv, !guest);
        if before == 0. && self.needs.bite > 0. {
            self.audio.play(Sfx::Bite);
        }
        if self.needs.bite > 0. && !self.orbit {
            self.eat_crumb_cd -= dt;
            if self.eat_crumb_cd <= 0.0 {
                self.eat_crumb_cd = 0.14;
                let eye = self.player.eye_world(self.realm.world.spec());
                let pos = eye + self.player.look_dir() * 0.55 - self.player.up() * 0.22;
                let col = crate::particles::item_color(self.held());
                self.particles.emit(
                    crate::particles::ParticleKind::EatCrumb,
                    pos,
                    Some(col),
                    self.settings.particles,
                    self.player.body.tile,
                );
            }
        } else {
            self.eat_crumb_cd = 0.0;
        }
        if !guest {
            let damage = self
                .needs
                .drain(dt * self.rules.hunger(), a, self.player.body.in_water, self.player.health)
                + self.needs.breathe(self.inv.air_time(dt), &self.realm.world, &self.player.body);
            if damage > 0. {
                self.hurt(damage, None);
            }
        }
        self.guest_needs(dt);
    }

    /// On a host: hunger, air and eating of the guests in the realm in place.
    pub(super) fn guest_needs(&mut self, dt: f32) {
        if self.creative { return; }
        let here = self.realm.id;
        if let Role::Host(h) = &mut self.role {
            for c in h.clients.iter_mut().filter(|c| c.realm == here) {
                let (Some(p), Some(body)) = (&c.last, &c.body) else {
                    continue;
                };
                c.needs.vitals.effects.tick(dt);
                let swim = world::fluid_at(&self.realm.world, body.tile, body.y + 0.75)
                    .is_some_and(|(lava, _)| !lava);
                let damage = c.needs.drain(dt * self.rules.hunger(), p.activity, swim, p.health)
                    + c.needs.breathe(c.inv.air_time(dt), &self.realm.world, body);
                if damage > 0. {
                    c.conn.send(&crate::net::Msg::Hurt {
                        damage,
                        from: None,
                        knockback: 0.,
                    });
                }
                let gliding = p.activity & GLIDE != 0 && glide::can_glide(&c.inv);
                if c.needs
                    .chew(dt, p.activity, p.slot as usize, &mut c.inv, true)
                    | (gliding && glide::wear(&mut c.inv, &mut c.glide_secs, dt))
                {
                    c.sync_inventory();
                }
            }
        }
    }

    pub(super) fn draw_needs(&self, hud: &mut Hud) {
        self.draw_effects(hud);
        let s = hud.scale;
        if self.eye_fluid == Some(false) {
            for i in 0..8 {
                let x = (361. + 16. * i as f32) * s;
                let lit = self.needs.vitals.air > i as f32 * 2.;
                let colour = if lit {
                    [0.48, 0.94, 1., 1.]
                } else {
                    [0.08, 0.15, 0.26, 0.85]
                };
                hud.rect(x, 15. * s, x + 12. * s, 23. * s, colour);
                hud.rect(x + 2. * s, 13. * s, x + 10. * s, 25. * s, colour);
                hud.rect(
                    x + 3. * s,
                    16. * s,
                    x + 9. * s,
                    22. * s,
                    [0.07, 0.28, 0.49, 1.],
                );
                if lit {
                    hud.rect(x + 3. * s, 15. * s, x + 6. * s, 18. * s, [1.; 4]);
                }
            }
        }
        if let Some(health) = self.mount_health() {
            return self.draw_mount_health(hud, health);
        }
        for i in 0..10 {
            let x = (187. + 16. * i as f32) * s;
            let y = 13. * s;
            let f = (self.needs.vitals.food / 10. - i as f32).clamp(0., 1.);
            for (dx, dy, w, h) in [(2., 0., 8., 12.), (0., 3., 12., 6.)] {
                hud.rect(
                    x + dx * s,
                    y + dy * s,
                    x + (dx + w) * s,
                    y + (dy + h) * s,
                    [0.21, 0.11, 0.04, 0.9],
                );
                if f > 0. {
                    hud.rect(
                        x + dx * s,
                        y + dy * s,
                        x + (dx + w * f) * s,
                        y + (dy + h) * s,
                        [1., 0.68, 0.17, 1.],
                    );
                }
            }
            hud.rect(
                x + 7. * s,
                y - s,
                x + 12. * s,
                y + 2. * s,
                [0.48, 0.82, 0.24, 1.],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drowning_repeats_only_below_the_surface() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let b = player::Body::new(&w, w.grid.center(100), 51., 0.3, 1.8);
        let mut n = Needs::default();
        w.set_edit(100, 51, world::WATER);
        assert_eq!(n.breathe(20., &w, &b), 0.);
        w.set_edit(100, 52, world::WATER);
        assert_eq!(n.breathe(15., &w, &b), 0.);
        assert_eq!(n.breathe(1., &w, &b), 2.);
        assert_eq!(n.breathe(0.2, &w, &b), 0.);
        assert_eq!(n.breathe(1.2, &w, &b), 2.);
        n.vitals.effects.apply(crate::effects::Effect::Gills, 1, false);
        assert_eq!(n.breathe(1., &w, &b), 0.);
        assert_eq!(n.vitals.air, 12.);
        n.vitals.effects.tick(40.);
        w.set_edit(100, 52, AIR);
        assert_eq!(n.breathe(3., &w, &b), 0.);
        assert_eq!(n.vitals.air, 16.);
    }

    #[test]
    fn diving_helm_extends_underwater_breath_and_stacks_with_air_boon() {
        let mut inv = Inventory::new();
        assert!((inv.air_time(1.0) - 1.0).abs() < 1e-5);
        inv.add(craft::DIVING_HELM, 1);
        assert!(inv.equip(0).is_some());
        let with_helm = inv.air_time(1.0);
        assert!((with_helm - 0.5).abs() < 1e-4, "diving helm should give twice normal breath ({with_helm})");
        // Stacks with Air boon on boots.
        let mut boots = craft::Stack::new(craft::IRON_BOOTS, 1).unwrap();
        boots.mark = Some(craft::boon::Mark { boon: craft::boon::Boon::Air, rank: 2 });
        inv.add_stack(boots);
        let slot = inv.find_in_hotbar(craft::IRON_BOOTS).unwrap();
        assert!(inv.equip(slot).is_some());
        assert!(inv.air_time(1.0) < with_helm, "air boon should further extend breath");
    }

    #[test]
    fn working_costs_more_than_rest_and_starvation_stops_at_three() {
        let loss = |a, swim| {
            let mut n = Needs::default();
            n.drain(20., a, swim, 20.);
            100. - n.vitals.food
        };
        let rest = loss(0, false);
        assert!(rest > 0. && loss(0, true) > rest);
        for flag in [RUN, DIG, FIGHT] {
            assert!(loss(flag, false) > rest);
        }
        let mut n = Needs::default();
        n.vitals.food = 0.;
        let mut hp = 5.5;
        for _ in 0..100 {
            hp -= n.drain(1., 0, false, hp);
        }
        assert_eq!(hp, 3.);
        let mut r = combat::Recovery::default();
        assert_eq!(r.step(12., hp, 20., 69.), 0.);
        assert_eq!(r.step(3., hp, 20., 71.), 1.);
    }
    #[test]
    fn bites_cancel_and_milk_returns_the_bucket() {
        let mut n = Needs::default();
        n.vitals.food = 30.;
        let mut inv = Inventory::new();
        inv.add(craft::MILK, 1);
        for a in [EAT, 0, EAT] {
            assert!(!n.chew(0.5, a, 0, &mut inv, true));
        }
        assert!(n.chew(0.5, EAT, 0, &mut inv, true));
        assert_eq!(inv.count(craft::BUCKET), 1);
        assert_eq!(n.vitals.food, 44.);
    }
    #[test]
    fn kiln_consumes_fuel_and_increases_nourishment() {
        for recipe in RECIPES
            .iter()
            .filter(|r| r.station.is_some() && r.output.0.def().nutrition > 0)
        {
            let mut inv = Inventory::new();
            inv.add(recipe.cells[0], 1);
            assert!(inv.craft_with(recipe, |_| true).is_err());
            inv.add(recipe.cells[1], 1);
            inv.craft_with(recipe, |_| true).unwrap();
            assert_eq!(inv.count(recipe.cells[1]), 0);
            assert!(recipe.output.0.def().nutrition > recipe.cells[0].def().nutrition);
        }
        assert!(craft::ITEMS.iter().filter(|d| d.nutrition > 0).count() >= 10);
    }
}
