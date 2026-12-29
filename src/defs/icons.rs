//! The inventory picture of every item as 16 by 16 pixels. An item with a
//! sprite shows it; any other placeable item shows its block as a small
//! hexagonal column seen from the front and above, with the block's own
//! look on the top and the sides. Callstones are pictured from their
//! creature's model instead (`game/calls.rs`).

use super::blocks::{Block, BlockDef, Shape, Tick};
use super::items::{ITEMS, Item};
use super::looks::{Look, Pattern};
use super::sprites::{SIZE, Sprite};
use glam::Vec3;
use std::sync::LazyLock;

/// A picture, row 0 at the top; None where it is empty.
pub type Pixels = [[Option<[f32; 3]>; SIZE]; SIZE];

static ICONS: LazyLock<Vec<Option<Pixels>>> = LazyLock::new(|| (0..ITEMS.len()).map(|i| draw(Item(i as u16))).collect());

/// The picture of `item`, or None for an item that has none here.
pub fn pixels(item: Item) -> Option<&'static Pixels> {
    ICONS.get(item.0 as usize)?.as_ref()
}

/// The pixels of sprite `s`.
pub fn sprite_pixels(s: &Sprite) -> Pixels {
    let mut p = [[None; SIZE]; SIZE];
    for (y, row) in p.iter_mut().enumerate() {
        for (x, px) in row.iter_mut().enumerate() {
            *px = s.pixel(x, y);
        }
    }
    p
}

fn draw(item: Item) -> Option<Pixels> {
    let def = item.def();
    if def.summons.is_some() {
        return None;
    }
    if let Some(s) = def.sprite {
        let mut pixels = sprite_pixels(&s);
        if let Some(tonic) = def.tonic {
            super::sprites::effects::badge(tonic.kind, &mut pixels, 1);
        }
        return Some(pixels);
    }
    def.places.filter(|b| draws_as_column(*b)).map(column)
}

/// True for blocks pictured as a column: anything that fills its cell or
/// part of it as solid stone, earth, wood or liquid.
pub fn draws_as_column(b: Block) -> bool {
    let d = b.def();
    d.look.pattern != Pattern::Plant && d.fixture.is_none() && d.climb.is_none() && !d.marker
        && !d.rail && d.tray.is_none() && !matches!(d.shape, Shape::Hatch | Shape::Pane) && d.decor.is_none() && (d.signal.is_none() || d.solid)
        && b != super::blocks::TURTLE_EGG
}

// The column is a hexagon of corner radius 1 with a corner toward the eye,
// so two sides show as on a cube drawn in perspective. It is `HEIGHT` tall
// and seen from 46 degrees above, steep enough that the top shows as a
// hexagon and the block does not read as a barrel, with sides tall enough
// to show bricks and boards.
const HEIGHT: f32 = 1.2;
const APOTHEM: f32 = 0.866_025_4;
const PITCH: f32 = 0.80;
/// Pixels per unit, so the column is 11 pixels wide and 15 tall.
const SCALE: f32 = 6.6;
/// The background of an inventory cell, seen through glass.
const CELL: [f32; 3] = [0.09, 0.15, 0.22];

/// One flat side of a convex solid: points p with `normal . p <= offset`.
#[derive(Clone, Copy)]
struct Plane {
    normal: Vec3,
    offset: f32,
}

/// The convex pieces of a block's shape. Full blocks use a hexagonal column;
/// slabs and steps use pixel-aligned isometric masks in `shaped_column`.
fn pieces() -> Vec<Plane> {
    let mut planes = vec![
        Plane { normal: Vec3::Y, offset: HEIGHT },
        Plane { normal: Vec3::NEG_Y, offset: 0.0 },
    ];
    for i in 0..6 {
        let a = (60.0 * i as f32).to_radians();
        planes.push(Plane { normal: Vec3::new(a.cos(), 0.0, a.sin()), offset: APOTHEM });
    }
    planes
}

/// Pixel-aligned 16x16 half-height slab mask (rows 0..7 empty above):
/// 1 top, 2 top rim, 3 front face, 4 right side.
const SLAB_MASK: [&str; SIZE] = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "...11111111111..",
    "..111111111114..",
    ".2222222222244..",
    ".3333333333344..",
    ".3333333333344..",
    ".3333333333344..",
    ".333333333344...",
    "................",
];

/// Pixel-aligned 16x16 two-tread stairs mask seen from side and above:
/// 1 tread top, 2 tread rim, 3 front face, 4 right side, 5 step riser.
const STEP_MASK: [&str; SIZE] = [
    "................",
    ".......1111111..",
    "......11111114..",
    ".....222222244..",
    ".....555555544..",
    ".....555555544..",
    ".....555555544..",
    "..111555555544..",
    ".1111111111144..",
    ".2222222222444..",
    ".3333333333444..",
    ".3333333333444..",
    ".3333333333444..",
    ".3333333333444..",
    ".3333333333444..",
    "................",
];

/// Where the ray from `origin` along `dir` enters the solid, and the index
/// of the plane it enters through.
fn enter(planes: &[Plane], origin: Vec3, dir: Vec3) -> Option<(f32, usize)> {
    let (mut t0, mut t1, mut hit) = (f32::MIN, f32::MAX, None);
    for (i, &p) in planes.iter().enumerate() {
        let (along, gap) = (p.normal.dot(dir), p.offset - p.normal.dot(origin));
        if along.abs() < 1e-6 {
            if gap < 0.0 {
                return None;
            }
        } else if along < 0.0 {
            if gap / along > t0 {
                (t0, hit) = (gap / along, Some(i));
            }
        } else {
            t1 = t1.min(gap / along);
        }
    }
    hit.filter(|_| t0 < t1).map(|p| (t0, p))
}

/// Block `def`'s colour at `point` on a face with outward `normal`,
/// before shading. One texel of the block's look covers one icon pixel, so
/// the pattern stays as sharp as it is in the world.
fn texel(def: &BlockDef, normal: Vec3, point: Vec3, seed: u32) -> Option<[f32; 3]> {
    let look = &def.look;
    let top = normal.y.abs() > 0.5;
    let (x, y) = if top {
        ((point.x + APOTHEM) * SCALE, (point.z + 1.0) * SCALE * PITCH.sin())
    } else {
        let (u, v) = side_uv(normal, point);
        (u * SCALE * APOTHEM, v * HEIGHT * SCALE * PITCH.cos())
    };
    let (x, y) = (x.max(0.0) as u32, y.max(0.0) as u32);
    let c = if top { top_pixel(look, point, x, y, seed)? } else { look.side_pixel(side_x(look, x, y), side_y(look, y), seed)? };
    // farmland shows its furrows on top
    let furrow = top && matches!(def.tick, Some((_, _, Tick::Moisture))) && y % 2 == 1;
    let hole = crate::noise::hash01(x as i64, y as i64, seed as i64 + normal.x.to_bits() as i64, 0x1C4);
    Some(if furrow {
        c.map(|v| v * 0.62)
    } else if def.sapling.is_some() && hole < 0.22 {
        // leaves have dark gaps between them
        c.map(|v| v * 0.35)
    } else if look.pattern == Pattern::Bricks && c == look.b {
        // mortar a little darker than in the world, so the courses read at 16 pixels
        c.map(|v| v * 0.72)
    } else if def.translucent && c == look.a {
        // glass lets the cell behind show through
        [0, 1, 2].map(|i| c[i] + (CELL[i] - c[i]) * 0.55)
    } else {
        c
    })
}

/// The texel column for pixel `x` across a side: bricks are four pixels
/// long and three high, with the joints offset course by course, and a
/// pane's frame sits on the edges of the face.
fn side_x(look: &Look, x: u32, y: u32) -> u32 {
    match look.pattern {
        Pattern::Bricks => if (y / 3) % 2 == 1 { (x + 2) % 4 + 4 } else { x % 4 },
        Pattern::Pane => [0, 1, 3, 5, 6, 7][x.min(5) as usize],
        _ => x % 8,
    }
}

/// The texel row for pixel `y` down a side; see `side_x`.
fn side_y(look: &Look, y: u32) -> u32 {
    match look.pattern {
        Pattern::Bricks => (y / 3) % 2 * 4 + [0, 1, 3][(y % 3) as usize],
        Pattern::Pane => [0, 1, 3, 5, 6, 7][y.min(5) as usize],
        _ => y % 8,
    }
}

/// Where `point` lies on a side face, from 0 to 1 across and down.
fn side_uv(normal: Vec3, point: Vec3) -> (f32, f32) {
    let u = Vec3::new(-normal.z, 0.0, normal.x).dot(point) + 0.5;
    (u.rem_euclid(1.0), 1.0 - point.y / HEIGHT)
}

/// The top of a block at pixel `x`, `y`: the end rings of a log, the turf
/// of a capped block, clear glass, bricks in courses, otherwise the same
/// picture as a side.
fn top_pixel(look: &Look, point: Vec3, x: u32, y: u32, seed: u32) -> Option<[f32; 3]> {
    let speck = |c: [f32; 3]| {
        let n = crate::noise::hash01(x as i64, y as i64, seed as i64, 0x1C3);
        c.map(|v| (v * (look.lo + look.amp * n)).min(1.0))
    };
    match look.pattern {
        Pattern::Capped => Some(speck(look.a)),
        Pattern::Rings => {
            let r = (point.x * point.x + point.z * point.z).sqrt();
            Some(if r > 0.78 { look.a } else if ((r * 5.0) as u32).is_multiple_of(2) { look.b } else { look.c })
        }
        Pattern::Pane => Some(look.a),
        Pattern::Bricks => look.side_pixel(side_x(look, x, y), side_y(look, y), seed),
        _ => look.side_pixel(x % 8, y % 8, seed),
    }
}

/// How bright a face is: lit from the upper left.
fn shade(normal: Vec3, glow: bool) -> f32 {
    let s = if normal.y > 0.5 {
        1.0
    } else if normal.x < -0.9 {
        // step riser: darker than treads so both horizontal steps stand out
        0.58
    } else if normal.x < -0.3 {
        0.82
    } else if normal.x > 0.3 {
        0.54
    } else {
        0.68
    };
    if glow { 1.0 - (1.0 - s) * 0.4 } else { s }
}

/// Draws a half-height slab or two-tread step from its pixel-aligned mask,
/// textured with the block's own look so planks, stone and brick read cleanly.
fn shaped_column(b: Block, mask: &[&str; SIZE]) -> Pixels {
    let def = b.def();
    let look = &def.look;
    let seed = b.0 as u32;
    let mut p: Pixels = [[None; SIZE]; SIZE];
    for (y, row) in mask.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let Some(sh) = (match ch {
                '1' => Some(1.0f32),
                '2' => Some(1.16),
                '3' => Some(0.76),
                '4' => Some(0.50),
                '5' => Some(0.62),
                _ => None,
            }) else {
                continue;
            };
            let is_top = matches!(ch, '1' | '2');
            let base = if is_top {
                top_pixel(look, Vec3::ZERO, x as u32, y as u32, seed)
            } else {
                look.side_pixel(side_x(look, x as u32, y as u32), side_y(look, y as u32), seed)
            };
            let base = base.map(|c| if look.pattern == Pattern::Bricks && c == look.b { c.map(|v| v * 0.72) } else { c });
            let s = if look.glow { 1.0 - (1.0 - sh.min(1.0)) * 0.4 } else { sh };
            p[y][x] = base.map(|c| c.map(|v| (v * s).min(1.0)));
        }
    }
    outline(&mut p, look.a.map(|v| v * 0.3));
    p
}

/// Block `b` as a column, outlined in a dark shade of its own colour.
fn column(b: Block) -> Pixels {
    let def = b.def();
    match def.shape {
        Shape::Half => return shaped_column(b, &SLAB_MASK),
        Shape::Step => return shaped_column(b, &STEP_MASK),
        Shape::Full | Shape::Hatch | Shape::Pane => {}
    }
    let solid = pieces();
    let (sin, cos) = PITCH.sin_cos();
    let (right, up, dir) = (Vec3::X, Vec3::new(0.0, cos, -sin), Vec3::new(0.0, -sin, -cos));
    // middle of the column on screen, between its lowest front and highest back point
    let mid = (HEIGHT * cos + 2.0 * sin) * 0.5 - sin;
    let mut p: Pixels = [[None; SIZE]; SIZE];
    // what each pixel shows: 0 nothing, 1 a top, 2 a side or riser
    let mut faces = [[0u8; SIZE]; SIZE];
    for (y, row) in p.iter_mut().enumerate() {
        for (x, px) in row.iter_mut().enumerate() {
            let (sx, sy) = ((x as f32 + 0.5 - 8.0) / SCALE, mid - (y as f32 + 0.5 - 8.0) / SCALE);
            let origin = right * sx + up * sy - dir * 10.0;
            if let Some((t, i)) = enter(&solid, origin, dir) {
                let plane = solid[i];
                let point = origin + dir * t;
                let base = texel(def, plane.normal, point, b.0 as u32);
                let (base, bright) = fitting_pixel(def, plane.normal, point, base).map_or((base, false), |(c, lit)| (Some(c), lit));
                *px = base.map(|c| c.map(|v| v * shade(plane.normal, def.look.glow || bright)));
                faces[y][x] = if plane.normal.y > 0.5 { 1 } else { 2 };
            }
        }
    }
    mark_edges(&mut p, &faces);
    outline(&mut p, def.look.a.map(|v| v * 0.3));
    p
}

/// Lightens the front rim of each top, so the hexagon reads at 16 pixels.
fn mark_edges(p: &mut Pixels, faces: &[[u8; SIZE]; SIZE]) {
    let scale = |c: &mut Option<[f32; 3]>, s: f32| *c = c.map(|c| c.map(|v| (v * s).min(1.0)));
    for y in 0..SIZE {
        for x in 0..SIZE {
            let f = faces[y][x];
            if f == 1 && y + 1 < SIZE && faces[y + 1][x] > 1 {
                scale(&mut p[y][x], 1.22);
            }
        }
    }
}

/// What a side shows in place of its texture at `point`: the fire opening
/// on the lit left front side of a furnace, or the lid seam and latch that
/// mark a container. The opening and latch are drawn bright; the seam is
/// a darker copy of `under`.
fn fitting_pixel(def: &BlockDef, normal: Vec3, point: Vec3, under: Option<[f32; 3]>) -> Option<([f32; 3], bool)> {
    if normal.y.abs() > 0.5 {
        return None;
    }
    let (front, down) = (normal.z > 0.3, 1.0 - point.y / HEIGHT);
    if let Some(fire) = def.icon_fire.filter(|_| front && normal.x < 0.0) {
        let across = side_uv(normal, point).0;
        let flame = (0.22..0.78).contains(&across) && (0.55..0.9).contains(&down) || (0.4..0.6).contains(&across) && (0.42..0.55).contains(&down);
        let opening = (0.04..0.96).contains(&across) && (0.3..0.9).contains(&down);
        return if flame { Some((fire, true)) } else if opening { Some(([0.08, 0.06, 0.06], true)) } else { None };
    }
    if def.storage == 0 {
        return None;
    }
    if front && point.x.abs() < 0.16 && (0.3..0.55).contains(&down) {
        Some(([0.86, 0.78, 0.52], true))
    } else if (0.3..0.38).contains(&down) {
        under.map(|c| (c.map(|v| v * 0.4), false))
    } else {
        None
    }
}

/// Fills every empty pixel beside a drawn one with `colour`.
fn outline(p: &mut Pixels, colour: [f32; 3]) {
    let filled = |p: &Pixels, x: i32, y: i32| (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) && p[y as usize][x as usize].is_some();
    let before = *p;
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            if !filled(&before, x, y) && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| filled(&before, x + dx, y + dy)) {
                p[y as usize][x as usize] = Some(colour);
            }
        }
    }
}

/// Checks that every item has a picture and that different items have
/// different pictures.
pub fn check() -> Result<(), String> {
    for (i, def) in ITEMS.iter().enumerate().skip(1) {
        if let Some(s) = def.sprite {
            s.check().map_err(|e| format!("{}: {e}", def.name))?;
        }
        ensure!(def.summons.is_some() || pixels(Item(i as u16)).is_some(), "{}: has no sprite and does not place a block drawn as a column", def.name);
        if let Some(p) = pixels(Item(i as u16))
            && let Some(j) = (1..i).find(|&j| pixels(Item(j as u16)) == Some(p)) {
            return Err(format!("{} and {} have the same picture", def.name, ITEMS[j].name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{blocks, items};

    #[test]
    fn every_item_has_a_picture_of_its_own() {
        check().unwrap();
    }

    #[test]
    fn a_furnace_shows_its_fire_and_a_slab_is_lower_than_its_block() {
        let has = |item: Item, colour: [f32; 3]| pixels(item).unwrap().iter().flatten().any(|c| c.is_some_and(|c| c.iter().zip(colour).all(|(a, b)| (a - b).abs() < 0.2)));
        assert!(has(items::FURNACE, [1.0, 0.55, 0.15]));
        assert!(!has(items::STONE, [1.0, 0.55, 0.15]));
        let top = |item: Item| pixels(item).unwrap().iter().position(|row| row.iter().any(Option::is_some));
        assert!(top(items::STONE_SLAB) > top(items::STONE));
        assert!(top(items::STONE_STEP) == top(items::STONE));
    }

    #[test]
    fn plants_fittings_and_furniture_are_not_drawn_as_columns() {
        for b in [blocks::TALL_GRASS, blocks::PITCH_TORCH, blocks::LADDER, blocks::MARKER, blocks::FENCE, blocks::LOOM, blocks::HATCH] {
            assert!(!draws_as_column(b), "{}", b.def().name);
            assert!(Item::placing(b).and_then(|i| i.def().sprite).is_some(), "{} has a sprite", b.def().name);
        }
        assert!(draws_as_column(blocks::STONE_SLAB));
    }

    #[test]
    fn small_goods_and_realm_lights_differ_in_shape_as_well_as_colour() {
        let items = [
            items::REED_JELLY, items::WICK_DROP, items::PETAL_DUST, items::WATER, items::SKYQUILL, items::NIGHT_PLUME,
            items::CHOIR_CRYSTAL, items::PLACE_WELL_LIGHT, items::PLACE_GATE_LIGHT, items::PLACE_HOME_LIGHT,
        ];
        let shape = |item: Item| pixels(item).unwrap().map(|row| row.map(|c| c.is_some()));
        for (i, &a) in items.iter().enumerate() {
            for &b in &items[..i] {
                assert_ne!(shape(a), shape(b), "{} and {} have the same shape", a.name(), b.name());
            }
        }
    }
}
