//! Distances use thousandths of a block. Time counts seconds spent playing.
use super::*;
use crate::net::{R,W};
use std::collections::BTreeMap;

const ROWS:[(Option<Item>,&str,u64);8]=[
    (Some(craft::STONE_PICK),"Blocks dug",1),
    (Some(craft::LEATHER_BOOTS),"Walked",1000),
    (Some(craft::SAILWING),"Flown",1000),
    (Some(craft::RAFT),"Ridden",1000),
    (Some(craft::IRON_SWORD),"Creatures defeated",1),
    (None,"Deaths",1),
    (Some(craft::DAYWHEEL),"Days played",DAY_LENGTH as u64),
    (Some(craft::FIN),"Fishing catches",1),
];

const DEATH_SKULL: crate::defs::sprites::Grid = [
    "................",
    ".....kkkkkk.....",
    "...kkwwwwwwkk...",
    "..kwwwwwwwwwwk..",
    "..kwwwwwwwwwwk..",
    "..kwwkkwwkkwwk..",
    "..kwwkkwwkkwwk..",
    "..kwwwwwwwwwwk..",
    "...kwwwkkwwwk...",
    "....kwwwwwwk....",
    "....kwkwkwkk....",
    "....kwkwkwkk....",
    ".....kkkkkk.....",
    "................",
    "................",
    "................",
];

#[derive(Default)]
pub(super) struct Book {
    pub rows:BTreeMap<String,[u64;8]>,
    pub open:bool,
}

pub(super) fn button((w,h):(f32,f32))->[f32;4] {
    let s=text::ui_scale(w,h).min(h/480.);
    [10.*s,10.*s,112.*s,44.*s]
}

impl Book {
    pub fn for_name(&self,name:&str)->[u64;8] {
        self.rows.get(&name.to_lowercase()).copied().unwrap_or_default()
    }

    pub fn add(&mut self,name:&str,i:usize,n:u64) {
        let entry=&mut self.rows.entry(name.to_lowercase()).or_default()[i];
        *entry=entry.saturating_add(n);
    }

    pub fn travel(&mut self,name:&str,d:f32,riding:bool,flying:bool) {
        if d>0. && d<6. {
            self.add(name,if riding {3} else if flying {2} else {1},(d*1000.).round() as u64);
        }
    }

    pub fn encode(&self)->Vec<u8> {
        let mut w=W::default();
        w.u32(self.rows.len() as u32);
        for (name,values) in &self.rows {
            w.str(name);
            for n in values { w.u64(*n); }
        }
        w.0
    }

    pub fn decode(bytes:&[u8])->Result<Self,String> {
        let mut r=R::new(bytes);
        let mut out=Self::default();
        let count=r.count(64)?;
        if count>4096 {return Err("Too many players".into())}
        for _ in 0..count {
            let name=r.str()?;
            let mut values=[0;8];
            for n in &mut values { *n=r.u64()?; }
            if out.rows.insert(name,values).is_some() {return Err("Duplicate player".into())}
        }
        if !r.done() {return Err("Extra statistics".into())}
        Ok(out)
    }

    pub fn draw(&self,hud:&mut Hud,pointer:(f32,f32)) {
        let d=(hud.h/10.).min(62.*hud.scale).min(hud.w/6.);
        let x=hud.w*0.5-2.*d;
        hud.rect(0.,0.,hud.w,hud.h,[0.02,0.04,0.08,0.94]);
        hud.pointer=Some(pointer);
        crate::menu::draw_button(hud,button((hud.w,hud.h)),"Back",false,false);
        let values=self.for_name("");
        for (i,(item,name,scale)) in ROWS.into_iter().enumerate() {
            let y=hud.h*0.5+(i as f32-4.)*d;
            hud.rect(x,y,x+4.*d,y+0.94*d,[0.11,0.17,0.24,1.]);
            match item {
                Some(it) => Game::draw_item_icon(hud,x+0.1*d,y+0.07*d,0.8*d,it),
                None => {
                    let s = crate::defs::sprites::drawn(&DEATH_SKULL, &[]);
                    super::hud::draw_sprite(hud,x+0.1*d,y+0.07*d,0.8*d,&s);
                }
            }
            hud.hover(x+0.5*d,y+0.47*d,d*0.49,name);
            let label=(values[i]/scale).to_string();
            let px=Hud::fit_px(&label,d/19.,2.7*d);
            hud.text(x+3.8*d-Hud::text_width(&label,px),y+0.3*d,&label,px,[1.;4]);
        }
        hud.show_hint();
    }
}

impl Game {
    pub(super) fn count_time(&mut self) {
        self.stats.add("",6,1);
        if let Role::Host(h)=&self.role {
            for c in &h.clients { self.stats.add(&c.name,6,1); }
        }
    }
}

#[test]
fn statistics_keep_players_and_movement_separate() {
    let mut b=Book::default();
    b.travel("Ada",1.25,false,false);
    b.travel("Ada",2.5,false,true);
    b.travel("Ada",3.,true,false);
    b.travel("Ada",50.,false,false);
    b.add("",5,1);
    let bytes=b.encode();
    let restored=Book::decode(&bytes).unwrap();
    assert_eq!(restored.for_name("ADA"),[0,1250,2500,3000,0,0,0,0]);
    assert_eq!(restored.for_name("")[5],1);
    assert!(Book::decode(&bytes[..bytes.len()-1]).is_err());
}
