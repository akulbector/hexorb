//! Append a stable id and a row to creatures! below. Models use half sizes
//! and local coordinates (right, height above feet, forward). A pair mirrors
//! across the centre line, with opposite strides for left and right limbs.
use super::{biomes::*, items::*, looks::*, shots::Shot};
use crate::sound::Sfx;

mod bee;
pub use bee::{FLOWERS, HIVES, HONEY_FULL};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwimRole {
    /// stays with nearby fish of its kind and can be caught
    School,
    /// releases an ink cloud and jets away when hurt
    Ink,
    /// swims in coastal water and crawls onto sand beaches to lay eggs
    ShoreEgg,
    /// follows nearby rafts playfully
    RaftFollow,
    /// hunts players swimming in the deeps
    AmbushHunt,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Behaviour {
    /// grazes and runs when hit
    Wander,
    Resident,
    /// runs at the nearest player and strikes
    Chase,
    /// walks slowly with others of its kind and strikes hard; roots in
    /// daylight
    Plod,
    /// sits still until a player comes close, then swells and bursts,
    /// hurting everyone nearby
    Ambush,
    /// keeps its distance and throws its `shot` in an arc
    Lob,
    /// grazes like a `Wander` creature until a player hits it or one of
    /// its kind close by; then it chases the nearest player and strikes
    /// until it calms down
    Provoked,
    /// shy: keeps away from players unless they hold what it wants
    /// (`trade`), and gives something back for it
    Trade,
    /// shared 3D swimming behaviour for aquatic creatures
    Swim(SwimRole),
    /// flies from its hive to flowers and back; stings when angry
    /// (`mobs::bee`)
    Hive,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Habitat {
    DayGrass,
    Court,
    NightOrCave,
    /// a realm below the surface, where there is no day or night
    Deep,
    /// underwater surface ocean biomes
    Water,
    /// comes only out of a hive, never from the spawner
    Hive,
}

/// What a `Trade` creature takes from a player's hand and gives back.
pub struct Trade {
    pub want: Item,
    pub give: Item,
    pub count: u32,
}

/// How a creature hurts players. Every strike follows `windup` seconds
/// in a pose the player can see, so they can step out of `reach`.
#[derive(Clone, Copy)]
pub struct Attack {
    pub damage: f32,
    pub reach: f32,
    pub windup: f32,
    pub cooldown: f32,
    pub knockback: f32,
    /// a hit during the wind-up cancels the attack
    pub interrupt: bool,
}

const HARMLESS: Attack = Attack { damage: 0., reach: 0., windup: 1., cooldown: 1., knockback: 0., interrupt: false };

/// What a tamed creature does for its owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Duty {
    /// fights what its owner fights and what hurts its owner
    Guard,
    /// keeps creatures of this kind away from where it is
    Ward(Kind),
}

/// How a wild creature grows tame, and how it shows whose it is.
pub struct Taming {
    /// what it eats to grow tame, and to heal once tame
    pub food: Item,
    /// the chance that one feeding tames it
    pub odds: f32,
    pub duty: Duty,
    /// centre and half size of its collar, drawn in the collar's dye once tame
    pub collar: ([f32; 3], [f32; 3]),
}

/// A creature a player can ride. A wild one throws its rider now and
/// then; each throw makes it likelier to accept the next ride, and once it
/// does it is tame. Only a saddled one can be steered.
pub struct Mount {
    /// running speed with a rider, in blocks a second
    pub gallop: f32,
    /// a fully charged jump is this many times a player's jump
    pub leap: f32,
    /// share of its speed it keeps while swimming
    pub swim: f32,
    /// height of the rider's feet above its own
    pub seat: f32,
    /// chance it accepts a rider at first, and how much each throw adds
    pub settle: (f32, f32),
    /// centre and half size of the saddle on its back
    pub saddle: ([f32; 3], [f32; 3]),
}

pub struct Livestock {
    pub feed: Item,
    pub collect: Option<(Item,Item)>,
}

pub struct CreatureDef {
    /// how it carries a rider, if it can
    pub mount: Option<Mount>,
    pub swims:bool,
    pub tame: Option<Taming>,
    pub farm: Option<Livestock>,
    pub trade: Option<Trade>,
    pub name: &'static str,
    pub half_width: f32,
    pub height: f32,
    pub health: f32,
    pub speed: f32,
    pub behaviour: Behaviour,
    pub habitat: Habitat,
    /// biomes where this creature spawns on the surface (empty means any biome)
    pub biomes: &'static [Biome],
    /// sound it makes now and then; quiet creatures have none
    pub call: Option<fn(f32) -> Sfx>,
    /// sound at the start of every wind-up
    pub warn: Option<fn(f32) -> Sfx>,
    /// sound when a burst or a shot goes off at the end of a wind-up
    pub release: Option<fn(f32) -> Sfx>,
    pub attack: Attack,
    /// how many appear together, fewest and most
    pub group: (usize, usize),
    /// health lost per second standing in daylight
    pub sun_damage: f32,
    /// what it throws; its attack reach is how far
    pub shot: Option<Shot>,
    pub drops: &'static [(Item, u16, f32)],
    pub model: &'static [Part],
}

pub struct Part {
    pub center: [f32; 3],
    pub half: [f32; 3],
    pub look: Material,
    pub pair: bool,
    pub stride: f32,
    /// forward swing in radians about the top of the part at the end of a wind-up
    pub raise: f32,
    /// growth of the part at the end of a wind-up, as a fraction of its size
    pub swell: f32,
}

const fn part(center: [f32; 3], half: [f32; 3], look: Material) -> Part {
    Part {
        center,
        half,
        look,
        pair: false,
        stride: 0.,
        raise: 0.,
        swell: 0.,
    }
}
impl Part {
    const fn raised(self, raise: f32) -> Part {
        Part { raise, ..self }
    }
    const fn swelling(self, swell: f32) -> Part {
        Part { swell, ..self }
    }
}
const fn pair(center: [f32; 3], half: [f32; 3], look: Material) -> Part {
    Part {
        pair: true,
        ..part(center, half, look)
    }
}
const fn limb(center: [f32; 3], half: [f32; 3], look: Material, stride: f32) -> Part {
    Part {
        stride,
        ..pair(center, half, look)
    }
}

macro_rules! creatures {
    ($($id:literal $kind:ident $row:expr;)*) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        #[repr(u16)]
        pub enum Kind { $($kind=$id,)* }
        static ROWS:&[CreatureDef]=&[$($row,)*];
        impl Kind {
            pub const ALL:&[Kind]=&[$(Kind::$kind,)*];
            pub fn net_kind(self)->u16 { self as u16 }
            pub fn from_net_kind(k:u16)->Option<Self> { Self::ALL.get(k as usize).copied() }
            pub fn def(self)->&'static CreatureDef { &ROWS[self as usize] }
            pub fn name(self)->&'static str { self.def().name }
            pub fn hostile(self)->bool { matches!(self.def().behaviour,Behaviour::Chase|Behaviour::Plod|Behaviour::Ambush|Behaviour::Lob|Behaviour::Swim(SwimRole::AmbushHunt)) }
        }
    }
}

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

creatures! {
    0 Mossback CreatureDef {
        mount:None,
        tame:None, swims:true, farm:None, trade:None,
        name:"Mossback",half_width:0.42,height:1.,health:8.,speed:1.4,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,MIRE_FEN,BOREAL],call:Some(Sfx::MossbackCall),warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[(LEAVES,2,1.)],
        model:&[
            part([0.,0.5,0.],[0.38,0.22,0.5],SHELL),
            part([0.,0.76,-0.05],[0.4,0.06,0.45],MOSS),
            part([0.,0.61,0.62],[0.2,0.18,0.16],BEAK),
            pair([0.1,0.66,0.785],[0.05,0.05,0.01],EYE),
            limb([0.25,0.14,-0.33],[0.08,0.14,0.08],HOOF,-1.),
            limb([0.25,0.14,0.33],[0.08,0.14,0.08],HOOF,1.),
        ]
    };
    1 Gloomstalker CreatureDef {
        mount:None,
        tame:None, swims:true, farm:None, trade:None,
        name:"Gloomstalker",half_width:0.3,height:1.9,health:12.,speed:3.3,
        behaviour:Behaviour::Chase,habitat:Habitat::NightOrCave,biomes:&[],call:Some(Sfx::StalkerGrowl),warn:None,release:None,
        attack:Attack{damage:3.,reach:1.25,windup:0.3,cooldown:1.,knockback:7.,interrupt:false},group:(1,1),sun_damage:1.5,shot:None,
        drops:&[(GLIMMER,1,0.25)],
        model:&[
            part([0.,1.25,0.],[0.22,0.395,0.14],DUSK),
            part([0.,1.78,0.02],[0.17,0.15,0.15],DUSK),
            pair([0.07,1.8,0.175],[0.04,0.025,0.01],EMBER),
            limb([0.1,0.44,0.],[0.07,0.44,0.07],DUSK,1.),
            limb([0.26,1.15,0.035],[0.065,0.4,0.065],DUSK,-1.).raised(1.3),
            part([0.,1.5,-0.2],[0.06,0.06,0.09],SPINE),
            part([0.,1.3,-0.2],[0.05,0.05,0.09],SPINE),
            part([0.,1.1,-0.2],[0.04,0.04,0.09],SPINE),
        ]
    };
    2 Cow CreatureDef {
        mount:None,
        tame:None, swims:true, farm:Some(Livestock {feed:GRAIN,collect:Some((BUCKET,MILK))}), trade:None,
        name:"Cow",half_width:0.44,height:1.52,health:12.,speed:1.1,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,OCHRE_SCRUB],call:Some(Sfx::Moo),warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[(RAW_MEAT,2,1.),(LEATHER,1,0.8)],
        model:&[
            part([0.,0.86,0.],[0.39,0.34,0.62],CREAM),
            part([0.,0.94,-0.35],[0.398,0.27,0.19],PATCH),
            pair([0.385,0.72,0.24],[0.014,0.17,0.2],PATCH),
            part([0.,1.14,0.69],[0.265,0.25,0.24],PATCH),
            pair([0.277,1.405,0.65],[0.05,0.115,0.052],CREAM),
            pair([0.30,1.265,0.695],[0.106,0.056,0.065],HOOF),
            part([0.,1.005,0.941],[0.224,0.117,0.085],ROSE),
            pair([0.115,1.02,1.025],[0.035,0.027,0.012],PATCH),
            pair([0.153,1.23,0.928],[0.064,0.063,0.012],CREAM),
            pair([0.143,1.23,0.94],[0.036,0.045,0.012],EYE),
            limb([0.255,0.27,0.418],[0.098,0.27,0.11],PATCH,1.),
            limb([0.255,0.27,-0.418],[0.098,0.27,0.11],PATCH,-1.),
        ]
    };
    3 Sheep CreatureDef {
        mount:None,
        tame:None, swims:true, farm:Some(Livestock {feed:POD,collect:Some((NOTHING,WOOL))}), trade:None,
        name:"Sheep",half_width:0.405,height:1.21,health:8.,speed:1.35,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,HIGHLANDS,BOREAL],call:Some(Sfx::Bleat),warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[(WOOL,2,1.),(RAW_MEAT,1,1.)],
        model:&[
            part([0.,0.7,0.],[0.383,0.335,0.495],FLEECE),
            part([0.,1.,-0.02],[0.33,0.106,0.43],FLEECE),
            pair([0.37,0.71,0.],[0.055,0.239,0.34],CREAM),
            part([0.,0.91,0.539],[0.215,0.227,0.191],SLATE),
            part([0.,1.131,0.531],[0.24,0.08,0.21],FLEECE),
            pair([0.26,0.99,0.56],[0.089,0.055,0.055],SLATE),
            pair([0.12,0.946,0.73],[0.048,0.041,0.009],CREAM),
            pair([0.12,0.946,0.74],[0.034,0.017,0.009],EYE),
            part([0.,0.798,0.739],[0.06,0.037,0.03],ROSE),
            limb([0.23,0.19,0.31],[0.077,0.19,0.08],SLATE,1.),
            limb([0.23,0.19,-0.31],[0.077,0.19,0.08],SLATE,-1.),
        ]
    };
    4 Pig CreatureDef {
        mount:None,
        tame:None, swims:true, farm:Some(Livestock {feed:ROOT,collect:None}), trade:None,
        name:"Pig",half_width:0.36,height:0.94,health:9.,speed:1.5,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,MIRE_FEN,OCHRE_SCRUB],call:Some(Sfx::Grunt),warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[(RAW_MEAT,2,1.)],
        model:&[
            part([0.,0.512,0.],[0.342,0.265,0.486],ROSE),
            part([0.,0.562,0.5],[0.268,0.236,0.212],ROSE),
            pair([0.196,0.846,0.49],[0.071,0.093,0.055],SNOUT),
            part([0.,0.475,0.755],[0.164,0.094,0.08],SNOUT),
            pair([0.076,0.48,0.835],[0.026,0.04,0.008],PATCH),
            pair([0.16,0.645,0.714],[0.034,0.04,0.012],EYE),
            part([0.,0.632,-0.528],[0.043,0.041,0.07],SNOUT),
            part([0.,0.688,-0.584],[0.037,0.052,0.03],SNOUT),
            limb([0.214,0.13,0.295],[0.08,0.13,0.08],SNOUT,1.),
            limb([0.214,0.13,-0.295],[0.08,0.13,0.08],SNOUT,-1.),
        ]
    };
    5 Chicken CreatureDef {
        mount:None,
        tame:None, swims:true, farm:Some(Livestock {feed:SEEDS,collect:None}), trade:None,
        name:"Chicken",half_width:0.24,height:0.88,health:4.,speed:1.8,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,OCHRE_SCRUB,BOREAL],call:Some(Sfx::Cluck),warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[(FEATHER,2,1.),(RAW_MEAT,1,1.)],
        model:&[
            part([0.,0.389,0.],[0.18,0.174,0.242],CREAM),
            pair([0.18,0.4,-0.03],[0.055,0.114,0.166],BEAK),
            part([0.,0.646,0.184],[0.134,0.153,0.126],CREAM),
            part([0.,0.826,0.18],[0.04,0.054,0.091],COMB),
            part([0.,0.606,0.366],[0.085,0.046,0.074],GOLD),
            part([0.,0.531,0.315],[0.043,0.055,0.029],COMB),
            pair([0.1,0.702,0.31],[0.027,0.032,0.01],EYE),
            part([0.,0.522,-0.265],[0.114,0.106,0.07],SLATE),
            limb([0.091,0.115,0.],[0.03,0.115,0.04],GOLD,1.),
        ]
    };
    6 Mirehulk CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Mirehulk",half_width:0.5,height:2.05,health:30.,speed:1.5,
        behaviour:Behaviour::Plod,habitat:Habitat::NightOrCave,biomes:&[MIRE_FEN,MEADOW,BOREAL],call:Some(Sfx::MireDrone),warn:Some(Sfx::MireHeave),release:None,
        attack:Attack{damage:5.,reach:1.7,windup:0.65,cooldown:1.8,knockback:11.,interrupt:false},group:(2,3),sun_damage:0.8,shot:None,
        drops:&[(PEAT,2,1.),(PEAT,1,0.5)],
        model:&[
            limb([0.22,0.3,0.],[0.15,0.3,0.16],PEAT_HIDE,1.),
            part([0.,1.05,0.04],[0.43,0.45,0.32],PEAT_HIDE),
            part([0.,1.58,-0.08],[0.38,0.13,0.28],MIRE_MOSS),
            part([0.,1.74,-0.14],[0.24,0.06,0.17],MIRE_MOSS),
            part([0.,1.08,-0.3],[0.3,0.3,0.04],MIRE_MOSS),
            part([0.,1.42,0.4],[0.18,0.15,0.13],MIRE_FACE),
            part([0.,1.6,0.42],[0.2,0.04,0.12],MIRE_MOSS),
            pair([0.08,1.47,0.535],[0.04,0.026,0.01],MIRE_EYE),
            limb([0.55,1.08,0.1],[0.12,0.44,0.13],PEAT_HIDE,-0.6).raised(1.7),
            part([-0.22,1.3,0.365],[0.08,0.06,0.01],LICHEN),
            part([0.12,0.78,0.365],[0.06,0.04,0.01],LICHEN),
            pair([0.435,1.2,-0.08],[0.01,0.09,0.07],LICHEN),
            part([0.18,0.95,-0.345],[0.09,0.1,0.01],LICHEN),
        ]
    };
    7 Shardbloom CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Shardbloom",half_width:0.45,height:0.9,health:14.,speed:0.7,
        behaviour:Behaviour::Ambush,habitat:Habitat::NightOrCave,biomes:&[PRISM_REACH,HIGHLANDS,MEADOW,BOREAL],call:None,warn:Some(Sfx::ShardRattle),release:Some(Sfx::ShardBurst),
        attack:Attack{damage:9.,reach:3.2,windup:1.4,cooldown:6.,knockback:12.,interrupt:true},group:(1,1),sun_damage:0.,shot:None,
        drops:&[(SHARD,2,1.),(GLIMMER,1,0.2)],
        model:&[
            part([0.,0.2,0.],[0.45,0.2,0.45],BLOOM_MOSS),
            part([0.,0.47,0.],[0.31,0.13,0.31],BLOOM_MOSS).swelling(0.15),
            part([0.,0.62,0.],[0.22,0.1,0.22],BLOOM_SKIN).swelling(0.5),
            part([0.,0.74,0.],[0.12,0.04,0.12],BLOOM_MOSS).swelling(0.5),
            pair([0.16,0.5,0.32],[0.05,0.025,0.01],BLOOM_EYE),
            pair([0.2,0.66,0.13],[0.035,0.09,0.035],SHARD_GLOW).swelling(1.6),
            pair([0.14,0.7,-0.18],[0.03,0.11,0.03],SHARD_GLOW).swelling(1.6),
            part([0.,0.78,0.04],[0.035,0.12,0.035],SHARD_GLOW).swelling(1.4),
            part([-0.25,0.58,-0.02],[0.03,0.08,0.03],SHARD_GLOW).swelling(1.8),
            limb([0.34,0.05,0.3],[0.06,0.05,0.07],BLOOM_SKIN,1.),
            limb([0.34,0.05,-0.3],[0.06,0.05,0.07],BLOOM_SKIN,-1.),
        ]
    };
    8 Cinderstilt CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Cinderstilt",half_width:0.3,height:2.5,health:12.,speed:2.4,
        behaviour:Behaviour::Lob,habitat:Habitat::NightOrCave,biomes:&[SUN_DUNES,OCHRE_SCRUB,PRISM_REACH,HIGHLANDS],call:Some(Sfx::StiltClack),warn:Some(Sfx::StiltDraw),release:Some(Sfx::StiltSpit),
        attack:Attack{damage:4.,reach:14.,windup:0.9,cooldown:2.6,knockback:4.,interrupt:true},group:(1,2),sun_damage:1.,shot:Some(Shot::Ember),
        drops:&[(CINDER,1,1.),(CINDER,1,0.5)],
        model:&[
            limb([0.12,0.75,0.],[0.032,0.75,0.032],STILT_ASH,0.5),
            limb([0.12,1.48,0.02],[0.06,0.05,0.06],STILT_ASH,0.5),
            part([0.,1.68,-0.02],[0.2,0.15,0.3],STILT_CHAR),
            part([0.,1.8,-0.36],[0.12,0.05,0.12],STILT_ASH),
            pair([0.205,1.7,0.02],[0.01,0.03,0.18],STILT_THROAT),
            pair([0.205,1.62,-0.1],[0.01,0.02,0.1],STILT_THROAT),
            part([0.,2.0,0.2],[0.05,0.22,0.05],STILT_ASH),
            part([0.,1.98,0.26],[0.06,0.07,0.04],STILT_THROAT).swelling(1.2),
            part([0.,2.27,0.25],[0.07,0.07,0.12],STILT_CHAR),
            part([0.,2.25,0.47],[0.022,0.022,0.11],STILT_ASH),
            pair([0.072,2.3,0.32],[0.01,0.022,0.022],STILT_EYE),
        ]
    };
    9 Frosthare CreatureDef {
        mount:None,
        tame:None, swims:true, farm:None, trade:None,
        name:"Frosthare",half_width:0.25,height:0.78,health:5.,speed:2.3,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[POLAR_CAP,BOREAL],call:None,warn:None,release:None,attack:HARMLESS,group:(1,2),sun_damage:0.,shot:None,
        drops:&[(WOOL,1,1.),(RAW_MEAT,1,0.7)],
        model:&[
            part([0.,0.30,0.],[0.19,0.16,0.28],HARE_FUR),
            part([0.,0.42,0.28],[0.14,0.13,0.14],HARE_FUR),
            pair([0.07,0.65,0.25],[0.035,0.13,0.035],HARE_FUR),
            pair([0.07,0.64,0.28],[0.02,0.09,0.01],ROSE),
            pair([0.11,0.45,0.42],[0.025,0.03,0.01],EYE),
            part([0.,0.39,0.43],[0.035,0.025,0.02],ROSE),
            part([0.,0.33,-0.30],[0.07,0.07,0.07],CREAM),
            limb([0.13,0.11,0.17],[0.045,0.11,0.05],SLATE,1.),
            limb([0.14,0.13,-0.17],[0.06,0.13,0.09],HARE_FUR,-1.),
        ]
    };
    10 Dunestrider CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Dunestrider",half_width:0.38,height:1.38,health:10.,speed:1.9,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[SUN_DUNES,OCHRE_SCRUB],call:None,warn:None,release:None,attack:HARMLESS,group:(1,2),sun_damage:0.,shot:None,
        drops:&[(LEATHER,2,1.),(RAW_MEAT,1,1.)],
        model:&[
            part([0.,0.74,0.],[0.30,0.22,0.44],DUNE_SHELL),
            part([0.,0.98,-0.04],[0.24,0.06,0.34],DUNE_CREST),
            part([0.,0.96,0.48],[0.16,0.14,0.18],DUNE_SHELL),
            part([0.,1.18,0.44],[0.04,0.14,0.16],DUNE_CREST),
            part([0.,0.90,0.68],[0.09,0.06,0.10],BEAK),
            pair([0.14,1.00,0.60],[0.025,0.03,0.01],EYE),
            part([0.,0.76,-0.52],[0.12,0.08,0.16],DUNE_SHELL),
            limb([0.18,0.28,0.22],[0.055,0.28,0.065],HOOF,1.),
            limb([0.18,0.28,-0.22],[0.055,0.28,0.065],HOOF,-1.),
        ]
    };
    11 CordSpinner folk("Cord spinner",mantle!(ROSE,0.16));
    12 SeedPresser folk("Seed presser",mantle!(MOSS,0.08));
    13 SkyFocuser folk("Sky focuser",mantle!(GLIMMER_WORN,0.22));
    14 MistCurer folk("Mist curer",mantle!(BEAK,0.12));
    15 BloomDyer folk("Bloom dyer",mantle!(BLOOM_SKIN,0.19));
    16 HearthBinder folk("Hearth binder",mantle!(DUNE_CREST,0.10));
    17 Ashwader CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Ashwader",half_width:0.36,height:1.4,health:10.,speed:1.3,
        behaviour:Behaviour::Wander,habitat:Habitat::Deep,biomes:&[ASH_DUNES,EMBER_FLATS],call:Some(Sfx::WaderHoot),warn:None,release:None,attack:HARMLESS,group:(2,3),sun_damage:0.,shot:None,
        drops:&[(LEATHER,2,1.),(CINDER_PEARL,1,0.25)],
        model:&[
            limb([0.22,0.3,0.3],[0.06,0.3,0.06],STILT_CHAR,1.),
            limb([0.22,0.3,-0.3],[0.06,0.3,0.06],STILT_CHAR,-1.),
            part([0.,0.82,0.],[0.34,0.22,0.48],STILT_ASH),
            part([0.,1.07,-0.04],[0.28,0.04,0.4],STILT_CHAR),
            part([0.,1.13,-0.1],[0.16,0.03,0.26],STILT_CHAR),
            part([0.,1.12,0.52],[0.08,0.2,0.09],STILT_ASH),
            part([0.,1.28,0.66],[0.12,0.1,0.15],STILT_ASH),
            part([0.,1.21,0.88],[0.05,0.035,0.1],STILT_CHAR),
            pair([0.07,1.31,0.815],[0.025,0.02,0.01],SEAM_GLOW),
            part([0.,0.9,-0.56],[0.06,0.05,0.1],STILT_CHAR),
        ]
    };
    18 SlagRam CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Slag ram",half_width:0.42,height:1.3,health:22.,speed:1.4,
        behaviour:Behaviour::Provoked,habitat:Habitat::Deep,biomes:&[VENT_RIDGES,EMBER_FLATS],call:Some(Sfx::RamSnort),warn:Some(Sfx::RamStamp),release:None,
        attack:Attack{damage:5.,reach:1.6,windup:0.55,cooldown:1.6,knockback:12.,interrupt:false},group:(2,3),sun_damage:0.,shot:None,
        drops:&[(HEARTSTONE,1,0.4),(LEATHER,1,1.)],
        model:&[
            part([0.,0.78,0.],[0.38,0.3,0.52],RAM_HIDE),
            part([0.,0.55,0.02],[0.3,0.1,0.42],STILT_CHAR),
            pair([0.385,0.88,0.1],[0.01,0.025,0.22],SEAM_GLOW),
            pair([0.385,0.72,-0.2],[0.01,0.02,0.16],SEAM_GLOW),
            part([0.,0.92,0.7],[0.19,0.17,0.17],RAM_HIDE).raised(0.7),
            part([0.,0.84,0.88],[0.13,0.09,0.04],STILT_CHAR).raised(0.7),
            pair([0.17,1.12,0.64],[0.05,0.07,0.09],HEART_WORN).raised(0.7),
            pair([0.25,1.0,0.68],[0.045,0.09,0.05],HEART_WORN).raised(0.7),
            pair([0.26,0.9,0.76],[0.04,0.04,0.05],HEART_WORN).raised(0.7),
            pair([0.1,0.98,0.875],[0.03,0.025,0.01],EMBER).raised(0.7),
            limb([0.25,0.25,0.33],[0.1,0.25,0.1],STILT_CHAR,1.),
            limb([0.25,0.25,-0.33],[0.1,0.25,0.1],STILT_CHAR,-1.),
        ]
    };
    19 Shardshell CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:Some(Trade{want:CINDER_PEARL,give:GLIMMER,count:2}),
        name:"Shardshell",half_width:0.42,height:1.02,health:14.,speed:0.9,
        behaviour:Behaviour::Trade,habitat:Habitat::Deep,biomes:&[SHARD_GROVE],call:Some(Sfx::ShellChime),warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[(SEAM_CRYSTAL,1,1.),(SHARD,1,0.5)],
        model:&[
            part([0.,0.34,0.],[0.42,0.04,0.5],STILT_ASH),
            part([0.,0.5,0.],[0.4,0.2,0.48],SLATE),
            part([0.,0.74,-0.02],[0.3,0.08,0.38],SLATE),
            part([0.,0.92,0.],[0.05,0.14,0.05],SHARD_GLOW),
            pair([0.17,0.86,0.12],[0.04,0.11,0.04],SHARD_GLOW),
            pair([0.14,0.84,-0.2],[0.035,0.09,0.035],SHARD_GLOW),
            part([0.,0.48,0.6],[0.13,0.11,0.14],STILT_ASH),
            pair([0.07,0.52,0.735],[0.025,0.025,0.01],EYE),
            limb([0.28,0.14,0.28],[0.09,0.14,0.09],STILT_ASH,1.),
            limb([0.28,0.14,-0.28],[0.09,0.14,0.09],STILT_ASH,-1.),
        ]
    };
    20 Cindermite CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Cindermite",half_width:0.34,height:0.9,health:9.,speed:3.0,
        behaviour:Behaviour::Chase,habitat:Habitat::Deep,biomes:&[EMBER_FLATS,ASH_DUNES,VENT_RIDGES],call:Some(Sfx::MiteHiss),warn:None,release:None,
        attack:Attack{damage:3.,reach:1.15,windup:0.35,cooldown:1.1,knockback:6.,interrupt:false},group:(1,2),sun_damage:0.,shot:None,
        drops:&[(CINDER,2,1.),(SEAM_CRYSTAL,1,0.3)],
        // a low body on long legs with two glowing spines on its back,
        // which flare up as it winds up a bite so it shows at eye height
        model:&[
            part([0.,0.42,0.],[0.3,0.14,0.42],STILT_CHAR),
            part([0.,0.58,-0.04],[0.22,0.04,0.32],CINDER_GLOW),
            pair([0.1,0.74,-0.06],[0.035,0.13,0.14],CINDER_GLOW).swelling(1.0),
            part([0.,0.40,0.48],[0.16,0.1,0.1],STILT_CHAR),
            pair([0.09,0.34,0.6],[0.03,0.03,0.06],STILT_ASH).raised(0.8),
            pair([0.08,0.44,0.585],[0.025,0.02,0.01],SEAM_GLOW),
            limb([0.32,0.17,0.28],[0.04,0.17,0.04],STILT_ASH,1.),
            limb([0.34,0.17,0.],[0.04,0.17,0.04],STILT_ASH,-1.),
            limb([0.32,0.17,-0.28],[0.04,0.17,0.04],STILT_ASH,1.),
        ]
    };
    21 Dog CreatureDef {
        mount:None,
        tame:Some(Taming{food:RAW_MEAT,odds:0.34,duty:Duty::Guard,collar:([0.,0.66,0.3],[0.15,0.04,0.1])}),
        swims:true, farm:None, trade:None,
        name:"Dog",half_width:0.3,height:0.92,health:16.,speed:2.0,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,BOREAL,HIGHLANDS],call:None,warn:None,release:None,
        attack:Attack{damage:4.,reach:1.5,windup:0.25,cooldown:0.9,knockback:5.,interrupt:false},group:(1,3),sun_damage:0.,shot:None,
        drops:&[],
        // a lean four-legged body with a long snout, ears up and the tail raised
        model:&[
            part([0.,0.52,-0.05],[0.17,0.14,0.36],PEAT_HIDE),
            part([0.,0.5,-0.06],[0.175,0.09,0.2],CREAM),
            part([0.,0.7,0.36],[0.13,0.12,0.13],PEAT_HIDE),
            part([0.,0.65,0.53],[0.07,0.06,0.07],CREAM),
            part([0.,0.67,0.6],[0.035,0.03,0.015],SLATE),
            pair([0.07,0.75,0.49],[0.025,0.025,0.01],EYE),
            pair([0.08,0.86,0.33],[0.035,0.06,0.025],SLATE),
            part([0.,0.67,-0.48],[0.04,0.04,0.14],PEAT_HIDE).raised(0.5),
            limb([0.1,0.2,0.2],[0.05,0.2,0.05],PEAT_HIDE,1.),
            limb([0.1,0.2,-0.3],[0.05,0.2,0.05],PEAT_HIDE,-1.),
        ]
    };
    22 Cat CreatureDef {
        mount:None,
        tame:Some(Taming{food:DART,odds:0.3,duty:Duty::Ward(Kind::Shardbloom),collar:([0.,0.47,0.22],[0.11,0.03,0.07])}),
        swims:false, farm:None, trade:None,
        name:"Cat",half_width:0.22,height:0.62,health:10.,speed:2.2,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[OCHRE_SCRUB,MIRE_FEN,MEADOW],call:None,warn:None,release:None,attack:HARMLESS,group:(1,1),sun_damage:0.,shot:None,
        drops:&[],
        // a small low body, a round head with pointed ears and a long curled tail
        model:&[
            part([0.,0.32,-0.04],[0.12,0.1,0.26],SLATE),
            part([0.,0.48,0.27],[0.11,0.1,0.1],SLATE),
            part([0.,0.44,0.37],[0.05,0.035,0.02],CREAM),
            pair([0.05,0.51,0.37],[0.025,0.02,0.01],BLOOM_EYE),
            pair([0.07,0.61,0.25],[0.03,0.04,0.02],SLATE),
            part([0.,0.4,-0.38],[0.03,0.03,0.12],SLATE).raised(0.8),
            part([0.,0.5,-0.5],[0.03,0.09,0.03],CREAM).raised(0.8),
            limb([0.07,0.12,0.15],[0.035,0.12,0.035],SLATE,1.),
            limb([0.07,0.12,-0.2],[0.035,0.12,0.035],SLATE,-1.),
        ]
    };
    23 Horse CreatureDef {
        mount:Some(Mount{gallop:8.0,leap:1.55,swim:0.35,seat:0.55,settle:(0.15,0.25),saddle:([0.,1.27,0.0],[0.30,0.045,0.26])}),
        tame:None, swims:true, farm:None, trade:None,
        name:"Horse",half_width:0.45,height:1.6,health:24.,speed:1.6,
        behaviour:Behaviour::Wander,habitat:Habitat::DayGrass,biomes:&[MEADOW,OCHRE_SCRUB,HIGHLANDS],call:None,warn:None,release:None,attack:HARMLESS,group:(1,3),sun_damage:0.,shot:None,
        drops:&[(LEATHER,2,1.)],
        // a long deep body on four long legs, a raised neck with a dark mane and a long head
        model:&[
            part([0.,1.0,-0.05],[0.29,0.26,0.69],DUNE_SHELL),
            part([0.,1.34,0.56],[0.155,0.30,0.17],DUNE_SHELL),
            part([0.,1.46,0.44],[0.035,0.26,0.05],SLATE),
            part([0.,1.56,0.82],[0.11,0.11,0.24],DUNE_SHELL),
            part([0.,1.53,1.05],[0.08,0.07,0.02],CREAM),
            pair([0.11,1.6,0.86],[0.015,0.025,0.03],EYE),
            pair([0.06,1.72,0.66],[0.03,0.06,0.025],DUNE_SHELL),
            part([0.,0.9,-0.77],[0.075,0.34,0.075],SLATE).raised(0.4),
            limb([0.18,0.4,0.49],[0.098,0.4,0.105],DUNE_SHELL,1.),
            limb([0.18,0.4,-0.55],[0.098,0.4,0.105],DUNE_SHELL,-1.),
        ]
    };
    24 Veilback CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Veilback",half_width:0.36,height:1.9,health:14.,speed:1.6,
        behaviour:Behaviour::Wander,habitat:Habitat::Deep,biomes:&[GLOW_LAWNS,CHIME_SPIRES],call:Some(Sfx::VeilbackCall),warn:None,release:None,attack:HARMLESS,group:(2,4),sun_damage:0.,shot:None,
        drops:&[(VEIL_SILK,1,1.),(RAW_MEAT,1,0.6)],
        // a pale grazer on six long legs with a tall lilac sail along its back,
        // a long neck, dark eyes and a tail with a glowing tip
        model:&[
            part([0.,1.0,0.],[0.24,0.2,0.55],CHALK_HIDE),
            part([0.,0.84,0.02],[0.2,0.05,0.45],VEIL),
            part([0.,1.36,-0.3],[0.03,0.18,0.16],VEIL),
            part([0.,1.5,0.],[0.03,0.32,0.15],VEIL),
            part([0.,1.36,0.28],[0.03,0.18,0.13],VEIL),
            part([0.,1.83,0.],[0.035,0.02,0.15],LUMEN_GLOW),
            part([0.,1.12,0.48],[0.19,0.18,0.17],CHALK_HIDE),
            part([0.,1.34,0.59],[0.14,0.23,0.14],CHALK_HIDE),
            part([0.,1.6,0.78],[0.155,0.145,0.22],CHALK_HIDE),
            part([0.,1.54,1.02],[0.09,0.07,0.05],VEIL),
            pair([0.157,1.65,0.86],[0.01,0.045,0.045],EYE),
            pair([0.09,1.77,0.7],[0.025,0.08,0.03],VEIL),
            part([0.,1.04,-0.72],[0.04,0.04,0.18],CHALK_HIDE),
            part([0.,1.04,-0.93],[0.055,0.055,0.04],LUMEN_GLOW),
            limb([0.2,0.42,0.38],[0.05,0.42,0.05],CHALK_HIDE,1.),
            limb([0.23,0.42,0.],[0.05,0.42,0.05],CHALK_HIDE,-1.),
            limb([0.2,0.42,-0.38],[0.05,0.42,0.05],CHALK_HIDE,1.),
        ]
    };
    25 Hushhound CreatureDef {
        mount:None,
        tame:None, swims:false, farm:None, trade:None,
        name:"Hushhound",half_width:0.32,height:1.2,health:16.,speed:3.1,
        behaviour:Behaviour::Chase,habitat:Habitat::Deep,biomes:&[GLOW_LAWNS,CHIME_SPIRES,GLASS_FLATS],call:Some(Sfx::HushhoundCall),warn:Some(Sfx::HushhoundWarn),release:None,
        attack:Attack{damage:4.,reach:1.3,windup:0.55,cooldown:1.2,knockback:7.,interrupt:true},group:(1,2),sun_damage:0.,shot:None,
        drops:&[(CHIMESTONE,1,1.),(SKYQUILL,1,0.15)],
        // an eyeless hunter, low at the shoulders, whose fan of lilac plates
        // spreads and rings before it lunges
        model:&[
            part([0.,0.62,-0.05],[0.27,0.19,0.48],KEEPER_PLATE),
            part([0.,0.78,0.28],[0.3,0.15,0.18],KEEPER_PLATE),
            part([0.,0.68,0.64],[0.16,0.13,0.18],CHALK_HIDE).raised(0.4),
            part([0.,0.62,0.825],[0.1,0.012,0.01],LUMEN_GLOW).raised(0.4),
            part([0.,1.0,0.15],[0.02,0.2,0.08],VEIL).swelling(0.6),
            pair([0.12,0.96,0.05],[0.02,0.17,0.07],VEIL).swelling(0.7),
            pair([0.21,0.9,-0.08],[0.02,0.14,0.06],VEIL).swelling(0.8),
            part([0.,1.21,0.15],[0.025,0.02,0.085],LUMEN_GLOW).swelling(0.6),
            limb([0.2,0.22,0.3],[0.065,0.22,0.065],KEEPER_PLATE,1.),
            limb([0.2,0.22,-0.32],[0.065,0.22,0.065],KEEPER_PLATE,-1.),
            part([0.,0.7,-0.6],[0.04,0.04,0.14],CHALK_HIDE).raised(0.5),
        ]
    };
    26 Bellcrab CreatureDef {
        mount:None, tame:None, swims:false, farm:None, trade:None,
        name:"Bellcrab",half_width:0.45,height:0.85,health:12.,speed:1.4,
        behaviour:Behaviour::Wander,habitat:Habitat::Deep,biomes:&[GLASS_FLATS,CHIME_SPIRES],
        call:None,warn:None,release:None,attack:HARMLESS,group:(2,3),sun_damage:0.,shot:None,
        drops:&[(CHIMESTONE,1,1.),(SHARD,1,0.25)],
        model:&[
            part([0.,0.34,0.],[0.41,0.14,0.34],KEEPER_PLATE),
            part([0.,0.51,-0.04],[0.34,0.09,0.26],VEIL),
            part([0.,0.64,-0.06],[0.23,0.05,0.19],CHALK_HIDE),
            pair([0.18,0.58,0.26],[0.035,0.15,0.035],CHALK_HIDE),
            pair([0.18,0.74,0.26],[0.09,0.09,0.09],LUMEN_GLOW),
            pair([0.18,0.75,0.34],[0.052,0.057,0.03],EYE),
            pair([0.34,0.31,0.43],[0.07,0.06,0.14],KEEPER_PLATE),
            pair([0.34,0.34,0.59],[0.13,0.11,0.1],VEIL),
            pair([0.34,0.42,0.72],[0.09,0.035,0.11],CHALK_HIDE),
            pair([0.34,0.28,0.72],[0.09,0.035,0.11],CHALK_HIDE),
            limb([0.43,0.15,0.23],[0.06,0.15,0.05],CHALK_HIDE,1.),
            limb([0.46,0.15,0.],[0.06,0.15,0.05],VEIL,-1.),
            limb([0.43,0.15,-0.23],[0.06,0.15,0.05],CHALK_HIDE,1.),
        ]
    };
    27 ShoalFin CreatureDef {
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
    28 InkSquid CreatureDef {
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
    29 SandTurtle CreatureDef {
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
    30 TideRunner CreatureDef {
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
    31 TrenchMaw CreatureDef {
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
    32 Bee bee::ROW;
}

pub const JOBS:[Kind;6]=[Kind::CordSpinner,Kind::SeedPresser,Kind::SkyFocuser,Kind::MistCurer,Kind::BloomDyer,Kind::HearthBinder];
pub fn check() -> Result<(), String> {
    for (i, &k) in Kind::ALL.iter().enumerate() {
        ensure!(k.net_kind() as usize == i && i < 255, "bad creature id {k:?}");
        let d = k.def();
        ensure!(
            d.health > 0. && d.speed > 0. && d.half_width > 0. && d.height > 0. && !d.model.is_empty(),
            "bad dimensions {k:?}"
        );
        ensure!(d.group.0 >= 1 && d.group.0 <= d.group.1 && d.group.1 <= 7, "bad group {k:?}");
        let a = d.attack;
        ensure!(
            !(k.hostile() || matches!(d.behaviour, Behaviour::Provoked | Behaviour::Hive)) || (a.damage > 0. && a.reach > 0. && a.windup > 0. && a.cooldown > 0. && a.knockback >= 0.),
            "bad attack {k:?}"
        );
        ensure!((d.behaviour == Behaviour::Lob) == d.shot.is_some(), "{k:?}: only a thrower has a shot");
        ensure!((d.behaviour == Behaviour::Trade) == d.trade.is_some(), "{k:?}: only a trader has a trade");
        if let Some(t) = &d.tame {
            ensure!(!k.hostile() && (0. ..=1.).contains(&t.odds) && Item::known(t.food.0).is_some(), "{k:?}: bad taming");
            ensure!(t.collar.1.iter().all(|v| *v > 0.), "{k:?}: bad collar");
            if let Duty::Ward(foe) = t.duty {
                ensure!(foe.hostile(), "{k:?} wards off a creature that is not hostile");
            }
        }
        if let Some(m) = &d.mount {
            ensure!(!k.hostile() && d.tame.is_none() && m.gallop > crate::player::SPRINT_SPEED, "{k:?}: a mount is tame by riding and outruns a sprint");
            ensure!(m.leap >= 1. && (0. ..=1.).contains(&m.swim) && m.seat > 0. && m.settle.0 > 0. && m.settle.1 > 0., "{k:?}: bad mount");
        }
        let below = d.biomes.iter().filter(|b| b.def().realm != super::realms::RealmId::SURFACE).count();
        let deep = d.habitat == Habitat::Deep;
        ensure!(if deep { below > 0 && below == d.biomes.len() } else { below == 0 }, "{k:?}: deep creatures and only they live in the biomes of realms below the surface");
        ensure!(d.habitat != Habitat::Water || (!d.biomes.is_empty() && d.biomes.iter().all(|b| b.def().sea)), "{k:?}: water creatures live in sea biomes");
        ensure!(d.biomes.iter().all(|b| b.def().realm == d.biomes.first().map_or(super::realms::RealmId::SURFACE, |f| f.def().realm)), "{k:?}: a creature lives in one realm");
        for p in d.model {
            ensure!(
                p.half.iter().all(|v| *v > 0.) && FIGURE_LOOKS.iter().any(|(id, _)| *id == p.look),
                "bad part {k:?}"
            );
        }
        for &(item, n, chance) in d.drops {
            ensure!(
                item != NOTHING && Item::known(item.0).is_some() && n > 0 && n <= item.def().max_stack && (0.0..=1.).contains(&chance),
                "bad drop {k:?}"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cindermite_flares_glowing_spines_toward_eye_height_as_it_bites() {
        let d = Kind::Cindermite.def();
        assert!(d.behaviour == Behaviour::Chase, "it still hunts the same way");
        let top = |charge: f32| d.model.iter().map(|p| p.center[1] + p.half[1] * (1. + p.swell * charge)).fold(0., f32::max);
        assert!(top(0.) > 0.85 && top(1.) > 0.98, "{} at rest, {} winding up", top(0.), top(1.));
        let glows = |m: Material| FIGURE_LOOKS.iter().any(|(id, l)| *id == m && l.glow);
        assert!(d.model.iter().any(|p| p.swell > 0. && glows(p.look)), "the part that flares glows");
    }

    #[test]
    fn bellcrabs_walk_in_small_groups_and_shed_chimestone() {
        let crab = Kind::Bellcrab.def();
        assert!(!Kind::Bellcrab.hostile());
        assert_eq!(crab.biomes, &[GLASS_FLATS, CHIME_SPIRES]);
        assert_eq!(crab.group, (2, 3));
        assert!(crab.drops.contains(&(CHIMESTONE, 1, 1.)));
    }

    #[test]
    fn hollowheart_creatures_give_its_materials_and_the_hushhound_warns_before_it_bites() {
        let gives = |k: Kind, item| k.def().drops.iter().any(|d| d.0 == item && d.2 >= 1.);
        assert!(gives(Kind::Veilback, VEIL_SILK), "every veilback gives silk for the sailwing");
        assert!(gives(Kind::Hushhound, CHIMESTONE));
        assert!(Kind::Hushhound.def().drops.iter().any(|d| d.0 == SKYQUILL && d.2 < 0.5), "a rare skyquill too");
        assert!(!Kind::Veilback.hostile() && Kind::Hushhound.hostile());
        let h = Kind::Hushhound.def();
        assert!(h.warn.is_some() && h.attack.windup >= 0.5, "time to raise a shield");
        assert!(h.model.iter().any(|p| p.swell > 0.), "its plates spread as it winds up");
        for k in [Kind::Veilback, Kind::Hushhound] {
            assert!(k.def().biomes.iter().all(|b| b.def().realm == super::super::realms::RealmId::HOLLOW));
        }
    }
}
