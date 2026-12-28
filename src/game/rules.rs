use super::*;
use crate::net::Msg;

const NAMES: [&str; 8] = ["Keep items", "Creature griefing", "Fire spread", "Daylight cycle",
    "Weather cycle", "Hostile creatures", "Natural healing", "PvP"];
const LEVELS: [&str; 4] = ["Peaceful","Easy","Normal","Hard"];

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct Rules(pub u16);
impl Default for Rules { fn default() -> Self { Self(127 | 2 << 8) } }
impl Rules {
    pub fn bits(self, pvp: bool) -> u16 { self.0 & !128 | (pvp as u16) << 7 }
    pub fn on(self, i: usize) -> bool { self.0 & (1 << i) != 0 }
    fn level(self) -> usize { ((self.0 >> 8) & 3) as usize }
    pub fn hostiles(self) -> bool { self.on(5) && self.level() > 0 }
    pub fn damage(self) -> f32 { [0.5,0.7,1.,1.4][self.level()] }
    pub fn hunger(self) -> f32 { [0.,0.65,1.,1.3][self.level()] }
    pub fn rate(self) -> f32 { [1.,0.7,1.,1.45][self.level()] }
    fn toggle(&mut self, i: usize) {
        if i < 8 { self.0 ^= 1 << i; } else { self.0 = (self.0 + 256) & 1023; }
    }
}

#[derive(Default)]
pub(crate) struct Page {
    pub open: bool,
    pub pointer: (f32,f32),
    pub size: (f32,f32),
}
fn cell((w,h): (f32,f32), i: usize) -> [f32;4] {
    let d = (w/4.).min(h/5.).min(110.);
    let x = w*0.5 + (i%3) as f32*d - d*1.45;
    let y = h*0.5 + (i/3) as f32*d - d*1.85;
    [x,y,x+d*0.9,y+d*0.9]
}
impl Page {
    pub fn click(&mut self, size: (f32,f32), rules: &mut Rules, x:f32,y:f32) {
        if let Some(i) = (0..9).find(|&i| crate::menu::hit_rect(cell(size,i),x,y)) {
            rules.toggle(i);
        } else if crate::menu::hit_rect(cell(size,10),x,y) { self.open=false; }
    }
    pub fn draw(&self,hud:&mut Hud,rules:Rules) {
        let size = (hud.w,hud.h);
        hud.rect(0.,0.,hud.w,hud.h,[0.02,0.04,0.08,0.95]);
        hud.pointer=Some(self.pointer);
        for (i,item) in [craft::CARRYSACK.0,14,266,craft::DAYWHEEL.0,95,190,122,30,251].into_iter().enumerate() {
            let [x,y,u,v] = cell(size,i);
            let d = u-x;
            let level = rules.level();
            let color = if i==8 { [[0.14,0.45,0.32,1.],[0.20,0.44,0.59,1.],[0.61,0.43,0.16,1.],[0.66,0.18,0.12,1.]][level] }
                else if rules.on(i) { [0.13,0.43,0.30,1.] } else { [0.30,0.18,0.20,1.] };
            hud.rect(x,y,u,v,color);
            Game::draw_item_icon(hud,x+d*0.14,y+d*0.09,d*0.72,Item(item));
            let n = if i==8 {level+1} else if rules.on(i) {1} else {0};
            for j in 0..n {
                let a=x+d*(0.5+0.18*(j as f32-n as f32/2.));
                hud.rect(a,v-d*0.12,a+d*0.14,v-d*0.05,[1.,0.92,0.55,1.]);
            }
            hud.hover(x+d/2.,y+d/2.,d/2.,if i==8 {LEVELS[level]} else {NAMES[i]});
        }
        crate::menu::draw_button(hud,cell(size,10),"Back",false,false);
        hud.show_hint();
    }
}

fn matches_name(name:&str, arg:&str) -> bool { name.replace(' ',"").eq_ignore_ascii_case(&arg.replace('_',"")) }

impl Game {
    pub(super) fn set_rules(&mut self, bits:u16) {
        self.rules = Rules(bits & 1023);
        self.pvp = self.rules.on(7);
        if let Role::Host(h)=&mut self.role {
            h.pvp=self.pvp;
            for c in &mut h.clients { c.conn.send(&Msg::Rules(self.rules.0)); }
        }
    }

    pub(super) fn admin(&mut self, line:&str) -> bool {
        let words: Vec<_> = line.split_whitespace().collect();
        let mut rules=Rules(self.rules.bits(self.pvp));
        match words.as_slice() {
            ["/difficulty", arg] => if let Some(i)=LEVELS.iter().position(|s| matches_name(s,arg)) {
                self.set_rules((rules.0 & 255) | (i as u16)<<8);
                return true;
            },
            ["/rule", name, value] => if let Some(i)=NAMES.iter().position(|s| matches_name(s,name))
                && let Ok(on)=value.parse::<bool>() {
                if rules.on(i)!=on { rules.toggle(i); }
                self.set_rules(rules.0);
                return true;
            },
            ["/give", name, rest @ ..] if rest.len()<=1 => {
                let found = name.parse().ok().and_then(Item::known).or_else(||
                    craft::ITEMS.iter().position(|d| matches_name(d.name,name)).map(|i| Item(i as u16)));
                if let Some(item)=found.filter(|&i| i!=NOTHING)
                    && let Ok(n @ 1..=4096)=rest.first().unwrap_or(&"1").parse::<u32>() {
                    if self.inv.add(item,n)>0 { self.chat.push("Inventory full".into()); }
                    return true;
                }
            }
            ["/mode", mode @ ("creative"|"survival"|"spectator")] => {
                if *mode=="spectator" {
                    self.leave_cart();
                    self.leave_raft();
                    self.spectator=true;
                    self.player.flying=true;
                    self.say("Spectator");
                } else {
                    self.apply_mode(*mode=="creative");
                    if let Role::Host(h)=&mut self.role {
                        for c in &mut h.clients { c.conn.send(&Msg::Mode(self.creative)); }
                    }
                }
                return true;
            }
            ["/spawnpoint"] if self.realm.id == crate::defs::realms::RealmId::SURFACE => {
                self.spawn=(self.player.up(),self.player.body.y);
                return true;
            }
            ["/kick", name] => if let Role::Host(h)=&self.role
                && let Some(c)=h.clients.iter().find(|c| matches_name(&c.name,name)) {
                self.host_remove(c.id,"Kicked");
                return true;
            },
            ["/summon", name] => if let Some(&kind)=Kind::ALL.iter().find(|k| matches_name(k.name(),name)) {
                let t=self.realm.world.grid.locate(self.ahead(3.,0.));
                let k=self.player.body.y.floor() as i32;
                if (k-2..=k+3).any(|y| self.realm.world.get(t,y-1).is_solid() && self.realm.summon(kind,&self.player.body,(t,y))) { return true; }
            },
            _ => return false,
        }
        self.chat.push("Check command".into());
        true
    }

    pub(super) fn observe(&mut self,input:Input,dt:f32) {
        let w=&self.realm.world;
        if std::mem::take(&mut self.pending_attack) {
            let eye=self.player.eye_world(w.spec());
            let aim=self.player.look_dir();
            self.follow=self.remotes.iter().filter_map(|p| {
                let v=p.feet+p.up-eye;
                let d=v.dot(aim);
                (d>0. && (v-d*aim).length()<0.85).then_some((d,p.id))
            }).min_by(|a,b| a.0.total_cmp(&b.0)).map(|(_,id)| id);
        }
        self.pending_place=false;
        if input.down { self.follow=None; }
        if let Some(p)=self.remotes.iter().find(|p| Some(p.id)==self.follow) {
            self.player=Player::new(w,p.up,p.y);
            self.player.heading=p.heading;
            self.player.pitch=p.pitch;
        } else {
            self.follow=None;
            let p=&mut self.player;
            let speed=dt*if input.sprint { 30. } else { 12. };
            let q=p.body.translate(w,(input.forward*p.heading+input.strafe*p.heading.cross(p.up()))*speed);
            p.heading=q*p.heading;
            p.body.y=(p.body.y+speed*((input.jump as i8-input.down as i8) as f32)).clamp(1.,w.spec().layers as f32+32.);
        }
        self.player.flying=true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_and_commands() {
        let mut g=Game::new(World::flat(Grid::new(PlanetSpec::new(40)),50),GameOpts{smoke:true});
        for name in NAMES {
            assert!(g.admin(&format!("/rule {} false",name.replace(' ',"_"))));
        }
        assert_eq!(g.rules.0&255,0);
        g.admin("/difficulty peaceful");
        assert!(!g.rules.hostiles());
        g.admin("/difficulty hard");
        assert!(g.rules.damage()>1. && g.rules.hunger()>1. && g.rules.rate()>1.);
        g.admin("/give stone 4");
        assert!(g.inv.slots().iter().flatten().any(|s| s.item==craft::STONE));
        g.admin("/mode spectator");
        let y=g.player.body.y;
        g.observe(Input{down:true,..Input::none()},0.25);
        assert!(g.player.body.y<y && g.spectator);
        g.admin("/mode survival");
        assert!(!g.spectator);
        g.respawn();
        assert!(g.inv.slots().iter().all(Option::is_none));
    }

    #[test]
    fn rules_grid_and_pause_pages_work_at_two_sizes() {
        let mut g=Game::new(World::flat(Grid::new(PlanetSpec::new(40)),40),GameOpts{smoke:true});
        for size in [(800.,600.),(1280.,720.)] {
            g.screen=size;
            g.open_pause();
            g.pause_click(size.0-55.,25.);
            assert!(g.rules_page.open);
            let mut hud=Hud::from_buf(Vec::new(),size.0,size.1);
            for i in 0..9 {
                let [l,t,r,b]=cell(size,i);
                let (x,y)=((l+r)/2.,(t+b)/2.);
                let before=g.rules;
                g.pause_hover(x,y);
                g.draw_pause(&mut hud);
                g.pause_click(x,y);
                assert_ne!(g.rules,before);
            }
            g.pause_key(KeyCode::Escape);
            assert!(!g.rules_page.open);
            g.pause_click(50.,25.);
            assert!(g.stats.open);
            g.draw_pause(&mut hud);
            g.pause_key(KeyCode::Escape);
            assert!(g.pause_open && !g.stats.open);
            g.close_pause();
        }
    }

    #[test]
    fn leaving_spectator_or_loading_inside_rock_moves_player_to_free_space() {
        let mut g = Game::new(World::flat(Grid::new(PlanetSpec::new(40)), 50), GameOpts { smoke: true });
        g.admin("/mode spectator");
        g.player.body.y = 30.0;
        assert!(g.player.body.overlaps(&g.realm.world, g.player.body.dir, g.player.body.tile, g.player.body.y));
        g.admin("/mode survival");
        assert!(!g.spectator);
        assert!(
            !g.player.body.overlaps(&g.realm.world, g.player.body.dir, g.player.body.tile, g.player.body.y),
            "leaving spectator in deep rock must place player in free space"
        );
        g.admin("/mode spectator");
        g.player.body.y = 28.0;
        g.admin("/mode creative");
        assert!(
            !g.player.body.overlaps(&g.realm.world, g.player.body.dir, g.player.body.tile, g.player.body.y),
            "leaving spectator into creative must place player in free space"
        );
        let mut st = g.save_state();
        let buried = g.player.body.dir * g.realm.world.spec().radius(25.0);
        st.player[0..3].copy_from_slice(&buried.to_array());
        g.spectator = false;
        g.apply_save_state(&st, false);
        assert!(
            !g.player.body.overlaps(&g.realm.world, g.player.body.dir, g.player.body.tile, g.player.body.y),
            "loading a save trapped in rock must place player in free space"
        );
    }
}
