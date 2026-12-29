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
    ('T', 0xb69464), // shaded pale cloth
    ('f', 0xc4dde6), // mist
    ('o', 0xf08a2c), // spark
];

// Cord spinner: rose head scarf, holding a ball of cream yarn with a loose
// thread.
const CORD_SPINNER: Grid = [
    "................",
    "...kkkkkk..w....",
    "..k443333k..w...",
    ".k43333333k.w...",
    ".k3kkkkkk3k..w..",
    ".kkssssssk...w..",
    "..kskssksk..w...",
    "..ksSssSsk..w...",
    "...kssssk..kwk..",
    "...kSssSk.kt3tk.",
    "..k23332kkt3tt3k",
    ".k2334332k3tt3tk",
    ".k2333332ktt3tTk",
    ".k2222222.kT3Tk.",
    "..kkkkkkk..kkk..",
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

// Sky focuser: pointed blue hood with a star, looking through a brass
// spyglass that points at the sky.
const SKY_FOCUSER: Grid = [
    "......kk....kkk.",
    ".....kCCk..kcwck",
    "....kCcwCk.kccck",
    "...kCccccCkkyyk.",
    "..kCccccccCyyk..",
    "..kCCCCCCCyyk...",
    "..ksssssyyk.....",
    "..kskssyyk......",
    "..ksssssk.......",
    "...kSsSk........",
    "..kCccccCk......",
    ".kCccwccccCk....",
    ".kCcccccccCk....",
    ".kCCCCCCCCCk....",
    "..kkkkkkkkkk....",
    "................",
];

// Mist curer: pale hood and a cloth over the mouth, beside a ham hanging in
// curls of mist.
const MIST_CURER: Grid = [
    "............k...",
    "....kkkkk...k...",
    "...kttttTk.kwk..",
    "..kttttttTkkwk..",
    "..ktkkkkkTkkrk..",
    "..ktksssskkrrRk.",
    "..ktkskskkrrrRk.",
    "..ktkssssktrrrRk",
    "..ktkffffktrrrRk",
    "..kttkffkTkttRk.",
    "...kttttTk.kkk.f",
    "..kgggggggk.ff.f",
    ".kGggttgggGk..f.",
    ".kGgggggggGk.ff.",
    "..kkkkkkkkk.....",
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

// Hearth binder: leather cap and brass goggles, holding up a smith's hammer
// with sparks.
const HEARTH_BINDER: Grid = [
    "..........kkkkk.",
    "....kkkkk.kiiiIk",
    "...kbbbbbkkiiiIk",
    "..kbbbbbbbkkjkkk",
    "..kyykkyykko.kjk",
    "..kycykycyk.okjk",
    "..kyykkyykko.kjk",
    "..ksssssssk..kjk",
    "..kskssskSk..kjk",
    "...kSsssSk..ksSk",
    "..kbbbbbbbbkkssk",
    ".kBbbIiiIbbBkkk.",
    ".kBbbbbbbbbBk...",
    ".kBbbbbbbbbBk...",
    "..kkkkkkkkkk....",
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

// Hexreaver: horned iron helm with red eyes, holding a violet double axe.
const HEXREAVER: Grid = [
    ".k.....k...kjk..",
    "ktk...ktk.kkjkk.",
    "ktkkkkktkkwvjvwk",
    ".kIiiiiIkkwvjvwk",
    ".kIiiiiIkkwvjvwk",
    ".kkkkkkkk.kkjkk.",
    ".kIrkkrIk..kjk..",
    ".kkkkkkkk..kjk..",
    "..kppppk...kjk..",
    "..kpPPpk...kjk..",
    ".kIiiiiIk..kpk..",
    "kIiiRRiiIk.kpk..",
    "kIiiiiiiIk.kjk..",
    "kIiiiiiiIk.kjk..",
    ".kkkkkkkk...k...",
    "................",
];

// Slingraider: brown hood with a red brow wrap, swinging a sling with a
// stone over its head.
const SLINGRAIDER: Grid = [
    ".kk.............",
    "kiik.jjjj.......",
    "kIik......jj....",
    ".kk.kkk.....j...",
    "...kBBBk.....j..",
    "..kBbbbBk.....j.",
    ".kBrrrrrBk....j.",
    ".kBppppbBk....j.",
    ".kBpkppkBk...kpk",
    ".kBIIIIIBk..kppk",
    ".kBiIIIiBk.kpPk.",
    "kBbbbbbbbBkpPk..",
    "kBbbbbbbbbBkk...",
    "kBbbbbbbbbBk....",
    ".kkkkkkkkkk.....",
    "................",
];

// Raid captain: gold-trimmed helm with a red crest and tusks, holding a red
// war banner on a gold pole.
const RAID_CAPTAIN: Grid = [
    "...kkkk...kkkkkk",
    "...krrk...kyrrrk",
    "...krrk...kyryrk",
    "..kkkkkk..kyrrrk",
    ".kIyyyyIk.kyrrk.",
    ".kIiiiiIk.kyrk..",
    ".kIkkkkIk.kyk...",
    ".kIrkkrIk.kyk...",
    ".kIkkkkIk.kyk...",
    "ktkppppktkkyk...",
    "kttkpPkttkpyk...",
    ".kkIiiIkkpPyk...",
    ".kIirrriIkkyk...",
    ".kIiyyyiIk.yk...",
    "..kkkkkkk..k....",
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
