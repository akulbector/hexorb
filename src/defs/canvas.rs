//! The pictures a hexcanvas shows (`assets/paintings/*.png`). A one-cell
//! canvas is `WIDTH` by `SHORT` pixels and a two-cell canvas is `WIDTH` by
//! `TALL` pixels. Each pixel maps to the nearest colour in `PAINT`, which
//! lives in the shader material palette (`looks::PAINT_BASE`).

use super::assets;
use std::sync::LazyLock;

/// Pixels across every painting.
pub const WIDTH: usize = 12;
/// Rows of a one-cell painting.
pub const SHORT: usize = 18;
/// Rows of a two-cell painting.
pub const TALL: usize = 36;

/// The 24 paint colours as 0xRRGGBB, in `looks::PAINT_BASE` order.
pub const PAINT: &[u32] = &[
    0x1a130e, // night, outline
    0xf4f1e8, // white
    0x2f5fa8, // deep water
    0x5d9be0, // sky blue
    0xa8d8f0, // pale sky
    0x3f8f3a, // grass
    0x6fbf4a, // light grass
    0x2b5a26, // pine
    0xf6d34a, // sun
    0xf08a2a, // orange
    0xc8402e, // red
    0xd87aa8, // rose
    0x7a5aa8, // mauve
    0x1e1840, // night blue
    0x8a8a92, // stone
    0x5a5a62, // dark stone
    0xc8a060, // sand
    0x8a6a3a, // dark sand
    0x7d5531, // wood
    0x4e3219, // dark wood
    0x9ee8f0, // seam glow
    0x3fa8a0, // teal
    0xe8f4ff, // frost
    0xb0703a, // amber
];

/// The PNG files of the four one-cell paintings.
pub const SHORT_PICTURES: [&str; 4] = [
    "paintings/dawn.png",
    "paintings/mossback.png",
    "paintings/orb.png",
    "paintings/rings.png",
];

/// The PNG files of the four two-cell paintings.
pub const TALL_PICTURES: [&str; 4] = [
    "paintings/falls.png",
    "paintings/dunes.png",
    "paintings/chevrons.png",
    "paintings/seam_cave.png",
];

pub type Row = [Option<u8>; WIDTH];

fn nearest_paint(r: u8, g: u8, b: u8) -> u8 {
    let mut best = 0usize;
    let mut best_d = u32::MAX;
    for (i, &c) in PAINT.iter().enumerate() {
        let dr = r as i32 - ((c >> 16) & 255) as i32;
        let dg = g as i32 - ((c >> 8) & 255) as i32;
        let db = b as i32 - (c & 255) as i32;
        let d = (dr * dr + dg * dg + db * db) as u32;
        if d < best_d {
            best_d = d;
            best = i;
            if d == 0 {
                break;
            }
        }
    }
    best as u8
}

fn load_painting(path: &str, rows: usize) -> Vec<Row> {
    let rgba = assets::load_rgba(path, WIDTH as u32, rows as u32)
        .unwrap_or_else(|e| panic!("failed to load painting {path}: {e}"));
    (0..rows)
        .map(|y| {
            let mut row = [None; WIDTH];
            for (x, slot) in row.iter_mut().enumerate() {
                let px = &rgba[(y * WIDTH + x) * 4..][..4];
                if px[3] >= 128 {
                    *slot = Some(nearest_paint(px[0], px[1], px[2]));
                }
            }
            row
        })
        .collect()
}

static SHORT_LOADED: LazyLock<Vec<Vec<Row>>> = LazyLock::new(|| {
    SHORT_PICTURES.iter().map(|p| load_painting(p, SHORT)).collect()
});

static TALL_LOADED: LazyLock<Vec<Vec<Row>>> = LazyLock::new(|| {
    TALL_PICTURES.iter().map(|p| load_painting(p, TALL)).collect()
});

/// The decoded paint rows of painting `n` for a canvas `height` cells tall.
pub fn picture(height: u8, n: u8) -> &'static [Row] {
    let all = if height >= 2 { &*TALL_LOADED } else { &*SHORT_LOADED };
    &all[n as usize % all.len()]
}

/// Checks that every painting file exists, decodes and has its expected size.
pub fn check() -> Result<(), String> {
    for (n, p) in SHORT_PICTURES.iter().enumerate() {
        ensure!(assets::embedded(p).is_some(), "missing embedded painting {p}");
        ensure!(picture(1, n as u8).len() == SHORT, "{p}: wrong height");
    }
    for (n, p) in TALL_PICTURES.iter().enumerate() {
        ensure!(assets::embedded(p).is_some(), "missing embedded painting {p}");
        ensure!(picture(2, n as u8).len() == TALL, "{p}: wrong height");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_painting_has_its_size_and_paint_colours() {
        check().unwrap();
        for (height, rows) in [(1, SHORT), (2, TALL)] {
            for n in 0..4 {
                let pic = picture(height, n);
                assert_eq!(pic.len(), rows, "picture {n} of height {height}");
                assert!(pic.iter().flatten().all(Option::is_some));
            }
        }
    }
}
