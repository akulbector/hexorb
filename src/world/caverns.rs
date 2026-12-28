//! Dress existing voids. The carver already knows the first dry layer,
//! so solid columns skip this pass entirely.
use super::*;
use crate::defs::creatures::Kind;

pub fn floor(biome: Biome, k: i32) -> Block {
    if k <= 26 { HUSH_FELT }
    else if k <= 33 || biome == biomes::PRISM_REACH { CHOIR_SEED }
    else if matches!(biome, biomes::MEADOW | biomes::MIRE_FEN | biomes::BOREAL) { RAINMOSS }
    else { LIME_SHELF }
}

pub fn resident(block: Block) -> Option<Kind> {
    Some(match block {
        RAINMOSS => Kind::Poolskip,
        LIME_SHELF => Kind::Limecrawler,
        CHOIR_SEED | CHOIR_CRYSTAL => Kind::Chimewing,
        HUSH_FELT => Kind::Stilljaw,
        _ => return None,
    })
}

pub(super) fn dress(col: &mut [Voxel], biome: Biome, first: usize, h: i32, d: Vec3) {
    let salt = d.x.to_bits() ^ d.y.to_bits().rotate_left(7) ^ d.z.to_bits();
    let mut k = first;
    while k + 4 < h as usize {
        if col[k].block() != AIR || col[k-1].block() != STONE || col[k+1].block() != AIR {
            k += 1;
            continue;
        }
        let mut roof = k + 2;
        while roof < h as usize && col[roof].block() == AIR { roof += 1; }
        let base = floor(biome, k as i32);
        let roll = salt.wrapping_add(k as u32).wrapping_mul(0x9e3779b9) >> 28;
        col[k-1] = base.into();
        let sealed = col[roof].block() == STONE;
        if sealed && base == CHOIR_SEED { col[roof] = base.into(); }
        match base {
            RAINMOSS if sealed && roll < 5 => {
                for j in 1..=(roof-k-1).min(1 + roll as usize % 3) { col[roof-j] = LANTERN_VINE.into(); }
            }
            RAINMOSS if roll == 6 => col[k-1] = WATER.into(),
            LIME_SHELF if sealed && roll < 5 => {
                col[roof-1] = ROOF_FANG.into();
                if roof > k + 2 && roll < 3 { col[k] = FLOOR_FANG.into(); }
            }
            CHOIR_SEED if roll < 4 && roof > k + 2 => col[k] = CHOIR_CRYSTAL.into(),
            HUSH_FELT if roll < 3 => col[k] = HUSH_FROND.into(),
            _ => {}
        }
        k = roof + 1;
    }
}

impl World {
    pub(super) fn grow_cavern(&mut self, t: u32, k: i32, b: Block) {
        match b {
            CHOIR_SEED if self.get(t,k+1) == AIR && self.get(t,k+2) == AIR => {
                self.set_edit(t,k+1,CHOIR_CRYSTAL);
            }
            ROOF_FANG => {
                if let Some(y) = (k.saturating_sub(8).max(2)..k).rev().find(|&y| self.get(t,y) != AIR)
                    && self.get(t,y).is_solid() && k-y > 3 {
                    self.set_edit(t,y+1,FLOOR_FANG);
                    self.set_edit(t,k-1,ROOF_FANG);
                }
            }
            HUSH_FELT if k <= 26 => {
                if let Some(n) = self.grid.neighbors(t).into_iter().find(|&n|
                    self.is_loaded(n) && self.get(n,k) == STONE && self.get(n,k+1) == AIR) {
                    self.set_edit(n,k,HUSH_FELT);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_and_climate_choose_distinct_cave_floors_and_residents() {
        for (b,k,kind) in [(biomes::MEADOW,42,Kind::Poolskip),(biomes::HIGHLANDS,42,Kind::Limecrawler),
            (biomes::PRISM_REACH,42,Kind::Chimewing),(biomes::BOREAL,21,Kind::Stilljaw)] {
            let mut col = [Voxel::from(STONE); 80];
            col[k..k+6].fill(AIR.into());
            dress(&mut col,b,k,65,Vec3::Y);
            assert_eq!(resident(col[k-1].block()), Some(kind));
            assert_eq!(col[k+7].block(),STONE);
        }
    }

    #[test]
    fn a_seed_grows_a_crystal_and_a_drip_builds_both_points() {
        let mut w = World::flat(Grid::new(PlanetSpec::new(40)), 20);
        let t = w.grid.locate(Vec3::Y);
        w.set_edit(t,20,CHOIR_SEED);
        w.grow_cavern(t,20,CHOIR_SEED);
        assert_eq!(w.get(t,21),CHOIR_CRYSTAL);
        w.set_edit(t,26,ROOF_FANG);
        w.grow_cavern(t,26,ROOF_FANG);
        assert_eq!(w.get(t,22),FLOOR_FANG);
        assert_eq!(w.get(t,25),ROOF_FANG);
        w.set_edit(t,20,HUSH_FELT);
        w.grow_cavern(t,20,HUSH_FELT);
        assert!(w.grid.neighbors(t).into_iter().any(|n| w.get(n,20) == HUSH_FELT));
    }

    #[test]
    fn only_new_worlds_grow_caverns() {
        let count = |version| {
            let w = World::generate_version(Grid::new(planet::SIZES[0].spec()),42,4,version);
            let mut found = [0; 4];
            for t in w.tiles() {
                for k in 18..w.surface_height(t) {
                    if let Some(kind) = resident(w.get(t,k)) {
                        found[kind.net_kind() as usize - Kind::Poolskip.net_kind() as usize] += 1;
                    }
                }
            }
            found
        };
        assert_eq!(count(14), [0; 4]);
        let current = count(15);
        assert!(current.iter().all(|&n| n > 0), "{current:?}");
    }
}
