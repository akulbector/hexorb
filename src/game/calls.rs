//! Callstones carry a creature's colours between two gold prongs.
use super::*;

pub(super) fn picture(hud: &mut Hud, x: f32, y: f32, size: f32, kind: Kind) {
    let u = size / 10.;
    let (x, y) = (x + 5.*u, y + 5.*u);
    let part = |i: usize| {
        let mat = kind.def().model[i].look;
        let [r,g,b] = crate::defs::looks::FIGURE_LOOKS.iter()
            .find(|(m,_)| *m == mat).map_or([0.5;3], |(_, look)| look.a);
        [r,g,b,1.]
    };
    let gold = [1., 0.74, 0.31, 1.];
    hud.hex(x, y, 4.8*u, gold);
    hud.hex(x, y, 4.1*u, part(0));
    hud.hex(x, y+1.7*u, 1.8*u, part(1));
    for side in [-1., 1.] {
        hud.hex(x+side*3.5*u, y-3.5*u, 1.35*u, gold);
        hud.hex(x+side*1.65*u, y-0.7*u, 1.2*u, [0.02,0.03,0.05,1.]);
        hud.hex(x+side*1.65*u, y-0.7*u, 0.65*u, [0.68,1.,1.,1.]);
    }
}

impl Game {
    pub(super) fn use_callstone(&mut self) -> bool {
        let Some(kind) = self.held().def().summons else { return false };
        if !self.creative { return true; }
        if let Some((_, Some(at))) = self.target {
            if self.role.is_guest() {
                self.send_inv_action(crate::net::InvAction::Use {
                    slot: self.hotbar as u8, cell: self.realm.world.cell_index(at.0, at.1),
                });
                return true;
            }
            if self.realm.summon(kind, &self.player.body, at) {
                self.audio.play(Sfx::Place);
                return true;
            }
        }
        self.say_failed("Cannot place here");
        true
    }
}

impl realm::Realm {
    pub(super) fn summon(&mut self, kind: Kind, body: &player::Body, (t,k): Cell) -> bool {
        let w = &self.world;
        let top = k + kind.def().height.ceil() as i32;
        if self.mobs.list.len() >= 128 || !w.grid.is_tile(t) || !w.is_loaded(t)
            || k < 1 || top > w.spec().layers || (k..top).any(|y| w.get(t,y).is_solid())
            || body.intersects_cell(w,t,k) || self.mobs.list.iter().any(|m| m.body.intersects_cell(w,t,k)) {
            return false;
        }
        let dir = w.grid.center(t);
        let reach = 7. * (w.spec().radius(body.y + 1.) - w.spec().radius(body.y));
        if body.world_at(w.spec(), player::EYE).distance(dir*w.spec().radius(k as f32 + 0.5)) > reach {
            return false;
        }
        self.mobs.spawn(w, kind, dir, k as f32 + 0.01);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_creative_only_callstone_and_sellers_trade() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        let t = g.realm.world.grid.locate(g.ahead(2.5, 0.));
        g.target = Some(((t,50),Some((t,51))));
        for &kind in Kind::ALL {
            let i = craft::ITEMS.iter().position(|d| d.summons == Some(kind)).unwrap();
            g.inv.stock(0, Item(i as u16));
            g.creative = false;
            g.pending_place = true;
            g.place_block();
            assert!(g.realm.mobs.list.is_empty());
            g.creative = true;
            g.pending_place = true;
            g.place_block();
            let m = &g.realm.mobs.list[0];
            assert_eq!(m.state.kind, kind);
            if kind == Kind::CordSpinner {
                let d = barter::Deal { id: m.id, row: 0, give: 4 };
                g.inv.add(craft::WOOL, 4);
                assert!(g.realm.trade(true, &g.player.body, &mut g.inv, d, ""));
                assert_eq!(g.inv.count(craft::LOOP_LINE), 1);
            }
            g.realm.mobs.list.clear();
        }
    }
}
