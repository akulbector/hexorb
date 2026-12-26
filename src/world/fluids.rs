use super::*;

/// The table row for a block id: flowing fluid ids use their source's row.
pub fn canonical(b: Block) -> Block {
    if (WATER_FLOW_MIN..=WATER_FLOW_MAX).contains(&b) {
        WATER
    } else if (LAVA_FLOW_MIN..=LAVA_FLOW_MAX).contains(&b) {
        LAVA
    } else {
        b
    }
}
pub fn is_water(b: Block) -> bool {
    b.def().fluid == Some(Fluid::Water)
}
pub fn is_lava(b: Block) -> bool {
    b.def().fluid == Some(Fluid::Lava)
}
pub fn is_fluid(b: Block) -> bool {
    b.def().fluid.is_some()
}
pub fn is_source(b: Block) -> bool {
    b == WATER || b == LAVA
}
pub fn fluid_level(b: Block) -> u8 {
    match b {
        WATER => WATER_SOURCE_LEVEL,
        LAVA => LAVA_SOURCE_LEVEL,
        _ if is_water(b) => b.0 - 15,
        _ if is_lava(b) => b.0 - 23,
        _ => 0,
    }
}
pub fn water_flow(level: u8) -> Block {
    Block(15 + level.clamp(1, 7))
}
pub fn lava_flow(level: u8) -> Block {
    Block(23 + level.clamp(1, 3))
}
/// Height of a fluid surface within its cell, 0..1: 1 when the same fluid
/// is above, 0.88 for a source, otherwise in proportion to the flow level.
/// The water and lava meshes are drawn at this height.
pub fn fluid_surface(world: &World, t: u32, k: i32, b: Block) -> f32 {
    let above = world.get(t, k + 1);
    if (is_water(b) && is_water(above)) || (is_lava(b) && is_lava(above)) {
        return 1.0;
    }
    if is_source(b) {
        return 0.88;
    }
    let max = if is_water(b) { 8.0 } else { 4.0 };
    (fluid_level(b) as f32 / max * 0.88).max(0.12)
}

/// Fluid at layer coordinate `y` in column `t`, if `y` is below that
/// fluid's drawn surface: (is lava, layer coordinate of the surface).
pub fn fluid_at(world: &World, t: u32, y: f32) -> Option<(bool, f32)> {
    let k = y.floor() as i32;
    let b = world.get(t, k);
    if !is_fluid(b) {
        return None;
    }
    let lava = is_lava(b);
    let same = |b: Block| if lava { is_lava(b) } else { is_water(b) };
    // walk up to the top of this body of fluid
    let mut top = k;
    while top < k + 8 && same(world.get(t, top + 1)) {
        top += 1;
    }
    let surface = top as f32 + fluid_surface(world, t, top, world.get(t, top));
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
        for &n in self.grid.neighbors(t) {
            cells[len] = (n, k);
            len += 1;
        }
        for &(c, kk) in &cells[..len] {
            if (0..LAYERS).contains(&kk) {
                let i = cell_index(c, kk) as u32;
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
        let mut cells: Vec<u32> = Vec::with_capacity(set.len().min(MAX_FLUID_UPDATES));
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
        let mut writes: Vec<(u32, i32, Block)> = Vec::new();
        for &c in &cells {
            let t = c / LAYERS as u32;
            let k = (c % LAYERS as u32) as i32;
            let cur = self.get(t, k);
            let new = self.fluid_target(t, k, cur, lava);
            if new != cur {
                writes.push((t, k, new));
            }
        }
        for (t, k, b) in writes {
            let old = self.get(t, k);
            if b == STONE && is_lava(old) {
                self.stone_made += 1;
            }
            self.set_raw(t, k, b);
            let ci = cell_index(t, k) as u32;
            self.edits.insert(ci, b);
            if let Some(d) = &mut self.net_dirty {
                d.push(ci);
            }
            self.note_edit_visibility(t, k, b);
            self.changed.push((t, k));
            let mut around = [(0u32, 0i32); 9];
            around[0] = (t, k);
            around[1] = (t, k + 1);
            around[2] = (t, k - 1);
            let mut alen = 3usize;
            for &n in self.grid.neighbors(t) {
                around[alen] = (n, k);
                alen += 1;
            }
            for &(c, kk) in &around[..alen] {
                if !(0..LAYERS).contains(&kk) {
                    continue;
                }
                let i = cell_index(c, kk) as u32;
                let nb = self.blocks[i as usize];
                if is_water(b) || is_water(old) || is_water(nb) {
                    self.water_active.insert(i);
                }
                if is_lava(b) || is_lava(old) || is_lava(nb) {
                    self.lava_active.insert(i);
                }
            }
        }
    }

    fn touches_water(&self, t: u32, k: i32) -> bool {
        if is_water(self.get(t, k + 1)) || is_water(self.get(t, k - 1)) {
            return true;
        }
        self.grid.neighbors(t).iter().any(|&n| is_water(self.get(n, k)))
    }

    /// The block a cell should hold after one flow step.
    fn fluid_target(&self, t: u32, k: i32, cur: Block, lava: bool) -> Block {
        if lava {
            if is_lava(cur) && self.touches_water(t, k) {
                return STONE;
            }
            if cur == LAVA || !(cur == AIR || is_lava(cur) || is_water(cur)) {
                return cur;
            }
            let level = self.inflow(t, k, true);
            if level == 0 {
                return if is_lava(cur) { AIR } else { cur };
            }
            if is_water(cur) || self.touches_water(t, k) {
                return STONE;
            }
            lava_flow(level)
        } else {
            if is_lava(cur) {
                return if self.touches_water(t, k) { STONE } else { cur };
            }
            if cur == WATER || !(cur == AIR || is_water(cur)) {
                return cur;
            }
            let level = self.inflow(t, k, false);
            if level == 0 { AIR } else { water_flow(level) }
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
        for &n in self.grid.neighbors(t) {
            let b = self.get(n, k);
            if !same(b) {
                continue;
            }
            // a fluid cell spreads sideways only when something holds it up
            let below = self.get(n, k - 1);
            if below == AIR || (same(below) && !is_source(below) && !is_source(b)) {
                continue;
            }
            let l = fluid_level(b);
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
        let mut w = World::flat(Grid::new(), 50);
        let t = w.grid.locate(Vec3::Z);
        // a source on the flat floor spreads sideways
        w.set_edit(t, 51, WATER);
        run(&mut w, 12, false);
        let ring1 = w.grid.neighbors(t).to_vec();
        for &n in &ring1 {
            assert_eq!(fluid_level(w.get(n, 51)), 7, "first ring level");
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
        let mut w = World::flat(Grid::new(), 50);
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
}
