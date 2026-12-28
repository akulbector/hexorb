//! Small signs drawn in a corner of another picture: what a goal asks the
//! player to do, or how a callstone's creature fights. See `mod.rs` for
//! how the grids are read.
use super::{Grid, Palette, Sprite, drawn};

pub const SIGN_PAL: &Palette = &[
    ('m', 0xc8ced6), // metal
    ('M', 0x6e7680), // metal, dark
    ('g', 0xf2c14e), // gold
    ('G', 0xfff0a0), // gold, light
    ('b', 0x5aa0e6), // blue
    ('S', 0x8a8a92), // stone
    ('d', 0x24202a), // dark doorway
    ('r', 0xd8383f), // red
    ('R', 0xff9a9a), // red, light
    ('L', 0x5cc65a), // green
];

/// Crossed swords: the goal is a fight.
pub const FIGHT_GRID: Grid = [
    "................",
    ".kkkk......kkkkk",
    ".kmwkk....kkwmmk",
    ".kmmwkk..kkwmmmk",
    ".kkmmwkkkkwmmmkk",
    "..kkmmwkkwmmmkk.",
    "...kkmmwwmmmkk..",
    "..kkkkmwmmmkkk..",
    "..kgkkwmmmkkgk..",
    "..kkgwmmmmwgkk..",
    "...kkgmmkmgmkk..",
    "..kkHHgkkgmHHkk.",
    ".kkHHHkggkkHHHkk",
    ".kHHHkkkkkkkHHHk",
    ".kHHkk.....kkHHk",
    ".kkkk.......kkkk",
];

/// Two arrows going opposite ways: the goal is a trade.
pub const SWAP_GRID: Grid = [
    ".........kkk....",
    ".........kgkk...",
    ".........kggkk..",
    ".kkkkkkkkkgggkk.",
    ".kggggggggggggk.",
    ".kgggggggggggkk.",
    ".kkkkkkkkkggkk..",
    "....kkk..kgkk...",
    "...kkbk..kkk....",
    "..kkbbk.........",
    ".kkbbbkkkkkkkkkk",
    ".kbbbbbbbbbbbbbk",
    ".kkbbbbbbbbbbbbk",
    "..kkbbkkkkkkkkkk",
    "...kkbk.........",
    "....kkk.........",
];

/// A stone doorway with an arrow going in: the goal is to enter a place.
pub const ENTER_GRID: Grid = [
    "................",
    "...kkkkkkkkkk...",
    "..kkSSSSSSSSkk..",
    ".kkSSSSSSSSSSkk.",
    ".kSSSddddddSSSk.",
    ".kSSdddggdddSSk.",
    ".kSSdddggdddSSk.",
    ".kSSdddggdddSSk.",
    ".kSSdddggdddSSk.",
    ".kSSdddggdddSSk.",
    ".kSSggggggggSSk.",
    ".kSSdggggggdSSk.",
    ".kSSddggggddSSk.",
    ".kSSdddggdddSSk.",
    ".kSSddddddddSSk.",
    ".kkkkkkkkkkkkkk.",
];

/// A heart: the goal is to tame a creature.
pub const HEART_GRID: Grid = [
    "................",
    "..kkkk....kkkk..",
    ".krrrrk..krrrrk.",
    "krRRrrrkkrrrrrrk",
    "krRrrrrrrrrrrrrk",
    "krrrrrrrrrrrrrrk",
    "krrrrrrrrrrrrrrk",
    ".krrrrrrrrrrrrk.",
    "..krrrrrrrrrrk..",
    "...krrrrrrrrk...",
    "....krrrrrrk....",
    ".....krrrrk.....",
    "......krrk......",
    ".......kk.......",
    "................",
    "................",
];

/// A fishing hook on its line: the goal is to catch something.
pub const HOOK_GRID: Grid = [
    "..........kk....",
    "..........kwk...",
    "..........kwk...",
    "..........kwk...",
    ".........kmmk...",
    ".........kmmk...",
    ".........kmmk...",
    ".........kmmk...",
    "..kk.....kmmk...",
    ".kmmk....kmmk...",
    ".kmmmk...kmmk...",
    ".kmmkk..kmmmk...",
    ".kmmmkkkmmmk....",
    "..kmmmmmmmk.....",
    "...kkkkkkk......",
    "................",
];

/// An arrow pointing ahead: the goal is to travel on something.
pub const GO_GRID: Grid = [
    "................",
    "........kk......",
    "........kLk.....",
    "........kLLk....",
    "........kLLLk...",
    "kkkkkkkkkLLLLk..",
    "kwwwwwwwwLLLLLk.",
    "kLLLLLLLLLLLLLLk",
    "kLLLLLLLLLLLLLLk",
    "kLLLLLLLLLLLLLk.",
    "kkkkkkkkkLLLLk..",
    "........kLLLk...",
    "........kLLk....",
    "........kLk.....",
    "........kk......",
    "................",
];

/// A four-pointed spark: the goal is to give gear a boon.
pub const SPARK_GRID: Grid = [
    "................",
    ".......kk.......",
    "......kggk......",
    "......kggk......",
    ".....kgGGgk.....",
    "..kkkgGwwGgkkk..",
    ".kggggGwwGggggk.",
    "kgggGGwwwwGGgggk",
    "kgggGGwwwwGGgggk",
    ".kggggGwwGggggk.",
    "..kkkgGwwGgkkk..",
    ".....kgGGgk.....",
    "......kggk......",
    "......kggk......",
    ".......kk.......",
    "................",
];

/// A heavy cleaver: the creature fights hand to hand.
pub const CLEAVER_GRID: Grid = [
    "................",
    "..kkkkkkkkkkk...",
    "..kwwwwwwwwwk...",
    "..kmmmmmmmmmk...",
    "..kmmmmmmmmmk...",
    "..kmmmmmmmmmk...",
    "..kmmmmmmmmmk...",
    "..kmmmmmmmmmk...",
    "..kmmmmmmmMMk...",
    "..kkkkkkkkHHkk..",
    ".........kHHHk..",
    ".........kHHHkk.",
    ".........kkHHHkk",
    "..........kkHHHk",
    "...........kHHHk",
    "...........kkHHk",
];

/// A sling holding a stone: the creature throws from afar.
pub const SLING_GRID: Grid = [
    ".kkk........kkk.",
    ".kHkk......kkHk.",
    ".kHHk......kHHk.",
    ".kkHkk....kkHkk.",
    "..kHHk....kHHk..",
    "..kkHk....kHkk..",
    "...kHkk..kkHk...",
    "...kHHk..kHHk...",
    "...kkHkkkkHkk...",
    "....kjmMMMjk....",
    "....kjMMMMjk....",
    "....kjMMMMjk....",
    "....kjjjjjjk....",
    "....kjjjjjjk....",
    "....kkkkkkkk....",
    "................",
];

pub const FIGHT: Sprite = drawn(&FIGHT_GRID, SIGN_PAL);
pub const SWAP: Sprite = drawn(&SWAP_GRID, SIGN_PAL);
pub const ENTER: Sprite = drawn(&ENTER_GRID, SIGN_PAL);
pub const HEART: Sprite = drawn(&HEART_GRID, SIGN_PAL);
pub const HOOK: Sprite = drawn(&HOOK_GRID, SIGN_PAL);
pub const GO: Sprite = drawn(&GO_GRID, SIGN_PAL);
pub const SPARK: Sprite = drawn(&SPARK_GRID, SIGN_PAL);
pub const CLEAVER: Sprite = drawn(&CLEAVER_GRID, SIGN_PAL);
pub const SLING: Sprite = drawn(&SLING_GRID, SIGN_PAL);

/// Every sign, for checks.
#[cfg(test)]
pub const SIGNS: [Sprite; 9] = [FIGHT, SWAP, ENTER, HEART, HOOK, GO, SPARK, CLEAVER, SLING];

#[cfg(test)]
mod tests {
    #[test]
    fn every_sign_is_a_full_grid_with_known_colours() {
        for (i, s) in super::SIGNS.iter().enumerate() {
            s.check().unwrap_or_else(|e| panic!("sign {i}: {e}"));
        }
    }
}
