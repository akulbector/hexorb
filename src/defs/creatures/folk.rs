//! The Hexfolk who live in courts (`game::court`) and trade there
//! (`game::barter`). They share one body and differ by the colour of their
//! cloth and the size of their ear fins. The wayfarer is a Hexfolk trader
//! who visits with haulhorns (`game::pedlar`).
use super::*;

const fn folk(name:&'static str,model:&'static [Part])->CreatureDef {
    CreatureDef {mount:None,tame:None,swims:true,farm:None,trade:None,name,half_width:0.24,height:1.63,health:26.,speed:1.9,
        behaviour:Behaviour::Resident,habitat:Habitat::Court,biomes:&[],call:Some(Sfx::ReedCall),
        warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,drops:&[],model}
}

// A four-footed body with a floating collar, a forward eye fan and two ear fins.
macro_rules! mantle {
    ($cloth:ident,$fin:literal)=>{&[
        limb([0.13,0.18,0.13],[0.065,0.18,0.075],SLATE,1.),
        limb([0.13,0.18,-0.13],[0.065,0.18,0.075],SLATE,-1.),
        part([0.,0.5,0.],[0.27,0.18,0.24],$cloth),
        part([0.,0.72,0.],[0.21,0.15,0.19],$cloth),
        part([0.,0.88,0.],[0.31,0.055,0.25],CREAM),
        part([0.,1.05,0.],[0.15,0.14,0.13],DUSK),
        part([0.,1.25,0.03],[0.32,0.14,0.20],SLATE),
        pair([0.18,1.26,0.237],[0.05,0.07,0.018],SHARD_GLOW),
        part([0.,1.21,0.24],[0.033,0.04,0.018],LICHEN),
        pair([0.26,1.41,-0.025],[0.05,$fin,0.083],$cloth),
        pair([0.31,0.79,0.09],[0.062,0.13,0.065],DUSK),
        part([0.,0.67,0.23],[0.06,0.09,0.027],MIRE_EYE),
    ]};
}

pub(super) const CORD_SPINNER: CreatureDef = folk("Cord spinner",mantle!(ROSE,0.16));
pub(super) const SEED_PRESSER: CreatureDef = folk("Seed presser",mantle!(MOSS,0.08));
pub(super) const SKY_FOCUSER: CreatureDef = folk("Sky focuser",mantle!(GLIMMER_WORN,0.22));
pub(super) const MIST_CURER: CreatureDef = folk("Mist curer",mantle!(BEAK,0.12));
pub(super) const BLOOM_DYER: CreatureDef = folk("Bloom dyer",mantle!(BLOOM_SKIN,0.19));
pub(super) const HEARTH_BINDER: CreatureDef = folk("Hearth binder",mantle!(DUNE_CREST,0.10));
pub(super) const FLASK_STEEPER: CreatureDef = folk("Flask steeper",mantle!(SQUID_TENTACLE,0.14));

/// Every kind of Hexfolk resident, by the job index the court and the
/// barter table use. The first six live on the six spokes of a court in
/// this order. A flask steeper takes the place of a bloom dyer in some
/// courts (`world::structures::Site::steeper_arm`).
pub const JOBS:[Kind;7]=[Kind::CordSpinner,Kind::SeedPresser,Kind::SkyFocuser,Kind::MistCurer,Kind::BloomDyer,Kind::HearthBinder,Kind::FlaskSteeper];

/// A Hexfolk body in a rust travelling cloak under a wide hat, with a tall
/// pack on its back and a staff tipped with a glowing seam crystal.
pub(super) const WAYFARER: CreatureDef = CreatureDef {
    habitat: Habitat::Visit,
    health: 30.,
    ..folk("Wayfarer", &[
        limb([0.13,0.18,0.13],[0.065,0.18,0.075],SLATE,1.),
        limb([0.13,0.18,-0.13],[0.065,0.18,0.075],SLATE,-1.),
        part([0.,0.5,0.],[0.27,0.18,0.24],DIVING_WORN),
        part([0.,0.72,0.],[0.21,0.15,0.19],DIVING_WORN),
        part([0.,0.88,0.],[0.31,0.055,0.25],CREAM),
        part([0.,1.05,0.],[0.15,0.14,0.13],DUSK),
        part([0.,1.25,0.03],[0.32,0.14,0.20],SLATE),
        pair([0.18,1.26,0.237],[0.05,0.07,0.018],SHARD_GLOW),
        part([0.,1.21,0.24],[0.033,0.04,0.018],LICHEN),
        pair([0.31,0.79,0.09],[0.062,0.13,0.065],DUSK),
        part([0.,0.67,0.23],[0.06,0.09,0.027],MIRE_EYE),
        // the wide hat with a gold band
        part([0.,1.42,0.03],[0.42,0.022,0.34],LEATHER_WORN),
        part([0.,1.5,0.01],[0.22,0.07,0.18],LEATHER_WORN),
        part([0.,1.455,0.01],[0.225,0.018,0.185],GOLD),
        // the pack with a red roll on top and a pot hanging from it
        part([0.,0.92,-0.34],[0.23,0.3,0.12],LEATHER_WORN),
        part([0.,1.26,-0.34],[0.27,0.06,0.07],COMB),
        part([0.17,0.62,-0.44],[0.07,0.07,0.05],IRON_WORN),
        // the staff
        part([0.44,0.95,0.16],[0.025,0.9,0.025],TROUSERS),
        part([0.44,1.9,0.16],[0.055,0.07,0.055],SEAM_GLOW),
    ])
};

/// A broad shaggy beast with curled horns, a pack strapped to each side
/// and a rug and two rolls on its back. It follows a wayfarer.
pub(super) const HAULHORN: CreatureDef = CreatureDef {
    mount: None, tame: None, swims: true, farm: None, trade: None,
    name: "Haulhorn", half_width: 0.46, height: 1.38, health: 22., speed: 2.1,
    behaviour: Behaviour::Resident, habitat: Habitat::Visit, biomes: &[],
    call: Some(Sfx::RamSnort), warn: None, release: None, attack: HARMLESS, group: (1, 2), sun_damage: 0., shot: None,
    drops: &[(LEATHER, 1, 1.)],
    model: &[
        limb([0.24,0.22,0.36],[0.1,0.22,0.1],PEAT_HIDE,1.),
        limb([0.24,0.22,-0.36],[0.1,0.22,0.1],PEAT_HIDE,-1.),
        part([0.,0.78,0.],[0.36,0.3,0.6],CHALK_HIDE),
        part([0.,0.5,0.],[0.37,0.08,0.56],SHELL),
        part([0.,0.9,0.66],[0.2,0.2,0.18],PEAT_HIDE),
        part([0.,0.8,0.86],[0.13,0.1,0.06],SHELL),
        pair([0.1,0.98,0.845],[0.03,0.03,0.01],EYE),
        // horns curl out, up and forward
        pair([0.26,1.1,0.62],[0.1,0.06,0.06],CREAM),
        pair([0.36,1.22,0.64],[0.055,0.13,0.055],CREAM),
        pair([0.36,1.36,0.74],[0.05,0.05,0.1],CREAM),
        // packs with gold buckles
        pair([0.42,0.82,0.05],[0.08,0.2,0.28],LEATHER_WORN),
        pair([0.505,0.84,0.05],[0.01,0.04,0.06],GOLD),
        part([0.,1.12,-0.05],[0.3,0.06,0.4],COMB),
        part([0.,1.25,-0.1],[0.26,0.08,0.08],FLEECE),
        part([0.,1.25,0.12],[0.26,0.08,0.08],DUNE_CREST),
        part([0.,0.86,-0.66],[0.05,0.16,0.05],PEAT_HIDE).raised(0.4),
    ],
};
