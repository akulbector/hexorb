//! Keeping the regions around every player loaded on planets too big to
//! hold whole. Creatures and dropped items in a region that unloads wait
//! with it and come back when it loads again.

use super::*;
use crate::net::NetEntity;
use crate::world::stream::Streamer;

/// Regions installed per frame at most; each one queues its chunks for meshing.
const INSTALLS_PER_FRAME: usize = 2;

impl Game {
    /// Where every player in this game stands: this one and, on a host, the guests.
    pub(super) fn player_dirs(&self) -> Vec<Vec3> {
        let mut dirs = vec![self.player.body.dir];
        if let Role::Host(h) = &self.role {
            dirs.extend(h.clients.iter().map(|c| c.body.as_ref().map_or(c.start_dir, |b| b.dir)));
        }
        dirs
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
        let Some(mut stream) = self.stream.take() else { return Vec::new() };
        let dirs = self.player_dirs();
        for (r, region, geo) in stream.take_done(INSTALLS_PER_FRAME) {
            self.install_streamed(r, region, geo);
        }
        let mut dropped = Vec::new();
        for r in stream.far_regions(&self.world, &dirs) {
            dropped.extend(self.unload_streamed(r));
        }
        stream.request(&self.world, &dirs);
        self.stream = Some(stream);
        dropped
    }

    fn install_streamed(&mut self, r: usize, region: world::Region, geo: std::sync::Arc<planet::RegionGeo>) {
        let edge: Vec<u32> = geo.tiles.iter().copied().filter(|&t| self.world.grid.tile(t).nbr[..self.world.grid.sides(t)].iter().any(|&n| Grid::region_of(n) != r)).collect();
        let gen_hash = region.gen_hash;
        self.world.install_region(r, region, geo);
        self.guest_region_loaded(r, gen_hash);
        let (pdir, py) = (self.player.up(), self.player.body.y);
        let mut pending = 0u8;
        for key in mesh::region_chunk_keys(&self.world, r) {
            if Self::desired_mesh_mode(&self.world, pdir, py, key).is_some() {
                self.remesh_new.push_back(key);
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
        // chunks across the border hid their faces toward this region
        let mut groups = BTreeSet::new();
        for t in edge {
            for n in self.world.grid.neighbors(t) {
                if Grid::region_of(n) != r && self.world.is_loaded(n) {
                    groups.insert(Grid::group_of(n));
                }
            }
        }
        for g in groups {
            for cy in 0..self.world.chunks_y() as u8 {
                let key = ChunkKey { group: g, cy };
                if Self::desired_mesh_mode(&self.world, pdir, py, key).is_some() {
                    self.remesh_new.push_back(key);
                }
            }
        }
        if let Some(es) = self.parked_entities.remove(&r) {
            self.restore_entities(&es);
        }
    }

    /// Unload region `r` and return its chunks, for the renderer to drop.
    fn unload_streamed(&mut self, r: usize) -> Vec<ChunkKey> {
        self.region_meshed[r] = false;
        self.region_pending.remove(&r);
        self.loaded_dirty = true;
        let keys: Vec<ChunkKey> = mesh::region_chunk_keys(&self.world, r).collect();
        for &key in &keys {
            self.chunk_mode[key.id()] = 0;
            self.remesh.remove(&key);
            self.remesh_lazy.remove(&key);
        }
        let parked = self.take_entities_in(r);
        if !parked.is_empty() {
            self.parked_entities.insert(r, parked);
        }
        self.world.unload_region(r);
        self.guest_region_dropped(r);
        keys
    }

    /// Remove the creatures and dropped items standing in region `r`, as
    /// saved entities. Flying shots there are dropped.
    pub(super) fn take_entities_in(&mut self, r: usize) -> Vec<NetEntity> {
        let inside = |t: u32| Grid::region_of(t) == r;
        let spec = self.world.spec().clone();
        let mut out = Vec::new();
        self.mobs.list.retain(|m| {
            let here = inside(m.body.tile);
            if here {
                out.push(entities::mob_entity(&spec, m, true));
            }
            !here
        });
        self.drops.list.retain(|d| {
            let here = inside(d.body.tile);
            if here {
                out.push(entities::drop_entity(&spec, d));
            }
            !here
        });
        let grid = &self.world.grid;
        self.shots.list.retain(|s| !inside(grid.locate(s.pos)));
        self.target_mob = None;
        out
    }

    /// Set aside the creatures and items standing in regions that are not
    /// loaded, as when those regions unloaded.
    pub(super) fn park_unloaded_entities(&mut self) {
        let tiles = self.mobs.list.iter().map(|m| m.body.tile).chain(self.drops.list.iter().map(|d| d.body.tile));
        let away: BTreeSet<usize> = tiles.filter(|&t| !self.world.is_loaded(t)).map(Grid::region_of).collect();
        for r in away {
            let parked = self.take_entities_in(r);
            self.parked_entities.entry(r).or_default().extend(parked);
        }
    }

    /// Start streaming if this planet is too big to hold whole.
    pub(super) fn start_streaming(&mut self) {
        if !self.world.spec().fits_whole() {
            self.stream = Some(Streamer::new(&self.world));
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
        let t = g.world.grid.locate(g.player.body.dir);
        let r = Grid::region_of(t);
        let k = g.world.surface_height(t) + 1;
        g.world.set_edit(t, k + 3, world::BRICK);
        g.world.set_edit(t, k, world::BROAD_SAPLING);
        let due = g.world.tick_due(g.world.cell_index(t, k));
        assert!(due.is_some());
        let up = g.player.up();
        g.mobs.spawn(&g.world, Kind::Cow, up, k as f32 + 0.01);
        let stack = craft::Stack::new(craft::PLANKS, 3).unwrap();
        g.drops.spawn(&g.world, up * g.world.spec().radius(k as f32 + 0.5), stack);
        let (mobs, drops) = (g.mobs.list.len(), g.drops.list.len());
        assert!(mobs > 0 && drops > 0);
        g.unload_streamed(r);
        assert!(!g.world.is_loaded(t));
        assert_eq!(g.world.get(t, k + 3), world::BEDROCK, "unloaded cells read as solid");
        assert_eq!((g.mobs.list.len(), g.drops.list.len()), (0, 0));
        let ctx = world::regiongen::GenCtx::new(&g.world.grid, g.world.seed);
        let (region, geo) = world::regiongen::generate_region(&ctx, r);
        g.install_streamed(r, region, geo);
        assert_eq!(g.world.get(t, k + 3), world::BRICK);
        assert_eq!(g.world.get(t, k), world::BROAD_SAPLING);
        assert_eq!(g.world.tick_due(g.world.cell_index(t, k)), due);
        assert_eq!((g.mobs.list.len(), g.drops.list.len()), (mobs, drops));
    }
}
