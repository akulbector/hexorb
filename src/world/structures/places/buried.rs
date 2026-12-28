use super::*;

impl PlaceBuilder<'_> {
    /// Timber-propped branching tunnels in the cave layers with plank walkways,
    /// exposed ore veins in the walls, loot crates, and a hostile mine zone.
    pub(super) fn build_mine(&mut self) {
        let k = self.ps.site.floor;
        let centre = self.tile((0, 0));
        if Grid::region_of(centre) == self.region {
            self.out.mine_zones.push((centre, k + 1, 14));
        }
        // Central timber-framed hub chamber (`disk(1)`, 3 blocks high).
        for p in disk(1) {
            self.put(p, k, PLANKS);
            for dy in 1..=3 {
                self.put(p, k + dy, AIR);
            }
            self.put(p, k + 4, STONE);
        }
        for arm in [3u8, 5] {
            let p = rotate((1, 0), arm);
            self.put(p, k + 1, LOG);
            self.put(p, k + 2, LOG);
            self.put(p, k + 3, PLANKS);
        }
        // Dim torch on a central floor post leaves the side branches dark for creatures.
        self.put((0, 0), k + 1, FENCE);
        self.put((0, 0), k + 2, PITCH_TORCH);
        let nook = rotate((1, 0), 1);
        self.put_crate(nook, k + 1);
        self.put(nook, k + 3, PLANKS);

        // Three branching timber-propped drifts along arms 0, 2, 4.
        let seed_mix = splitmix(self.ctx.seed ^ centre as u64);
        for (bi, &arm) in [0u8, 2, 4].iter().enumerate() {
            for d in 1..=4 {
                let mid = rotate((d, 0), arm);
                self.put(mid, k, PLANKS);
                self.put(mid, k + 1, AIR);
                self.put(mid, k + 2, AIR);
                self.put(mid, k + 3, if d % 2 == 0 { PLANKS } else { AIR });
                self.put(mid, k + 4, STONE);
                if self.ctx.gen_version >= 12 && (1..=3).contains(&d) {
                    // Lay real hex rails along the mine drift floor in v12+ worlds.
                    let t_mid = self.tile(mid);
                    if Grid::region_of(t_mid) == self.region {
                        let t_prev = self.tile(rotate((d - 1, 0), arm));
                        let t_next = self.tile(rotate((d + 1, 0), arm));
                        let nb = crate::planet::tile_geometry(&self.ctx.lat, t_mid).nbr;
                        let ea = nb.iter().position(|&n| n == t_prev).unwrap_or(0) as u8;
                        let eb = nb.iter().position(|&n| n == t_next).unwrap_or(3) as u8;
                        let shape = crate::world::rail::flat_shape(ea, eb);
                        if let Some(col) = self.column(mid) {
                            col[(k + 1) as usize] = Voxel::new(TRACK_RAIL, shape);
                        }
                    }
                }
                for side in [-1, 1] {
                    let wall = rotate((d, side), arm);
                    // The first inner wall belongs to the hub, including its loot nook.
                    if self.ctx.gen_version >= 9 && hex_dist(wall) == 1 { continue; }
                    self.put(wall, k, STONE);
                    if d % 2 == 0 {
                        // Timber prop post and cross-brace.
                        self.put(wall, k + 1, LOG);
                        self.put(wall, k + 2, LOG);
                        self.put(wall, k + 3, PLANKS);
                    } else {
                        // Exposed stone wall with depth-appropriate ore veins.
                        let oh = splitmix(seed_mix ^ ((bi as u64) << 8) ^ (d as u64 * 17) ^ (side as u64));
                        let gv = self.ctx.gen_version;
                        let b1 = if oh.is_multiple_of(3) { ore_for_layer(k + 1, oh >> 4, gv) } else { STONE };
                        let b2 = if (oh >> 6).is_multiple_of(4) { ore_for_layer(k + 2, oh >> 10, gv) } else { STONE };
                        self.put(wall, k + 1, b1);
                        self.put(wall, k + 2, b2);
                        self.put(wall, k + 3, STONE);
                    }
                }
            }
            // Dead-end ore face at d = 5 and crate in the end alcove of arms 2 & 4.
            let face = rotate((5, 0), arm);
            let gv = self.ctx.gen_version;
            let ore_1 = ore_for_layer(k + 1, seed_mix.wrapping_add(bi as u64), gv);
            let ore_2 = ore_for_layer(k + 2, seed_mix.wrapping_add(bi as u64 + 3), gv);
            self.put(face, k, STONE);
            self.put(face, k + 1, ore_1);
            self.put(face, k + 2, ore_2);
            self.put(face, k + 3, STONE);
            if bi > 0 {
                self.put_crate(rotate((4, 0), arm), k + 1);
            } else {
                // Plank walkway slab leading down arm 0 entrance.
                self.put(rotate((3, 0), arm), k, PLANK_SLAB);
            }
        }
    }

    /// Buried stone-and-brick vaulted chamber with a creature nest in the centre and two loot crates.
    pub(super) fn build_vault(&mut self) {
        let k = self.ps.site.floor;
        if self.ctx.gen_version >= 15 && (19..=26).contains(&k) {
            for p in disk(4) {
                let d = hex_dist(p);
                let pillar = d == 3 && (p.0 == 0 || p.1 == 0 || p.0 + p.1 == 0);
                self.put(p, k, if d == 2 { BRICK } else { HUSH_FELT });
                for dy in 1..=5 {
                    let wall = d == 4 && p.1 != 0 && (p.0 + 2*p.1 + dy).rem_euclid(5) != 0;
                    let stone = wall || pillar || (dy == 5 && d > 1);
                    self.put(p, k+dy, if stone { BASALT } else { AIR });
                }
            }
            self.put_crate((2,-1), k+1);
            self.put_crate((-2,1), k+1);
            self.put_crate((0,0), k+1);
            return;
        }
        // Solid outer shell (`d == 4`) so caves cannot break in or leak sky light.
        for p in disk(4) {
            let d = hex_dist(p);
            if d == 4 {
                for dy in 0..=5 {
                    self.put(p, k + dy, STONE);
                }
            } else if d == 3 {
                let corner = p.0 == 0 || p.1 == 0 || p.0 + p.1 == 0;
                self.put(p, k, BASALT);
                self.put(p, k + 1, if corner { BASALT } else { BRICK });
                self.put(p, k + 2, if corner { BASALT } else if (p.0 + p.1).rem_euclid(2) == 0 { STONE } else { BRICK });
                self.put(p, k + 3, BRICK);
                self.put(p, k + 4, STONE);
                self.put(p, k + 5, STONE);
            } else {
                self.put(p, k, if d == 1 { BRICK } else { BASALT });
                for dy in 1..=3 {
                    self.put(p, k + dy, AIR);
                }
                self.put(p, k + 4, if d == 2 { STONE } else { AIR });
                self.put(p, k + 5, STONE);
            }
        }
        // Central creature nest on the basalt floor.
        let centre = self.tile((0, 0));
        self.put((0, 0), k + 1, NEST);
        if Grid::region_of(centre) == self.region {
            self.out.nests.push((centre, k + 1));
        }
        // Two loot crates flanking the far walls of the chamber.
        self.put_crate(rotate((2, 0), 1), k + 1);
        self.put_crate(rotate((2, 0), 5), k + 1);
    }

    /// The short plank hull of generator version 7, kept so those worlds
    /// generate unchanged.
    pub(super) fn build_wreck_v7(&mut self) {
        let k = self.ps.site.floor;
        let sea = self.ctx.spec.sea_level;
        let under = k < sea;
        let bed = if under { SAND } else { SANDSTONE };
        let hull: &[Hex] = &[
            (-3, 0), (-2, 0), (-1, 0), (0, 0), (1, 0), (2, 0), (3, 0),
            (-2, 1), (-1, 1), (0, 1), (1, 1), (2, 1),
            (-2, -1), (-1, -1), (0, -1), (1, -1), (2, -1),
        ];
        for &p in hull {
            self.put(p, k - 2, bed);
            self.put(p, k - 1, bed);
            self.put(p, k, PLANKS);
            for dy in 1..=7 {
                self.clear_fill(p, k + dy);
            }
        }
        // Heavy keel spine and curved bow prow (plank hull with fence spars, no tree logs).
        for q in -3..=3 {
            self.put((q, 0), k - 1, PLANKS);
        }
        self.put((3, 0), k + 1, PLANKS);
        self.put((3, 0), k + 2, PLANK_SLAB);
        self.put((3, 0), k + 3, FENCE);
        // Intact port gunwale with timber posts and plank railing.
        for &p in &[(-2, 1), (-1, 1), (0, 1), (1, 1), (2, 1)] {
            self.put(p, k + 1, PLANKS);
        }
        self.put((-2, 1), k + 2, PLANKS);
        self.put((-1, 1), k + 2, PLANK_SLAB);
        self.put((0, 1), k + 2, FENCE);
        self.put((1, 1), k + 2, PLANK_SLAB);
        self.put((2, 1), k + 2, PLANKS);
        // Starboard side has a jagged breach midships at (0, -1) exposing the deck.
        self.put((-2, -1), k + 1, PLANKS);
        self.put((-2, -1), k + 2, PLANKS);
        self.put((-1, -1), k + 1, PLANKS);
        self.put((-1, -1), k + 2, PLANK_SLAB);
        self.put((1, -1), k + 1, PLANK_SLAB);
        self.put((2, -1), k + 1, PLANKS);
        self.put((2, -1), k + 2, PLANK_SLAB);
        // Broken stern cabin roof arch and sternpost lantern.
        self.put((-3, 0), k + 1, PLANKS);
        self.put((-3, 0), k + 2, PLANKS);
        self.put((-3, 0), k + 3, PLANKS);
        self.put((-3, 0), k + 4, if under { FENCE } else { LANTERN });
        self.put((-2, 0), k + 3, PLANKS);
        self.put((-2, 1), k + 3, PLANK_SLAB);
        self.put((-2, -1), k + 3, PLANK_SLAB);
        // Snapped mainmast spar with cross-yard, hanging rope rigging and weathered pennant.
        let mast_h = if under { 5 } else { 6 };
        self.put((0, 0), k + 1, PLANKS);
        for dy in 2..=mast_h {
            self.put((0, 0), k + dy, FENCE);
        }
        self.put((0, 1), k + mast_h - 1, FENCE);
        self.put((0, -1), k + mast_h - 1, FENCE);
        self.put((0, 1), k + mast_h - 2, ROPE);
        self.put((0, 1), k + mast_h - 3, ROPE);
        self.put((0, 0), k + mast_h + 1, MARKER);
        // One crate in the stern hold, and a second on the fore-deck on half of wrecks.
        self.put_crate((-1, 0), k + 1);
        let h = splitmix(self.ctx.seed ^ self.tile((0, 0)) as u64);
        if h.is_multiple_of(2) {
            self.put_crate((1, 0), k + 1);
        }
    }
}
