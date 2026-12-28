//! The haul crate, which keeps its contents when it is broken, and the
//! kinchests, which share one store between every chest with the same
//! three dye marks (`game::kinchest`).
//!
//! A kinchest's marks are 0 for no dye or 1 to 6 for gold, sky, rose,
//! mint, ember and black. The block id holds the first mark and the
//! block state the other two (`mark2 * 7 + mark3`).
use super::*;

/// Slots of a haul crate.
pub const HAUL_SLOTS: u8 = 9;
/// Slots of the store a kinchest opens.
pub const KIN_SLOTS: u8 = 18;
/// Values a kinchest mark can take: no dye and the six dyes.
pub const MARK_VALUES: u8 = 7;

const HAUL_WOOD: [f32; 3] = [0.62, 0.44, 0.26];
const KIN_WOOD: [f32; 3] = [0.30, 0.42, 0.44];

pub(super) const ROW_HAUL_CRATE: BlockDef = BlockDef {
    name: "Haul crate",
    // the crate drops itself with its contents (`game::storage`)
    drop: None,
    hardness: 1.4,
    tool: ToolClass::Axe,
    storage: HAUL_SLOTS,
    look: Look::speckle(HAUL_WOOD, 0.90, 0.14).with(Pattern::Boards, [0.40, 0.22, 0.10], [0.0; 3]),
    colour: HAUL_WOOD,
    sound: Sound::Wood,
    ..SOLID
};

/// A kinchest row; the block id says its first mark.
pub(super) const fn kinchest(name: &'static str) -> BlockDef {
    BlockDef {
        name,
        drop: Some(items::KINCHEST),
        hardness: 2.0,
        tool: ToolClass::Axe,
        storage: KIN_SLOTS,
        look: Look::speckle(KIN_WOOD, 0.88, 0.14).with(Pattern::Pane, [0.16, 0.22, 0.24], [0.14, 1.0, 0.0]),
        colour: KIN_WOOD,
        sound: Sound::Wood,
        ..SOLID
    }
}

/// The kinchest blocks by first mark.
const KINCHESTS: [Block; MARK_VALUES as usize] = [KINCHEST, KINCHEST_GOLD, KINCHEST_SKY, KINCHEST_ROSE, KINCHEST_MINT, KINCHEST_EMBER, KINCHEST_BLACK];

/// True for every kinchest block.
pub fn is_kinchest(b: Block) -> bool {
    KINCHESTS.contains(&b)
}

/// The three marks of kinchest block `b` with state `state`.
pub fn kin_marks(b: Block, state: u8) -> Option<[u8; 3]> {
    KINCHESTS.iter().position(|&k| k == b).map(|first| [first as u8, state / MARK_VALUES % MARK_VALUES, state % MARK_VALUES])
}

/// The kinchest block and state that show `marks`.
pub fn kin_block(marks: [u8; 3]) -> (Block, u8) {
    let m = marks.map(|m| m.min(MARK_VALUES - 1));
    (KINCHESTS[m[0] as usize], m[1] * MARK_VALUES + m[2])
}

/// The code of a kinchest whose three marks are all dyed, 0 to 215.
pub fn kin_code(marks: [u8; 3]) -> Option<u8> {
    marks.iter().all(|m| (1..MARK_VALUES).contains(m)).then(|| (marks[0] - 1) * 36 + (marks[1] - 1) * 6 + (marks[2] - 1))
}

/// The marks after a dye of mark value `dye` goes on: the first mark
/// drops off and the dye goes at the end, so the code is always the last
/// three dyes used.
pub fn kin_dyed(marks: [u8; 3], dye: u8) -> [u8; 3] {
    [marks[1], marks[2], dye]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinchest_marks_round_trip_through_block_and_state() {
        for a in 0..MARK_VALUES {
            for b in 0..MARK_VALUES {
                for c in 0..MARK_VALUES {
                    let (block, state) = kin_block([a, b, c]);
                    assert!(state < 64, "the state fits in six bits");
                    assert_eq!(kin_marks(block, state), Some([a, b, c]));
                }
            }
        }
        assert_eq!(kin_code([1, 1, 1]), Some(0));
        assert_eq!(kin_code([6, 6, 6]), Some(215));
        assert_eq!(kin_code([0, 2, 3]), None);
        assert_eq!(kin_dyed(kin_dyed(kin_dyed([0; 3], 2), 4), 6), [2, 4, 6]);
        assert!(!is_kinchest(HAUL_CRATE) && kin_marks(CRATE, 0).is_none());
    }
}
