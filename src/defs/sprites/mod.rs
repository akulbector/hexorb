//! Inventory pictures of items, drawn as 16 by 16 pixel grids in the
//! source. Each row of a grid is one string; each character names a
//! colour:
//! - `.` is empty;
//! - `1` to `4` are shades of the sprite's `tint`, darkest first, so one
//!   grid serves every material of the same object (five picks, three
//!   ingots, every bucket);
//! - any other character is looked up in the sprite's own palette, then
//!   in `COMMON`.
//!
//! Full blocks have no sprite: `icons.rs` draws them from their look.

mod bees;
mod blocks;
mod compost;
mod decor;
mod display;
mod food;
mod handy;
mod rig;
pub mod canvas;
mod gear;
mod sea;
mod signals;
/// Corner signs; named through the module because some names match items.
pub mod signs;
pub mod effects;
mod folk_portraits;
pub mod portraits;
pub mod reels;
pub mod caverns;
pub mod festival;
pub mod wild;
mod tack;
mod terrain;
mod heart;
mod quake;
mod things;

pub use bees::*;
pub use blocks::*;
pub use compost::*;
pub use decor::*;
pub use display::*;
pub use food::*;
pub use handy::*;
pub use rig::*;
pub use gear::*;
pub use sea::*;
pub use signals::*;
pub use tack::*;
pub use terrain::*;
pub use heart::*;
pub use quake::*;
pub use things::*;

pub const SIZE: usize = 16;

/// The rows of a picture, top row first.
pub type Grid = [&'static str; SIZE];

/// Colours of the characters of a grid, as 0xRRGGBB.
pub type Palette = [(char, u32)];

/// One inventory picture: a grid, its own colours and a tint for the
/// shade characters `1` to `4`.
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub grid: &'static Grid,
    pub palette: &'static Palette,
    pub tint: [f32; 3],
}

/// Colours every grid may use.
pub const COMMON: &Palette = &[
    ('k', 0x1a130e), // outline
    ('w', 0xf4f1e8), // white highlight
    ('h', 0x4e3219), // wood, dark
    ('H', 0x7d5531), // wood
    ('j', 0xae8352), // wood, light
];

pub const fn sprite(grid: &'static Grid, palette: &'static Palette, tint: [f32; 3]) -> Sprite {
    Sprite { grid, palette, tint }
}

/// A sprite with no shade characters, drawn only from its own and the
/// common colours.
pub const fn drawn(grid: &'static Grid, palette: &'static Palette) -> Sprite {
    Sprite { grid, palette, tint: [1.0; 3] }
}

/// A sprite that uses only its tint and the common colours.
pub const fn tinted(grid: &'static Grid, tint: [f32; 3]) -> Sprite {
    Sprite { grid, palette: &[], tint }
}

fn rgb(c: u32) -> [f32; 3] {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

/// Shade `n` (1 to 4) of `tint`: dark, shadow, the tint itself, highlight.
fn shade(tint: [f32; 3], n: u32) -> [f32; 3] {
    match n {
        1 => tint.map(|c| c * 0.42),
        2 => tint.map(|c| c * 0.70),
        3 => tint,
        _ => tint.map(|c| c + (1.0 - c) * 0.5),
    }
}

impl Sprite {
    /// The colour of character `ch`, or None if no palette has it.
    pub fn colour(&self, ch: char) -> Option<[f32; 3]> {
        if let Some(n) = ch.to_digit(10).filter(|n| (1..=4).contains(n)) {
            return Some(shade(self.tint, n));
        }
        self.palette.iter().chain(COMMON).find(|(c, _)| *c == ch).map(|&(_, c)| rgb(c))
    }

    /// Pixel (x, y), row 0 at the top; None where the picture is empty.
    pub fn pixel(&self, x: usize, y: usize) -> Option<[f32; 3]> {
        let ch = self.grid[y].chars().nth(x)?;
        if ch == '.' { None } else { self.colour(ch) }
    }

    /// Checks that the grid is 16 by 16 and every character has a colour.
    pub fn check(&self) -> Result<(), String> {
        for (y, row) in self.grid.iter().enumerate() {
            ensure!(row.chars().count() == SIZE, "row {y} is {} wide, not {SIZE}", row.chars().count());
            if let Some(ch) = row.chars().find(|&c| c != '.' && self.colour(c).is_none()) {
                return Err(format!("row {y} uses '{ch}', which no palette has"));
            }
        }
        ensure!(self.grid.iter().any(|r| r.contains(|c| c != '.')), "the grid is empty");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOT: Grid = [
        "k...............", "................", "................", "................",
        "................", "................", "................", "................",
        "................", "................", "................", "................",
        "................", "................", "...............3", "...............q",
    ];

    #[test]
    fn pixels_come_from_the_tint_the_palette_and_the_common_colours() {
        let s = sprite(&DOT, &[('q', 0xff0000)], [0.5, 0.25, 1.0]);
        assert_eq!(s.pixel(0, 0), Some(rgb(0x1a130e)));
        assert_eq!(s.pixel(15, 14), Some([0.5, 0.25, 1.0]));
        assert_eq!(s.pixel(15, 15), Some([1.0, 0.0, 0.0]));
        assert_eq!(s.pixel(1, 0), None);
        assert!(s.check().is_ok());
        assert!(tinted(&DOT, [1.0; 3]).check().unwrap_err().contains("'q'"));
    }
}
