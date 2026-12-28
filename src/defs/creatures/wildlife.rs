use super::*;
use super::caverns::denizen;

pub(super) const VEILHOOK: CreatureDef = CreatureDef {
    half_width: 0.19, height: 0.47, group: (1,1),
    behaviour: Behaviour::Chase, speed: 3.0, health: 12.,
    attack: Attack { damage: 4., reach: 1.3, windup: 0.4, cooldown: 1.2, knockback: 2., interrupt: true },
    ..denizen("Veilhook", &[
        part([0.,0.19,0.],[0.19,0.19,0.237],DUSK),
        part([0.,0.295,0.19],[0.19,0.114,0.114],SHARD_GLOW),
        pair([0.114,0.342,0.304],[0.022,0.025,0.02],EYE),
        pair([0.29,0.3,0.],[0.22,0.05,0.19],DUSK),
    ], &[(NIGHT_PLUME,1,1.)])
};

pub(super) const CRAGCLASP: CreatureDef = CreatureDef {
    half_width: 0.16, height: 0.40, group: (1,1),
    behaviour: Behaviour::Chase, speed: 3.25, health: 9.,
    attack: Attack { damage: 3., reach: 1.3, windup: 0.4, cooldown: 1.2, knockback: 2., interrupt: true },
    ..denizen("Cragclasp", &[
        part([0.,0.16,0.],[0.16,0.16,0.200],SLATE),
        part([0.,0.248,0.16],[0.16,0.096,0.096],LICHEN),
        pair([0.096,0.288,0.256],[0.022,0.025,0.02],EYE),
        pair([0.21,0.23,0.],[0.06,0.22,0.08],LICHEN),
    ], &[(CLASP_THREAD,1,1.)])
};

pub(super) const SANDFIN: CreatureDef = CreatureDef {
    half_width: 0.2, height: 0.50, group: (1,1),
    behaviour: Behaviour::Chase, speed: 3.5, health: 6.,
    attack: Attack { damage: 2., reach: 1.3, windup: 0.4, cooldown: 1.2, knockback: 2., interrupt: true },
    ..denizen("Sandfin", &[
        part([0.,0.2,0.],[0.2,0.2,0.250],GOLD),
        part([0.,0.310,0.2],[0.2,0.120,0.120],EMBER),
        pair([0.120,0.360,0.320],[0.022,0.025,0.02],EYE),
        part([0.,0.34,-0.03],[0.045,0.17,0.15],EMBER),
    ], &[(OCHRE_SCALE,1,1.)])
};

pub(super) const PITMOTE: CreatureDef = CreatureDef {
    half_width: 0.09, height: 0.22, group: (1,1),
    behaviour: Behaviour::Chase, speed: 3.75, health: 3.,
    attack: Attack { damage: 1., reach: 1.3, windup: 0.4, cooldown: 1.2, knockback: 2., interrupt: true },
    ..denizen("Pitmote", &[
        part([0.,0.09,0.],[0.09,0.09,0.112],PEAT_HIDE),
        part([0.,0.139,0.09],[0.09,0.054,0.054],CREAM),
        pair([0.054,0.162,0.144],[0.022,0.025,0.02],EYE),
        pair([0.066,0.09,0.14],[0.025,0.055,0.08],CREAM),
    ], &[(PIT_TOOTH,1,1.)])
};

pub(super) const FOLDBAT: CreatureDef = CreatureDef {
    half_width: 0.11, height: 0.28, group: (1,3),
    ..denizen("Foldbat", &[
        part([0.,0.11,0.],[0.11,0.11,0.138],STILT_CHAR),
        part([0.,0.171,0.11],[0.11,0.066,0.066],PEAT_HIDE),
        pair([0.066,0.198,0.176],[0.022,0.025,0.02],EYE),
        pair([0.23,0.2,0.],[0.18,0.04,0.17],PEAT_HIDE),
    ], &[(FOLD_HIDE,1,1.)])
};

pub(super) const REEDFROG: CreatureDef = CreatureDef {
    half_width: 0.16, height: 0.40, group: (1,3),
    ..denizen("Reedfrog", &[
        part([0.,0.16,0.],[0.16,0.16,0.200],BLOOM_MOSS),
        part([0.,0.248,0.16],[0.16,0.096,0.096],LICHEN),
        pair([0.096,0.288,0.256],[0.022,0.025,0.02],EYE),
        limb([0.17,0.08,-0.1],[0.09,0.08,0.16],MOSS,1.),
    ], &[(REED_JELLY,1,1.)])
};

pub(super) const WICKFLY: CreatureDef = CreatureDef {
    half_width: 0.06, height: 0.15, group: (1,3),
    ..denizen("Wickfly", &[
        part([0.,0.06,0.],[0.06,0.06,0.075],STILT_CHAR),
        part([0.,0.093,0.06],[0.06,0.036,0.036],CINDER_GLOW),
        pair([0.036,0.108,0.096],[0.022,0.025,0.02],EYE),
        part([0.,0.12,-0.13],[0.08,0.08,0.1],CINDER_GLOW),
    ], &[(WICK_DROP,1,1.)])
};

pub(super) const PETALWING: CreatureDef = CreatureDef {
    half_width: 0.06, height: 0.15, group: (1,3),
    ..denizen("Petalwing", &[
        part([0.,0.06,0.],[0.06,0.06,0.075],DUSK),
        part([0.,0.093,0.06],[0.06,0.036,0.036],BLOOM_SKIN),
        pair([0.036,0.108,0.096],[0.022,0.025,0.02],EYE),
        pair([0.15,0.19,0.],[0.1,0.16,0.11],BLOOM_SKIN),
    ], &[(PETAL_DUST,1,1.)])
};

