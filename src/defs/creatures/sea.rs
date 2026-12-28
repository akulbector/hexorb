//! Creatures of the surface ocean biomes (`mobs::swim`).
use super::*;

pub(super) const SHOAL_FIN: CreatureDef = CreatureDef {
    mount:None, tame:None, swims:true, farm:None, trade:None,
    name:"Shoal fin",half_width:0.22,height:0.42,health:4.,speed:2.4,
    behaviour:Behaviour::Swim(SwimRole::School),habitat:Habitat::Water,biomes:&[SEA_SHALLOWS,KELP_FOREST,WARM_REEF],
    call:None,warn:None,release:None,attack:HARMLESS,group:(3,5),sun_damage:0.,shot:None,
    drops:&[(FIN,1,1.)],
    model:&[
        part([0.,0.05,0.02],[0.03,0.05,0.10],FIN_TEAL),
        part([0.,0.20,0.02],[0.08,0.12,0.26],FIN_SILVER),
        part([0.,0.35,-0.02],[0.025,0.07,0.14],FIN_TEAL),
        part([0.,0.20,-0.34],[0.025,0.13,0.10],FIN_TEAL),
        limb([0.11,0.16,0.08],[0.05,0.04,0.08],FIN_TEAL,1.),
        pair([0.082,0.23,0.18],[0.01,0.03,0.03],EYE),
    ]
};
pub(super) const INK_SQUID: CreatureDef = CreatureDef {
    mount:None, tame:None, swims:true, farm:None, trade:None,
    name:"Ink squid",half_width:0.32,height:0.94,health:10.,speed:2.1,
    behaviour:Behaviour::Swim(SwimRole::Ink),habitat:Habitat::Water,biomes:&[SEA_SHALLOWS,KELP_FOREST,COLD_DEEPS],
    call:None,warn:None,release:None,attack:HARMLESS,group:(1,2),sun_damage:0.,shot:None,
    drops:&[(INK_SAC,2,1.)],
    model:&[
        limb([0.13,0.16,0.12],[0.04,0.16,0.04],SQUID_TENTACLE,1.),
        limb([0.13,0.16,-0.12],[0.04,0.16,0.04],SQUID_TENTACLE,-1.),
        part([0.,0.42,0.],[0.20,0.14,0.20],SQUID_MANTLE),
        part([0.,0.70,-0.04],[0.22,0.22,0.24],SQUID_MANTLE),
        pair([0.24,0.82,-0.12],[0.08,0.04,0.14],SQUID_TENTACLE),
        pair([0.205,0.44,0.10],[0.014,0.055,0.055],CREAM),
        pair([0.214,0.44,0.115],[0.01,0.032,0.032],EYE),
    ]
};
pub(super) const SAND_TURTLE: CreatureDef = CreatureDef {
    mount:None, tame:None, swims:true, farm:None, trade:None,
    name:"Sand turtle",half_width:0.44,height:0.62,health:16.,speed:1.7,
    behaviour:Behaviour::Swim(SwimRole::ShoreEgg),habitat:Habitat::Water,biomes:&[SEA_SHALLOWS,WARM_REEF],
    call:None,warn:None,release:None,attack:HARMLESS,group:(1,2),sun_damage:0.,shot:None,
    drops:&[(KELP,2,1.)],
    model:&[
        limb([0.36,0.06,0.24],[0.16,0.06,0.10],TURTLE_SKIN,1.),
        limb([0.30,0.06,-0.28],[0.12,0.06,0.12],TURTLE_SKIN,-1.),
        part([0.,0.15,0.],[0.34,0.07,0.42],CREAM),
        part([0.,0.31,0.],[0.42,0.14,0.48],TURTLE_SHELL),
        part([0.,0.48,-0.02],[0.28,0.06,0.34],TURTLE_SHELL),
        part([0.,0.24,0.56],[0.13,0.11,0.15],TURTLE_SKIN),
        pair([0.132,0.27,0.62],[0.01,0.03,0.03],EYE),
        part([0.,0.16,-0.52],[0.05,0.04,0.08],TURTLE_SKIN),
    ]
};
pub(super) const TIDE_RUNNER: CreatureDef = CreatureDef {
    mount:None, tame:None, swims:true, farm:None, trade:None,
    name:"Tide runner",half_width:0.34,height:0.74,health:14.,speed:3.4,
    behaviour:Behaviour::Swim(SwimRole::RaftFollow),habitat:Habitat::Water,biomes:&[SEA_SHALLOWS,KELP_FOREST,WARM_REEF],
    call:None,warn:None,release:None,attack:HARMLESS,group:(2,3),sun_damage:0.,shot:None,
    drops:&[(DART,1,0.75)],
    model:&[
        limb([0.26,0.08,0.14],[0.14,0.08,0.09],DOLPHIN_BACK,0.8),
        part([0.,0.18,0.04],[0.20,0.08,0.48],DOLPHIN_BELLY),
        part([0.,0.34,0.],[0.22,0.15,0.54],DOLPHIN_BACK),
        part([0.,0.58,-0.06],[0.03,0.14,0.14],DOLPHIN_BACK),
        part([0.,0.26,0.68],[0.10,0.07,0.18],DOLPHIN_BACK),
        part([0.,0.30,-0.66],[0.11,0.09,0.22],DOLPHIN_BACK),
        pair([0.18,0.30,-0.92],[0.18,0.035,0.11],DOLPHIN_BACK),
        pair([0.222,0.34,0.40],[0.01,0.03,0.03],EYE),
    ]
};
pub(super) const TRENCH_MAW: CreatureDef = CreatureDef {
    mount:None, tame:None, swims:true, farm:None, trade:None,
    name:"Trench maw",half_width:0.48,height:1.12,health:24.,speed:2.8,
    behaviour:Behaviour::Swim(SwimRole::AmbushHunt),habitat:Habitat::Water,biomes:&[COLD_DEEPS],
    call:Some(Sfx::MireDrone),warn:Some(Sfx::MireHeave),release:None,
    attack:Attack{damage:5.,reach:1.8,windup:0.6,cooldown:1.4,knockback:8.,interrupt:true},group:(1,1),sun_damage:0.,shot:None,
    drops:&[(BRINE_BULB,2,1.),(GLIMMER,1,0.35)],
    model:&[
        limb([0.34,0.12,0.10],[0.16,0.12,0.14],MAW_FIN,1.),
        part([0.,0.44,-0.04],[0.34,0.26,0.52],MAW_SCALE),
        part([0.,0.78,-0.10],[0.04,0.14,0.34],MAW_FIN),
        part([0.,0.26,0.54],[0.30,0.09,0.24],MAW_SCALE).raised(0.45),
        pair([0.18,0.38,0.72],[0.03,0.07,0.03],MAW_LURE).swelling(0.6),
        part([0.,0.56,0.50],[0.32,0.14,0.26],MAW_SCALE),
        pair([0.22,0.60,0.76],[0.045,0.035,0.015],MAW_LURE),
        part([0.,0.86,0.42],[0.03,0.20,0.03],MAW_SCALE),
        part([0.,1.02,0.64],[0.03,0.03,0.22],MAW_SCALE),
        part([0.,0.90,0.86],[0.08,0.08,0.08],MAW_LURE).swelling(1.2),
        part([0.,0.42,-0.76],[0.05,0.28,0.22],MAW_FIN),
    ]
};
