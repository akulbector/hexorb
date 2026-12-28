//! The Hexfolk who live in courts (`game::court`) and trade there
//! (`game::barter`). They share one body and differ by the colour of their
//! cloth and the size of their ear fins.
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
