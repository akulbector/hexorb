use super::*;

pub(super) const fn part(name: &'static str, grid: &'static sp::Grid, colour: [f32;3]) -> ItemDef {
    ItemDef { name, sprite: Some(sp::tinted(grid,colour)), model: Model::Chunk(colour), ..PLAIN }
}
