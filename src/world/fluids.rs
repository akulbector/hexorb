use super::*;

pub fn is_water(b: Block) -> bool {
    b.def().fluid == Some(Fluid::Water)
}
/// True for water itself and underwater plants/growths that sit inside water.
#[inline]
pub fn is_water_like(b: Block) -> bool {
    is_water(b) || b.def().submerged
}
pub fn is_lava(b: Block) -> bool {
    b.def().fluid == Some(Fluid::Lava)
}
pub fn is_fluid(b: Block) -> bool {
    b.def().fluid.is_some()
}
/// A fluid cell that does not drain away: flow level 0 in its state.
pub fn is_source(v: Voxel) -> bool {
    is_fluid(v.block()) && v.state() == 0
}
/// Flow level of a fluid cell: the source level for a source, otherwise
/// the level in its state; 0 for anything that is not fluid.
pub fn fluid_level(v: Voxel) -> u8 {
    match v.block().def().fluid {
        Some(Fluid::Water) if v.state() == 0 => WATER_SOURCE_LEVEL,
        Some(Fluid::Lava) if v.state() == 0 => LAVA_SOURCE_LEVEL,
        Some(_) => v.state(),
        None => 0,
    }
}
pub fn water_flow(level: u8) -> Voxel {
    Voxel::new(WATER, level.clamp(1, WATER_SOURCE_LEVEL - 1))
}
pub fn lava_flow(level: u8) -> Voxel {
    Voxel::new(LAVA, level.clamp(1, LAVA_SOURCE_LEVEL - 1))
}
/// Height of a fluid surface within its cell, 0..1: 1 when the same fluid
/// is above, 0.88 for a source, otherwise in proportion to the flow level.
/// The water and lava meshes are drawn at this height.
pub fn fluid_surface(world: &World, t: u32, k: i32, v: Voxel) -> f32 {
    let b = v.block();
    let above = world.get(t, k + 1);
    if (is_water_like(b) && is_water_like(above)) || (is_lava(b) && is_lava(above)) {
        return 1.0;
    }
    if b.def().submerged {
        return 0.88;
    }
    if is_source(v) {
        return 0.88;
    }
    let max = if is_water(b) { WATER_SOURCE_LEVEL } else { LAVA_SOURCE_LEVEL } as f32;
    (fluid_level(v) as f32 / max * 0.88).max(0.12)
}

/// Fluid at layer coordinate `y` in column `t`, if `y` is below that
/// fluid's drawn surface: (is lava, layer coordinate of the surface).
pub fn fluid_at(world: &World, t: u32, y: f32) -> Option<(bool, f32)> {
    let k = y.floor() as i32;
    let b = world.get(t, k);
    if !is_fluid(b) && !b.def().submerged {
        return None;
    }
    let lava = is_lava(b);
    let same = |b: Block| if lava { is_lava(b) } else { is_water_like(b) };
    // walk up to the top of this body of fluid
    let mut top = k;
    while top < k + 8 && same(world.get(t, top + 1)) {
        top += 1;
    }
    let surface = top as f32 + fluid_surface(world, t, top, world.voxel(t, top));
    if y < surface { Some((lava, surface)) } else { None }
}

/// The fluid the camera is in, if the eye at layer coordinate `eye` is below
/// its surface: Some(false) for water, Some(true) for lava. `was` is the
/// previous answer; the eye must cross the surface by a small margin to
/// change it, so a camera resting right at the surface does not flicker.
pub fn eye_fluid(world: &World, t: u32, eye: f32, was: Option<bool>) -> Option<bool> {
    const MARGIN: f32 = 0.02;
    let probe = if was.is_some() { eye - MARGIN } else { eye + MARGIN };
    fluid_at(world, t, probe).map(|(lava, _)| lava)
}

impl World {
    /// Wake fluid around a cell so it can start flowing.
    pub fn wake(&mut self, t: u32, k: i32) {
        let mut cells = [(0u32, 0i32); 9];
        cells[0] = (t, k);
        cells[1] = (t, k + 1);
        cells[2] = (t, k - 1);
        let mut len = 3usize;
        for n in self.grid.neighbors(t) {
            cells[len] = (n, k);
            len += 1;
        }
        for &(c, kk) in &cells[..len] {
            if (0..self.spec().layers).contains(&kk) {
                let i = self.cell_index(c, kk);
                self.water_active.insert(i);
                self.lava_active.insert(i);
            }
        }
    }

    pub fn active_fluid_cells(&self) -> usize {
        self.water_active.len() + self.lava_active.len()
    }

    /// Advance fluid flow by dt seconds.
    pub fn tick_fluids(&mut self, dt: f32) {
        self.fluid_updates_last = 0;
        self.water_timer += dt;
        self.lava_timer += dt;
        if self.water_timer >= WATER_TICK {
            self.water_timer = 0.0;
            self.fluid_step(false);
        }
        if self.lava_timer >= LAVA_TICK {
            self.lava_timer = 0.0;
            self.fluid_step(true);
        }
    }

    /// One flow step for water (lava = false) or lava.
    pub fn fluid_step(&mut self, lava: bool) {
        let set = if lava { &mut self.lava_active } else { &mut self.water_active };
        let mut cells: Vec<Cell> = Vec::with_capacity(set.len().min(MAX_FLUID_UPDATES));
        for &c in set.iter() {
            if cells.len() >= MAX_FLUID_UPDATES {
                break;
            }
            cells.push(c);
        }
        for c in &cells {
            set.remove(c);
        }
        self.fluid_updates_last += cells.len();
        // compute all new states first so the update order does not matter
        let mut writes: Vec<(u32, i32, Voxel)> = Vec::new();
        for &c in &cells {
            let (t, k) = self.cell_of(c);
            let cur = self.voxel(t, k);
            let new = self.fluid_target(t, k, cur, lava);
            if new != cur {
                writes.push((t, k, new));
            }
        }
        for (t, k, v) in writes {
            let old = self.get(t, k);
            let b = v.block();
            if b == STONE && is_lava(old) {
                self.stone_made += 1;
            }
            if !self.set_raw(t, k, v) {
                continue;
            }
            self.record_change(self.cell_index(t, k), v);
            let mut around = [(0u32, 0i32); 9];
            around[0] = (t, k);
            around[1] = (t, k + 1);
            around[2] = (t, k - 1);
            let mut alen = 3usize;
            for n in self.grid.neighbors(t) {
                around[alen] = (n, k);
                alen += 1;
            }
            for &(c, kk) in &around[..alen] {
                if !(0..self.spec().layers).contains(&kk) {
                    continue;
                }
                let i = self.cell_index(c, kk);
                let nb = self.get(c, kk);
                if is_water(b) || is_water(old) || is_water(nb) {
                    self.water_active.insert(i);
                }
                if is_lava(b) || is_lava(old) || is_lava(nb) {
                    self.lava_active.insert(i);
                }
            }
        }
    }

    pub(crate) fn touches_water(&self, t: u32, k: i32) -> bool {
        if is_water_like(self.get(t, k + 1)) || is_water_like(self.get(t, k - 1)) {
            return true;
        }
        self.grid.neighbors(t).iter().any(|&n| is_water_like(self.get(n, k)))
    }

    /// Siltmix in cell (t, k) or beside it that touches water sets into
    /// its setstone.
    pub(super) fn set_siltmix_near(&mut self, t: u32, k: i32) {
        let layers = self.spec().layers;
        let around = [(t, k), (t, k + 1), (t, k - 1)].into_iter().chain(self.grid.neighbors(t).into_iter().map(|n| (n, k)));
        for (u, j) in around {
            if !(0..layers).contains(&j) || !self.is_loaded(u) {
                continue;
            }
            if let Some(to) = self.get(u, j).def().hardens
                && self.touches_water(u, j)
                && self.set_raw(u, j, to)
            {
                self.record_change(self.cell_index(u, j), to.into());
            }
        }
    }

    /// Soak up connected water within `SPONGE_RADIUS` steps of a placed `SEA_SPONGE`,
    /// turning the sponge into `WET_SPONGE` if any water was absorbed.
    pub fn soak_sponge(&mut self, t: u32, k: i32) -> usize {
        const SPONGE_RADIUS: u8 = 4;
        const SPONGE_MAX: usize = 48;
        let layers = self.spec().layers;
        let mut q = std::collections::VecDeque::new();
        let mut seen = HashSet::new();
        let mut drained = Vec::new();
        seen.insert((t, k));
        q.push_back((t, k, 0u8));
        while let Some((ct, ck, dist)) = q.pop_front() {
            if dist >= SPONGE_RADIUS || drained.len() >= SPONGE_MAX {
                continue;
            }
            for (nt, nk) in [(ct, ck + 1), (ct, ck - 1)]
                .into_iter()
                .chain(self.grid.neighbors(ct).into_iter().map(|n| (n, ck)))
            {
                if !(0..layers).contains(&nk) || !self.is_loaded(nt) || !seen.insert((nt, nk)) {
                    continue;
                }
                if is_water(self.get(nt, nk)) {
                    drained.push((nt, nk));
                    if drained.len() >= SPONGE_MAX {
                        break;
                    }
                    q.push_back((nt, nk, dist + 1));
                }
            }
        }
        if drained.is_empty() {
            return 0;
        }
        for &(dt, dk) in &drained {
            if self.set_raw(dt, dk, AIR) {
                self.record_change(self.cell_index(dt, dk), AIR.into());
                self.wake_coral_around(dt, dk);
            }
        }
        if self.set_raw(t, k, WET_SPONGE) {
            self.record_change(self.cell_index(t, k), WET_SPONGE.into());
        }
        drained.len()
    }

    /// What a cell should hold after one flow step.
    fn fluid_target(&self, t: u32, k: i32, v: Voxel, lava: bool) -> Voxel {
        let cur = v.block();
        if lava {
            if is_lava(cur) && self.touches_water(t, k) {
                return STONE.into();
            }
            if (is_lava(cur) && is_source(v)) || !(cur == AIR || is_fluid(cur)) {
                return v;
            }
            let level = self.inflow(t, k, true);
            if level == 0 {
                return if is_lava(cur) { AIR.into() } else { v };
            }
            if is_water(cur) || self.touches_water(t, k) {
                return STONE.into();
            }
            lava_flow(level)
        } else {
            if is_lava(cur) {
                return if self.touches_water(t, k) { STONE.into() } else { v };
            }
            if is_source(v) || !(cur == AIR || is_water(cur)) {
                return v;
            }
            let level = self.inflow(t, k, false);
            if level == 0 { AIR.into() } else { water_flow(level) }
        }
    }

    /// Level that flows into a non-source cell from its neighbours.
    fn inflow(&self, t: u32, k: i32, lava: bool) -> u8 {
        let same = |b: Block| if lava { is_lava(b) } else { is_water(b) };
        let max_flow = if lava { 3 } else { 7 };
        if same(self.get(t, k + 1)) {
            return max_flow;
        }
        let mut best = 0u8;
        for n in self.grid.neighbors(t) {
            let v = self.voxel(n, k);
            if !same(v.block()) {
                continue;
            }
            // a fluid cell spreads sideways only when something holds it up
            let below = self.voxel(n, k - 1);
            if below.block() == AIR || (same(below.block()) && !is_source(below) && !is_source(v)) {
                continue;
            }
            let l = fluid_level(v);
            if l >= 2 {
                best = best.max(l - 1);
            }
        }
        best.min(max_flow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut World, steps: usize, lava: bool) {
        for _ in 0..steps {
            w.fluid_step(lava);
        }
    }

    #[test]
    fn water_flows_sideways_and_down() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = w.grid.locate(Vec3::Z);
        // a source on the flat floor spreads sideways
        w.set_edit(t, 51, WATER);
        run(&mut w, 12, false);
        let ring1 = w.grid.neighbors(t).to_vec();
        for &n in &ring1 {
            assert_eq!(fluid_level(w.voxel(n, 51)), 7, "first ring level");
            assert!(is_water(w.get(n, 51)));
        }
        let far = w.grid.ring(t, 7);
        let wet = far.iter().filter(|&&n| is_water(w.get(n, 51))).count();
        assert!(wet > 60, "water spread to {wet} tiles");
        assert!(!is_water(w.get(t, 52)), "water must not climb");
        // dig a hole next to the pool: water falls into it
        let n = ring1[0];
        let hole: Vec<u32> = w.grid.neighbors(n).to_vec();
        let side = *hole.iter().find(|&&x| x != t && !ring1.contains(&x)).unwrap();
        w.set_edit(side, 50, AIR);
        w.set_edit(side, 49, AIR);
        run(&mut w, 6, false);
        assert!(is_water(w.get(side, 49)), "water flowed down into the hole");
        // remove the source: flowing water drains away
        w.set_edit(t, 51, STONE);
        run(&mut w, 40, false);
        let left = far.iter().filter(|&&x| is_water(w.get(x, 51))).count();
        assert_eq!(left, 0, "water drained after source removed");
    }

    #[test]
    fn lava_flows_slower_and_meets_water_as_stone() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = w.grid.locate(Vec3::X);
        w.set_edit(t, 51, LAVA);
        run(&mut w, 10, true);
        // lava reaches only 3 rings
        let r4: Vec<u32> = w.grid.ring(t, 4).into_iter().filter(|x| !w.grid.ring(t, 3).contains(x)).collect();
        assert!(r4.iter().all(|&x| !is_lava(w.get(x, 51))));
        assert!(w.grid.neighbors(t).iter().all(|&x| is_lava(w.get(x, 51))));
        // pour water next to the lava front
        let ring3: Vec<u32> = w.grid.ring(t, 3).into_iter().filter(|x| !w.grid.ring(t, 2).contains(x)).collect();
        let front = ring3[0];
        assert!(is_lava(w.get(front, 51)));
        let outside = *w.grid.neighbors(front).iter().find(|x| r4.contains(x)).unwrap();
        w.set_edit(outside, 51, WATER);
        run(&mut w, 3, false);
        run(&mut w, 3, true);
        assert_eq!(w.get(front, 51), STONE, "lava touching water turned to stone");
        // the lava source touching water also becomes stone
        w.set_edit(t, 52, WATER);
        run(&mut w, 2, true);
        assert_eq!(w.get(t, 51), STONE);
    }

    #[test]
    fn sea_sponge_soaks_nearby_water_and_turns_wet() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = w.grid.locate(Vec3::Y);
        for u in w.grid.ring(t, 2) {
            w.set_raw(u, 51, WATER);
            w.set_raw(u, 52, WATER);
        }
        w.set_edit(t, 51, SEA_SPONGE);
        assert_eq!(w.get(t, 51), WET_SPONGE, "sponge should become wet after soaking");
        for n in w.grid.neighbors(t) {
            assert_eq!(w.get(n, 51), AIR, "adjacent water should be soaked up");
        }
        // Placing a sponge on dry land keeps it dry.
        let dry = w.grid.locate(-Vec3::Y);
        w.set_edit(dry, 51, SEA_SPONGE);
        assert_eq!(w.get(dry, 51), SEA_SPONGE, "sponge stays dry without water");
    }

    #[test]
    fn siltmix_sets_into_setstone_beside_water_and_nowhere_else() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = w.grid.locate(Vec3::new(0.3, -0.6, 0.7).normalize());
        // dry ground keeps it as it is
        w.set_edit(t, 51, ROSE_SILTMIX);
        run(&mut w, 20, false);
        assert_eq!(w.get(t, 51), ROSE_SILTMIX);
        // water placed beside it sets it
        let n = w.grid.neighbors(t)[0];
        w.set_edit(n, 51, WATER);
        assert_eq!(w.get(t, 51), ROSE_SETSTONE);
        // siltmix placed beside water sets at once
        let m = w.grid.neighbors(n)[2];
        assert!(m != t);
        w.set_edit(m, 52, SKY_SILTMIX);
        w.set_edit(m, 51, MINT_SILTMIX);
        assert_eq!(w.get(m, 51), MINT_SETSTONE);
        assert_eq!(w.get(m, 52), SKY_SILTMIX, "touching only setstone below it");
        // water that flows up to it sets it too, and leaves siltmix it does not reach
        let far = w.grid.locate(Vec3::new(-0.7, 0.2, 0.6).normalize());
        let edge = w.grid.ring(far, 2).into_iter().find(|u| !w.grid.ring(far, 1).contains(u)).unwrap();
        let out = w.grid.ring(far, 12).into_iter().find(|u| !w.grid.ring(far, 11).contains(u)).unwrap();
        w.set_edit(edge, 51, GOLD_SILTMIX);
        w.set_edit(out, 51, EMBER_SILTMIX);
        w.set_edit(far, 51, WATER);
        run(&mut w, 8, false);
        assert_eq!((w.get(edge, 51), w.get(out, 51)), (GOLD_SETSTONE, EMBER_SILTMIX));
    }
}
