use super::*;

impl Game {
    fn collect_changes(&mut self) {
        let changed = std::mem::take(&mut self.realm.world.changed);
        for (t, k) in changed {
            let mut tiles = [0u32; 7];
            tiles[0] = t;
            let nbs = self.realm.world.grid.neighbors(t);
            tiles[1..1 + nbs.len()].copy_from_slice(&nbs);
            for &tt in &tiles[..1 + nbs.len()] {
                for dk in -1..=1 {
                    if let Some(key) = ChunkKey::of_cell(&self.realm.world, tt, k + dk) {
                        self.remesh.insert(key);
                    }
                }
            }
        }
        for (group, cy) in self.realm.world.take_light_changes() {
            let key = ChunkKey { group, cy };
            if self.chunk_mode.get(key.id()).is_some_and(|&m| m != 0) && !self.remesh.contains(&key) {
                self.remesh_light.insert(key);
            }
        }
    }

    /// Up to `limit` chunks whose light changed, nearest first.
    fn light_jobs(&mut self, jobs: &mut Vec<(ChunkKey, MeshMode)>, limit: usize) {
        if self.remesh_light.is_empty() || limit == 0 {
            return;
        }
        let (pdir, py) = (self.player.up(), self.player.body.y);
        let grid = &self.realm.world.grid;
        let mut keys: Vec<ChunkKey> = self.remesh_light.iter().copied().collect();
        if keys.len() > limit {
            keys.sort_by(|a, b| grid.group_dir(b.group).dot(pdir).total_cmp(&grid.group_dir(a.group).dot(pdir)));
            keys.truncate(limit);
        }
        for key in keys {
            self.remesh_light.remove(&key);
            if jobs.iter().any(|j| j.0 == key) {
                continue;
            }
            if let Some(mode) = Self::desired_mesh_mode(&self.realm.world, pdir, py, key) {
                jobs.push((key, mode));
            }
        }
    }

    pub(super) fn desired_mesh_mode(world: &World, player_dir: Vec3, player_y: f32, key: ChunkKey) -> Option<MeshMode> {
        let gi = key.group as usize;
        world.region(gi / planet::GROUPS_PER_REGION)?;
        if world.group_edited(gi as u32) {
            return Some(MeshMode::Full);
        }
        let streaming = !world.spec().fits_whole();
        let near_r = if streaming { 40.0f32 } else { 52.0f32 };
        let near_v = if streaming { 20.0f32 } else { 28.0f32 };
        let near_cos = (near_r / world.spec().r_sea).cos();
        let near_horiz = world.grid.group_dir(gi as u32).dot(player_dir) >= near_cos;
        let cy_bot = key.cy as i32 * mesh::CL;
        let cy_top = cy_bot + mesh::CL;
        let near_vert = cy_top as f32 >= player_y - near_v && cy_bot as f32 <= player_y + near_v;
        let high_above = streaming && {
            let pt = world.grid.locate(player_dir);
            world.is_loaded(pt) && player_y > world.surface_height(pt) as f32 + 10.0
        };
        if near_horiz && near_vert && !high_above {
            Some(MeshMode::Full)
        } else if mesh::chunk_is_sealed_deep(world, key) {
            None
        } else {
            Some(MeshMode::Surface)
        }
    }

    fn update_chunk_detail(&mut self, renderer: &mut Renderer) {
        let pdir = self.player.up();
        let py = self.player.body.y;
        let moved_horiz = pdir.dot(self.last_detail_dir) < (8.0f32 / self.realm.world.spec().r_sea).cos();
        let moved_vert = (py - self.last_detail_y).abs() >= 6.0;
        if !moved_horiz && !moved_vert {
            return;
        }
        self.last_detail_dir = pdir;
        self.last_detail_y = py;
        let streaming = !self.realm.world.spec().fits_whole();
        let near_r = if streaming { 40.0f32 } else { 52.0f32 };
        let far_r = if streaming { 64.0f32 } else { 76.0f32 };
        let near_v = if streaming { 20.0f32 } else { 28.0f32 };
        let near_cos = (near_r / self.realm.world.spec().r_sea).cos();
        let far_cos = (far_r / self.realm.world.spec().r_sea).cos();
        let high_above = streaming && {
            let pt = self.player.body.tile;
            self.realm.world.is_loaded(pt) && py > self.realm.world.surface_height(pt) as f32 + 10.0
        };
        let chunks_y = self.realm.world.chunks_y() as u8;
        for r in self.realm.world.loaded_regions() {
            for q in 0..planet::GROUPS_PER_REGION {
                let gi = r * planet::GROUPS_PER_REGION + q;
                let d = self.realm.world.grid.group_dir(gi as u32).dot(pdir);
                let edited = self.realm.world.group_edited(gi as u32);
                if d >= near_cos && !high_above {
                    for cy in 0..chunks_y {
                        let cy_bot = cy as i32 * mesh::CL;
                        let cy_top = cy_bot + mesh::CL;
                        if cy_top as f32 >= py - near_v && cy_bot as f32 <= py + near_v {
                            let key = ChunkKey { group: gi as u32, cy };
                            if self.chunk_mode[key.id()] != 2 {
                                self.remesh_lazy.insert(key);
                            }
                        }
                    }
                } else if d < far_cos && !edited {
                    for cy in 0..chunks_y {
                        let key = ChunkKey { group: gi as u32, cy };
                        let id = key.id();
                        if self.chunk_mode[id] == 2 && mesh::chunk_is_sealed_deep(&self.realm.world, key) {
                            renderer.unload_chunk(key);
                            self.chunk_mode[id] = 0;
                        }
                    }
                }
            }
        }
    }

    /// Total threads for `mesh_many_modes`: the calling thread plus remaining worker slots
    /// (`THREADS - background_workers`), keeping total worker threads strictly <= `THREADS`.
    fn mesh_threads(&self) -> usize {
        let bg = if self.realm.stream.is_some() { world::stream::WORKERS } else { 0 } + usize::from(self.realm.coarse.is_some());
        1 + THREADS.saturating_sub(bg)
    }

    fn note_region_chunk_done(&mut self, key: ChunkKey) {
        let r = key.group as usize / planet::GROUPS_PER_REGION;
        if let Some(left) = self.region_pending.get_mut(&r) {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.region_pending.remove(&r);
                if self.realm.world.region(r).is_some() {
                    self.region_meshed[r] = true;
                    self.loaded_dirty = true;
                }
            }
        }
    }

    /// Mesh jobs for chunks of newly loaded regions, nearest to the player first, at most `limit`.
    fn new_region_jobs(&mut self, renderer: &mut Renderer, limit: usize) -> Vec<(ChunkKey, MeshMode)> {
        let (pdir, py) = (self.player.up(), self.player.body.y);
        // Drop queued chunks whose regions have already unloaded.
        self.remesh_new.retain(|k| self.realm.world.region(k.group as usize / planet::GROUPS_PER_REGION).is_some());
        let moved = pdir.dot(self.remesh_new_dir) < (16.0f32 / self.realm.world.spec().r_sea).cos();
        if self.remesh_new.len() > limit * 2 && (self.remesh_new_dirty || moved) {
            // Sort in place nearest-first only when new chunks arrive or the player moves,
            // avoiding per-frame allocations and full re-sorts of large arrival queues.
            let grid = &self.realm.world.grid;
            let slice = self.remesh_new.make_contiguous();
            slice.sort_unstable_by(|a, b| grid.group_dir(b.group).dot(pdir).total_cmp(&grid.group_dir(a.group).dot(pdir)));
            let mut w = 0usize;
            for r in 0..slice.len() {
                if w == 0 || slice[r] != slice[w - 1] {
                    slice[w] = slice[r];
                    w += 1;
                }
            }
            self.remesh_new.truncate(w);
            self.remesh_new_dirty = false;
            self.remesh_new_dir = pdir;
        }
        let mut jobs = Vec::new();
        while jobs.len() < limit {
            let Some(key) = self.remesh_new.pop_front() else { break };
            match Self::desired_mesh_mode(&self.realm.world, pdir, py, key) {
                Some(mode) => jobs.push((key, mode)),
                None => {
                    renderer.unload_chunk(key);
                    self.chunk_mode[key.id()] = 0;
                    self.note_region_chunk_done(key);
                }
            }
        }
        jobs
    }

    fn remesh_some(&mut self, renderer: &mut Renderer, limit: usize, step_start: Instant) {
        if self.remesh.is_empty() && self.remesh_lazy.is_empty() && self.remesh_new.is_empty() && self.remesh_light.is_empty() {
            return;
        }
        let pdir = self.player.up();
        let py = self.player.body.y;
        let mut jobs: Vec<(ChunkKey, MeshMode)> = Vec::with_capacity(limit);
        let urgent_keys: Vec<ChunkKey> = self.remesh.iter().take(limit).copied().collect();
        for key in urgent_keys {
            self.remesh.remove(&key);
            self.remesh_lazy.remove(&key);
            match Self::desired_mesh_mode(&self.realm.world, pdir, py, key) {
                Some(mode) => jobs.push((key, mode)),
                None => {
                    renderer.unload_chunk(key);
                    self.chunk_mode[key.id()] = 0;
                }
            }
        }
        let urgent = !jobs.is_empty();
        if !urgent && step_start.elapsed() >= BG_REMESH_BUDGET {
            return;
        }
        if jobs.is_empty() {
            jobs = self.new_region_jobs(renderer, NEW_REMESH_PER_FRAME);
            for &(key, _) in &jobs {
                self.remesh_light.remove(&key);
            }
        }
        if jobs.is_empty() && !self.remesh_lazy.is_empty() {
            let lazy_keys: Vec<ChunkKey> = self.remesh_lazy.iter().take(LAZY_REMESH_PER_FRAME).copied().collect();
            for key in lazy_keys {
                self.remesh_lazy.remove(&key);
                if self.chunk_mode[key.id()] == 2 {
                    continue;
                }
                if let Some(mode) = Self::desired_mesh_mode(&self.realm.world, pdir, py, key) {
                    jobs.push((key, mode));
                }
            }
        }
        let light_room = LIGHT_REMESH_PER_FRAME.min(NEW_REMESH_PER_FRAME.saturating_sub(jobs.len()));
        self.light_jobs(&mut jobs, light_room);
        let threads = self.mesh_threads();
        if urgent && jobs.len() >= 3 && threads >= 2 {
            let meshes = mesh::mesh_many_modes(&self.realm.world, &jobs, threads.min(jobs.len()));
            for ((key, m), &(_, mode)) in meshes.into_iter().zip(jobs.iter()) {
                renderer.upload_chunk(key, m);
                self.chunk_mode[key.id()] = if mode == MeshMode::Full { 2 } else { 1 };
                self.note_region_chunk_done(key);
            }
            return;
        }
        for (idx, &(key, mode)) in jobs.iter().enumerate() {
            if !urgent && idx > 0 && step_start.elapsed() >= BG_REMESH_BUDGET {
                for &(rem_key, _) in jobs[idx..].iter().rev() {
                    if self.region_pending.contains_key(&(rem_key.group as usize / planet::GROUPS_PER_REGION)) {
                        self.remesh_new.push_front(rem_key);
                    } else {
                        self.remesh_light.insert(rem_key);
                    }
                }
                break;
            }
            let m = mesh::mesh_chunk_mode(&self.realm.world, key, mode);
            renderer.upload_chunk(key, m);
            self.chunk_mode[key.id()] = if mode == MeshMode::Full { 2 } else { 1 };
            self.note_region_chunk_done(key);
        }
    }

    /// Once per frame after the simulation steps: rebuild changed meshes.
    pub(super) fn after_steps(&mut self, renderer: &mut Renderer) {
        let step_start = Instant::now();
        if std::mem::take(&mut self.realm_changed) {
            renderer.unload_all();
            renderer.set_planet(self.realm.world.spec());
            for r in &mut self.away {
                r.coarse = None;
            }
            self.start_coarse(renderer);
        }
        self.stream_regions(renderer);
        self.update_chunk_detail(renderer);
        self.collect_changes();
        self.remesh_some(renderer, REMESH_PER_FRAME, step_start);
        if self.smoke {
            self.smoke_state.remesh_times.push(step_start.elapsed().as_secs_f32() * 1000.0);
        }
    }

    /// Start the far terrain of the realm the player is in, on spheres that
    /// stream, with the patches near the player uploaded straight away.
    pub(super) fn start_coarse(&mut self, renderer: &mut Renderer) {
        if self.realm.world.spec().fits_whole() {
            self.realm.coarse = None;
            return;
        }
        let world = &self.realm.world;
        let loaded = coarse::LoadedRegions::from_regions(&world.grid.lat, world.loaded_regions());
        self.coarse_edit_rev = world.edit_rev;
        let edits = std::sync::Arc::new(coarse::CoarseEdits::from_world(world, self.coarse_edit_rev));
        let mut cs = coarse::CoarseSystem::new(world.grid.lat.clone(), world.spec().clone(), world.seed, world.gen_version, edits);
        let eye = self.player.eye_world(world.spec());
        cs.prewarm(eye, self.settings.view_distance, &loaded, 1, |slot, verts| renderer.upload_coarse_patch(slot, verts));
        self.loaded_ready = loaded;
        self.loaded_dirty = false;
        self.realm.coarse = Some(cs);
    }
}
