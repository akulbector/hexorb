use super::*;

pub(super) const TUBE: ItemDef = wildlife::part("Sky tube", "icons/items/sky_tube.png", COPPER_COLOUR);
pub const fn colour(i: usize) -> [f32; 3] {
    if i == 5 { [0.36, 0.29, 0.47] } else { blocks::MARKER_COLORS[i + 1] }
}
pub(super) const fn charge(name: &'static str, icon: &'static str, i: usize) -> ItemDef {
    wildlife::part(name, icon, colour(i))
}
pub fn code(item: Item) -> Option<u8> {
    (GOLD_RING.0..=BLACK_BLOOM.0).contains(&item.0).then(|| (item.0 - GOLD_RING.0) as u8)
}
