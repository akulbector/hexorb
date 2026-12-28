use super::*;
use crate::defs::blocks::{BIN_FULL, BIN_READY};
use crate::defs::items::Item;

/// Block ticks a bee's visit to a flower helps crops for: a minute.
const BLOOM_TICKS: u64 = 3600;
/// The most visited flowers kept; the oldest goes first.
const BLOOMS: usize = 64;
/// How far from a visited flower, in blocks, a crop grows faster.
const BLOOM_REACH: f32 = 2.5;
/// The growth chance a visited flower nearby adds.
const BLOOM_BONUS: f32 = 0.25;

/// Flowers bees visited lately, with the block tick each visit stops
/// helping.
#[derive(Default)]
pub(super) struct Blooms(Vec<((u32, i32), u64)>);

pub fn bonus(v: Voxel, roll: f32) -> Option<Item> {
    let d = v.block().def();
    if let Some((_, _, Tick::Grow { produce, .. })) = d.tick
        && v.state() == 3
    {
        return Some(produce);
    }
    d.sapling.filter(|_| roll < 0.19)
}

impl World {
    pub fn trample(&mut self, t: u32, k: i32) {
        if matches!(self.get(t, k), TILLED | WET) {
            if self.get(t, k + 1).is_plant() {
                self.set_edit(t, k + 1, AIR);
            }
            self.set_edit(t, k, DIRT);
        }
    }
    pub fn irrigated(&self, t: u32, k: i32) -> bool {
        self.grid.neighbors(t).iter().any(|&a| {
            let water = |u| (k - 1..=k + 1).any(|h| self.get(u, h) == WATER);
            water(a) || self.grid.neighbors(a).iter().copied().any(water)
        })
    }
    pub(super) fn moisture(&mut self, t: u32, k: i32, v: Voxel) {
        let next = if self.irrigated(t, k) {
            WET.into()
        } else if v.state() >= 19 && self.get(t, k + 1) == AIR {
            DIRT.into()
        } else {
            Voxel::new(TILLED, (v.state() + 1).min(19))
        };
        if next == v {
            self.schedule(self.cell_index(t, k), v);
        } else if next.block() == v.block() {
            // The dry timer changes no faces. Keep it in saves and LAN edits.
            let i = self.cell_index(t, k);
            self.set_raw(t, k, next);
            self.edits.insert(i, next);
            if let Some(d) = &mut self.net_dirty {
                d.push(i);
            }
            self.schedule(i, next);
        } else {
            self.set_edit(t, k, next);
        }
    }
    /// Note that a bee visited the flower at (t, k).
    pub fn pollinate(&mut self, t: u32, k: i32) {
        let now = self.ticks.now;
        let list = &mut self.blooms.0;
        list.retain(|&(c, end)| end > now && c != (t, k));
        if list.len() == BLOOMS {
            list.remove(0);
        }
        list.push(((t, k), now + BLOOM_TICKS));
    }
    /// True if a bee visited a flower near cell (t, k) lately.
    fn near_bloom(&self, t: u32, k: i32) -> bool {
        let at = self.grid.center(t);
        let now = self.ticks.now;
        self.blooms.0.iter().any(|&((f, fk), end)| end > now && (fk - k).abs() <= 1 && self.spec().blocks_between(self.grid.center(f), at) <= BLOOM_REACH)
    }
    /// True if cell (t, k) has light enough for a plant to grow there.
    pub fn lit(&self, t: u32, k: i32) -> bool {
        light::grows(self.light(t, k))
    }
    pub(super) fn grow(&mut self, t: u32, k: i32, v: Voxel, home: Biome, aquatic: bool) {
        if v.state() >= 3 {
            return;
        }
        let soil = self.get(t, k - 1);
        let wet = soil == WET;
        let chance = 0.27 + if wet { 0.42 } else { 0. } + if self.biome(t) == home { 0.31 } else { 0. } + if self.near_bloom(t, k) { BLOOM_BONUS } else { 0. };
        let roll = crate::noise::hash01(t.into(), k.into(), self.ticks.now as i64, self.seed);
        if (wet || (!aquatic && soil == TILLED)) && self.lit(t, k) && roll < chance {
            self.set_edit(t, k, Voxel::new(v.block(), v.state() + 1));
        } else {
            self.schedule(self.cell_index(t, k), v);
        }
    }
    pub(super) fn sapling(&mut self, t: u32, k: i32, v: Voxel) {
        if !self.grow_sapling(t, k) {
            self.schedule(self.cell_index(t, k), v);
        }
    }
    /// Trunk height used when a sapling grows into a tree: at least 5 when
    /// the biome allows it so a player standing beside the sapling has two
    /// layers of headroom under the crown.
    fn sapling_height(spec: &crate::defs::biomes::TreeSpec) -> i32 {
        spec.min_height.max(5).min(spec.max_height)
    }
    /// True if growing the sapling at (t, k) would enclose `body` in its trunk
    /// or crown leaves.
    pub fn sapling_blocks_body(&self, t: u32, k: i32, body: &crate::player::Body) -> bool {
        use crate::defs::biomes::CrownShape;
        let Some((_, _, Tick::Tree(home))) = self.get(t, k).def().tick else {
            return false;
        };
        let Some(spec) = home.def().trees.first() else {
            return false;
        };
        let height = Self::sapling_height(spec);
        let top = k - 1 + height;
        if (k..=top).any(|h| body.intersects_cell(self, t, h)) {
            return true;
        }
        let r1 = self.grid.ring(t, 1);
        let r2 = self.grid.ring(t, 2);
        let layers = self.spec().layers;
        let hits = |tiles: &[u32], dy_lo: i32, dy_hi: i32| -> bool {
            for dy in dy_lo..=dy_hi {
                let h = top + dy;
                if h <= 0 || h >= layers {
                    continue;
                }
                for &n in tiles {
                    if self.get(n, h) == AIR && body.intersects_cell(self, n, h) {
                        return true;
                    }
                }
            }
            false
        };
        match spec.shape {
            CrownShape::Broad => hits(&r2, -2, -1) || hits(&r1, 0, 1) || hits(&[t], 2, 2),
            CrownShape::Spire => hits(&r2, -3, -2) || hits(&r1, -1, 0) || hits(&[t], 1, 2),
            CrownShape::Umbrella => hits(&r2, 0, 0) || hits(&r1, 1, 1),
            CrownShape::Droop => hits(&r2, -2, 0) || hits(&r1, 1, 1),
            CrownShape::Prism => hits(&r2, -1, -1) || hits(&r1, 0, 0) || hits(&[t], 1, 2),
        }
    }
    /// Grow the sapling at (t, k) into a tree of its home biome now, if it
    /// stands on soil in light with room above. True if it grew.
    pub fn grow_sapling(&mut self, t: u32, k: i32) -> bool {
        let Some((_, _, Tick::Tree(home))) = self.get(t, k).def().tick else {
            return false;
        };
        let Some(spec) = home.def().trees.first() else {
            return false;
        };
        let height = Self::sapling_height(spec);
        if !(self.get(t, k - 1).def().soil && self.lit(t, k) && k + height + 2 < self.spec().layers && (k + 1..k + height).all(|h| self.get(t, h) == AIR)) {
            return false;
        }
        let seed = self.seed;
        flora::place_tree(self, t, k - 1, height, spec, seed);
        true
    }
    /// A full compost bin turns ready.
    pub(super) fn ripen(&mut self, t: u32, k: i32, v: Voxel) {
        if v.state() == BIN_FULL {
            self.set_edit(t, k, Voxel::new(v.block(), BIN_READY));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trampling_removes_the_plant_and_restores_dirt() {
        let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), 2);
        for soil in [TILLED, WET] {
            w.set_edit(55, 40, soil);
            w.set_edit(55, 41, GRAIN);
            w.trample(55, 40);
            assert_eq!(w.get(55, 40), DIRT);
            assert_eq!(w.get(55, 41), AIR);
        }
    }
    #[test]
    fn irrigation_growth_harvest_darkness_and_drying() {
        let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), 4);
        let n = w.grid.neighbors(0)[0];
        w.set_edit(n, 40, WATER);
        w.set_edit(0, 40, TILLED);
        for _ in 0..180 {
            w.tick_blocks(&[]);
        }
        assert_eq!(w.get(0, 40), WET);
        w.relight();
        let roof = w.grid.ring(0, 8);
        for b in [GRAIN, ROOT, POD, MELON] {
            let Some((_, _, Tick::Grow { home, produce, aquatic })) = b.def().tick else {
                panic!()
            };
            w.set_biome(0, home);
            w.set_edit(0, 41, b);
            // a wide roof keeps the plant dark, and a lamp in it is light enough
            for &t in &roof {
                w.set_edit(t, 43, STONE);
            }
            w.settle_light();
            w.grow(0, 41, b.into(), home, aquatic);
            assert_eq!(w.voxel(0, 41).state(), 0);
            w.set_edit(0, 43, LAMP);
            w.settle_light();
            for s in 0..3 {
                let v = w.voxel(0, 41);
                assert_eq!(v.state(), s);
                assert_eq!(bonus(v, 0.), None);
                assert_eq!(b.def().drop.unwrap().def().sows, Some(b));
                w.grow(0, 41, v, home, aquatic);
            }
            assert_eq!(bonus(w.voxel(0, 41), 0.), Some(produce));
            assert!(Voxel::new(b, 4).known().is_none());
            for &t in &roof {
                w.set_edit(t, 43, AIR);
            }
        }
        w.set_edit(n, 40, AIR);
        w.set_edit(0, 41, AIR);
        for _ in 0..3600 {
            w.tick_blocks(&[]);
        }
        assert_eq!(w.get(0, 40), DIRT);
    }
    #[test]
    fn crops_near_a_flower_bees_visited_grow_faster() {
        let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), 6);
        let far = *w.grid.ring(0, 12).last().unwrap();
        let flower = w.grid.neighbors(0)[0];
        let (home, other) = (biomes::MEADOW, biomes::POLAR_CAP);
        for t in [0, far] {
            w.set_biome(t, other);
            w.set_edit(t, 40, TILLED);
        }
        w.set_edit(flower, 41, SUNPETAL);
        w.relight();
        w.settle_light();
        w.pollinate(flower, 41);
        let (mut near, mut away) = (0, 0);
        for _ in 0..400 {
            w.ticks.now += 1;
            for (t, count) in [(0, &mut near), (far, &mut away)] {
                w.set_edit(t, 41, GRAIN);
                w.grow(t, 41, GRAIN.into(), home, false);
                *count += w.voxel(t, 41).state() as i32;
            }
        }
        assert!(near > away + 60, "near {near}, away {away}");
        w.ticks.now += BLOOM_TICKS;
        assert!(!w.near_bloom(0, 41), "a visit stops helping after a while");
    }
    #[test]
    fn crowns_match_the_parent_tree() {
        let mut w = World::empty(Grid::new(crate::planet::PlanetSpec::default_size()), 3);
        for (i, b) in [BROAD_SAPLING, PINE_SAPLING, SCRUB_SAPLING, FEN_SAPLING, PRISM_SAPLING]
            .into_iter()
            .enumerate()
        {
            let Some((_, _, Tick::Tree(home))) = b.def().tick else { panic!() };
            let tree = home.def().trees[0];
            let t = i as u32 * 12000;
            w.set_edit(t, 40, DIRT);
            w.set_edit(t, 41, b);
            assert!(w.grow_sapling(t, 41));
            assert_eq!(w.get(t, 41), tree.trunk);
            assert_eq!(bonus(tree.leaves.into(), 0.), b.def().drop);
            assert!(w.edits.values().any(|v| v.block() == tree.leaves));
        }
    }
}
