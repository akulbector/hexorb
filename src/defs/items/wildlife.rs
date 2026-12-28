use super::*;

pub(super) const fn part(name: &'static str, grid: &'static sp::Grid, colour: [f32;3]) -> ItemDef {
    ItemDef { name, sprite: Some(sp::sprite(grid,&[('b',0x39233a),('c',0x674c70),('d',0x966f99)],colour)),
        model: Model::Chunk(colour), ..PLAIN }
}
