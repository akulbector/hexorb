//! Numbers for the combat rules in `combat.rs`. Weapon numbers are in the
//! item table and creature attacks in the creature table.

pub struct Rules {
    /// seconds a player ignores further hits after one lands
    pub player_invulnerable: f32,
    /// seconds a creature ignores further hits after one lands; shorter
    /// than every weapon's cooldown, so a held button never wastes a swing
    pub creature_invulnerable: f32,
    /// damage multiplier for a swing made while falling onto the target
    pub falling_bonus: f32,
    /// the attacker is falling below this vertical speed, in layers per second
    pub falling_speed: f32,
    /// upward speed every knockback adds, in layers per second
    pub knock_lift: f32,
    /// seconds without giving or taking a hit before health comes back
    pub calm_after: f32,
    /// seconds per point of health regained while calm
    pub regen_every: f32,
    /// share of a hit each point of worn armour defence takes away
    pub armour_per_point: f32,
    /// the largest share armour can take away
    pub armour_most: f32,
    /// durability every worn piece loses per hit taken
    pub armour_wear: u16,
    /// share of damage and knockback a raised sword takes from a hit in front
    pub guard_share: f32,
    /// a hit counts as in front when the cosine of the angle between
    /// facing and the attacker is above this
    pub guard_front: f32,
}

pub const RULES: Rules = Rules {
    player_invulnerable: 0.5,
    creature_invulnerable: 0.25,
    falling_bonus: 1.5,
    falling_speed: -2.5,
    knock_lift: 5.0,
    calm_after: 6.0,
    regen_every: 2.0,
    armour_per_point: 0.04,
    armour_most: 0.8,
    armour_wear: 1,
    guard_share: 0.6,
    guard_front: 0.3,
};
