//! Buildable constructs: the heavy Iron warden and the small Driftling.
use super::*;

/// Heavy metal guard assembled from four iron blocks and a waker mask,
/// or raised by a Hexfolk court with enough residents.
pub(super) const IRON_WARDEN: CreatureDef = CreatureDef {
    mount: None,
    tame: None,
    swims: false,
    farm: None,
    trade: None,
    name: "Iron warden",
    half_width: 0.52,
    height: 2.2,
    health: 80.,
    speed: 2.6,
    behaviour: Behaviour::Construct,
    habitat: Habitat::Construct,
    biomes: &[],
    call: None,
    warn: Some(Sfx::HushhoundWarn),
    release: None,
    attack: Attack { damage: 11., reach: 2.4, windup: 0.45, cooldown: 1.0, knockback: 11., interrupt: false },
    group: (1, 1),
    sun_damage: 0.,
    shot: None,
    drops: &[(IRON_BAR, 4, 1.)],
    model: &[
        // thick iron legs
        limb([0.20, 0.40, 0.], [0.13, 0.40, 0.13], SLATE, 0.8),
        // broad iron torso and glowing core plate
        part([0., 1.24, 0.], [0.42, 0.44, 0.24], IRON_WORN),
        part([0., 1.28, 0.24], [0.12, 0.12, 0.03], SEAM_GLOW),
        // heavy shoulder plates
        pair([0.46, 1.56, 0.], [0.16, 0.14, 0.20], SLATE),
        // long iron arms that swing up on strike
        limb([0.52, 0.96, 0.04], [0.12, 0.48, 0.12], IRON_WORN, -0.8).raised(1.3),
        // forged helm head with twin amber eyes
        part([0., 1.92, 0.04], [0.22, 0.22, 0.22], IRON_WORN),
        part([0., 1.92, 0.25], [0.16, 0.06, 0.02], SLATE),
        pair([0.08, 1.92, 0.27], [0.04, 0.035, 0.01], SEAM_GLOW),
    ],
};

/// Small snow or silt helper assembled from two snow or silt blocks and
/// a waker mask. Throws harmless pellets to draw hostile creatures away
/// and leaves a thin trail as it walks.
pub(super) const DRIFTLING: CreatureDef = CreatureDef {
    mount: None,
    tame: None,
    swims: false,
    farm: None,
    trade: None,
    name: "Driftling",
    half_width: 0.34,
    height: 1.35,
    health: 20.,
    speed: 3.1,
    behaviour: Behaviour::Construct,
    habitat: Habitat::Construct,
    biomes: &[],
    call: None,
    warn: None,
    release: Some(Sfx::StiltSpit),
    attack: HARMLESS,
    group: (1, 1),
    sun_damage: 0.,
    shot: None,
    drops: &[(SNOW, 2, 1.)],
    model: &[
        // lower snow body
        part([0., 0.32, 0.], [0.30, 0.32, 0.30], HARE_FUR),
        // upper snow body
        part([0., 0.78, 0.], [0.24, 0.22, 0.24], HARE_FUR),
        // stick arms
        limb([0.30, 0.78, 0.06], [0.05, 0.20, 0.05], HOOF, 0.6).raised(0.9),
        // waker mask head
        part([0., 1.14, 0.], [0.19, 0.19, 0.19], DUNE_SHELL),
        pair([0.07, 1.16, 0.195], [0.035, 0.035, 0.01], SEAM_GLOW),
    ],
};
