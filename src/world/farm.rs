use super::*;
use crate::defs::items::Item;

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
            self.schedule(self.cell_index(t, k) as u32, v);
        } else if next.block() == v.block() {
            // The dry timer changes no faces. Keep it in saves and LAN edits.
            let i = self.cell_index(t, k);
            self.cells[i] = next;
            self.edits.insert(i as u32, next);
            if let Some(d) = &mut self.net_dirty {
                d.push(i as u32);
            }
            self.schedule(i as u32, next);
        } else {
            self.set_edit(t, k, next);
        }
    }
    pub fn lit(&self, t: u32, k: i32) -> bool {
        (k + 1..self.spec().layers).all(|h| !self.get(t, h).is_opaque())
            || std::iter::once(t)
                .chain(self.grid.neighbors(t).iter().copied())
                .any(|n| (k - 2..=k + 3).any(|h| self.get(n, h).def().light >= 6))
    }
    pub(super) fn grow(&mut self, t: u32, k: i32, v: Voxel, home: Biome, aquatic: bool) {
        if v.state() >= 3 {
            return;
        }
        let soil = self.get(t, k - 1);
        let wet = soil == WET;
        let chance = 0.27 + if wet { 0.42 } else { 0. } + if self.biome(t) == home { 0.31 } else { 0. };
        let roll = crate::noise::hash01(t.into(), k.into(), self.ticks.now as i64, self.seed);
        if (wet || (!aquatic && soil == TILLED)) && self.lit(t, k) && roll < chance {
            self.set_edit(t, k, Voxel::new(v.block(), v.state() + 1));
        } else {
            self.schedule(self.cell_index(t, k) as u32, v);
        }
    }
    pub(super) fn sapling(&mut self, t: u32, k: i32, v: Voxel, home: Biome) {
        let Some(spec) = home.def().trees.first() else {
            return;
        };
        let height = spec.min_height;
        if self.get(t, k - 1).def().soil && self.lit(t, k) && k + height + 2 < self.spec().layers && (k + 1..k + height).all(|h| self.get(t, h) == AIR) {
            flora::place_tree::<true>(self, t, k - 1, height, spec, self.seed);
        } else {
            self.schedule(self.cell_index(t, k) as u32, v);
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
        for b in [GRAIN, ROOT, POD, MELON] {
            let Some((_, _, Tick::Grow { home, produce, aquatic })) = b.def().tick else {
                panic!()
            };
            w.biomes[0] = home.0;
            w.set_edit(0, 41, b);
            w.set_edit(0, 43, STONE);
            w.grow(0, 41, b.into(), home, aquatic);
            assert_eq!(w.voxel(0, 41).state(), 0);
            w.set_edit(0, 43, AIR);
            for s in 0..3 {
                let v = w.voxel(0, 41);
                assert_eq!(v.state(), s);
                assert_eq!(bonus(v, 0.), None);
                assert_eq!(b.def().drop.unwrap().def().sows, Some(b));
                w.grow(0, 41, v, home, aquatic);
            }
            assert_eq!(bonus(w.voxel(0, 41), 0.), Some(produce));
            assert!(Voxel::new(b, 4).known().is_none());
        }
        w.set_edit(n, 40, AIR);
        w.set_edit(0, 41, AIR);
        for _ in 0..3600 {
            w.tick_blocks(&[]);
        }
        assert_eq!(w.get(0, 40), DIRT);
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
            w.sapling(t, 41, b.into(), home);
            assert_eq!(w.get(t, 41), tree.trunk);
            assert_eq!(bonus(tree.leaves.into(), 0.), b.def().drop);
            assert!(w.edits.values().any(|v| v.block() == tree.leaves));
        }
    }
}
