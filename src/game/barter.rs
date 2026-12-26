//! The traveller sets a quantity. Only the host can exchange the stacks,
//! using the current court stock and the named resident's actual job.
use super::*;
use crate::defs::creatures::JOBS;
use court::{Court, Courts};
use craft::*;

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
}
impl Quote {
    pub fn fair(&self, n: u8) -> bool {
        self.left > 0 && n >= self.need && n <= 32
    }
}

impl Court {
    pub fn quote(&self, d: Deal) -> Option<Quote> {
        let job = self.people.iter().position(|&id| id != 0 && id == d.id)? % 6;
        let (material, offer) = GOODS[job];
        let left = self.stock[job];
        let (want, base) = match d.row {
            0 => (material, 4),
            1 => (self.biome.def().fish, 3),
            2 => (LOAF, if self.food < 5 { 2 } else { 4 }),
            _ => return None,
        };
        Some(Quote {
            want,
            need: base + (4 - left),
            offer,
            left,
        })
    }

    fn exchange(&mut self, inv: &mut Inventory, d: Deal) -> bool {
        let Some(q) = self.quote(d) else { return false };
        if !q.fair(d.give) {
            return false;
        }
        let mut next = inv.clone();
        if !next.remove(q.want, d.give.into()) || next.add(q.offer, 1) != 0 {
            return false;
        }
        let Some(job) = GOODS.iter().position(|&(_, reward)| reward == q.offer) else {
            return false;
        };
        self.stock[job] -= 1;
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

    pub fn trade(
        &mut self,
        w: &World,
        m: &Mobs,
        p: &player::Body,
        inv: &mut Inventory,
        d: Deal,
    ) -> bool {
        let Some(i) = m.index_of(d.id) else {
            return false;
        };
        let actor = &m.list[i];
        if !JOBS.contains(&actor.state.kind)
            || actor.state.herd.young > 0.
            || actor.state.health <= 0.
            || w.spec().blocks_between(actor.body.dir, p.dir) > 5.
            || (actor.body.y - p.y).abs() > 3.
        {
            return false;
        }
        let Some(t) = self.merchant(d.id) else {
            return false;
        };
        self.records.get_mut(&t).is_some_and(|c| c.exchange(inv, d))
    }
}

impl Game {
    pub(super) fn open_deal(&mut self) -> bool {
        let Some(m) = self.target_mob.and_then(|i| self.mobs.list.get(i)) else {
            return false;
        };
        if !JOBS.contains(&m.state.kind) || m.state.herd.young > 0. || self.role.is_guest() {
            return false;
        }
        let id = m.id;
        if self.courts.merchant(id).is_none() {
            return false;
        }
        self.open_inventory(inv_ui::InvFocus::Slots);
        self.inv_ui.deal = Some(Deal {
            id,
            row: 0,
            give: 1,
        });
        true
    }

    pub(super) fn barter_click(&mut self, x: f32, y: f32, right: bool) {
        let Some(mut d) = self.inv_ui.deal else {
            return;
        };
        let x = x - self.screen.0 / 2.;
        let y = y - self.screen.1 / 2.;
        if (y + 100.).abs() < 38. && x.abs() < 150. {
            d.row = ((x + 150.) / 100.) as u8;
            d.give = 1;
        } else if (y - 30.).abs() < 55. {
            if (x + 130.).abs() < 55. {
                d.give = if right {
                    d.give.saturating_sub(1).max(1)
                } else {
                    (d.give + 1).min(32)
                };
            } else if (x - 130.).abs() < 55.
                && !right
                && self
                    .courts
                    .trade(&self.world, &self.mobs, &self.player.body, &mut self.inv, d)
            {
                d.give = 1;
                self.audio.play(Sfx::Place);
            }
        }
        self.inv_ui.deal = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_job_checks_the_offer_and_pays_from_finite_stock() {
        let mut c = Court {
            people: [1, 2, 3, 4, 5, 6, 0],
            food: 0,
            growth: 0.,
            restock: 0.,
            stock: [4; 6],
            biome: world::biomes::MEADOW,
        };
        for id in 1..=6 {
            let mut inv = Inventory::new();
            let mut d = Deal {
                id,
                row: 0,
                give: 1,
            };
            let q = c.quote(d).unwrap();
            inv.add(q.want, 12);
            assert!(!c.exchange(&mut inv, d));
            assert_eq!(inv.count(q.want), 12);
            d.give = q.need;
            assert!(c.exchange(&mut inv, d));
            assert_eq!(inv.count(q.offer), 1);
            assert!(c.quote(d).unwrap().need > q.need);
            d.row = 2;
            c.food = 0;
            let hungry = c.quote(d).unwrap();
            c.food = 9;
            assert!(c.quote(d).unwrap().need > hungry.need);
        }
    }
}
