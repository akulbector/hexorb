//! Append a stable id and a row to creatures! below. Models use half sizes
//! and local coordinates (right, height above feet, forward). A pair mirrors
//! across the centre line, with opposite strides for left and right limbs.
use super::{items::*, looks::*};
use crate::sound::Sfx;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Behaviour {
    Wander,
    Chase,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Habitat {
    DayGrass,
    NightOrCave,
}

pub struct CreatureDef {
    pub name: &'static str,
    pub half_width: f32,
    pub height: f32,
    pub health: f32,
    pub speed: f32,
    pub behaviour: Behaviour,
    pub habitat: Habitat,
    pub call: fn(f32) -> Sfx,
    pub drops: &'static [(Item, u16, f32)],
    pub model: &'static [Part],
}

pub struct Part {
    pub center: [f32; 3],
    pub half: [f32; 3],
    pub look: Material,
    pub pair: bool,
    pub stride: f32,
}

const fn part(center: [f32; 3], half: [f32; 3], look: Material) -> Part {
    Part {
        center,
        half,
        look,
        pair: false,
        stride: 0.,
    }
}
const fn pair(center: [f32; 3], half: [f32; 3], look: Material) -> Part {
    Part {
        pair: true,
        ..part(center, half, look)
    }
}
const fn limb(center: [f32; 3], half: [f32; 3], look: Material, stride: f32) -> Part {
    Part {
        stride,
        ..pair(center, half, look)
    }
}

macro_rules! creatures {
    ($($id:literal $kind:ident $row:expr;)*) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        #[repr(u16)]
        pub enum Kind { $($kind=$id,)* }
        static ROWS:&[CreatureDef]=&[$($row,)*];
        impl Kind {
            pub const ALL:&[Kind]=&[$(Kind::$kind,)*];
            pub fn net_kind(self)->u16 { self as u16 }
            pub fn from_net_kind(k:u16)->Option<Self> { Self::ALL.get(k as usize).copied() }
            pub fn def(self)->&'static CreatureDef { &ROWS[self as usize] }
            pub fn name(self)->&'static str { self.def().name }
            pub fn hostile(self)->bool { self.def().behaviour==Behaviour::Chase }
        }
    }
}

creatures! {
    0 Mossback CreatureDef {
        name:"Mossback",half_width:0.42,height:1.,health:8.,speed:1.4,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,call:Sfx::MossbackCall,
        drops:&[(LEAVES,2,1.)],
        model:&[
            part([0.,0.5,0.],[0.38,0.22,0.5],SHELL),
            part([0.,0.76,-0.05],[0.4,0.06,0.45],MOSS),
            part([0.,0.61,0.62],[0.2,0.18,0.16],BEAK),
            pair([0.1,0.66,0.785],[0.05,0.05,0.01],EYE),
            limb([0.25,0.14,-0.33],[0.08,0.14,0.08],HOOF,-1.),
            limb([0.25,0.14,0.33],[0.08,0.14,0.08],HOOF,1.),
        ]
    };
    1 Gloomstalker CreatureDef {
        name:"Gloomstalker",half_width:0.3,height:1.9,health:12.,speed:3.3,
        behaviour:Behaviour::Chase,habitat:Habitat::NightOrCave,call:Sfx::StalkerGrowl,
        drops:&[(GLIMMER,1,0.25)],
        model:&[
            part([0.,1.25,0.],[0.22,0.395,0.14],DUSK),
            part([0.,1.78,0.02],[0.17,0.15,0.15],DUSK),
            pair([0.07,1.8,0.175],[0.04,0.025,0.01],EMBER),
            limb([0.1,0.44,0.],[0.07,0.44,0.07],DUSK,1.),
            limb([0.26,1.15,0.035],[0.065,0.4,0.065],DUSK,-1.),
            part([0.,1.5,-0.2],[0.06,0.06,0.09],SPINE),
            part([0.,1.3,-0.2],[0.05,0.05,0.09],SPINE),
            part([0.,1.1,-0.2],[0.04,0.04,0.09],SPINE),
        ]
    };
}

pub fn check() -> Result<(), String> {
    for (i, &k) in Kind::ALL.iter().enumerate() {
        ensure!(k.net_kind() as usize == i && i < 255, "bad creature id {k:?}");
        let d = k.def();
        ensure!(
            d.health > 0. && d.speed > 0. && d.half_width > 0. && d.height > 0. && !d.model.is_empty(),
            "bad dimensions {k:?}"
        );
        for p in d.model {
            ensure!(
                p.half.iter().all(|v| *v > 0.) && FIGURE_LOOKS.iter().any(|(id, _)| *id == p.look),
                "bad part {k:?}"
            );
        }
        for &(item, n, chance) in d.drops {
            ensure!(
                item != NOTHING && Item::known(item.0).is_some() && n > 0 && n <= item.def().max_stack && (0.0..=1.).contains(&chance),
                "bad drop {k:?}"
            );
        }
    }
    Ok(())
}
