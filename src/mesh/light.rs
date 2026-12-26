//! Light and corner darkening for face corners.
//!
//! A corner of a face takes the average light of the see-through cells in
//! front of the face that touch that corner. On a top face that is the cell
//! above and the two columns meeting at the corner; on a side face it is
//! the cell across the face, the one above or below it, and the same two in
//! the column beside the corner. Solid cells among them darken the corner
//! (ambient occlusion) instead of adding light, so inner corners look
//! grounded and no hard step shows between neighbouring columns.

use crate::world::light::{self, Light};

/// The packed light of a vertex: sky light in bits 0-7 and block light in
/// bits 8-15, each 0..255 for 0..15. A face lit by `l` alone gets `flat(l)`.
#[inline]
pub fn flat(l: Light) -> u32 {
    (light::sky(l) as u32 * 17) | ((light::block(l) as u32 * 17) << 8)
}

/// Full sky light and no block light, for figures until they are lit.
pub const OPEN: u32 = 255;

/// Light of a corner from the cells touching it: `front` is the cell the
/// face looks into and is always counted; each of `others` counts if it is
/// see-through. `corner` is the cell diagonal to the face, which only
/// counts if one of the first two `others` is see-through too, so light does
/// not leak around a solid edge.
#[inline]
pub fn corner(front: Light, others: [(Light, bool); 2], diagonal: Option<(Light, bool)>) -> u32 {
    let (mut s, mut b, mut n) = (light::sky(front) as u32, light::block(front) as u32, 1u32);
    let mut add = |l: Light| {
        s += light::sky(l) as u32;
        b += light::block(l) as u32;
        n += 1;
    };
    for &(l, open) in &others {
        if open {
            add(l);
        }
    }
    if let Some((l, open)) = diagonal
        && open
        && (others[0].1 || others[1].1)
    {
        add(l);
    }
    let avg = |sum: u32| (sum * 17 + n / 2) / n;
    avg(s) | avg(b) << 8
}

/// Corner darkening from 3 (open) to 0 (tucked into an inner corner): two
/// solid sides darken it fully, otherwise each solid side or diagonal adds
/// one step.
#[inline]
pub fn occlusion(side_a: bool, side_b: bool, diagonal: bool) -> u32 {
    if side_a && side_b {
        0
    } else {
        3 - side_a as u32 - side_b as u32 - diagonal as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_average_open_cells_and_skip_hidden_diagonals() {
        let lit = light::pack(15, 0);
        let dark = light::pack(0, 0);
        assert_eq!(corner(lit, [(lit, true), (lit, true)], Some((lit, true))), 255);
        // a solid neighbour adds nothing, so it neither brightens nor darkens the average
        assert_eq!(corner(lit, [(dark, false), (lit, true)], None), 255);
        assert_eq!(corner(lit, [(dark, true), (dark, true)], None), 85);
        // a diagonal behind two solid sides cannot be seen from the face
        assert_eq!(corner(dark, [(dark, false), (dark, false)], Some((lit, true))), 0);
        assert_eq!(corner(light::pack(0, 12), [(0, false); 2], None) >> 8, 204);
        assert_eq!((occlusion(true, true, false), occlusion(false, true, true), occlusion(false, false, false)), (0, 1, 3));
    }
}
