//! A realm: one sphere of a world with its own planet description,
//! terrain, creatures, items on the ground, flying shots, settlements,
//! weather and region streaming. The game holds the realm its player is
//! in as `Game::realm`; see `realms` for the others.

use super::*;
use crate::defs::realms::RealmId;

pub struct Realm {
    pub id: RealmId,
    pub world: World,
    pub mobs: Mobs,
    pub motes: experience::Motes,
    pub drops: drops::Drops,
    pub shots: shots::Shots,
    pub rafts: raft::Rafts,
    pub carts: cart::Carts,
    pub courts: court::Courts,
    pub storage: storage::Storage,
    pub signals: super::signal::Signals,
    /// weather of this realm (host-authoritative on LAN)
    pub weather: world::weather::Weather,
    /// region generation near the players, on spheres too big to hold whole
    pub stream: Option<world::stream::Streamer>,
    /// distant coarse terrain for unloaded regions and orbit, on spheres that stream
    pub coarse: Option<coarse::CoarseSystem>,
    /// creatures and items of unloaded regions, by region
    pub parked_entities: HashMap<usize, Vec<crate::net::NetEntity>>,
    /// the Heartkeeper, in Hollowheart
    pub boss: super::boss::Boss,
    /// the Quakeback, while one is called up here
    pub quake: Option<super::quake::Quakeback>,
    pub hives: super::bees::Hives,
    pub beacons: super::beacon::Beacons,
    /// the wayfarer's visits, on the surface
    pub pedlar: super::pedlar::Visit,
}

/// Regions an away realm installs per frame at most.
const AWAY_INSTALLS_PER_FRAME: usize = 2;
/// Regions an away realm unloads per frame at most when idle, spreading drops across frames.
pub(super) const AWAY_UNLOADS_PER_FRAME: usize = 10;

impl Realm {
    /// Realm `id` of the world with `world_seed` whose surface has
    /// `surface_freq`, with no region loaded yet. It streams regions, so
    /// it holds only those near the players in it.
    pub fn open(id: RealmId, world_seed: u64, surface_freq: usize, generator: u32) -> Realm {
        let world = World::unloaded_in_version(id, Grid::new(id.spec(surface_freq)), id.seed(world_seed), generator);
        let mut r = Realm::new(id, world);
        r.stream = Some(world::stream::Streamer::new(&r.world));
        r
    }

    /// Whether this realm holds every region at once. It has no streamer,
    /// so it must keep them all, even while nobody is in it.
    pub fn whole(&self) -> bool {
        self.world.spec().fits_whole() && !self.id.def().always_streams
    }

    /// Load the regions round `dir` now, with the creatures and items that
    /// waited while they were unloaded, and return the regions loaded.
    /// Only a realm that streams has regions to load.
    pub fn load_round(&mut self, dir: Vec3, threads: usize) -> Vec<usize> {
        let Some(s) = &self.stream else { return Vec::new() };
        let before: BTreeSet<usize> = self.world.loaded_regions().collect();
        self.world.load_near(&s.map, &[dir], world::stream::LOAD_BLOCKS, threads);
        let new: Vec<usize> = self.world.loaded_regions().filter(|r| !before.contains(r)).collect();
        for r in &new {
            if let Some(es) = self.parked_entities.remove(r) {
                self.restore_entities(&es);
            }
        }
        new
    }

    /// Load the regions near `dirs` and unload the others, for a realm the
    /// local player is not in, whose chunks nobody here draws.
    pub fn stream_unseen(&mut self, dirs: &[Vec3]) {
        let Some(mut stream) = self.stream.take() else { return };
        for (r, region, geo) in stream.take_done(AWAY_INSTALLS_PER_FRAME) {
            self.install(r, region, geo);
        }
        let far = stream.far_regions(&self.world, dirs);
        let over = self.world.loaded_count().saturating_sub(world::stream::MAX_LOADED * dirs.len().max(1));
        for r in far.into_iter().take(AWAY_UNLOADS_PER_FRAME.max(over)) {
            self.unload(r);
        }
        stream.request(&self.world, dirs);
        self.stream = Some(stream);
    }

    /// Unload up to `max` loaded regions of an empty away realm without starting workers.
    pub fn unload_some(&mut self, max: usize) {
        let drop_list: Vec<usize> = self.world.loaded_regions().take(max).collect();
        for r in drop_list {
            self.unload(r);
        }
    }
    /// Realm `id` holding `world`, with nothing in it yet.
    pub fn new(id: RealmId, world: World) -> Realm {
        let seed = world.seed;
        Realm {
            id,
            world,
            mobs: Mobs::new(SEED),
            motes: Default::default(),
            drops: drops::Drops::default(),
            shots: shots::Shots::default(),
            rafts: raft::Rafts::default(),
            carts: cart::Carts::default(),
            courts: Default::default(),
            storage: storage::Storage::default(),
            signals: Default::default(),
            weather: world::weather::Weather::new(seed),
            stream: None,
            coarse: None,
            parked_entities: HashMap::new(),
            boss: Default::default(),
            quake: None,
            hives: Default::default(),
            beacons: Default::default(),
            pedlar: Default::default(),
        }
    }

    /// Remove the creatures and dropped items standing in region `r`, as
    /// saved entities. Flying shots there are dropped.
    pub fn take_entities_in(&mut self, r: usize) -> Vec<crate::net::NetEntity> {
        let inside = |t: u32| Grid::region_of(t) == r;
        let spec = self.world.spec().clone();
        let mut out = Vec::new();
        self.mobs.list.retain(|m| {
            let here = inside(m.body.tile);
            if here {
                out.push(super::entities::mob_entity(&spec, m, true));
            }
            !here
        });
        self.drops.list.retain(|d| {
            let here = inside(d.body.tile);
            if here {
                out.push(super::entities::drop_entity(&spec, d));
            }
            !here
        });
        self.rafts.list.retain(|rf| {
            let here = inside(rf.body.tile);
            if here {
                out.push(super::raft::raft_entity(&spec, rf));
            }
            !here
        });
        self.carts.list.retain(|ct| {
            let here = inside(ct.body.tile);
            if here {
                out.push(super::cart::cart_entity(&spec, ct));
            }
            !here
        });
        let grid = &self.world.grid;
        self.shots.list.retain(|s| !inside(grid.locate(s.pos)));
        out
    }

    /// Whether the raider with this id waits in a region that is not loaded.
    pub fn parks_raider(&self, id: u32) -> bool {
        self.parked_entities.values().flatten().any(|e| {
            e.id == id && crate::defs::creatures::Kind::from_net_kind(e.kind).is_some_and(|k| k.raider())
        })
    }

    /// Set aside the creatures, rafts and items standing in regions that are not
    /// loaded, as when those regions unloaded.
    pub fn park_unloaded_entities(&mut self) {
        let tiles = self
            .mobs
            .list
            .iter()
            .map(|m| m.body.tile)
            .chain(self.drops.list.iter().map(|d| d.body.tile))
            .chain(self.rafts.list.iter().map(|r| r.body.tile))
            .chain(self.carts.list.iter().map(|c| c.body.tile));
        let away: BTreeSet<usize> = tiles.filter(|&t| !self.world.is_loaded(t)).map(Grid::region_of).collect();
        for r in away {
            let parked = self.take_entities_in(r);
            self.parked_entities.entry(r).or_default().extend(parked);
        }
    }

    /// Install generated region `r` and bring back the creatures and items
    /// that waited while it was unloaded.
    pub fn install(&mut self, r: usize, region: world::Region, geo: std::sync::Arc<planet::RegionGeo>) {
        self.world.install_region(r, region, geo);
        if let Some(es) = self.parked_entities.remove(&r) {
            self.restore_entities(&es);
        }
    }

    /// Unload region `r`, setting its creatures and items aside.
    pub fn unload(&mut self, r: usize) {
        let parked = self.take_entities_in(r);
        if !parked.is_empty() {
            self.parked_entities.insert(r, parked);
        }
        self.world.unload_region(r);
    }
}
