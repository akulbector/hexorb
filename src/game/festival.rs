use super::*;
use crate::{defs::items::festival::{code,colour},net::Msg,particles::ParticleShape::Spark};

pub(super) struct Burst {
    pub age:f32,
    pos:Vec3,
    code:u8,
    realm:crate::defs::realms::RealmId,
}

fn spoke(i:usize,bloom:bool)->Vec3 {
    let a=std::f32::consts::TAU*i as f32/48.;
    let z=if bloom { (i as f32*2.4).cos()*0.9 } else { 0. };
    let r=(1.-z*z).sqrt();
    Vec3::new(a.cos()*r,a.sin()*r,z)
}

impl Game {
    pub(super) fn fire_charge(&mut self)->bool {
        let Some(code)=code(self.held()) else { return false };
        if let Role::Guest(g)=&mut self.role {
            g.conn.send(&Msg::Launch(self.hotbar as u8));
        } else {
            if !self.creative { self.inv.take_from_slot(self.hotbar,1); }
            self.launch(self.player.eye_world(self.realm.world.spec()),code);
        }
        if self.player.gliding {
            self.player.body.vel+=self.player.heading*15.;
            self.player.body.vy=7.;
        }
        true
    }

    pub(super) fn guest_charge(&mut self,id:u16,slot:usize) {
        if slot>=craft::HOTBAR_SLOTS { return; }
        let Role::Host(h)=&mut self.role else {return};
        let Some(c)=h.clients.iter_mut().find(|c| c.id==id) else {return};
        let Some(code)=code(c.inv.hotbar_item(slot)) else {return};
        let Some(body)=&c.body else {return};
        let pos=body.world_at(self.realm.world.spec(),1.5);
        if !self.creative { c.inv.take_from_slot(slot,1); c.sync_inventory(); }
        self.launch(pos,code);
    }

    pub(super) fn launch(&mut self,pos:Vec3,code:u8) {
        if code>=12 || !pos.is_finite() || pos.length_squared()<1. || self.fireworks.len()>=24 {return}
        let realm=self.realm.id;
        self.fireworks.push(Burst{pos,code,age:0.,realm});
        if let Role::Host(h)=&mut self.role {
            for c in h.clients.iter_mut().filter(|c|c.realm==realm) {
                c.conn.send(&Msg::Burst(pos.into(),code));
            }
        }
    }

    pub(super) fn show_fireworks(&mut self) {
        for f in self.fireworks.iter().filter(|f|f.realm==self.realm.id) {
            let up=f.pos.normalize();
            let (a,b)=planet::tangent_frame(up);
            let rgb=colour(f.code as usize/2);
            let t=f.age-0.85;
            if t<0. {
                for i in 0..8 {
                    let h=(f.age-i as f32*0.018).max(0.)*18.;
                    self.particles.sign(f.pos+up*h,0.15-i as f32*0.015,rgb,Spark);
                }
            } else {
                let centre=f.pos+up*(15.3-2.8*t*t);
                for i in 0..48 {
                    let s=spoke(i,f.code%2==1);
                    let v=a*s.x+b*s.y+up*s.z;
                    self.particles.sign(centre+v*(7.*t-2.*t*t),0.24*(1.-t/1.55),rgb,Spark);
                }
            }
        }
    }
}

#[test]
fn a_loaded_tube_launches_once_and_boosts_a_glide() {
    let mut g=Game::new(World::flat(Grid::new(PlanetSpec::new(40)),40),GameOpts{smoke:true});
    g.inv.add(craft::ROSE_BLOOM,1);
    g.hotbar=g.inv.find_in_hotbar(craft::ROSE_BLOOM).unwrap();
    g.player.gliding=true;
    assert!(g.fire_charge() && !g.fire_charge());
    assert!(g.player.body.vy>0.);
    assert_eq!(g.fireworks[0].code,5);
    assert_eq!(spoke(0,false).z,0.);
    assert!(spoke(0,true).z>0.);
}
