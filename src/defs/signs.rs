//! Small 16x16 signs drawn in a corner of a goal or tutorial card
//! (`assets/icons/signs/*.png`).

use super::assets;
use super::icons::{Pixels, SIZE};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Fight = 0,
    Swap = 1,
    Enter = 2,
    Heart = 3,
    Hook = 4,
    Go = 5,
    Spark = 6,
}

/// Every sign and its PNG file path under `assets/`.
pub const ALL: [(Sign, &str); 7] = [
    (Sign::Fight, "icons/signs/fight.png"),
    (Sign::Swap, "icons/signs/swap.png"),
    (Sign::Enter, "icons/signs/enter.png"),
    (Sign::Heart, "icons/signs/heart.png"),
    (Sign::Hook, "icons/signs/hook.png"),
    (Sign::Go, "icons/signs/go.png"),
    (Sign::Spark, "icons/signs/spark.png"),
];

pub const FIGHT: Sign = Sign::Fight;
pub const SWAP: Sign = Sign::Swap;
pub const ENTER: Sign = Sign::Enter;
pub const HEART: Sign = Sign::Heart;
pub const HOOK: Sign = Sign::Hook;
pub const GO: Sign = Sign::Go;
pub const SPARK: Sign = Sign::Spark;

static LOADED: LazyLock<[Pixels; 7]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let path = ALL[i].1;
        assets::load_grid::<SIZE>(path)
            .unwrap_or_else(|e| panic!("failed to load sign {path}: {e}"))
    })
});

impl Sign {
    pub fn pixels(self) -> &'static Pixels {
        &LOADED[self as usize]
    }
}

/// Checks that every sign PNG exists, decodes cleanly and is non-empty.
pub fn check() -> Result<(), String> {
    for (sign, path) in ALL {
        ensure!(assets::embedded(path).is_some(), "missing embedded sign {path}");
        ensure!(sign.pixels().iter().flatten().any(Option::is_some), "{path}: sign is empty");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_sign_decodes_at_16x16() {
        super::check().unwrap();
    }
}
