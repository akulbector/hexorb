//! What a fishing line brings up when it is reeled in during a bite.
//!
//! Each row is an item, a weight and the water it is found in. Fish are
//! most of the haul; junk is common in small ponds and rare in open water;
//! treasure is rare everywhere and a little less rare in rain and open
//! water. The biome's own fish is added with a large weight, so a line in
//! a cold lake mostly brings up snow char.

use crate::craft::Item;
use crate::defs::items;

/// Which water a row is found in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Water {
    Sea,
    Fresh,
    Any,
}

/// What kind of thing a row is, which decides how rain and open water
/// change its weight.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Haul {
    Fish,
    Junk,
    Treasure,
}

#[derive(Clone, Copy, Debug)]
pub struct CatchRow {
    pub item: Item,
    pub weight: f32,
    pub water: Water,
    pub haul: Haul,
}

const fn row(item: Item, weight: f32, water: Water, haul: Haul) -> CatchRow {
    CatchRow { item, weight, water, haul }
}

pub const CATCHES: &[CatchRow] = &[
    row(items::FIN, 30.0, Water::Sea, Haul::Fish),
    row(items::DART, 30.0, Water::Fresh, Haul::Fish),
    row(items::CHAR, 8.0, Water::Fresh, Haul::Fish),
    row(items::CHAR, 4.0, Water::Sea, Haul::Fish),
    row(items::STICK, 6.0, Water::Any, Haul::Junk),
    row(items::LEATHER, 3.0, Water::Any, Haul::Junk),
    row(items::KELP, 6.0, Water::Sea, Haul::Junk),
    row(items::INK_SAC, 2.0, Water::Sea, Haul::Junk),
    row(items::REEDS, 5.0, Water::Fresh, Haul::Junk),
    row(items::STAR_GRIT, 0.8, Water::Any, Haul::Treasure),
    row(items::GLIMMER, 0.6, Water::Any, Haul::Treasure),
    row(items::NAME_TAG, 0.4, Water::Any, Haul::Treasure),
    row(items::SADDLE, 0.25, Water::Sea, Haul::Treasure),
];

/// Weight added to the biome's own fish.
const HOME_FISH: f32 = 40.0;

/// Where the float sits when the line is reeled in.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub sea: bool,
    /// the fish of the biome the float is in; nothing where no fish live
    pub fish: Item,
    pub rain: bool,
    /// water all round and deep enough below
    pub open: bool,
}

/// How much a row weighs at `spot`, or 0 when it is not found there.
pub fn weight(r: &CatchRow, spot: Spot) -> f32 {
    let here = match r.water {
        Water::Any => true,
        Water::Sea => spot.sea,
        Water::Fresh => !spot.sea,
    };
    if !here {
        return 0.0;
    }
    let (rain, open) = (f32::from(u8::from(spot.rain)), f32::from(u8::from(spot.open)));
    r.weight * match r.haul {
        Haul::Fish => 1.0 + 0.2 * rain,
        Haul::Junk => 1.0 - 0.6 * open,
        Haul::Treasure => (1.0 + 0.5 * rain) * (1.0 + open),
    }
}

/// The item a bite at `spot` brings up for a roll in 0..1, or None where
/// no fish live (the realms under the surface).
pub fn roll_catch(roll: f32, spot: Spot) -> Option<Item> {
    if spot.fish == items::NOTHING {
        return None;
    }
    let home = CatchRow { item: spot.fish, weight: HOME_FISH, water: Water::Any, haul: Haul::Fish };
    let rows = || CATCHES.iter().chain(std::iter::once(&home));
    let total: f32 = rows().map(|r| weight(r, spot)).sum();
    let mut left = roll.clamp(0.0, 0.999_999) * total;
    for r in rows() {
        left -= weight(r, spot);
        if left < 0.0 {
            return Some(r.item);
        }
    }
    Some(spot.fish)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(spot: Spot, haul: Haul) -> f32 {
        let n = 4000;
        let hits = (0..n).filter(|i| {
            let item = roll_catch(*i as f32 / n as f32, spot).unwrap();
            CATCHES.iter().any(|r| r.item == item && r.haul == haul && weight(r, spot) > 0.0)
        });
        hits.count() as f32 / n as f32
    }

    #[test]
    fn the_sea_and_fresh_water_hold_their_own_catches() {
        let sea = Spot { sea: true, fish: items::FIN, rain: false, open: false };
        let pond = Spot { sea: false, fish: items::DART, rain: false, open: false };
        let all = |s: Spot| (0..1000).filter_map(|i| roll_catch(i as f32 / 1000.0, s)).collect::<Vec<_>>();
        assert!(all(sea).contains(&items::KELP) && !all(sea).contains(&items::REEDS));
        assert!(all(pond).contains(&items::REEDS) && !all(pond).contains(&items::KELP));
        let fish = all(pond).iter().filter(|&&i| i == items::DART).count();
        assert!(fish > 600, "the home fish is most of the haul ({fish} of 1000)");
        assert_eq!(roll_catch(0.5, Spot { fish: items::NOTHING, ..pond }), None, "no fish in the core");
    }

    #[test]
    fn rain_and_open_water_raise_the_odds_of_treasure_and_cut_junk() {
        let calm = Spot { sea: true, fish: items::FIN, rain: false, open: false };
        let best = Spot { rain: true, open: true, ..calm };
        assert!(share(best, Haul::Treasure) > 2.0 * share(calm, Haul::Treasure));
        assert!(share(best, Haul::Junk) < share(calm, Haul::Junk));
        assert!(share(calm, Haul::Treasure) > 0.0 && share(calm, Haul::Treasure) < 0.05, "treasure is rare");
    }
}
