//! The pictures a hexcanvas shows. A one-cell canvas shows a picture of
//! `WIDTH` by `SHORT` pixels and a two-cell canvas one of `WIDTH` by `TALL`
//! pixels, because a wall face of a hex tile is a little over half as wide
//! as it is tall. Each character names a colour of `PAINT`.

/// Pixels across every picture.
pub const WIDTH: usize = 12;
/// Rows of a one-cell picture.
pub const SHORT: usize = 18;
/// Rows of a two-cell picture.
pub const TALL: usize = 36;

/// The paint colours, as 0xRRGGBB. Each is one entry of the shader
/// palette (`looks::PAINT_BASE`).
pub const PAINT: &[(char, u32)] = &[
    ('k', 0x1a130e), // night, outline
    ('w', 0xf4f1e8), // white
    ('b', 0x2f5fa8), // deep water
    ('B', 0x5d9be0), // sky blue
    ('c', 0xa8d8f0), // pale sky
    ('g', 0x3f8f3a), // grass
    ('G', 0x6fbf4a), // light grass
    ('d', 0x2b5a26), // pine
    ('y', 0xf6d34a), // sun
    ('o', 0xf08a2a), // orange
    ('r', 0xc8402e), // red
    ('p', 0xd87aa8), // rose
    ('m', 0x7a5aa8), // mauve
    ('n', 0x1e1840), // night blue
    ('s', 0x8a8a92), // stone
    ('S', 0x5a5a62), // dark stone
    ('t', 0xc8a060), // sand
    ('T', 0x8a6a3a), // dark sand
    ('H', 0x7d5531), // wood
    ('h', 0x4e3219), // dark wood
    ('l', 0x9ee8f0), // seam glow
    ('e', 0x3fa8a0), // teal
    ('f', 0xe8f4ff), // frost
    ('a', 0xb0703a), // amber
];

/// The index in `PAINT` of character `ch`.
pub fn paint(ch: char) -> Option<usize> {
    PAINT.iter().position(|&(c, _)| c == ch)
}

/// Sunrise over the sea between grassy hex columns.
const DAWN: [&str; SHORT] = [
    "ccccccccBccc",
    "cccccccccccc",
    "ccccyyyycccc",
    "cccyyyyyyccc",
    "ccoyyyyyyocc",
    "BBBooooooBBB",
    "GGBBBBBBBBBB",
    "gGBBBBBBBBGG",
    "ggGBBBBBBGgg",
    "sggbbyybbggg",
    "ssgbbbbbbggs",
    "Ssgbbyybbgss",
    "SsTbbbbbbTsS",
    "SSTtbbbbtTsS",
    "SSTttbbttTSS",
    "SSSTtttttTSS",
    "kSSSTTTTTSSk",
    "kkSSSSSSSSkk",
];

/// A Mossback on the grass, its shell grown over with moss.
const MOSSBACK: [&str; SHORT] = [
    "cccccccccccc",
    "cccccccccccc",
    "cccccccccccc",
    "ccccGGGGcccc",
    "cccGgGgGGccc",
    "ccGgGGgGgGcc",
    "ccgGgGGgGgcc",
    "cTttttttttTc",
    "TtTtTtTtTtTc",
    "aattttttttTc",
    "akatTttTttTc",
    "aaaTTTTTTTTc",
    "cahhcchhcchc",
    "cchhcchhcchc",
    "GGGGGGGGGGGG",
    "gGgGgGgGgGgG",
    "gggggggggggg",
    "dgdgdgdgdgdg",
];

/// The hex planet seen from far above, among the stars.
const ORB: [&str; SHORT] = [
    "nnnnnnnwnnnn",
    "nwnnnnnnnnnn",
    "nnnnbbbbnnnn",
    "nnnbBgBbbnnw",
    "nnbgGbBgGbnn",
    "nbBbgGbBgbbn",
    "nbgGbBgGbBbn",
    "bBbgGbbBgGbb",
    "bgGbBgGbbBgb",
    "bbBgGbBgGbbb",
    "nbgbBbgGbBbn",
    "nbBgGbBbgGbn",
    "nnbbgGbBgbnn",
    "nnnbBbbgbnnn",
    "nnnnbbbbnnnn",
    "nnwnnnnnnnnn",
    "nnnnnnnnnnwn",
    "nnnnnnnnnnnn",
];

/// Hexagons inside hexagons in the dye colours.
const RINGS: [&str; SHORT] = [
    "mmmmmmmmmmmm",
    "mmmmmyymmmmm",
    "mmmmyooymmmm",
    "mmmyoppoymmm",
    "mmyoppppoymm",
    "myopprrppoym",
    "myoprwwrpoym",
    "myoprwwrpoym",
    "myoprwwrpoym",
    "myoprwwrpoym",
    "myoprwwrpoym",
    "myoprwwrpoym",
    "myopprrppoym",
    "mmyoppppoymm",
    "mmmyoppoymmm",
    "mmmmyooymmmm",
    "mmmmmyymmmmm",
    "mmmmmmmmmmmm",
];

/// A stream falls from a cliff of hex columns past a pine.
const FALLS: [&str; TALL] = [
    "cccccccccccc",
    "cccwwccccccc",
    "ccwwwwcccccc",
    "cccccccccccc",
    "cccccccdcccc",
    "ccccccdddccc",
    "cccccccdcccc",
    "ccccccdddccc",
    "cccccdddddcc",
    "ccccccdddccc",
    "cccccdddddcc",
    "ccccdddddddc",
    "cccccccHcccc",
    "BBBGGGGHGGGG",
    "bBwgGgGgGgGg",
    "sbBwsssSssss",
    "sbwBsSssssSs",
    "SsBwBssSsSss",
    "ssbwBsssssss",
    "sSBwbsSssSss",
    "ssbBwssssssS",
    "SsBwBsSsSsss",
    "ssbwBssssSss",
    "sSBwbsssSsss",
    "ssbBwsSsssss",
    "SsBwBsssssSs",
    "ssbwBsSsSsss",
    "sSBwbsssssss",
    "ssbBwssSssSs",
    "SwBwBwsssSss",
    "wbwbwbwsssss",
    "bBbBbBbwGGGG",
    "BbBbBbBbGgGg",
    "bBbBbBbGgggg",
    "BbBbBbGgggdg",
    "bbbbbGgggddg",
];

/// The moon over the sun dunes at dusk.
const DUNES: [&str; TALL] = [
    "nnnnnnnnnnnn",
    "nnwnnnnnnwnn",
    "nnnnnnnnnnnn",
    "nnnnnnffnnnn",
    "nnnnnfffnnnn",
    "nnnnnffnnnnn",
    "nwnnnfffnnnn",
    "nnnnnnffnnwn",
    "nnnnnnnnnnnn",
    "nnnnwnnnnnnn",
    "nnnnnnnnnnnn",
    "nnnnnnnnnwnn",
    "mnnnnnnnnnnn",
    "mmnnnnnnnnnm",
    "mmmnnnnnnnmm",
    "mmmmnnnnmmmm",
    "ommmmnnmmmmo",
    "oommmmmmmmoo",
    "ooommmmmmooo",
    "tooooommoooo",
    "ttoooooooott",
    "tttooooootTt",
    "TtttooootTTt",
    "TTttttttTTTT",
    "tTTttttTTTtt",
    "ttTTTTTTTttt",
    "tttTTTTTtttt",
    "ttttttttttTT",
    "TTtttttttTTT",
    "TTTTtttTTTTt",
    "tTTTTTTTTttt",
    "ttTTTTTtttTT",
    "tttTTTttTTTT",
    "TtttttTTTTTt",
    "TTTttTTTTttt",
    "TTTTTTTTtttt",
];

/// Bands of colour in chevrons.
const CHEVRONS: [&str; TALL] = [
    "oooyyyyyyooo",
    "poooyyyyooop",
    "ppoooyyooopp",
    "pppooooooppp",
    "rpppoooopppr",
    "rrpppooppprr",
    "rrrpppppprrr",
    "mrrrpppprrrm",
    "mmrrrpprrrmm",
    "mmmrrrrrrmmm",
    "BmmmrrrrmmmB",
    "BBmmmrrmmmBB",
    "BBBmmmmmmBBB",
    "eBBBmmmmBBBe",
    "eeBBBmmBBBee",
    "eeeBBBBBBeee",
    "geeeBBBBeeeg",
    "ggeeeBBeeegg",
    "gggeeeeeeggg",
    "ygggeeeegggy",
    "yygggeegggyy",
    "yyyggggggyyy",
    "oyyyggggyyyo",
    "ooyyyggyyyoo",
    "oooyyyyyyooo",
    "poooyyyyooop",
    "ppoooyyooopp",
    "pppooooooppp",
    "rpppoooopppr",
    "rrpppooppprr",
    "rrrpppppprrr",
    "mrrrpppprrrm",
    "mmrrrpprrrmm",
    "mmmrrrrrrmmm",
    "BmmmrrrrmmmB",
    "BBmmmrrmmmBB",
];

/// Seam crystals in a cave over a pool of lava.
const SEAM_CAVE: [&str; TALL] = [
    "SSSSSSSSSSSS",
    "SSsSSSSSsSSS",
    "SsSkSSSSkSsS",
    "SSkkkSSkkkSS",
    "SkkkkSkkkkkS",
    "SkkkkkkkkkkS",
    "slkkkkkkkkkS",
    "SllkkkkkkkeS",
    "SlekkkkkkllS",
    "SSlkkkkkkleS",
    "SSkkkkkkkkSS",
    "SkkkknkkkkkS",
    "SkkknnnkkkkS",
    "SskknlnkkksS",
    "SSkkkekkkkSS",
    "SkkkkkkkkkkS",
    "SekkkkkkkkkS",
    "SlekkkkkkkkS",
    "SllkkkkkklSS",
    "SSlkkkkkllSS",
    "SSkkkkkkkeSS",
    "SkkkkkkkkkkS",
    "SkkkkkkkkkkS",
    "SSkkkkkkkkSS",
    "SSkkkkkkkkSS",
    "SSSkkkkkkSSS",
    "SSakkkkkkaSS",
    "SaakkkkkkaaS",
    "SaookkkkooaS",
    "aoooyoooyooa",
    "ooyoooyooooo",
    "orooyooroooo",
    "rorrooorrorr",
    "rrorrrorrrro",
    "rrrrrrrrrrrr",
    "SrrSrrrrSrrS",
];

/// The pictures of a one-cell canvas.
pub const SHORT_PICTURES: [&[&str]; 4] = [&DAWN, &MOSSBACK, &ORB, &RINGS];
/// The pictures of a two-cell canvas, top row first.
pub const TALL_PICTURES: [&[&str]; 4] = [&FALLS, &DUNES, &CHEVRONS, &SEAM_CAVE];

/// The picture `n` of a canvas `height` cells tall.
pub fn picture(height: u8, n: u8) -> &'static [&'static str] {
    let all = if height >= 2 { &TALL_PICTURES } else { &SHORT_PICTURES };
    all[n as usize % all.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_has_its_size_and_only_paint_colours() {
        for (height, rows) in [(1, SHORT), (2, TALL)] {
            for n in 0..4 {
                let p = picture(height, n);
                assert_eq!(p.len(), rows, "picture {n} of height {height}");
                for (y, row) in p.iter().enumerate() {
                    assert_eq!(row.chars().count(), WIDTH, "picture {n} of height {height}, row {y}");
                    assert!(row.chars().all(|c| paint(c).is_some()), "picture {n} of height {height}, row {y}");
                }
            }
        }
        assert_eq!(PAINT.iter().map(|p| p.0).collect::<std::collections::HashSet<_>>().len(), PAINT.len());
    }
}
