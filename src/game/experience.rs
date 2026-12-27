use super::*;
use crate::net::NetEntity;
use player::Body;

pub const LEVEL: u32 = 24;
/// Entity kind of a mote; creature kinds count up from 0 and the other
/// entity kinds count down from 255.
pub(super) const MOTE: u16 = 252;
const LIMIT: usize = 512;
/// Seconds an uncollected mote lasts.
const MOTE_LIFE: f32 = 180.;

pub enum Source { Ore, Kiln, Hunt, Birth, Fish, Trade, Keeper }

impl Source {
    fn points(self) -> u32 {
        match self {
            Self::Ore => 3, Self::Kiln => 2, Self::Hunt => 7,
            Self::Birth => 5, Self::Fish => 4, Self::Trade => 6,
            Self::Keeper => 160,
        }
    }
}

struct Mote { pos: Vec3, points: u32, age: f32 }

#[derive(Default)]
pub struct Motes(Vec<Mote>);

impl Motes {
    fn spawn(&mut self, pos: Vec3, points: u32) {
        if points == 0 { return; }
        if self.0.len() == LIMIT { self.0.swap_remove(0); }
        self.0.push(Mote { pos, points, age: 0. });
    }

    pub fn give(&mut self, pos: Vec3, source: Source) { self.spawn(pos, source.points()); }

    pub fn death(&mut self, w: &World, b: &Body, v: &mut world::Vitals) {
        self.spawn(b.world_at(w.spec(),0.5), std::mem::take(&mut v.xp)/2);
    }

    pub fn mine(&mut self, w: &World, (t,k): (u32,i32), b: world::Block) {
        if craft::boon::ore(b) {
            self.give(w.grid.center(t)*w.spec().radius(k as f32+0.5), Source::Ore);
        }
    }

    pub fn craft(&mut self, w: &World, b: &Body, recipe: &craft::Recipe) {
        if recipe.station == Some(world::FURNACE) {
            self.give(b.world_at(w.spec(),0.6), Source::Kiln);
        }
    }

    // Guests draw motes but never collect them, so only a save carries
    // each mote's value and age.
    pub fn snapshots(&self, saving: bool) -> impl Iterator<Item=NetEntity> + '_ {
        self.0.iter().enumerate().map(move |(i,m)| {
            let mut w = crate::net::W::default();
            if saving {
                w.u32(m.points);
                w.f32(m.age);
            }
            NetEntity { id: 0x70000000 + i as u32, kind: MOTE, pos: m.pos.into(), heading: [0.;3], body: w.0 }
        })
    }

    /// Put back a saved mote. Returns whether `e` was one, even a damaged
    /// one, which is skipped.
    pub fn restore(&mut self, e: &NetEntity) -> bool {
        if e.kind != MOTE {
            return false;
        }
        let mut r = crate::net::R::new(&e.body);
        let (Ok(points), Ok(age)) = (r.u32(), r.f32()) else { return true };
        let pos = Vec3::from(e.pos);
        if r.done() && pos.is_finite() && pos.length_squared() > 1. && (0. ..MOTE_LIFE).contains(&age) && points > 0 {
            self.spawn(pos, points);
            if let Some(m) = self.0.last_mut() { m.age = age; }
        }
        true
    }

    pub fn receive(&mut self, entities: &[NetEntity]) {
        self.0.clear();
        for e in entities.iter().filter(|e| e.kind == MOTE).take(LIMIT) {
            let pos = Vec3::from(e.pos);
            if pos.is_finite() && pos.length_squared() > 1. && pos.length_squared().is_finite() { self.spawn(pos,1); }
        }
    }

    pub fn mesh(&self, spec: &PlanetSpec, time: f32, out: &mut Vec<mesh::Vertex>) {
        for m in &self.0 {
            let up = m.pos.normalize();
            let (x,z) = planet::tangent_frame(up);
            let y = spec.layer_of_radius(m.pos.length());
            let s = spec.radius(y+1.) - spec.radius(y);
            let mid = m.pos + up*s*(0.14+0.09*(time*5.+m.pos.x).sin());
            mesh::push_cube(out,mid,[x,up,z].map(|a| a*s*0.075),world::SIGNAL_LAMP_LIT.material());
        }
    }
}

impl realm::Realm {
    pub(super) fn tend(&mut self, inv: &mut Inventory, slot: usize, body: &Body, id: u32, key: mobs::OwnerKey) -> bool {
        if inv.hotbar_item(slot) == craft::NOTHING && self.storage.loaded_pack(id) {
            return false;
        }
        let before = self.mobs.list.len();
        let done = self.mobs.tend(&self.world,inv,slot,body,id,key);
        if let Some(kid) = self.mobs.list.get(before) {
            self.motes.give(kid.body.world_at(self.world.spec(),0.5), Source::Birth);
        }
        done
    }
}

impl Game {
    pub(super) fn collect_motes(&mut self, dt: f32) {
        if self.role.is_guest() || self.realm.motes.0.is_empty() { return; }
        let here = self.realm.id;
        let spec = self.realm.world.spec();
        let me = (!self.visiting).then(|| self.player.body.world_at(spec,0.8));
        let role = &mut self.role;
        self.realm.motes.0.retain_mut(|m| {
            m.age += dt;
            if m.age > MOTE_LIFE { return false; }
            if m.age < 0.45 { return true; }
            let mut nearest = me.map(|pos| (pos.distance_squared(m.pos),pos,None));
            if let Role::Host(h) = &*role {
                for (i,c) in h.clients.iter().enumerate() {
                    if c.realm != here { continue; }
                    let Some(b) = &c.body else { continue };
                    let p = b.world_at(spec,0.8);
                    let d = p.distance_squared(m.pos);
                    if nearest.is_none_or(|n| d < n.0) { nearest = Some((d,p,Some(i))); }
                }
            }
            let Some((d,p,guest)) = nearest else { return true };
            let y = spec.layer_of_radius(p.length());
            let s = spec.radius(y+1.) - spec.radius(y);
            if d > (8.*s).powi(2) { return true; }
            if d > (0.5*s).powi(2) {
                m.pos += (p-m.pos).normalize()*dt*6.*s;
                return true;
            }
            if let (Some(i),Role::Host(h)) = (guest,&mut *role) {
                let c = &mut h.clients[i];
                c.needs.vitals.xp = c.needs.vitals.xp.saturating_add(m.points);
                if c.inv.mend(m.points) { c.sync_inventory(); }
            } else {
                self.needs.vitals.xp = self.needs.vitals.xp.saturating_add(m.points);
                self.inv.mend(m.points);
            }
            false
        });
    }

    pub(super) fn draw_xp(&self, hud: &mut Hud, top: f32) {
        let xp = self.needs.vitals.xp;
        let (x,s) = (hud.w/2.,hud.scale);
        let y = top-12.*s;
        let green = [0.55,1.,0.58,1.];
        hud.rect(x-222.*s,y,x+222.*s,y+4.*s,[0.02,0.06,0.04,0.8]);
        hud.rect(x-222.*s,y,x+(-222.+444.*(xp%LEVEL) as f32/LEVEL as f32)*s,y+4.*s,green);
        let mut buf = [0u8; 12];
        let n = fmt_u32(xp / LEVEL, &mut buf);
        hud.text(x-226.*s-Hud::text_width(n,1.4*s),y-3.*s,n,1.4*s,green);
    }
}

fn fmt_u32(mut v: u32, buf: &mut [u8; 12]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 { break; }
    }
    std::str::from_utf8(&buf[i..]).unwrap_or("0")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mining_smelting_breeding_and_hostiles_spawn_motes() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::default_size()),50),GameOpts{smoke:true});
        g.player = Player::new(&g.realm.world,Vec3::Y,51.);
        let t = g.player.body.tile;
        let near = g.realm.world.grid.neighbors(t)[0];
        g.realm.world.set_edit(near,51,world::IRON_ORE);
        g.inv.add(craft::GLIMMER_PICK,1);
        g.target = Some(((near,51),None));
        g.mouse_left = true;
        g.dig_block(8.);
        assert_eq!(g.realm.motes.0[0].points,3);
        g.realm.world.set_edit(near,51,world::FURNACE);
        g.inv.add(craft::RAW_IRON,1);
        g.inv.add(craft::PLANKS,1);
        let recipe = RECIPES.iter().position(|r| r.output.0==craft::IRON_BAR && r.cells.contains(&craft::PLANKS)).unwrap();
        assert!(g.craft(recipe));
        assert_eq!(g.realm.motes.0[1].points,2);
        let mut inv = Inventory::new();
        inv.add(Kind::Cow.lure().unwrap(),2);
        for _ in 0..2 {
            let i = g.realm.mobs.spawn(&g.realm.world,Kind::Cow,g.player.up(),g.player.body.y);
            let id = g.realm.mobs.list[i].id;
            assert!(g.realm.tend(&mut inv,0,&g.player.body,id,0));
        }
        assert_eq!(g.realm.motes.0[2].points,5);
        let i = g.realm.mobs.spawn(&g.realm.world,Kind::Gloomstalker,g.player.up(),g.player.body.y);
        g.realm.mobs.list[i].state.health = 0.;
        g.update_mobs(STEP,false);
        assert_eq!(g.realm.motes.0[3].points,7);
    }

    #[test]
    fn rewards_drift_and_death_halves_the_total() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::default_size()),50),GameOpts{smoke:true});
        let p = g.player.body.world_at(g.realm.world.spec(),0.8);
        let mut motes = Motes::default();
        for source in [Source::Ore,Source::Kiln,Source::Hunt,Source::Birth,Source::Fish,Source::Trade] {
            motes.give(p + g.player.up()*2.,source);
        }
        g.realm.motes = motes;
        for _ in 0..120 { g.collect_motes(STEP); }
        assert_eq!(g.needs.vitals.xp,27);
        g.respawn();
        assert_eq!(g.needs.vitals.xp,0);
        assert_eq!(g.realm.motes.0[0].points,13);
        let mut guest = Motes::default();
        guest.receive(&g.realm.motes.snapshots(false).collect::<Vec<_>>());
        assert_eq!(guest.0.len(),1);
    }

    #[test]
    fn motes_on_the_ground_come_back_after_a_reload() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::default_size()),50),GameOpts{smoke:true});
        let p = g.player.body.world_at(g.realm.world.spec(),0.8) + g.player.up()*30.;
        g.realm.motes.give(p,Source::Hunt);
        g.realm.motes.0[0].age = 40.;
        let saved = g.realm.saved_entities();
        g.realm.motes = Motes::default();
        g.realm.restore_entities(&saved);
        let m = &g.realm.motes.0[0];
        assert_eq!((m.points,m.age,m.pos),(7,40.,p));
        let good = saved.iter().find(|e| e.kind==MOTE).unwrap().clone();
        let mut motes = Motes::default();
        for body in [vec![], vec![1,0,0,0], [0u32.to_le_bytes(),1f32.to_le_bytes()].concat(), [3u32.to_le_bytes(),f32::NAN.to_le_bytes()].concat(), [3u32.to_le_bytes(),999f32.to_le_bytes()].concat()] {
            assert!(motes.restore(&NetEntity{body,..good.clone()}));
        }
        assert!(motes.restore(&NetEntity{pos:[f32::INFINITY;3],..good.clone()}));
        assert!(motes.0.is_empty(), "damaged motes are skipped");
        assert!(!motes.restore(&NetEntity{kind:MOTE+1,..good}));
    }
}
