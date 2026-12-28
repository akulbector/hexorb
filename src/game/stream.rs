//! Keeping the regions around every player loaded on planets too big to
//! hold whole. Creatures and dropped items in a region that unloads wait
//! with it and come back when it loads again.

use super::*;
use crate::world::stream::Streamer;

/// Regions installed per frame at most; each one queues its chunks for meshing.
const INSTALLS_PER_FRAME: usize = 1;
/// Far regions unloaded per frame at most (unless above `MAX_LOADED`), spreading
/// light unjoin and GPU chunk drops across frames.
const UNLOADS_PER_FRAME: usize = 4;

impl Game {
    /// Where every player in this game stands: this one and, on a host, the guests.
    /// Only the players in the realm in place count.
    pub(super) fn fill_player_dirs(&self, dirs: &mut Vec<Vec3>) {
        dirs.clear();
        if self.here() {
            dirs.push(self.player.body.dir);
        }
        if let Role::Host(h) = &self.role {
            let id = self.realm.id;
            dirs.extend(h.clients.iter().filter(|c| c.realm == id).map(|c| c.body.as_ref().map_or(c.start_dir, |b| b.dir)));
            dirs.extend(h.guest_journeys_to(id));
        }
        // the land a journey will arrive in loads before the player gets there
        if let Some(tr) = &self.travel
            && tr.to == self.realm.id
            && tr.out.is_none()
        {
            dirs.push(tr.dir);
        }
        // Ridden carts keep their region and the track ahead loaded.
        let spec = self.realm.world.spec();
        for c in &self.realm.carts.list {
            if c.rider_player.is_some() {
                let ahead = (c.body.dir + c.heading * spec.angle(12.0)).normalize_or(c.body.dir);
                dirs.push(ahead);
            }
        }
    }

    /// Once per frame: install finished regions, drop far ones and ask for
    /// missing ones.
    pub(super) fn stream_regions(&mut self, renderer: &mut Renderer) {
        for key in self.stream_step() {
            renderer.unload_chunk(key);
        }
    }

    /// The work of `stream_regions`; returns the chunks of dropped regions.
    pub(super) fn stream_step(&mut self) -> Vec<ChunkKey> {
        self.stream_away();
        let Some(mut stream) = self.realm.stream.take() else { return Vec::new() };
        let mut dirs = std::mem::take(&mut self.stream_dirs);
        self.fill_player_dirs(&mut dirs);
        for (r, region, geo) in stream.take_done(INSTALLS_PER_FRAME) {
            self.install_streamed(r, region, geo);
        }
        let mut dropped = Vec::new();
        let far = stream.far_regions(&self.realm.world, &dirs);
        let over = self.realm.world.loaded_count().saturating_sub(world::stream::MAX_LOADED * dirs.len().max(1));
        for r in far.into_iter().take(UNLOADS_PER_FRAME.max(over)) {
            dropped.extend(self.unload_streamed(r));
        }
        stream.request(&self.realm.world, &dirs);
        self.stream_dirs = dirs;
        self.realm.stream = Some(stream);
        dropped
    }

    fn install_streamed(&mut self, r: usize, region: world::Region, geo: std::sync::Arc<planet::RegionGeo>) {
        let mut border_groups = BTreeSet::new();
        for &t in &geo.tiles {
            if let Some(tg) = geo.tile(t) {
                for &n in &tg.nbr[..tg.sides as usize] {
                    if Grid::region_of(n) != r && self.realm.world.is_loaded(n) {
                        border_groups.insert(Grid::group_of(n));
                    }
                }
            }
        }
        let gen_hash = region.gen_hash;
        self.realm.install(r, region, geo);
        self.guest_region_loaded(r, gen_hash);
        self.queue_region_meshes(r);
        // chunks across the border hid their faces toward this region; only re-mesh ones already uploaded
        for g in border_groups {
            for cy in 0..self.realm.world.chunks_y() as u8 {
                let key = ChunkKey { group: g, cy };
                if self.chunk_mode[key.id()] != 0 {
                    self.remesh_new.push_back(key);
                    self.remesh_new_dirty = true;
                }
            }
        }
    }

    /// Queue the chunks of loaded region `r` that should be drawn.
    pub(super) fn queue_region_meshes(&mut self, r: usize) {
        let (pdir, py) = (self.player.up(), self.player.body.y);
        let mut pending = 0u8;
        for key in mesh::region_chunk_keys(&self.realm.world, r) {
            if Self::desired_mesh_mode(&self.realm.world, pdir, py, key).is_some() {
                self.remesh_new.push_back(key);
                self.remesh_new_dirty = true;
                pending += 1;
            }
        }
        if pending > 0 {
            self.region_pending.insert(r, pending);
            self.region_meshed[r] = false;
        } else {
            self.region_meshed[r] = true;
            self.loaded_dirty = true;
        }
    }

    /// Unload region `r` and return its chunks, for the renderer to drop.
    fn unload_streamed(&mut self, r: usize) -> Vec<ChunkKey> {
        self.region_meshed[r] = false;
        self.region_pending.remove(&r);
        self.loaded_dirty = true;
        let keys: Vec<ChunkKey> = mesh::region_chunk_keys(&self.realm.world, r).collect();
        for &key in &keys {
            self.chunk_mode[key.id()] = 0;
            self.remesh.remove(&key);
            self.remesh_lazy.remove(&key);
            self.remesh_light.remove(&key);
        }
        self.target_mob = None;
        self.realm.unload(r);
        self.guest_region_dropped(r);
        keys
    }

    /// Start streaming if this planet is too big to hold whole.
    pub(super) fn start_streaming(&mut self) {
        if !self.realm.world.spec().fits_whole() || self.realm.id.def().always_streams {
            self.realm.stream = Some(Streamer::new(&self.realm.world));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::PlanetSize;
    use crate::world::stream::RegionMap;

    fn huge_game() -> Game {
        let mut w = World::unloaded(Grid::new(PlanetSize::by_name("Huge").unwrap().spec()), 11);
        let map = RegionMap::new(&w.grid);
        w.load_near(&map, &[first_spawn_dir()], 48.0, 4);
        Game::new(w, GameOpts { smoke: true })
    }

    #[test]
    fn unloading_and_reloading_a_region_keeps_edits_creatures_drops_and_ticks() {
        let mut g = huge_game();
        let t = g.realm.world.grid.locate(g.player.body.dir);
        let r = Grid::region_of(t);
        let k = g.realm.world.surface_height(t) + 1;
        g.realm.world.set_edit(t, k + 3, world::BRICK);
        g.realm.world.set_edit(t, k, world::BROAD_SAPLING);
        let due = g.realm.world.tick_due(g.realm.world.cell_index(t, k));
        assert!(due.is_some());
        let up = g.player.up();
        g.realm.mobs.spawn(&g.realm.world, Kind::Cow, up, k as f32 + 0.01);
        let stack = craft::Stack::new(craft::PLANKS, 3).unwrap();
        g.realm.drops.spawn(&g.realm.world, up * g.realm.world.spec().radius(k as f32 + 0.5), stack);
        let (mobs, drops) = (g.realm.mobs.list.len(), g.realm.drops.list.len());
        assert!(mobs > 0 && drops > 0);
        g.unload_streamed(r);
        assert!(!g.realm.world.is_loaded(t));
        assert_eq!(g.realm.world.get(t, k + 3), world::BEDROCK, "unloaded cells read as solid");
        assert_eq!((g.realm.mobs.list.len(), g.realm.drops.list.len()), (0, 0));
        let ctx = world::regiongen::GenCtx::new(&g.realm.world.grid, g.realm.world.seed);
        let (region, geo) = world::regiongen::generate_region(&ctx, r);
        g.install_streamed(r, region, geo);
        assert_eq!(g.realm.world.get(t, k + 3), world::BRICK);
        assert_eq!(g.realm.world.get(t, k), world::BROAD_SAPLING);
        assert_eq!(g.realm.world.tick_due(g.realm.world.cell_index(t, k)), due);
        assert_eq!((g.realm.mobs.list.len(), g.realm.drops.list.len()), (mobs, drops));
    }
}
