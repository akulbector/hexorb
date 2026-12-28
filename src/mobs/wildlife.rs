use super::*;
use crate::defs::biomes::*;

pub(super) fn choose(b:Biome,cave:bool,dark:bool,tired:bool,r:f32)->Option<Kind> {
    Some(match () {
        _ if cave && r<0.26 => Kind::Foldbat,
        _ if cave && r<0.52 => Kind::Cragclasp,
        _ if cave => return None,
        _ if dark && tired && r<0.3 => Kind::Veilhook,
        _ if b==SUN_DUNES && dark && r<0.63 => Kind::Sandfin,
        _ if b==MIRE_FEN && r<0.42 => Kind::Reedfrog,
        _ if matches!(b,MIRE_FEN|MEADOW|BOREAL) && dark && r<0.18 => Kind::Wickfly,
        _ if b==MEADOW && !dark && r<0.22 => Kind::Petalwing,
        _ => return None,
    })
}

pub(super) fn motion(m:&mut Mob,w:&World,dist:f32,speed:f32,vy:Option<f32>,dt:f32)->(f32,Option<f32>) {
    let t=m.body.tile;
    let k=m.body.y.floor() as i32;
    match m.state.kind {
        Kind::Cragclasp if dist>3. && w.get(t,k+1).is_solid() => return (0.,Some(0.)),
        Kind::Sandfin if m.state.burrow>0. || (matches!(w.get(t,k-1),world::SAND|world::RED_SAND) && dist>2.5) => {
            m.state.burrow=(m.state.burrow+dt)%4.;
            if m.state.burrow<2.5 && dist>2.5 && matches!(w.get(t,w.surface_height(t)),world::SAND|world::RED_SAND) {
                let q=m.body.translate(w,m.state.heading*speed*dt);
                m.state.heading=q*m.state.heading;
                m.body.y=w.surface_height(m.body.tile) as f32+0.55;
                return (0.,Some(0.));
            }
            if m.state.burrow<2.5 { m.state.burrow=2.5; }
            m.body.y=m.body.y.max(w.surface_height(t) as f32+1.01);
            if m.state.burrow<3.99 { return (speed,vy); }
        }
        Kind::Reedfrog if m.body.on_ground && m.state.think<0.12 => m.body.vy=5.,
        Kind::Foldbat|Kind::Wickfly|Kind::Petalwing|Kind::Veilhook => {
            let height=if m.state.kind==Kind::Foldbat { 3 } else { 1 };
            let near=(1..=height).any(|h| w.get(t,k-h).is_solid());
            return (speed,Some(if near && !w.get(t,k+1).is_solid() {1.4} else {-0.8}));
        }
        _=>{}
    }
    m.state.burrow=0.;
    (speed,vy)
}

#[test]
fn wildlife_depends_on_place_time_and_rest() {
    assert_eq!(choose(MEADOW,false,true,true,0.1),Some(Kind::Veilhook));
    assert_eq!(choose(MEADOW,false,true,false,0.1),Some(Kind::Wickfly));
    assert_eq!(choose(MEADOW,false,false,false,0.1),Some(Kind::Petalwing));
    assert_eq!(choose(MIRE_FEN,false,false,false,0.1),Some(Kind::Reedfrog));
    assert_eq!(choose(SUN_DUNES,false,true,false,0.1),Some(Kind::Sandfin));
    assert_eq!(choose(MEADOW,true,false,false,0.1),Some(Kind::Foldbat));
    assert_eq!(choose(MEADOW,true,false,false,0.4),Some(Kind::Cragclasp));
}
