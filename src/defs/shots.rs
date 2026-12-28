//! The projectile table: everything that flies. Append a row to `shots!`
//! with the next free id; ids are saved and sent over the network. A
//! player's ammunition names its row in the item table (`ammo`), and a
//! creature that shoots names its row in the creature table.
use super::looks::*;

pub struct ShotDef {
    pub fishes:bool,
    pub arrow: Option<super::items::Item>,
    pub burn: bool,
    pub glow: bool,
    pub name: &'static str,
    /// launch speed at full draw, in blocks per second
    pub speed: f32,
    /// fraction of normal gravity that pulls it down
    pub gravity: f32,
    /// seconds before it falls apart in the air
    pub lifetime: f32,
    /// damage on a hit at full draw
    pub damage: f32,
    pub knockback: f32,
    /// drawn as a cube of this half size, in blocks
    pub size: f32,
    pub look: Material,
}

macro_rules! shots {
    ($($id:literal $kind:ident $row:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Shot { $($kind = $id,)* }
        static ROWS: &[ShotDef] = &[$($row,)*];
        impl Shot {
            pub const ALL: &[Shot] = &[$(Shot::$kind,)*];
            pub fn from_u8(v: u8) -> Option<Shot> { Self::ALL.get(v as usize).copied() }
            pub fn def(self) -> &'static ShotDef { &ROWS[self as usize] }
        }
    };
}

shots! {
    0 SlingStone ShotDef {
        arrow: None, burn: false, glow: false,
        fishes:false,name: "Sling stone", speed: 26., gravity: 0.45, lifetime: 4., damage: 5., knockback: 5.,
        size: 0.07, look: PEBBLE,
    };
    1 Ember ShotDef {
        arrow: None, burn: false, glow: false,
        fishes:false,name: "Ember", speed: 15., gravity: 0.45, lifetime: 5., damage: 4., knockback: 4.,
        size: 0.13, look: STILT_THROAT,
    };
    2 Cinder ShotDef {
        arrow: None, burn: false, glow: false,
        fishes:false,name: "Cinder shot", speed: 28., gravity: 0.45, lifetime: 4., damage: 7., knockback: 6.,
        size: 0.075, look: CINDER_GLOW,
    };
    3 Float ShotDef {
        arrow: None, burn: false, glow: false,
        fishes:true, name:"Line float", speed:13.,gravity:0.65,lifetime:90.,damage:0.,knockback:0.,
        size:0.12,look:COMB,
    };
    4 Arrow ShotDef {
        arrow: Some(super::items::ARROW), burn: false, glow: false,
        fishes: false, name: "Arrow", speed: 36., gravity: 0.42, lifetime: 6., damage: 9., knockback: 6.,
        size: 0.032, look: IRON_WORN,
    };
    5 FireArrow ShotDef {
        arrow: Some(super::items::CINDER_ARROW), burn: true, glow: false,
        fishes: false, name: "Cinder arrow", speed: 36., gravity: 0.42, lifetime: 6., damage: 7., knockback: 6.,
        size: 0.032, look: CINDER_GLOW,
    };
    6 GlowArrow ShotDef {
        arrow: Some(super::items::GLIMMER_ARROW), burn: false, glow: true,
        fishes: false, name: "Glimmer arrow", speed: 36., gravity: 0.42, lifetime: 6., damage: 8., knockback: 6.,
        size: 0.032, look: SHARD_GLOW,
    };
    // the Heartkeeper's volley: slow and straight, so it can be seen,
    // dodged, or turned back with a shield
    7 KeeperShard ShotDef {
        arrow: None, burn: false, glow: true,
        fishes: false, name: "Keeper shard", speed: 13., gravity: 0., lifetime: 5., damage: 5., knockback: 5.,
        size: 0.16, look: LUMEN_GLOW,
    };
    8 Flask ShotDef {
        arrow: None, burn: false, glow: false,
        fishes: false, name: "Burst flask", speed: 16., gravity: 0.85, lifetime: 4., damage: 0., knockback: 0.,
        size: 0.13, look: VEIL,
    };
    // a slingraider's stone: slower and lighter than a player's, so it can
    // be stepped away from and an armoured player can stand a few
    9 RaiderStone ShotDef {
        arrow: None, burn: false, glow: false,
        fishes: false, name: "Raider stone", speed: 17., gravity: 0.45, lifetime: 4., damage: 3., knockback: 3.,
        size: 0.08, look: PEBBLE,
    };
    // a driftling's harmless snow or clay pellet: draws hostile creatures away
    10 Pellet ShotDef {
        arrow: None, burn: false, glow: false,
        fishes: false, name: "Pellet", speed: 19., gravity: 0.55, lifetime: 3.5, damage: 0., knockback: 2.5,
        size: 0.09, look: HARE_FUR,
    };
    // a tide spear thrown through air or water without losing speed underwater
    11 Spear ShotDef {
        arrow: None, burn: false, glow: false,
        fishes: false, name: "Tide spear", speed: 32., gravity: 0.36, lifetime: 8., damage: 11., knockback: 7.,
        size: 0.048, look: GLIMMER_WORN,
    };
}

pub fn check() -> Result<(), String> {
    for (i, &s) in Shot::ALL.iter().enumerate() {
        let d = s.def();
        ensure!(s as usize == i, "bad projectile id {s:?}");
        ensure!(
            d.speed > 0. && d.gravity >= 0. && d.lifetime > 0. && (d.damage > 0. || d.fishes || s == Shot::Flask || s == Shot::Pellet) && d.size > 0.,
            "bad projectile {}",
            d.name
        );
        ensure!(FIGURE_LOOKS.iter().any(|(m, _)| *m == d.look), "{}: no look", d.name);
    }
    Ok(())
}
