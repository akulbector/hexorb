//! The short smoke run of the core realm (`--smoke-realm`): go down to
//! the core, stand in each of its biomes for a picture, walk a while to
//! time frames there, then come back up to the surface.

use super::smoke::footprint_mb;
use super::*;
use crate::defs::biomes::{self, Biome};
use crate::defs::realms::RealmId;

const CORE_BIOMES: [Biome; 4] = [
    biomes::EMBER_FLATS,
    biomes::SHARD_GROVE,
    biomes::ASH_DUNES,
    biomes::VENT_RIDGES,
];
/// Frames to wait for a place to load before going on without it.
const LOAD_WAIT: u32 = 900;
/// Frames walked in the core to time it.
const WALK_FRAMES: u32 = 300;

/// What the realm run is doing.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Stage {
    #[default]
    Start,
    /// going to biome n of `CORE_BIOMES`, sent at frame `since`
    Biome {
        n: usize,
        since: u32,
        landed: bool,
    },
    Walk {
        since: u32,
    },
    Home {
        since: u32,
    },
    Done,
}

#[derive(Default)]
pub(super) struct RealmRun {
    pub on: bool,
    pub done: bool,
    /// picture to take after this frame
    pub shot: Option<String>,
    stage: Stage,
    walk_ms: Vec<f32>,
    peak_core: f64,
}

impl Game {
    pub(super) fn realm_smoke_input(&self) -> Input {
        let mut i = Input::none();
        if matches!(self.smoke_state.realm.stage, Stage::Walk { .. }) {
            i.forward = 1.0;
        }
        i
    }

    /// The regions round the player are loaded and meshed.
    fn place_ready(&self) -> bool {
        self.realm.world.is_loaded(self.player.body.tile)
            && self.remesh_new.is_empty()
            && self.region_pending.is_empty()
            && self.realm.stream.as_ref().is_none_or(|s| s.idle())
    }

    /// One frame of the realm run.
    pub(super) fn realm_script(&mut self) {
        let n = self.frame_no;
        let stage = self.smoke_state.realm.stage;
        let next = match stage {
            Stage::Start if n >= 10 => Some(Stage::Biome {
                n: 0,
                since: n,
                landed: false,
            }),
            Stage::Start => None,
            Stage::Biome {
                n: i,
                since,
                landed,
            } => self.realm_biome_step(i, since, landed),
            Stage::Walk { since } => {
                if let Some(&ms) = self.smoke_state.frame_times.last() {
                    self.smoke_state.realm.walk_ms.push(ms);
                }
                (n >= since + WALK_FRAMES).then(|| {
                    self.realm_walk_results();
                    let dir = self.spawn.0;
                    self.enter_realm(RealmId::SURFACE, dir, self.spawn.1);
                    Stage::Home { since: n }
                })
            }
            Stage::Home { since } => {
                ((self.place_ready() || n > since + LOAD_WAIT) && n > since + 2).then(|| {
                    self.smoke_state.realm.shot = Some("realm_home.png".into());
                    let (_, peak) = footprint_mb();
                    self.smoke_note(|| {
                        format!("realm run done: back on the surface, peak memory {peak:.0} MB")
                    });
                    self.smoke_state.realm.done = true;
                    Stage::Done
                })
            }
            Stage::Done => None,
        };
        if let Some(s) = next {
            if let Stage::Biome { n: i, .. } = s
                && !matches!(stage, Stage::Biome { n: j, .. } if j == i)
            {
                self.go_to_core_biome(i);
            }
            self.smoke_state.realm.stage = s;
        }
    }

    fn go_to_core_biome(&mut self, i: usize) {
        let spec = RealmId::CORE.spec(self.surface_freq);
        let seed = RealmId::CORE.seed(self.world_seed);
        let dir =
            crate::world::core::find_biome(&spec, seed, CORE_BIOMES[i]).unwrap_or(self.player.up());
        self.enter_realm(RealmId::CORE, dir, spec.layers as f32 - 6.0);
        self.player.flying = true;
    }

    fn realm_biome_step(&mut self, i: usize, since: u32, landed: bool) -> Option<Stage> {
        let n = self.frame_no;
        if !landed {
            let tile = self.player.body.tile;
            if !self.realm.world.is_loaded(tile) && n < since + LOAD_WAIT {
                return None;
            }
            let h = self.realm.world.surface_height(tile) as f32;
            let dir = self.player.up();
            self.player = Player::new(&self.realm.world, dir, h + 1.01);
            self.player.pitch = -0.32;
            self.smoke_note(|| {
                format!(
                    "core {}: loaded after {} frames",
                    CORE_BIOMES[i].name(),
                    n - since
                )
            });
            return Some(Stage::Biome {
                n: i,
                since: n,
                landed: true,
            });
        }
        if !(self.place_ready() || n > since + LOAD_WAIT) || n < since + 3 {
            return None;
        }
        let slug = CORE_BIOMES[i].name().replace(' ', "_").to_lowercase();
        self.smoke_state.realm.shot = Some(format!("realm_biome_{slug}.png"));
        let (_, peak) = footprint_mb();
        self.smoke_state.realm.peak_core = self.smoke_state.realm.peak_core.max(peak);
        Some(if i + 1 < CORE_BIOMES.len() {
            Stage::Biome {
                n: i + 1,
                since: n,
                landed: false,
            }
        } else {
            Stage::Walk { since: n }
        })
    }

    fn realm_walk_results(&mut self) {
        let r = &self.smoke_state.realm;
        let avg = r.walk_ms.iter().sum::<f32>() / r.walk_ms.len().max(1) as f32;
        let worst = r.walk_ms.iter().copied().fold(0.0, f32::max);
        let (now, peak) = footprint_mb();
        let loaded = self.realm.world.loaded_count();
        let biomes_peak = r.peak_core;
        self.smoke_note(|| format!("core walk: avg frame {avg:.2} ms, worst {worst:.1} ms, {loaded} regions loaded, memory now {now:.0} MB, peak {peak:.0} MB ({biomes_peak:.0} MB by the last biome)"));
    }
}
