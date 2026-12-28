//! The palette uses the same cell centres for drawing and picking.
use super::*;
use craft::Group::{self, *};

const TABS: &[(Group, Item)] = &[
    (Blocks, craft::BRICK), (Tools, craft::IRON_PICK), (Armour, craft::GLIMMER_CUIRASS),
    (Food, craft::LOAF), (Farm, craft::SEEDS), (Creatures, craft::CALL_MOSSBACK), (Folk, craft::PLACE_LOOM), (Realm, craft::HEARTSTONE),
    (Signals, craft::REPEATER),
];
const COLS: usize = 9;
const PAGE: usize = COLS * 5;

#[derive(Default)]
pub(super) struct Palette {
    pub open: bool,
    group: Group,
    page: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pick {
    Tab(Group), Take(Item), Slot(usize), Page(usize),
}

impl Palette {
    fn items(&self) -> impl Iterator<Item = Item> + '_ {
        craft::ITEMS.iter().enumerate().skip(1)
            .filter_map(|(i, d)| (d.group() == self.group).then_some(Item(i as u16)))
    }

    fn pages(&self) -> usize {
        self.items().count().div_ceil(PAGE).max(1)
    }

    pub fn scroll(&mut self, delta: f32) {
        self.page = self.page.saturating_add_signed(-delta.signum() as isize).min(self.pages() - 1);
    }

    fn cells(&self, inv: &Inventory, mut visit: impl FnMut(Pick, Item, f32, f32, f32)) {
        for (i, &(group, item)) in TABS.iter().enumerate() {
            visit(Pick::Tab(group), item, (i as f32 - (TABS.len()-1) as f32 / 2.) * 74., -222., 35.);
        }
        for (i, item) in self.items().skip(self.page * PAGE).take(PAGE).enumerate() {
            let row = i / COLS;
            let x = (i % COLS) as f32 - 4. + if row.is_multiple_of(2) { -0.25 } else { 0.25 };
            visit(Pick::Take(item), item, x * 66., -142. + row as f32 * 57., 32.);
        }
        let pages = self.pages();
        if pages > 1 {
            for i in 0..pages {
                visit(Pick::Page(i), NOTHING, (i as f32 - (pages-1) as f32 / 2.) * 32., 144., 12.);
            }
        }
        for i in 0..craft::HOTBAR_SLOTS {
            visit(Pick::Slot(i), inv.hotbar_item(i), (i as f32 - 4.) * 66., 224., 32.);
        }
    }
}

fn scale(w: f32, h: f32) -> f32 { (w / 740.).min(h / 580.) }

impl Game {
    fn pick_at(&self, x: f32, y: f32) -> Option<Pick> {
        let (w, h) = self.screen;
        let s = scale(w, h);
        let (x, y) = ((x - w / 2.) / s, (y - h / 2.) / s);
        let mut hit = None;
        self.inv_ui.palette.cells(&self.inv, |pick, _, cx, cy, r| {
            let (dx, dy) = ((x-cx).abs(), (y-cy).abs());
            if dy <= r * 0.866 && dx + dy * 0.577 <= r { hit = Some(pick); }
        });
        hit
    }

    pub(super) fn palette_click(&mut self, x: f32, y: f32) {
        if !self.creative { return; }
        match self.pick_at(x, y) {
            Some(Pick::Tab(group)) => {
                self.inv_ui.palette.group = group;
                self.inv_ui.palette.page = 0;
            }
            Some(Pick::Slot(i)) => self.hotbar = i,
            Some(Pick::Page(i)) => self.inv_ui.palette.page = i,
            Some(Pick::Take(item)) => {
                self.inv.stock(self.hotbar, item);
                self.send_inv_action(crate::net::InvAction::Stock { slot: self.hotbar as u8, item: item.0 });
            }
            None => {}
        }
    }

    pub(super) fn draw_palette(&self, hud: &mut Hud) {
        let (w, h) = (hud.w, hud.h);
        let s = scale(w, h);
        let hover = self.pick_at(self.cursor.0, self.cursor.1);
        let p = &self.inv_ui.palette;
        hud.rect(0., 0., w, h, [0.02, 0.045, 0.08, 0.81]);
        let mut name = match hover {
            Some(Pick::Tab(group)) => Some(match group {
                Blocks => "Blocks", Tools => "Tools", Armour => "Armour", Food => "Food",
                Farm => "Farming", Creatures => "Creatures", Folk => "Hexfolk",
                Realm => "Realms", Signals => "Signals",
            }),
            Some(Pick::Page(_)) => Some("Change page"),
            _ => None,
        };
        p.cells(&self.inv, |pick, item, cx, cy, r| {
            let (x, y, r) = (w/2. + cx*s, h/2. + cy*s, r*s);
            let selected = match pick {
                Pick::Tab(g) => p.group == g,
                Pick::Slot(i) => i == self.hotbar,
                Pick::Page(i) => i == p.page,
                Pick::Take(_) => false,
            };
            let rim = if hover == Some(pick) { [1., 0.81, 0.42, 1.] }
                else if selected { [0.34, 0.98, 0.89, 1.] } else { [0.28, 0.4, 0.5, 0.96] };
            hud.hex(x, y, r, rim);
            hud.hex(x, y, r - if selected { 5. } else { 2. } * s, [0.09, 0.15, 0.22, 1.]);
            if item != NOTHING {
                let a = r * 0.49;
                Self::draw_item_icon(hud, x-a, y-a, a*2., item);
                if hover == Some(pick) && !matches!(pick, Pick::Tab(_)) { name = Some(item.name()); }
            }
        });
        if let Some(text) = name {
            let px = Hud::fit_px(text, 2.2*s, w-40.);
            hud.text((w-Hud::text_width(text, px))/2., h/2.+164.*s, text, px, [1.;4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_and_item_can_be_picked_at_small_size() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.creative = true;
        g.screen = (800., 600.);
        g.open_inventory(inv_ui::InvFocus::Slots);
        let mut seen = vec![false; craft::ITEMS.len()];
        for &(group, _) in TABS {
            g.inv_ui.palette.group = group;
            for page in 0..g.inv_ui.palette.pages() {
                g.inv_ui.palette.page = page;
                let mut cells = Vec::new();
                g.inv_ui.palette.cells(&g.inv, |pick, _, x, y, r| cells.push((pick,x,y,r)));
                for (pick, x, y, r) in cells {
                    let s = scale(800., 600.);
                    assert!((x.abs()+r)*s < 400. && (y.abs()+r)*s < 300.);
                    let (x,y) = (400.+x*s, 300.+y*s);
                    assert_eq!(g.pick_at(x,y), Some(pick));
                    if let Pick::Take(item) = pick {
                        g.inv_click(x,y,false);
                        assert_eq!(g.inv.slot(0), craft::Stack::new(item, item.def().max_stack));
                        seen[item.0 as usize] = true;
                    }
                }
            }
        }
        assert!(seen[1..].iter().all(|&v| v));
        // A lit or switched form is placed as its other form, a pusher
        // makes its own arm, an unlit combwick or a cold firering is a lit
        // one put out, a hexcanvas hangs tall where it fits, and a
        // kinchest's first mark is dyed on after it is placed.
        let made_otherwise = [world::PUSH_ARM, world::COMBWICK, world::FIRERING_COLD, world::TALL_HEXCANVAS, world::RIME_TRACE, world::SILT_TRACE];
        for i in 1..crate::defs::blocks::BLOCKS.len() {
            let b = world::Block(i as u16);
            let other = b.def().flip.and_then(Item::placing);
            let dyed = crate::defs::blocks::is_kinchest(b);
            assert!(Item::placing(b).or(other).is_some() || made_otherwise.contains(&b) || dyed, "{}", b.name());
        }
    }
}
