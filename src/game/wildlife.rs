use super::*;

fn night(record:&mut (u8,bool), dark:bool) -> bool {
    if dark && !record.1 { record.0=record.0.saturating_add(1); }
    record.1=dark;
    record.0>=3 && dark
}

impl Game {
    pub(super) fn check_nights(&mut self) {
        let sun=self.sun_dir();
        let mobs=&mut self.realm.mobs;
        mobs.sleepless.fill(false);
        let mut i=0;
        if !self.visiting && (!self.spectator || self.remotes.is_empty()) {
            i=1;
            mobs.sleepless[0]=night(self.nights.entry(String::new()).or_default(),self.player.up().dot(sun)< -0.05);
            mobs.hide_hook=!mobs.sleepless[0] && !self.creative;
        }
        if let Role::Host(h)=&self.role {
            for c in h.clients.iter().filter(|c| c.realm==self.realm.id) {
                if let (Some(body),Some(_))=(&c.body,&c.last) {
                    mobs.sleepless[i]=night(self.nights.entry(c.name.clone()).or_default(),body.dir.dot(sun)< -0.05);
                    i+=1;
                }
            }
        }
        if !mobs.sleepless.iter().any(|v|*v) && !self.creative { mobs.list.retain(|m| m.state.kind!=Kind::Veilhook); }
    }

    pub(super) fn release_swarm(&mut self,b:world::Block,t:u32,k:i32) {
        if b!=world::PITSTONE || !self.rules.hostiles() { return; }
        let w=&self.realm.world;
        let d=w.grid.center(t);
        let (a,b)=planet::tangent_frame(d);
        for side in [a,b,-a,-b] {
            if self.realm.mobs.list.len()>=128 { break; }
            let i=self.realm.mobs.spawn(w,Kind::Pitmote,d,k as f32+0.01);
            self.realm.mobs.list[i].body.vel=side*3.;
        }
    }
}

#[test]
fn three_nights_and_a_broken_nest() {
    let mut n=(0,false);
    for i in 1..=3 {
        assert_eq!(night(&mut n,true),i==3);
        assert_eq!(night(&mut n,true),i==3);
        assert!(!night(&mut n,false));
    }
    let mut g=Game::new(World::flat(Grid::new(PlanetSpec::new(40)),40),GameOpts{smoke:true});
    let t=g.player.body.tile;
    g.realm.world.set_edit(t,40,world::PITSTONE);
    g.break_cell((t,40));
    assert_eq!(g.realm.mobs.list.iter().filter(|m| m.state.kind==Kind::Pitmote).count(),4);
}
