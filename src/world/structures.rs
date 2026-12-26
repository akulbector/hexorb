//! Each face owns a triangular grid of sites. Keep an untouched strip along
//! face edges so no plan crosses a pentagon or needs a change of basis.
//! Region boundaries, in contrast, may cut straight through any piece.
use super::{regiongen::GenCtx, *};
use crate::planet::{Lattice, Pt, REGION_STEPS};

type Hex = (i32, i32);
const STEP: i32 = 26;
const MARGIN: i32 = 12;
const REACH: i32 = 10;

fn rotate((mut q, mut r): Hex, turns: u8) -> Hex {
    for _ in 0..turns % 6 {
        (q, r) = (-r, q + r);
    }
    (q, r)
}

fn disk(radius: i32) -> impl Iterator<Item = Hex> {
    (-radius..=radius).flat_map(move |q| {
        (-radius..=radius).filter_map(move |r| ((q + r).abs() <= radius).then_some((q, r)))
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    origin: Pt,
    turn: u8,
    pub floor: i32,
    pub biome: Biome,
}

impl Site {
    pub fn tile(self, lat: &Lattice, offset: Hex) -> u32 {
        let (q, r) = rotate(offset, self.turn);
        lat.tile_id(Pt {
            f: self.origin.f,
            i: self.origin.i.checked_add_signed(q).unwrap(),
            j: self.origin.j.checked_add_signed(r).unwrap(),
        })
    }

    fn survey(ctx: &GenCtx, origin: Pt) -> Option<Self> {
        let lat = &ctx.lat;
        let sample = |p| {
            ctx.terrain
                .clim
                .sample(lat.legacy(p), lat.position(p).as_vec3())
        };
        let c = sample(origin);
        if matches!(c.biome, biomes::POLAR_CAP | biomes::SUN_DUNES)
            || c.height <= ctx.spec.sea_level
            || c.height + 9 >= ctx.spec.layers
        {
            return None;
        }
        let hash = crate::noise::splitmix(ctx.seed ^ lat.tile_id(origin) as u64);
        let site = Site {
            origin,
            turn: (hash % 6) as u8,
            floor: c.height,
            biome: c.biome,
        };
        for offset in disk(REACH) {
            let h = sample(lat.point_of_tile(site.tile(lat, offset))?).height;
            if h < ctx.spec.sea_level || (h - c.height).abs() > 7 {
                return None;
            }
        }
        Some(site)
    }
}

pub fn sites(ctx: &GenCtx, region: usize, mut visit: impl FnMut(Site)) {
    let (f, x, y) = ctx.lat.region_block(region);
    let range = |a: usize| {
        let start = (a * REGION_STEPS) as i32;
        let low = (start - REACH - MARGIN + STEP - 1).max(0) / STEP;
        (low..=(start + REGION_STEPS as i32 + REACH - MARGIN) / STEP).map(|i| MARGIN + i * STEP)
    };
    for i in range(x) {
        for j in range(y) {
            if i + j + MARGIN > ctx.lat.n as i32 {
                continue;
            }
            if let Some(site) = Site::survey(
                ctx,
                Pt {
                    f,
                    i: i as u32,
                    j: j as u32,
                },
            ) {
                visit(site)
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Paint {
    Local,
    Fixed(Block),
}
struct Piece(&'static [(Hex, i32, Paint)]);
const POST: Piece = Piece(&[
    ((0, 0), 1, Paint::Local),
    ((0, 0), 2, Paint::Local),
    ((0, 0), 3, Paint::Fixed(LAMP)),
]);

struct Builder<'a> {
    site: Site,
    ctx: &'a GenCtx,
    region: usize,
    out: &'a mut Region,
}

impl Builder<'_> {
    fn column(&mut self, at: Hex) -> Option<&mut [Voxel]> {
        let t = self.site.tile(&self.ctx.lat, at);
        if Grid::region_of(t) != self.region {
            return None;
        }
        let n = self.ctx.spec.layers as usize;
        Some(&mut self.out.cells[slot(t) * n..][..n])
    }

    fn level(&mut self, at: Hex, k: i32, b: Block) {
        let Some(col) = self.column(at) else { return };
        col[k as usize + 1..].fill(AIR.into());
        col[k as usize] = b.into();
        for v in col[..k as usize].iter_mut().rev() {
            if v.block().is_opaque()
                && !matches!(
                    v.block(),
                    LOG | PINE_LOG
                        | SCRUB_LOG
                        | LEAVES
                        | PINE_NEEDLES
                        | FEN_LEAVES
                        | SCRUB_LEAVES
                        | PRISM_CRYSTAL
                )
            {
                break;
            }
            *v = STONE.into();
        }
    }

    fn place(&mut self, piece: &Piece, anchor: Hex, k: i32, turn: u8) {
        for &(offset, h, paint) in piece.0 {
            let (q, r) = rotate(offset, turn);
            let b = match paint {
                Paint::Fixed(b) => b,
                Paint::Local => match self.site.biome {
                    biomes::BOREAL => STONE,
                    biomes::OCHRE_SCRUB => SANDSTONE,
                    biomes::HIGHLANDS => BASALT,
                    biomes::PRISM_REACH => PRISM_CRYSTAL,
                    biomes::MIRE_FEN => BRICK,
                    _ => PLANKS,
                },
            };
            if let Some(col) = self.column((anchor.0 + q, anchor.1 + r)) {
                col[(k + h) as usize] = b.into()
            }
        }
    }

    fn square(&mut self) {
        let k = self.site.floor;
        for p in disk(2) {
            self.level(p, k, BRICK)
        }
        self.place(&POST, (0, 0), k, 0);
    }
}

pub(super) fn stamp(ctx: &GenCtx, region: usize, out: &mut Region) {
    sites(ctx, region, |site| {
        Builder {
            site,
            ctx,
            region,
            out,
        }
        .square()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sites_have_dry_separated_footprints() {
        for size in planet::SIZES {
            let grid = Grid::new(size.spec());
            let ctx = GenCtx::new(&grid, 20261225);
            let mut occupied = HashSet::new();
            let mut centers = HashSet::new();
            for f in 0..20 {
                sites(&ctx, f * ctx.lat.per_face, |s| {
                    if centers.insert(s.tile(&ctx.lat, (0, 0))) {
                        for p in disk(REACH) {
                            let t = s.tile(&ctx.lat, p);
                            assert!(occupied.insert(t));
                            assert!(!grid.is_pentagon(t));
                            let g = grid.tile(t);
                            assert!(
                                ctx.terrain.clim.sample(g.legacy, g.center).height
                                    >= ctx.spec.sea_level
                            );
                        }
                    }
                })
            }
            assert!(!centers.is_empty(), "{}", size.name)
        }
    }
}
