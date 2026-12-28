use super::*;

pub(super) const fn denizen(name: &'static str, model: &'static [Part], drops: &'static [(Item, u16, f32)]) -> CreatureDef {
    CreatureDef {
        name, model, drops, mount: None, tame: None, swims: true, farm: None, trade: None,
        half_width: 0.25, height: 0.5, health: 6., speed: 1.6, behaviour: Behaviour::Wander,
        habitat: Habitat::Cavern, biomes: &[], call: None, warn: None, release: None,
        attack: HARMLESS, group: (1, 2), sun_damage: 0., shot: None,
    }
}

pub(super) const POOLSKIP: CreatureDef = denizen("Poolskip", &[
    part([0.,0.16,0.],[0.21,0.12,0.22],MOSS),
    part([0.,0.24,0.2],[0.24,0.09,0.13],LICHEN),
    pair([0.15,0.35,0.23],[0.055,0.055,0.06],GOLD),
    pair([0.15,0.36,0.29],[0.025,0.04,0.01],EYE),
    limb([0.2,0.08,-0.13],[0.09,0.08,0.15],MOSS,1.),
    limb([0.17,0.055,0.19],[0.04,0.05,0.08],LICHEN,-1.),
], &[(POD,1,0.5)]);

pub(super) const LIMECRAWLER: CreatureDef = denizen("Limecrawler", &[
    part([0.,0.19,0.],[0.26,0.15,0.31],CHALK_HIDE),
    part([0.,0.29,0.],[0.16,0.14,0.23],CREAM),
    pair([0.15,0.23,0.32],[0.045,0.035,0.02],EMBER),
    limb([0.25,0.07,0.19],[0.055,0.07,0.08],SLATE,1.),
    limb([0.25,0.07,-0.19],[0.055,0.07,0.08],SLATE,-1.),
], &[(LIME_SHELF,2,1.)]);

pub(super) const CHIMEWING: CreatureDef = denizen("Chimewing", &[
    part([0.,0.22,0.],[0.11,0.15,0.22],DUSK),
    pair([0.21,0.3,0.],[0.11,0.17,0.13],SHARD_GLOW),
    pair([0.08,0.29,0.22],[0.04,0.04,0.035],GOLD),
    limb([0.08,0.06,0.],[0.025,0.06,0.05],SLATE,1.),
], &[(SHARD,1,0.8)]);

pub(super) const STILLJAW: CreatureDef = CreatureDef {
    behaviour: Behaviour::Chase, health: 48., speed: 3.5, height: 1.6, half_width: 0.43, group: (1,1),
    attack: Attack { damage: 7., reach: 1.8, windup: 0.65, cooldown: 1.5, knockback: 6., interrupt: false },
    ..denizen("Stilljaw", &[
        part([0.,0.8,0.],[0.39,0.39,0.43],DUSK),
        part([0.,1.23,0.25],[0.38,0.19,0.28],SLATE),
        part([0.,1.08,0.52],[0.34,0.045,0.06],PEAT_HIDE),
        pair([0.25,1.13,0.56],[0.05,0.1,0.04],CREAM),
        pair([0.39,1.34,0.12],[0.055,0.24,0.12],LICHEN),
        limb([0.28,0.29,0.25],[0.14,0.29,0.14],SLATE,1.),
        limb([0.28,0.29,-0.25],[0.14,0.29,0.14],SLATE,-1.),
    ], &[(GLIMMER,3,1.)])
};
