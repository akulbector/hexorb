//! The two input slots point into the pack. Closing the bench or losing
//! the connection never leaves an item in a temporary inventory.
use super::*;
use craft::boon::{Boon,offers};
use crate::net::InvAction;
use experience::LEVEL;

pub(super) fn imprint(w: &World, body: &player::Body, inv: &mut Inventory, v: &mut world::Vitals,
                      cell: world::Cell, slot: usize, offer: usize) -> bool {
    if !w.is_cell(cell) || w.voxel_at(cell).block() != world::FACET_BENCH
        || !craft::station_in_reach(w,body.tile,body.y,w.cell_of(cell)) { return false; }
    let Some(mut gear) = inv.slot(slot).filter(|s| s.mark.is_none()) else { return false };
    let Some(mark) = offers(w.seed,gear.item).nth(offer) else { return false };
    if v.xp < mark.cost()*LEVEL || !inv.remove(craft::STAR_GRIT,1) { return false; }
    v.xp -= mark.cost()*LEVEL;
    gear.mark = Some(mark);
    let mut slots = *inv.slots();
    slots[slot] = Some(gear);
    inv.set_slots(slots);
    true
}

fn picture(boon: Boon) -> Item {
    use Boon::*;
    match boon {
        Cut => craft::GLIMMER_PICK, Vein => craft::GLIMMER, Edge => craft::IRON_SWORD,
        Push => craft::PUSHER, Tempo => craft::FEATHER, Shell => craft::IRON_CUIRASS,
        Air => craft::WATER_PAIL, Mend => craft::IRON_BAR, Brace => craft::SHIELD, Draw => craft::BOW,
        Forked => craft::ARROW, Skewer => craft::CRANK_BOW,
        Recall => craft::TIDE_SPEAR, Stormcall => craft::LIGHTNING_ROD,
    }
}

pub(super) fn pack(i: usize) -> (f32,f32) { if i == craft::OFF_HAND { return (232., -103.); } ((i%10) as f32*52.-234.,(i/10) as f32*52.-10.) }
fn choice(i: usize) -> (f32,f32) { (i as f32*94.-50.,-101.) }

impl Game {
    pub(super) fn open_bench(&mut self, at: (u32,i32)) {
        self.open_inventory(inv_ui::InvFocus::Craft);
        self.inv_ui.bench = Some(self.realm.world.cell_index(at.0,at.1));
        self.ungrab = true;
    }

    pub(super) fn bench_click(&mut self, cell: world::Cell, x: f32, y: f32) {
        let (w,h) = self.screen;
        let s = text::ui_scale(w,h);
        let hit = |(a,b): (f32,f32), r: f32| ((x-w/2.)/s-a).abs() < r && ((y-h/2.)/s-b).abs() < r;
        if let Some(i) = (0..craft::SLOTS).find(|&i| hit(pack(i),24.)) {
            self.inv_ui.slot_cursor = i;
            return;
        }
        let Some(offer) = (0..3).find(|&i| hit(choice(i),40.)) else { return };
        let slot = self.inv_ui.slot_cursor;
        if self.role.is_guest() {
            self.send_inv_action(InvAction::Imprint{cell,slot:slot as u8,offer:offer as u8});
        } else if imprint(&self.realm.world,&self.player.body,&mut self.inv,&mut self.needs.vitals,cell,slot,offer) {
            self.audio.play(Sfx::Craft);
        }
    }

    pub(super) fn gear_icon(&self, hud: &mut Hud, x: f32, y: f32, size: f32, st: craft::Stack) {
        let start = hud.v.len();
        match self.live_pixels(st.item) {
            Some(p) => super::hud::draw_pixels(hud, x - size / 2., y - size / 2., size, &p),
            None => Self::draw_item_icon(hud,x-size/2.,y-size/2.,size,st.item),
        }
        hud.hover(x, y, size * 0.68, st.item.name());
        if st.mark.is_some() {
            for v in &mut hud.v[start..] {
                let phase = (v.pos[0]*hud.w-v.pos[1]*hud.h)*0.06-self.time*3.;
                let a = 0.36*phase.sin().max(0.).powi(3);
                for (c,t) in v.color.iter_mut().zip([0.77,0.68,1.]) { *c += (t-*c)*a; }
            }
        }
        if st.charge != 0 {
            let r = (size * 0.14).max(3.0);
            let px = x + size * 0.34;
            let py = y - size * 0.34;
            hud.rect(px - r, py - r, px + r, py + r, [0.35, 0.96, 0.56, 0.95]);
        }
    }

    pub(super) fn draw_bench(&self, hud: &mut Hud) {
        let (x,y,s) = (hud.w/2.,hud.h/2.,hud.scale);
        let gold = [1.,0.83,0.38,1.];
        let green = [0.55,1.,0.58,1.];
        let base = [0.10,0.14,0.21,1.];
        let xp = self.needs.vitals.xp/LEVEL;
        let grit = self.inv.count(craft::STAR_GRIT);
        let slot = self.inv_ui.slot_cursor;
        let gear = self.inv.slot(slot);
        hud.rect(x-280.*s,y-210.*s,x+280.*s,y+192.*s,[0.025,0.04,0.07,0.97]);
        hud.text(x-255.*s,y-185.*s,"Facet bench",2.3*s,gold);
        hud.text(x+155.*s,y-185.*s,&format!("{xp}"),2.*s,green);
        for i in 0..craft::SLOTS {
            let (a,b) = pack(i);
            let (u,v) = (x+a*s,y+b*s);
            hud.rect(u-24.*s,v-24.*s,u+24.*s,v+24.*s,if i==slot {gold} else {base});
            if let Some(st) = self.inv.slot(i) { self.gear_icon(hud,u,v,34.*s,st); }
        }
        for a in [-222.,-151.] {
            hud.rect(x+(a-30.)*s,y-131.*s,x+(a+30.)*s,y-71.*s,base);
        }
        Self::draw_item_icon(hud,x-171.*s,y-121.*s,40.*s,craft::STAR_GRIT);
        hud.text(x-150.*s,y-84.*s,&grit.to_string(),1.5*s,if grit>0 {green} else {gold});
        let Some(st) = gear else { return };
        self.gear_icon(hud,x-222.*s,y-101.*s,42.*s,st);
        if let Some(mark) = st.mark {
            hud.text(x-80.*s,y-108.*s,&mark.label(),2.*s,gold);
            return;
        }
        for (i,m) in offers(self.realm.world.seed,st.item).enumerate() {
            let (a,b) = choice(i);
            let (u,v) = (x+a*s,y+b*s);
            let color = if xp>=m.cost() && grit>0 {green} else {[1.,0.48,0.38,1.]};
            hud.rect(u-41.*s,v-42.*s,u+41.*s,v+42.*s,base);
            Self::draw_item_icon(hud,u-17.*s,v-36.*s,34.*s,picture(m.boon));
            let name = m.label();
            hud.text(u-Hud::text_width(&name,1.5*s)/2.,v+4.*s,&name,1.5*s,[1.;4]);
            hud.text(u-5.*s,v+22.*s,&m.cost().to_string(),1.8*s,color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::boon::Mark;

    fn gear(item: Item, boon: Boon) -> Inventory {
        let mut inv = Inventory::new();
        let mut st = craft::Stack::new(item,1).unwrap();
        st.mark = Some(Mark{boon,rank:2});
        inv.add_stack(st);
        if item.def().wear.is_some() { inv.equip(0); }
        inv
    }

    #[test]
    fn each_boon_changes_its_rule() {
        use Boon::*;
        let pick = craft::IRON_PICK;
        assert!(gear(pick,Cut).dig_seconds(0,world::STONE) < craft::dig_time(world::STONE,pick));
        assert_eq!(gear(pick,Vein).extra_ore(0,world::ORE),2);
        assert_eq!(gear(pick,Vein).extra_ore(0,world::STONE),0);
        let sword = craft::IRON_SWORD;
        let hit = |b| combat::armed(&gear(sword,b),0,false,Vec3::Y);
        assert!(hit(Edge).damage > hit(Push).damage);
        assert!(hit(Push).knockback > hit(Edge).knockback);
        assert!(gear(sword,Tempo).cooldown(0) < sword.def().attack_cooldown);
        let helm = craft::IRON_HELM;
        assert!(gear(helm,Air).air_time(1.) < 1.);
        assert!(combat::absorb(&mut gear(helm,Shell),8.).0 < combat::absorb(&mut gear(helm,Air),8.).0);
        let mut inv = gear(pick,Mend);
        inv.damage_slot(0,9);
        assert!(inv.mend(6));
        assert_eq!(inv.slot(0).unwrap().durability,pick.def().durability-5);
    }

    #[test]
    fn a_fixed_offer_spends_grit_and_levels_once() {
        let mut w = World::flat(Grid::new(PlanetSpec::default_size()),50);
        let t = w.grid.locate(Vec3::Y);
        let cell = w.cell_index(t,51);
        w.set_edit(t,51,world::FACET_BENCH);
        let p = Player::new(&w,w.grid.center(t),52.);
        let mut inv = Inventory::new();
        inv.add(craft::IRON_PICK,1);
        let list = || offers(w.seed,craft::IRON_PICK).collect::<Vec<_>>();
        let first = list();
        assert_eq!(first,list());
        assert_eq!(first.len(),3);
        let mut v = world::Vitals{xp:5*LEVEL+3,..Default::default()};
        let buy = |inv: &mut Inventory,v: &mut world::Vitals| imprint(&w,&p.body,inv,v,cell,0,0);
        assert!(!buy(&mut inv,&mut v));
        inv.add(craft::STAR_GRIT,2);
        assert!(!buy(&mut inv,&mut world::Vitals::default()));
        assert!(buy(&mut inv,&mut v));
        assert!(!buy(&mut inv,&mut v));
        assert_eq!(inv.slot(0).unwrap().mark,Some(first[0]));
        assert_eq!(inv.count(craft::STAR_GRIT),1);
        assert_eq!(v.xp,(5-first[0].cost())*LEVEL+3);
    }
}
