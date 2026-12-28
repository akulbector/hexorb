//! The bee: a small flying creature that lives in a hive (`mobs::bee`,
//! `game::bees`).
use super::*;
use crate::defs::blocks::{self, Block};

/// Blocks bees live in. A hive's state is the honey it holds.
pub const HIVES: [Block; 2] = [blocks::WILD_HIVE, blocks::HIVE_BOX];
/// The honey of a full hive, which can be collected.
pub const HONEY_FULL: u8 = 4;
/// Blocks bees fly to for pollen.
pub const FLOWERS: [Block; 2] = [blocks::SUNPETAL, blocks::SKYBELL];

pub(super) const ROW: CreatureDef = CreatureDef {
    mount: None, tame: None, swims: false, farm: None, trade: None,
    name: "Bee", half_width: 0.12, height: 0.26, health: 3., speed: 2.6,
    behaviour: Behaviour::Hive, habitat: Habitat::Hive, biomes: &[],
    call: None, warn: None, release: None,
    attack: Attack { damage: 1.5, reach: 1.0, windup: 0.3, cooldown: 1.1, knockback: 1.5, interrupt: true },
    group: (1, 1), sun_damage: 0., shot: None,
    drops: &[],
    // a striped gold body, a dark head and two pale wings
    model: &[
        part([0., 0.12, -0.07], [0.07, 0.065, 0.07], GOLD),
        part([0., 0.12, -0.05], [0.074, 0.069, 0.018], SLATE),
        part([0., 0.12, 0.03], [0.065, 0.06, 0.04], GOLD),
        part([0., 0.12, -0.15], [0.02, 0.02, 0.02], SLATE),
        part([0., 0.13, 0.11], [0.05, 0.05, 0.04], SLATE),
        pair([0.04, 0.15, 0.15], [0.015, 0.02, 0.01], EYE),
        pair([0.08, 0.2, -0.02], [0.07, 0.008, 0.05], BEE_WING),
        limb([0.04, 0.03, 0.01], [0.01, 0.03, 0.01], SLATE, 1.),
    ],
};
