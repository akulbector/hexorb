use super::*;

pub(super) const fn part(name: &'static str, grid: &'static sp::Grid, colour: [f32;3]) -> ItemDef {
    drawn_part(name, sp::sprite(grid,&[('b',0x39233a),('c',0x674c70),('d',0x966f99)],colour), colour)
}

/// A creature part with its own picture; `colour` is the colour of the dropped chunk.
pub(super) const fn drawn_part(name: &'static str, sprite: sp::Sprite, colour: [f32;3]) -> ItemDef {
    ItemDef { name, sprite: Some(sprite), model: Model::Chunk(colour), ..PLAIN }
}
