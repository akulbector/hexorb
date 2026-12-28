//! Raider creatures that roam in patrols and attack Hexfolk courts in waves
//! (`game::raid`). Original Hexorb silhouettes with iron plates and crimson
//! banners.
use super::*;

/// Melee raider: iron-clad marauder with a crimson sash and heavy cleaver arm.
pub(super) const HEXREAVER: CreatureDef = CreatureDef {
    mount: None,
    tame: None,
    swims: false,
    farm: None,
    trade: None,
    name: "Hexreaver",
    half_width: 0.34,
    height: 1.85,
    health: 22.,
    speed: 3.0,
    behaviour: Behaviour::Chase,
    habitat: Habitat::Raid,
    biomes: &[],
    call: Some(Sfx::StalkerGrowl),
    warn: Some(Sfx::HushhoundWarn),
    release: None,
    attack: Attack { damage: 5., reach: 1.5, windup: 0.45, cooldown: 1.15, knockback: 6.5, interrupt: true },
    group: (1, 2),
    sun_damage: 0.,
    shot: None,
    drops: &[(IRON_BAR, 1, 0.35), (LEATHER, 1, 0.5)],
    model: &[
        // iron boots and dark legs
        limb([0.13, 0.28, 0.], [0.09, 0.28, 0.09], BOOT_HIDE, 1.),
        limb([0.13, 0.62, 0.], [0.09, 0.14, 0.09], TROUSERS, 1.),
        // plated torso with crimson waist sash
        part([0., 1.06, 0.], [0.26, 0.30, 0.15], IRON_WORN),
        part([0., 0.80, 0.], [0.27, 0.08, 0.16], COMB),
        // broad shoulder pauldrons
        pair([0.30, 1.28, 0.], [0.10, 0.09, 0.14], SLATE),
        // horned iron helm and glowing amber eyes
        part([0., 1.54, 0.], [0.18, 0.18, 0.18], SLATE),
        pair([0.07, 1.56, 0.18], [0.04, 0.03, 0.01], EMBER),
        pair([0.18, 1.73, 0.02], [0.04, 0.11, 0.04], CREAM),
        // arms: right arm carries a heavy iron cleaver that swings up on wind-up
        limb([0.33, 0.98, 0.04], [0.07, 0.24, 0.07], IRON_WORN, -1.),
        part([0.36, 0.96, 0.28], [0.04, 0.22, 0.12], IRON_WORN).raised(1.3),
    ],
};

/// Ranged raider: hooded crimson skirmisher that slings stones from afar.
pub(super) const SLINGRAIDER: CreatureDef = CreatureDef {
    mount: None,
    tame: None,
    swims: false,
    farm: None,
    trade: None,
    name: "Slingraider",
    half_width: 0.30,
    height: 1.72,
    health: 16.,
    speed: 2.5,
    behaviour: Behaviour::Lob,
    habitat: Habitat::Raid,
    biomes: &[],
    call: Some(Sfx::StiltClack),
    warn: Some(Sfx::StiltDraw),
    release: Some(Sfx::StiltSpit),
    attack: Attack { damage: 4., reach: 12., windup: 0.75, cooldown: 2.2, knockback: 4., interrupt: true },
    group: (1, 2),
    sun_damage: 0.,
    shot: Some(Shot::SlingStone),
    drops: &[(ARROW, 2, 0.5), (IRON_BAR, 1, 0.25)],
    model: &[
        limb([0.11, 0.34, 0.], [0.075, 0.34, 0.075], BOOT_HIDE, 1.),
        part([0., 1.00, 0.], [0.22, 0.30, 0.14], SLATE),
        part([0., 1.18, -0.06], [0.24, 0.16, 0.12], COMB),
        // hood and eyes
        part([0., 1.48, 0.], [0.17, 0.18, 0.17], COMB),
        part([0., 1.46, 0.05], [0.13, 0.12, 0.13], SLATE),
        pair([0.06, 1.48, 0.18], [0.035, 0.028, 0.01], EMBER),
        // sling arm raises during wind-up
        limb([0.27, 0.98, 0.06], [0.06, 0.24, 0.06], LEATHER_WORN, -1.),
        part([0.28, 1.16, 0.24], [0.04, 0.06, 0.16], PEBBLE).raised(1.2),
    ],
};

/// Roaming raider captain carrying a tall marked banner on its back.
pub(super) const RAID_CAPTAIN: CreatureDef = CreatureDef {
    mount: None,
    tame: None,
    swims: false,
    farm: None,
    trade: None,
    name: "Raid captain",
    half_width: 0.36,
    height: 1.95,
    health: 28.,
    speed: 2.8,
    behaviour: Behaviour::Chase,
    habitat: Habitat::Raid,
    biomes: &[],
    call: Some(Sfx::StalkerGrowl),
    warn: Some(Sfx::HushhoundWarn),
    release: None,
    attack: Attack { damage: 6., reach: 1.6, windup: 0.50, cooldown: 1.2, knockback: 7.5, interrupt: true },
    group: (1, 1),
    sun_damage: 0.,
    shot: None,
    drops: &[(RAID_BANNER, 1, 1.0), (IRON_BAR, 1, 0.6)],
    model: &[
        limb([0.14, 0.30, 0.], [0.095, 0.30, 0.095], BOOT_HIDE, 1.),
        limb([0.14, 0.65, 0.], [0.095, 0.15, 0.095], SLATE, 1.),
        // dark core armour with gold trim and crimson cloak
        part([0., 1.10, 0.], [0.28, 0.32, 0.16], CORE_WORN),
        part([0., 1.12, -0.17], [0.24, 0.36, 0.03], COMB),
        pair([0.32, 1.32, 0.], [0.11, 0.10, 0.15], GOLD),
        // crowned helm
        part([0., 1.60, 0.], [0.19, 0.19, 0.19], CORE_WORN),
        part([0., 1.78, 0.], [0.20, 0.05, 0.20], GOLD),
        pair([0.07, 1.62, 0.19], [0.045, 0.03, 0.01], EMBER),
        // tall marked banner pole rising behind the captain
        part([0., 1.90, -0.22], [0.03, 0.72, 0.03], BOOT_HIDE),
        part([0., 2.34, -0.26], [0.26, 0.30, 0.025], COMB),
        part([0., 2.34, -0.28], [0.11, 0.11, 0.015], GOLD),
        // heavy blade arm
        limb([0.36, 1.02, 0.04], [0.08, 0.26, 0.08], CORE_WORN, -1.),
        part([0.39, 1.00, 0.30], [0.045, 0.26, 0.13], GOLD).raised(1.35),
    ],
};
