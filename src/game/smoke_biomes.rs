//! Post-smoke biome, orbit-band and cave interior screenshots and per-biome
//! frame-time measurements, run after every existing smoke frame.

use super::*;
use crate::defs::biomes::{self, Biome};

impl Game {
    pub(super) fn biome_and_cave_gallery(&mut self, renderer: &mut Renderer) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.realm.shots.list.clear();
        self.message.1 = 0.0;
        self.orbit = false;
        self.player.flying = false;

        println!("--- biome shots ---");
        for biome in biomes::surface_biomes() {
            self.shoot_biome(renderer, biome);
        }
        self.shoot_orbit_bands(renderer);
        self.shoot_cave_with_ore_and_lamp(renderer);
    }

    fn shoot_biome(&mut self, renderer: &mut Renderer, biome: Biome) {
        let Some(tile) = self.find_scenic_biome_tile(biome) else {
            panic!("no scenic tile found for biome {}", biome.name());
        };
        let dir = self.realm.world.grid.center(tile);
        let y = self.realm.world.surface_height(tile) as f32 + 1.01;
        self.player = Player::new(&self.realm.world, dir, y);
        // Aim toward nearby flora or a dramatic crag so the biome's signature features fill the frame.
        if let Some(focus) = self.find_nearby_feature(tile, biome) {
            let target_dir = self.realm.world.grid.center(focus);
            let fh = self.realm.world.surface_height(focus) as f32;
            let target_y = if is_tree_crown(&self.realm.world, focus, fh as i32, biome) {
                fh - 1.5
            } else {
                fh + 1.5
            };
            self.look_at(target_dir * self.realm.world.spec().radius(target_y));
            self.player.pitch = self.player.pitch.clamp(-0.18, 0.10);
        } else {
            self.player.pitch = -0.10;
        }
        self.time = noon_at(dir) - DAY_LENGTH * 0.07;
        self.sky_tint = Vec3::from(biome.def().sky_tint);
        self.orbit = false;

        // Mesh chunks around this viewpoint using the game's normal detail policy
        // and unload distant sealed deep chunks from previous shots.
        self.sync_viewpoint_chunks(renderer, dir, y, false);

        let (uniforms, view_proj, cam) = self.frame_data(1280.0 / 720.0);
        let frame = Frame {
            uniforms,
            view_proj,
            cam,
            outline: &[],
            mobs: &[],
            crack: &[],
            particles: &[],
            hand: &[],
            hud: &[],
            coarse: &[],
            draw_chunks: true,
            shadow: self.shadow_view(1280.0 / 720.0),
        };
        // Warm up 2 frames, then time 10 offscreen frames to report per-biome cost.
        for _ in 0..2 {
            renderer.render(&frame);
        }
        let mut total_ms = 0.0f32;
        for _ in 0..10 {
            let t0 = Instant::now();
            renderer.render(&frame);
            total_ms += t0.elapsed().as_secs_f32() * 1000.0;
        }
        let avg_ms = total_ms / 10.0;
        let slug = biome.name().replace(' ', "_");
        let name = format!("smoke_biome_{slug}.png");
        renderer.screenshot(&frame, 1280, 720, &name).expect("biome screenshot");
        println!(
            "biome {}: avg {:.2} ms, {} calls, {} drawn quads ({name})",
            biome.name(),
            avg_ms,
            renderer.draw_calls,
            renderer.drawn_quads
        );
    }

    fn find_scenic_biome_tile(&self, biome: Biome) -> Option<u32> {
        // Prefer deep interior tiles (ring 4 all same biome) so neighboring biomes
        // or ocean edges do not crowd the shot; relax to ring 3 or 2 if needed.
        for interior_radius in [4usize, 3, 2] {
            if let Some(t) = self.find_scenic_biome_tile_with_radius(biome, interior_radius) {
                return Some(t);
            }
        }
        None
    }

    fn find_scenic_biome_tile_with_radius(&self, biome: Biome, interior_radius: usize) -> Option<u32> {
        let w = &self.realm.world;
        let min_h = if biome == biomes::MIRE_FEN {
            self.realm.world.spec().sea_level + 1
        } else {
            self.realm.world.spec().sea_level + 3
        };
        let mut best: Option<(i32, u32)> = None;
        for t in (0..self.realm.world.spec().tile_count() as u32).step_by(17) {
            if w.biome(t) != biome {
                continue;
            }
            let h = w.surface_height(t);
            if h < min_h || !is_open_clearing(w, t, h) {
                continue;
            }
            let ring_in = w.grid.ring(t, interior_radius);
            if !ring_in.iter().all(|&n| w.biome(n) == biome) {
                continue;
            }
            if !w.grid.ring(t, 2).iter().all(|&n| (w.surface_height(n) - h).abs() <= 3) {
                continue;
            }
            // Score nearby trees, ground plants, and (for highlands) dramatic elevation relief.
            let mut score = 0i32;
            let mut trees = 0i32;
            let mut plants = 0i32;
            let mut water = 0i32;
            let mut max_rel_h = 0i32;
            for n in w.grid.ring(t, 9) {
                if w.biome(n) == biome {
                    score += 1;
                } else {
                    score -= 4;
                }
                let nh = w.surface_height(n);
                max_rel_h = max_rel_h.max(nh - h);
                if nh <= self.realm.world.spec().sea_level {
                    water += 1;
                }
                let above = w.get(n, nh + 1);
                if above.is_plant() {
                    plants += 1;
                } else if is_tree_crown(w, n, nh, biome) {
                    trees += 1;
                }
            }
            score += trees.min(10) * 6 + plants.min(12) * 3;
            if biome == biomes::MIRE_FEN {
                score += water.min(8) * 3;
                if trees < 2 {
                    score -= 40;
                }
            } else {
                score -= water * 3;
            }
            if biome == biomes::HIGHLANDS {
                score += max_rel_h.min(14) * 5;
            }
            if (biome == biomes::MIRE_FEN || biome == biomes::PRISM_REACH)
                && self.find_nearby_feature(t, biome).is_none()
            {
                continue;
            }
            if best.is_none_or(|(bs, _)| score > bs) {
                best = Some((score, t));
            }
        }
        best.map(|(_, t)| t)
    }

    fn find_nearby_feature(&self, origin: u32, biome: Biome) -> Option<u32> {
        let w = &self.realm.world;
        let h = w.surface_height(origin);
        if biome == biomes::HIGHLANDS {
            let inner = w.grid.ring(origin, 5);
            return w
                .grid
                .ring(origin, 12)
                .into_iter()
                .filter(|&n| !inner.contains(&n) && w.biome(n) == biome && w.surface_height(n) >= h + 4)
                .max_by_key(|&n| w.surface_height(n));
        }
        let want_tree = !biome.def().trees.is_empty();
        let inner = w.grid.ring(origin, 4);
        let mut fallback = None;
        for n in w.grid.ring(origin, 9) {
            if n == origin || w.biome(n) != biome {
                continue;
            }
            let nh = w.surface_height(n);
            let above = w.get(n, nh + 1);
            let matches = (want_tree && is_tree_crown(w, n, nh, biome)) || (!want_tree && above.is_plant());
            if matches {
                if !inner.contains(&n) {
                    return Some(n);
                }
                if fallback.is_none() && !w.grid.ring(origin, 2).contains(&n) {
                    fallback = Some(n);
                }
            }
        }
        fallback
    }

    fn shoot_orbit_bands(&mut self, renderer: &mut Renderer) {
        // View from above the equator with north pole at the top so climate bands show clearly.
        let dir = Vec3::new(0.85, 0.08, 0.52).normalize();
        let tile = self.realm.world.grid.locate(dir);
        let y = self.realm.world.surface_height(tile) as f32 + 2.0;
        self.player = Player::new(&self.realm.world, dir, y);
        self.player.heading = Vec3::Y;
        self.player.fix_heading();
        self.orbit = true;
        self.time = noon_at(dir) - DAY_LENGTH * 0.03;
        self.sky_tint = Vec3::ONE;
        let (uniforms, view_proj, cam) = self.frame_data(1280.0 / 720.0);
        let frame = Frame {
            uniforms,
            view_proj,
            cam,
            outline: &[],
            mobs: &[],
            crack: &[],
            particles: &[],
            hand: &[],
            hud: &[],
            coarse: &[],
            draw_chunks: true,
            shadow: render::ShadowView::default(),
        };
        let name = "smoke_orbit_bands.png";
        renderer.screenshot(&frame, 1280, 720, name).expect("orbit bands screenshot");
        println!("screenshot saved: {name}");
        self.orbit = false;
    }

    fn shoot_cave_with_ore_and_lamp(&mut self, renderer: &mut Renderer) {
        let w = &self.realm.world;
        let mut found: Option<(u32, i32, u32, i32)> = None;
        'outer: for t in (0..self.realm.world.spec().tile_count() as u32).step_by(7) {
            let h = w.height(t) as i32;
            if h < self.realm.world.spec().sea_level + 4 {
                continue;
            }
            for k in 14..=(h - 14).min(68) {
                if w.get(t, k) != AIR || w.get(t, k + 1) != AIR || !w.get(t, k - 1).is_solid() {
                    continue;
                }
                // Check for a visible ore block 2..=5 blocks away along an open tunnel.
                for n in w.grid.ring(t, 4) {
                    if n == t || w.grid.neighbors(t).contains(&n) {
                        continue;
                    }
                    for ok in (k - 1)..=(k + 2) {
                        let b = w.get(n, ok);
                        if matches!(b, world::ORE | world::IRON_ORE | world::COPPER_ORE | world::COAL_ORE | world::ASTRAL_ORE)
                            && w.grid.neighbors(n).iter().any(|&nb| w.get(nb, ok) == AIR)
                        {
                            // Verify clear sightline from camera eye to ore block.
                            let eye = w.grid.center(t) * self.realm.world.spec().radius(k as f32 + player::EYE);
                            let aim = w.grid.center(n) * self.realm.world.spec().radius(ok as f32 + 0.5);
                            let dir = (aim - eye).normalize();
                            let dist = eye.distance(aim);
                            if (2.2..=5.5).contains(&dist)
                                && actions::raycast(w, eye, dir, dist + 0.6, t).is_some_and(|((ht, hk), _)| ht == n && hk == ok)
                            {
                                found = Some((t, k, n, ok));
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
        let (t, k, ore_t, ore_k) = found.expect("underground cave with visible ore vein");
        let dir = self.realm.world.grid.center(t);
        self.player = Player::new(&self.realm.world, dir, k as f32 + 0.01);
        let ore_pos = self.realm.world.grid.center(ore_t) * self.realm.world.spec().radius(ore_k as f32 + 0.5);
        self.look_at(ore_pos);

        // Place a lamp beside the ore vein so the cave walls and ore gleam warmly.
        let lamp_spot = self
            .realm.world
            .grid
            .neighbors(ore_t)
            .iter()
            .copied()
            .find(|&nb| self.realm.world.get(nb, k) == AIR && nb != t)
            .unwrap_or_else(|| self.realm.world.grid.neighbors(t)[0]);
        let old_vox = self.realm.world.voxel(lamp_spot, k);
        self.realm.world.set_edit(lamp_spot, k, world::LAMP);
        self.sync_viewpoint_chunks(renderer, dir, k as f32, true);

        self.time = noon_at(dir);
        self.sky_tint = Vec3::ONE;
        let (uniforms, view_proj, cam) = self.frame_data(1280.0 / 720.0);
        let frame = Frame {
            uniforms,
            view_proj,
            cam,
            outline: &[],
            mobs: &[],
            crack: &[],
            particles: &[],
            hand: &[],
            hud: &[],
            coarse: &[],
            draw_chunks: true,
            shadow: self.shadow_view(1280.0 / 720.0),
        };
        let name = "smoke_cave_ore.png";
        renderer.screenshot(&frame, 1280, 720, name).expect("cave ore screenshot");
        println!(
            "cave interior shot: tile {t} layer {k} viewing {} at ({ore_t}, {ore_k}) with lamp at ({lamp_spot}, {k}) ({name})",
            self.realm.world.get(ore_t, ore_k).name()
        );
        self.realm.world.set_edit(lamp_spot, k, old_vox);
    }

    pub(super) fn sync_viewpoint_chunks(&mut self, renderer: &mut Renderer, dir: Vec3, y: f32, force_full: bool) {
        self.realm.world.settle_light();
        let far_cos = (76.0f32 / self.realm.world.spec().r_sea).cos();
        let near_cos = (52.0f32 / self.realm.world.spec().r_sea).cos();
        let top_cy = self.realm.world.chunks_y() as i32 - 1;
        let center_cy = (y.floor() as i32 / mesh::CL).clamp(0, top_cy);
        let mut jobs = Vec::new();
        for gi in 0..self.realm.world.grid.group_count() {
            let dot = self.realm.world.grid.group_dir(gi as u32).dot(dir);
            if dot < far_cos {
                for cy in 0..self.realm.world.chunks_y() as u8 {
                    let key = ChunkKey { group: gi as u32, cy };
                    if self.chunk_mode[key.id()] == 2 {
                        if mesh::chunk_is_sealed_deep(&self.realm.world,key) {
                            renderer.unload_chunk(key);
                            self.chunk_mode[key.id()]=0;
                        } else {
                            jobs.push((key,MeshMode::Surface));
                        }
                    }
                }
                continue;
            }
            if dot < near_cos {
                continue;
            }
            let (lo, hi) = if force_full {
                ((center_cy - 2).max(0), (center_cy + 2).min(top_cy))
            } else {
                (0, top_cy)
            };
            for cy in lo..=hi {
                let key = ChunkKey { group: gi as u32, cy: cy as u8 };
                let mode = if force_full {
                    Some(MeshMode::Full)
                } else {
                    Self::desired_mesh_mode(&self.realm.world, dir, y, key)
                };
                if let Some(m) = mode {
                    let target_code = if m == MeshMode::Full { 2 } else { 1 };
                    if self.chunk_mode[key.id()] != target_code || force_full {
                        jobs.push((key, m));
                    }
                }
            }
        }
        // A gallery teleport can replace hundreds of meshes at once. Limit
        // how many CPU copies and queued Metal staging buffers coexist.
        for batch in jobs.chunks(48) {
            let meshes = mesh::mesh_many_modes(&self.realm.world, batch, THREADS);
            for ((key, m), &(_, mode)) in meshes.into_iter().zip(batch.iter()) {
                renderer.upload_chunk(key, m);
                self.chunk_mode[key.id()] = if mode == MeshMode::Full { 2 } else { 1 };
            }
            renderer.finish_transfers();
        }
    }
}

fn is_open_clearing(w: &World, tile: u32, h: i32) -> bool {
    if !((h + 1)..w.spec().layers).all(|k| w.get(tile, k) == AIR) {
        return false;
    }
    w.grid.ring(tile, 2).into_iter().all(|n| {
        ((h + 1)..=(h + 4).min(w.spec().layers - 1)).all(|k| !w.get(n, k).is_solid())
    })
}

fn is_tree_crown(w: &World, tile: u32, h: i32, biome: Biome) -> bool {
    let top = w.get(tile, h);
    biome.def().trees.iter().any(|tr| top == tr.leaves)
}
