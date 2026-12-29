use super::*;

pub(super) const fn part(name: &'static str, icon: &'static str, colour: [f32; 3]) -> ItemDef {
    ItemDef { name, icon: Some(icon), model: Model::Chunk(colour), ..PLAIN }
}
