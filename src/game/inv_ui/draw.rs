//! Drawing and hit testing share one coordinate system. The outer six
//! flat-topped cells follow the same clockwise order as recipe patterns.
use super::*;
type Color = [f32; 4];
const GOLD: Color = [1., 0.81, 0.35, 1.];
const BLUE: Color = [0.39, 0.82, 1., 1.];
const BASE: Color = [0.10, 0.14, 0.21, 1.];
const READY: Color = [0.54, 0.82, 0.46, 1.];
const READY_BG: Color = [0.14, 0.21, 0.22, 1.];
const EDGE: Color = [0.24, 0.31, 0.40, 1.];
/// a lighter edge, for a face that waits
const EDGE_LIGHT: Color = [0.52, 0.60, 0.70, 1.];
const REFUSED: Color = [0.98, 0.38, 0.25, 1.];
const WHITE: Color = [1.; 4];
/// a full output slot, or a pattern cell the player has nothing for
const RED: Color = [1., 0.31, 0.22, 1.];

pub(super) struct StoreLayout {
    left: f32,
    top: f32,
    s: f32,
    box_rows: usize,
    width: f32,
    height: f32,
}

pub(super) fn store_layout(w: f32, h: f32, box_rows: usize) -> StoreLayout {
    let width = 524.;
    let height = 286. + box_rows as f32 * 53.;
    let s = text::ui_scale(w, h).min((w - 20.) / width).min((h - 20.) / height);
    StoreLayout { left: (w - width * s) * 0.5, top: (h - height * s) * 0.5, s, box_rows, width, height }
}

impl StoreLayout {
    fn xy(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.s, self.top + y * self.s)
    }
    pub(super) fn slot_rect(&self, i: usize) -> (f32, f32, f32, f32) {
        let (row, col, y_off) = if i >= SLOTS {
            let s = i - SLOTS;
            (s / HOTBAR_SLOTS, s % HOTBAR_SLOTS, 22.)
        } else {
            let (r, c) = grid_of_slot(i);
            let extra = if r == STORAGE_ROWS { 12. } else { 0. };
            (r, c, 40. + self.box_rows as f32 * 53. + extra)
        };
        let (x, y) = self.xy(26. + 53. * col as f32, y_off + 53. * row as f32);
        (x, y, x + 48. * self.s, y + 48. * self.s)
    }
    pub(super) fn slot_at(&self, x: f32, y: f32, cap: usize) -> Option<usize> {
        (0..INV_SLOTS).chain(SLOTS..SLOTS + cap).find(|&i| {
            let (a, b, c, d) = self.slot_rect(i);
            x >= a && x <= c && y >= b && y <= d
        })
    }
}

pub(super) struct Layout {
    left: f32,
    top: f32,
    s: f32,
}
pub(super) fn inv_layout(w: f32, h: f32) -> Layout {
    let s = text::ui_scale(w, h).min(w / 1100.).min(h / 430.);
    Layout { left: w / 2. - 530. * s, top: h / 2. - 194. * s, s }
}

impl Layout {
    fn xy(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.s, self.top + y * self.s)
    }
    pub(super) fn slot_rect(&self, i: usize) -> (f32, f32, f32, f32) {
        let (row, col) = grid_of_slot(i);
        // the armour column stands a little apart from the storage
        let gap = if col == ARMOUR_COLUMN { 18. } else { 0. };
        if i == craft::OFF_HAND {
            let (x, y) = self.xy(987., 46.);
            return (x, y, x + 48. * self.s, y + 48. * self.s);
        }
        let (x, y) = self.xy(492. + 53. * col as f32 + gap, 105. + 53. * row as f32 + if row == 3 { 12. } else { 0. });
        (x, y, x + 48. * self.s, y + 48. * self.s)
    }
    pub(super) fn slot_at(&self, x: f32, y: f32) -> Option<usize> {
        (0..SLOTS).find(|&i| {
            let (a, b, c, d) = self.slot_rect(i);
            x >= a && x <= c && y >= b && y <= d
        })
    }
    pub(super) fn cell(&self, k: usize, n: usize) -> (f32, f32, f32) {
        let (x, y, r) = if k == n {
            (389., 211., 52.)
        } else if n == 2 {
            (165., if k == 0 { 151. } else { 271. }, 45.)
        } else if k == 0 {
            (165., 211., 44.)
        } else {
            let a = (k - 1) as f32 * std::f32::consts::FRAC_PI_3;
            (165. + 82. * a.sin(), 211. - 82. * a.cos(), 44.)
        };
        let (x, y) = self.xy(x, y);
        (x, y, r * self.s)
    }
    pub(super) fn cell_at(&self, x: f32, y: f32, n: usize) -> Option<usize> {
        (0..=n).find(|&i| {
            let (cx, cy, r) = self.cell(i, n);
            let (dx, dy) = ((cx - x).abs(), (cy - y).abs());
            dy <= 0.8660254 * r && dx + dy / 1.7320508 <= r
        })
    }
    pub(super) fn book_slot(&self, k: usize, n: usize) -> (f32, f32, f32) {
        let rows = if n > 24 { 2 } else { 1 };
        let cols = n.max(1).div_ceil(rows);
        let step = (980. / cols as f32).min(if rows == 1 { 48. } else { 34. });
        let (row, col) = (k / cols, k % cols);
        let y = if rows == 1 { 40. } else { 22. + row as f32 * 34. };
        let (x, y) = self.xy(530. + (col as f32 + 0.5 - cols as f32 * 0.5) * step, y);
        (x, y, (step - 4.) * self.s)
    }
    pub(super) fn book_at(&self, x: f32, y: f32, n: usize) -> Option<usize> {
        (0..n).find(|&i| {
            let (cx, cy, size) = self.book_slot(i, n);
            (x - cx).abs().max((y - cy).abs()) <= size / 2.
        })
    }
}

/// The first armour item worn in armour slot `a`, drawn faintly in an
/// empty slot to show what goes there.
fn armour_outline(a: usize) -> Option<Item> {
    if a == craft::ARMOUR_SLOTS { return Some(craft::SHIELD); }
    let i = craft::ITEMS.iter().position(|d| d.wear.is_some_and(|w| w.slot as usize == a))?;
    Some(Item(i as u16))
}

fn square(hud: &mut Hud, x: f32, y: f32, r: f32, color: Color) {
    hud.rect(x - r, y - r, x + r, y + r, color);
}
pub(in crate::game) fn icon(hud: &mut Hud, x: f32, y: f32, size: f32, item: Item, dim: bool) {
    let start = hud.v.len();
    Game::draw_item_icon(hud, x - size / 2., y - size / 2., size, item);
    if dim {
        for v in &mut hud.v[start..] {
            v.color[3] *= 0.36;
        }
    }
}
pub(in crate::game) fn count(hud: &mut Hud, x: f32, y: f32, value: u16, s: f32) {
    let label = value.to_string();
    let px = 1.65 * s;
    hud.text(x - Hud::text_width(&label, px), y - 7. * px, &label, px, WHITE);
}

impl Game {
    pub(in crate::game) fn draw_inv_screen(&self, hud: &mut Hud) {
        if self.inv_ui.bench.is_some() { return self.draw_bench(hud); }
        if self.inv_ui.mending.is_some() { return self.draw_mending(hud); }
        if self.inv_ui.upgrade.is_some() { return self.draw_upgrade(hud); }
        if self.inv_ui.beacon.is_some() { return self.draw_beacon(hud); }
        if let Some(d)=self.inv_ui.deal {self.draw_deal(hud,d);return}
        if let Some(open) = &self.inv_ui.store {
            self.draw_store_screen(hud, open);
            return;
        }
        self.draw_effects(hud);
        let lay = inv_layout(hud.w, hud.h);
        let (x, y) = lay.xy(1060., 388.);
        hud.rect(lay.left, lay.top, x, y, [0.025, 0.04, 0.07, 0.96]);
        hud.rect(lay.left + 24. * lay.s, lay.top + 78. * lay.s, x - 24. * lay.s, lay.top + 80. * lay.s, EDGE);
        let ui = &self.inv_ui;
        let book = self.book();
        for (k, &id) in book.iter().enumerate() {
            let (x, y, size) = lay.book_slot(k, book.len());
            let r = &RECIPES[id];
            let craftable = self.inv.can_craft_with(r, |_| true);
            let edge = if ui.focus == Book && ui.book == k {
                BLUE
            } else if ui.ghost == Some(id) {
                GOLD
            } else if craftable {
                READY
            } else {
                EDGE
            };
            square(hud, x, y, size / 2., edge);
            square(hud, x, y, size / 2. - 2. * lay.s, if craftable { READY_BG } else { BASE });
            icon(hud, x, y, size * 0.75, r.output.0, !craftable);
        }
        let free = self.available();
        self.draw_cells(hud, &lay, &free);
        self.draw_slots(hud, &lay, &free);
        // a held stack is described while the cursor rests on an empty slot
        let pointed = free.slot(ui.slot_cursor).or_else(|| ui.held.and_then(|(i, _)| free.slot(i)));
        let selected = match ui.focus {
            Slots => pointed.map(|st| st.item),
            Book => book.get(ui.book).map(|&id| RECIPES[id].output.0),
            Craft if ui.cursor == ui.count() => ui.result().map(|id| RECIPES[id].output.0),
            Craft => Some(if ui.cells[ui.cursor] != NOTHING { ui.cells[ui.cursor] } else { ui.ghost.map_or(NOTHING, |id| RECIPES[id].cells[ui.cursor]) }),
        };
        if let Some(item) = selected.filter(|&i| i != NOTHING) {
            let (x, y) = lay.xy(530., 351.);
            let pointed = pointed.filter(|_| ui.focus == Slots);
            let mark = pointed.and_then(|s| s.mark);
            let name = match &pointed {
                Some(st) if st.book.signed() => st.book.title(),
                Some(st) if !st.name.is_empty() => st.name.as_str(),
                _ => item.name(),
            };
            let label = mark.map_or_else(|| name.to_owned(), |m| format!("{name}   {}", m.label()));
            let px = Hud::fit_px(&label, 2.1 * lay.s, 490. * lay.s);
            hud.text(x - Hud::text_width(&label, px) / 2., y, &label, px, WHITE);
        }
        if let Some((slot, split)) = ui.held
            && let Some(st) = free.slot(slot)
        {
            let (x, y) = lay.xy(909., 356.);
            icon(hud, x, y, 32. * lay.s, st.item, false);
            count(hud, x + 48. * lay.s, y + 7. * lay.s, if split { st.count.div_ceil(2) } else { st.count }, lay.s);
        }
    }

    fn draw_cells(&self, hud: &mut Hud, lay: &Layout, free: &Inventory) {
        let ui = &self.inv_ui;
        let s = lay.s;
        let n = ui.count();
        let result = ui.result();
        let blocked = result.is_some_and(|id| {
            let (item, n) = RECIPES[id].output;
            !free.can_add(item, n)
        });
        let (x, y) = lay.xy(299., 211.);
        let arrow = if result.is_some() { GOLD } else { EDGE };
        hud.rect(x - 16. * s, y - 3. * s, x + 13. * s, y + 3. * s, arrow);
        for i in 0..5 {
            let d = i as f32 * 3. * s;
            hud.rect(x + 11. * s - d, y - d - 2. * s, x + 16. * s - d, y - d + 2. * s, arrow);
            hud.rect(x + 11. * s - d, y + d - 2. * s, x + 16. * s - d, y + d + 2. * s, arrow);
        }
        if n == 2 {
            if ui.station == Some(world::STEEPER) {
                let (x, y) = lay.xy(299., 236.);
                let progress = self.needs.steep.progress();
                hud.rect(x - 31.*s, y, x + 31.*s, y + 6.*s, EDGE);
                hud.rect(x - 31.*s, y, x + (62.*progress - 31.)*s, y + 6.*s, BLUE);
            }
            // Flames between the inputs show the heat.
            let (x, y) = lay.xy(165., 211.);
            for (dx, h) in [(-9., 17.), (-3., 28.), (3., 22.), (9., 13.)] {
                hud.rect(x + dx * s, y + (14. - h) * s, x + (dx + 6.) * s, y + 14. * s, [1., 0.41, 0.09, 1.]);
            }
            hud.rect(x - 3. * s, y, x + 6. * s, y + 14. * s, GOLD);
        }
        let missing = self.missing_cells(free);
        for k in 0..=n {
            let (x, y, r) = lay.cell(k, n);
            let lacking = missing.get(k).is_some_and(|&m| m != NOTHING);
            let edge = if k == n && blocked {
                RED
            } else if ui.focus == Craft && ui.cursor == k {
                BLUE
            } else if lacking {
                RED
            } else if k == n {
                GOLD
            } else {
                EDGE
            };
            hud.hex(x, y, r, edge);
            let fill = if k == n {
                [0.18, 0.15, 0.10, 1.]
            } else if lacking {
                [0.30, 0.08, 0.07, 1.]
            } else {
                BASE
            };
            hud.hex(x, y, r - 3. * s, fill);
            if k == n {
                if let Some(id) = result {
                    let (item, amount) = RECIPES[id].output;
                    icon(hud, x, y, r, item, false);
                    count(hud, x + 0.51 * r, y + 0.68 * r, amount as u16, s);
                }
            } else if ui.cells[k] != NOTHING {
                icon(hud, x, y, r, ui.cells[k], false);
            } else if let Some(id) = ui.ghost {
                let item = RECIPES[id].cells[k];
                if item != NOTHING {
                    icon(hud, x, y, r, item, true);
                }
            }
        }
    }

    fn draw_slots(&self, hud: &mut Hud, lay: &Layout, free: &Inventory) {
        let ui = &self.inv_ui;
        let s = lay.s;
        for idx in 0..SLOTS {
            let (l, t, r, b) = lay.slot_rect(idx);
            let (x, y) = ((l + r) / 2., (t + b) / 2.);
            let held = ui.held.is_some_and(|(src, _)| src == idx);
            let edge = if held {
                GOLD
            } else if ui.focus == Slots && ui.slot_cursor == idx {
                BLUE
            } else if idx == self.hotbar {
                WHITE
            } else {
                EDGE
            };
            square(hud, x, y, 24. * s, edge);
            square(hud, x, y, 22. * s, if idx < HOTBAR_SLOTS { BASE } else { [0.065, 0.085, 0.13, 1.] });
            if let Some(st) = free.slot(idx) {
                self.gear_icon(hud,x,y,32.*s,st);
                if st.max_durability() > 0 {
                    Self::draw_durability_bar(hud, l + 4. * s, b - 7. * s, 40. * s, 3. * s, st.durability, st.max_durability());
                } else {
                    let amount = if ui.held == Some((idx, true)) { st.count / 2 } else { st.count };
                    count(hud, r - 4. * s, b - 4. * s, amount, s);
                }
            } else if let Some(shape) = idx.checked_sub(INV_SLOTS).and_then(armour_outline) {
                // an empty armour slot shows a grey outline of the kind it takes
                let start = hud.v.len();
                icon(hud, x, y, 32. * s, shape, true);
                for v in &mut hud.v[start..] {
                    v.color = [0.55, 0.6, 0.68, v.color[3]];
                }
            }
        }
    }

    fn draw_store_screen(&self, hud: &mut Hud, open: &OpenStore) {
        let rows = open.rows();
        let lay = store_layout(hud.w, hud.h, rows);
        let s = lay.s;
        let (rx, ry) = lay.xy(lay.width, lay.height);
        hud.rect(lay.left, lay.top, rx, ry, [0.025, 0.04, 0.07, 0.96]);
        let div_y = lay.top + (29. + rows as f32 * 53.) * s;
        hud.rect(lay.left + 22. * s, div_y, rx - 22. * s, div_y + 2. * s, EDGE);
        if let crate::net::StoreKey::Sack(_) = open.cell {
            // how full the carrysack is, as a bar along the divider
            let share = craft::packed::load(&open.slots) as f32 / craft::packed::SACK_ROOM as f32;
            let (l, r) = (lay.left + 22. * s, rx - 22. * s);
            hud.rect(l, div_y - 2. * s, r, div_y + 4. * s, BASE);
            hud.rect(l, div_y - 2. * s, l + (r - l) * share.min(1.), div_y + 4. * s, GOLD);
        }
        let ui = &self.inv_ui;
        for idx in (SLOTS..SLOTS + open.slots.len()).chain(0..INV_SLOTS) {
            let (l, t, r, b) = lay.slot_rect(idx);
            let (x, y) = ((l + r) * 0.5, (t + b) * 0.5);
            let held = ui.held.is_some_and(|(src, _)| src == idx);
            let edge = if held {
                GOLD
            } else if open.cursor == idx {
                BLUE
            } else if idx == self.hotbar {
                WHITE
            } else {
                EDGE
            };
            let bg = if idx >= SLOTS { [0.09, 0.12, 0.17, 1.] } else if idx < HOTBAR_SLOTS { BASE } else { [0.065, 0.085, 0.13, 1.] };
            square(hud, x, y, 24. * s, edge);
            square(hud, x, y, 22. * s, bg);
            let st = if idx < SLOTS { self.inv.slot(idx) } else { open.slot(idx - SLOTS) };
            if let Some(st) = st {
                self.gear_icon(hud,x,y,32.*s,st);
                if st.max_durability() > 0 {
                    Self::draw_durability_bar(hud, l + 4. * s, b - 7. * s, 40. * s, 3. * s, st.durability, st.max_durability());
                } else {
                    let amount = if ui.held == Some((idx, true)) { st.count / 2 } else { st.count };
                    count(hud, r - 4. * s, b - 4. * s, amount, s);
                }
            }
        }
        if let Some((slot, split)) = ui.held
            && let Some(st) = if slot < SLOTS { self.inv.slot(slot) } else { open.slot(slot - SLOTS) }
        {
            let (x, y) = lay.xy(lay.width - 76., lay.height - 20.);
            icon(hud, x, y, 28. * s, st.item, false);
            count(hud, x + 44. * s, y + 6. * s, if split { st.count.div_ceil(2) } else { st.count }, s);
        }
    }
}

impl Game {
    fn draw_deal(&self,hud:&mut Hud,d:barter::Deal){
        let Some(q)=self.deal_quote(d) else{return};
        let courts = &self.realm.courts;
        // the wayfarer's requests are all glimmer, so its rows show the goods
        let pedlar=self.realm.mobs.index_of(d.id).is_some_and(|m| self.realm.mobs.list[m].state.kind==Kind::Wayfarer);
        let (x,y)=(hud.w*0.5,hud.h*0.5);
        let flash=self.inv_ui.deal_flash;
        let mood=barter::mood(&q,d.give,self.inv.count(q.want),flash);
        let tint=match mood {
            barter::Mood::Pleased=>READY,
            barter::Mood::Waiting=>EDGE,
            barter::Mood::Refusing=>REFUSED,
        };
        hud.rect(x-242.,y-165.,x+242.,y+154.,[0.025,0.04,0.07,0.96]);
        for row in 0..4{
            let Some(r)=self.deal_quote(barter::Deal{row,..d}) else{continue};
            let a=x+100.*(row as f32-1.5);
            hud.hex(a,y-100.,40.,if d.row==row {GOLD}else{EDGE});
            hud.hex(a,y-100.,37.,BASE);
            icon(hud,a,y-100.,38.,if pedlar {r.offer}else{r.want},false);
            if pedlar {icon(hud,a-30.,y-78.,16.,r.want,false);}
            count(hud,a+24.,y-81.,r.need.into(),1.);
        }
        // the goods just received glow and shrink back to their pile
        if flash>0. {
            let f=flash/barter::DEAL_FLASH;
            hud.hex(x+130.,y+30.,63.+10.*f,[GOLD[0],GOLD[1],GOLD[2],f]);
        }
        for (a,item,n) in [(x-130.,q.want,d.give),(x+130.,q.offer,q.count)]{
            hud.hex(a,y+30.,63.,tint);
            hud.hex(a,y+30.,59.,BASE);
            icon(hud,a,y+30.,64.,item,false);
            count(hud,a+34.,y+62.,n.into(),1.5);
        }
        let score=courts.merchant(d.id).and_then(|t| courts.records.get(&t)).map_or(0,|c| c.score(""));
        for j in (-2i8..=2).filter(|_| !pedlar) {
            let color=if j==score/6 {if score<0 {REFUSED}else{GOLD}}else{EDGE};
            hud.hex(x+j as f32*15.,y+110.,if j==score/6 {8.}else{5.},color);
        }
        for i in 0..4 {hud.hex(x+100.+20.*i as f32,y+112.,7.,if i<q.left{GOLD}else{EDGE});}
        count(hud,x-116.,y+119.,self.inv.count(q.want) as u16,1.6);
        draw_face(hud,x,y,mood,tint);
    }
}

/// The resident's face between the two piles: a smile when pleased, a
/// straight mouth while the offer is short, a frown when refusing.
fn draw_face(hud:&mut Hud,x:f32,y:f32,mood:barter::Mood,tint:Color){
    let (eye,bend)=match mood {
        barter::Mood::Pleased=>(READY,-1.),
        barter::Mood::Waiting=>(EDGE_LIGHT,0.),
        barter::Mood::Refusing=>(tint,1.),
    };
    for sign in [-1.,1.] {hud.hex(x+sign*12.,y+24.,5.,eye);}
    for i in -3i32..=3{
        hud.hex(x+i as f32*5.,y+45.+bend*(i*i) as f32*0.65,3.5,eye);
    }
}
