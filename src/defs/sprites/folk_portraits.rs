//! Distinct 16x16 callstone portraits for Hexfolk traders, the Wayfarer,
//! and raiders so each role reads by silhouette as well as colour.
use super::{Grid, Palette, Sprite, drawn, sprite};
use crate::defs::creatures::Kind;

const PAL: &Palette = &[
    ('s', 0xd8b490), // warm skin
    ('S', 0xa67f5e), // shaded skin
    ('p', 0x7c8694), // pale raider skin
    ('P', 0x525a66), // shaded raider skin
    ('y', 0xe8c45c), // straw / gold
    ('Y', 0xa8822c), // dark straw / bronze
    ('c', 0x58a6c4), // sky cloth / glass
    ('C', 0x2c5c78), // deep blue
    ('g', 0x5ea864), // herb green
    ('G', 0x2f683a), // dark green
    ('m', 0xd65e92), // magenta / rose
    ('M', 0x862c56), // plum
    ('r', 0xd83b2e), // crimson / red eye
    ('R', 0x7a1c18), // dark crimson
    ('i', 0x9aa4b2), // iron
    ('I', 0x555e6a), // dark iron
    ('b', 0x7a4e32), // leather brown
    ('B', 0x422616), // dark brown
    ('t', 0xe2c496), // pale cloth / ivory
    ('v', 0x9868c8), // violet brew
];

// Cord spinner: wrapped round turban with a side bobbin pin.
const CORD_SPINNER: Grid = [
    "................",
    "....kttttttk....",
    "...ktttttTtk....",
    "..kttttttttyyk..",
    "..ktTTTTtttkYk..",
    "..kkkkkkkkkk....",
    "...kssssssk.....",
    "...kskssksk.....",
    "...ksSsssSk.....",
    "....kssssk......",
    "....kSssSk......",
    "...k233332k.....",
    "..k233yy332k....",
    "..k23333332k....",
    "...kkkkkkkk.....",
    "................",
];

// Seed presser: wide low straw sun-hat brimming across the portrait.
const SEED_PRESSER: Grid = [
    "................",
    ".....kkkkkk.....",
    "....kyyyyyyk....",
    "...kyyYYYYyyk...",
    ".kkkyyyyyyyykkk.",
    "kyyyyyYYYYyyyyyk",
    ".kkkkkkkkkkkkkk.",
    "...kssssssk.....",
    "...kskssksk.....",
    "...kssssssk.....",
    "....kSssSk......",
    "...kGggggGk.....",
    "..kGggssggGk....",
    "..kGggggggGk....",
    "...kkkkkkkk.....",
    "................",
];

// Sky focuser: tall pointed scholar hood with a brass monocle over one eye.
const SKY_FOCUSER: Grid = [
    ".......kk.......",
    "......kCCk......",
    ".....kCccCk.....",
    "....kCccccCk....",
    "...kCccccccCk...",
    "...kCyyyyyyCk...",
    "...ksssssyyk....",
    "...kskssycCk....",
    "...ksssssyyk....",
    "....kssssk......",
    "....kSssSk......",
    "...kCccccCk.....",
    "..kCccwwccCk....",
    "..kCccccccCk....",
    "...kkkkkkkk.....",
    "................",
];

// Mist curer: rounded pale apothecary cowl with a green leaf badge on the brow.
const MIST_CURER: Grid = [
    "................",
    "....kkkkkkkk....",
    "...kttttttttk...",
    "..ktttkggktttk..",
    "..kttkggggkttk..",
    "..ktttkggktttk..",
    "..kttksssskttk..",
    "..kttkskskkttk..",
    "..kttksssskttk..",
    "..ktttkssktttk..",
    "...kttttttttk...",
    "...kggggggggk...",
    "..kGggttttggGk..",
    "..kGggggggggGk..",
    "...kkkkkkkkkk...",
    "................",
];

// Bloom dyer: jaunty slanted beret with a bright flower plume on the right.
const BLOOM_DYER: Grid = [
    "................",
    ".....kkkkkk.kk..",
    "...kmmmmmmmkmmk.",
    "..kmmmmmmMMkmwk.",
    "..kmmMMMMmmkmmk.",
    "...kkkkkkkkkggk.",
    "...kssssssk.kk..",
    "...kskssksk.....",
    "...kssssssk.....",
    "....kSssSk......",
    "...kMmmmmMk.....",
    "..kMmmyymmMk....",
    "..kMmmmmmmMk....",
    "...kkkkkkkk.....",
    "................",
    "................",
];

// Hearth binder: heavy forged brow-guard with twin glowing smith goggles.
const HEARTH_BINDER: Grid = [
    "................",
    "...kkkkkkkkkk...",
    "..kIiiiiiiiiIk..",
    "..kIiiYYYYiiIk..",
    "..kkyykkkkkyyk..",
    "..kywwkyykywwk..",
    "..kkyykkkkkyyk..",
    "...kssssssk.....",
    "...ksSssSsk.....",
    "....kSssSk......",
    "..kBbbbbbbbbBk..",
    "..kBbIiiiiIbBk..",
    "..kBbbbbbbbbBk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

// Flask steeper: tall flared alchemist hat with a bright violet band and cork.
const FLASK_STEEPER: Grid = [
    "......kkkk......",
    ".....kbbbbk.....",
    ".....kvvvvk.....",
    "....kBbbbbBk....",
    "....kBbbbbBk....",
    "...kBvvvvvvBk...",
    "..kkbbbbbbbbkk..",
    "...kssssssk.....",
    "...kskssksk.....",
    "...kssssssk.....",
    "....kSssSk......",
    "...kBvvvvvvBk...",
    "..kBbvwwwwvbBk..",
    "..kBvvvvvvvvBk..",
    "...kkkkkkkkkk...",
    "................",
];

// Wayfarer: broad notched traveller hat with a high crimson neck-scarf.
const WAYFARER: Grid = [
    "................",
    "....kk....kk....",
    "...kbbkkkkbbk...",
    "...kbbbbbbbbk...",
    ".kkbbbbYYbbbbkk.",
    "kbbBBBBBBBBBBbbk",
    ".kkkkkkkkkkkkkk.",
    "...kssssssk.....",
    "...kskssksk.....",
    "..kkRRRRRRkk....",
    "..krrrrrrrrrk...",
    "..krrRrrrrRrk...",
    "..krrrrrrrrrk...",
    "...kkkk..kkk....",
    "..........kk....",
    "................",
];

// Hexreaver: horned iron war-helm with a glowing red eye slit.
const HEXREAVER: Grid = [
    "..kk........kk..",
    ".kttk......kttk.",
    ".kttkk....kkttk.",
    "..kIikkkkkkiIk..",
    "..kIiiiiiiiiIk..",
    "..kIiiIIIIiiIk..",
    "..kIkkkkkkkkIk..",
    "..kIkrkIIkrkIk..",
    "..kIkkkkkkkkIk..",
    "...kIppppppIk...",
    "...kIpPPPPpIk...",
    "..kIiiiiiiiiIk..",
    "..kIiiRRRRiiIk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

// Slingraider: pointed dark bandit hood with a red brow wrap and face mask.
const SLINGRAIDER: Grid = [
    ".......kk.......",
    "......kBBk......",
    ".....kBbbBk.....",
    "....kBbbbbBk....",
    "...kBrrrrrrBk...",
    "...kBppppppBk...",
    "...kBpkppkpBk...",
    "...kBppppppBk...",
    "...kBIIIIIIBk...",
    "...kBiiIIiiBk...",
    "..kBbiIIIIibBk..",
    "..kBbbbbbbbbBk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
    "................",
];

// Raid captain: towering crimson banner crest above a tusked war-helm.
const RAID_CAPTAIN: Grid = [
    ".....kkkkkk.....",
    ".....krrrrk.....",
    ".....kryyrk.....",
    ".....krrrrk.....",
    "...kkIiiiiIkk...",
    "..kIiiiiiiiiIk..",
    "..kIkkkkkkkkIk..",
    "..kIkrkIIkrkIk..",
    "..kIkkkkkkkkIk..",
    ".ktkIppppppIktk.",
    ".kttkIpPPpIkttk.",
    "..kkIiiiiiiIkk..",
    "..kIirrrrrriIk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];

// Iron warden: broad square iron helm with a visor slit and glowing chest core.
const IRON_WARDEN: Grid = [
    "................",
    "..kkkkkkkkkkkk..",
    ".kIiiiiiiiiiiIk.",
    ".kIiiIIIIIIiiIk.",
    ".kIkkkkkkkkkkIk.",
    ".kIkkyyIIyykkIk.",
    ".kIkkkkkkkkkkIk.",
    ".kIiiiiiiiiiiIk.",
    "..kIiiIIIIiiIk..",
    ".kkIiiiiiiiiIkk.",
    "kIiiIiYYYYiIiiIk",
    "kIiiIiywwyiIiiIk",
    "kIiiIiYYYYiIiiIk",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
];

// Driftling: rounded snow head topped by a carved bronze waker mask.
const DRIFTLING: Grid = [
    "................",
    "....kkkkkkkk....",
    "...kbbbbbbbbk...",
    "..kbbkkyykkbbk..",
    "..kbbkywwykbbk..",
    "..kbbkkyykkbbk..",
    "...kBbbbbbbBk...",
    "....kkkkkkkk....",
    "...kwwwwwwwwk...",
    "..kwwttwwttwwk..",
    "..kwwwwwwwwwwk..",
    ".khhkwwwwwwkhhk.",
    "..kk.kwwwwk.kk..",
    ".....kkkkkk.....",
    "................",
    "................",
];

const SPINNER_PAL: &Palette = &[
    ('s', 0xd8b490), ('S', 0xa67f5e), ('t', 0xe2c496), ('T', 0xb69464),
    ('y', 0xe8c45c), ('Y', 0xa8822c), ('c', 0x58a6c4), ('C', 0x2c5c78),
];

pub fn portrait(kind: Kind) -> Option<Sprite> {
    Some(match kind {
        Kind::CordSpinner => sprite(&CORD_SPINNER, SPINNER_PAL, [0.98, 0.55, 0.46]),
        Kind::SeedPresser => drawn(&SEED_PRESSER, PAL),
        Kind::SkyFocuser => drawn(&SKY_FOCUSER, PAL),
        Kind::MistCurer => drawn(&MIST_CURER, PAL),
        Kind::BloomDyer => drawn(&BLOOM_DYER, PAL),
        Kind::HearthBinder => drawn(&HEARTH_BINDER, PAL),
        Kind::FlaskSteeper => drawn(&FLASK_STEEPER, PAL),
        Kind::Wayfarer => drawn(&WAYFARER, PAL),
        Kind::Hexreaver => drawn(&HEXREAVER, PAL),
        Kind::Slingraider => drawn(&SLINGRAIDER, PAL),
        Kind::RaidCaptain => drawn(&RAID_CAPTAIN, PAL),
        Kind::IronWarden => drawn(&IRON_WARDEN, PAL),
        Kind::Driftling => drawn(&DRIFTLING, PAL),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trader_and_raider_portraits_have_distinct_silhouettes() {
        let kinds = [
            Kind::CordSpinner, Kind::SeedPresser, Kind::SkyFocuser, Kind::MistCurer,
            Kind::BloomDyer, Kind::HearthBinder, Kind::FlaskSteeper, Kind::Wayfarer,
            Kind::Hexreaver, Kind::Slingraider, Kind::RaidCaptain,
            Kind::IronWarden, Kind::Driftling,
        ];
        let mut shapes: Vec<[u16; 16]> = Vec::new();
        for kind in kinds {
            let s = portrait(kind).expect("portrait exists");
            s.check().unwrap();
            let mut mask = [0u16; 16];
            for (y, row) in mask.iter_mut().enumerate() {
                for x in 0..16 {
                    if s.pixel(x, y).is_some() {
                        *row |= 1 << x;
                    }
                }
            }
            assert!(!shapes.contains(&mask), "{kind:?} shares an identical silhouette with another portrait");
            shapes.push(mask);
        }
    }
}
