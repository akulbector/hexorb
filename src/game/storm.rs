//! Thunderstorms: lightning strike scheduling, lightning rod attraction and
//! signal charging, wood ignition, strike damage, jagged sky bolt geometry,
//! sky flash, and distance-delayed thunder.

use super::*;
use crate::combat::Blow;
use crate::net::Msg;
use crate::noise::splitmix;
use crate::particles::ParticleKind;
use crate::world::{Block, Voxel, World, AIR};

/// How long a drawn sky bolt remains visible (seconds).
pub const BOLT_LIFE: f32 = 0.28;
/// Horizontal tile ring searched around a strike site for a lightning rod (~24 blocks).
const ROD_SEARCH_RING: usize = 16;
/// Strike splash radius (blocks) for hurting players and creatures.
const STRIKE_RADIUS: f32 = 3.5;
/// Strike damage dealt within `STRIKE_RADIUS`.
const STRIKE_DAMAGE: f32 = 7.0;
/// Effective speed of sound in blocks per second for thunder delay.
pub const THUNDER_SPEED: f32 = 34.0;

#[derive(Clone, Copy, Debug)]
pub struct Bolt {
    pub pos: Vec3,
    pub top: Vec3,
    pub age: f32,
    pub seed: u64,
}

#[derive(Default)]
pub struct StormFx {
    pub bolts: Vec<Bolt>,
    /// Brief sky and scene flash brightness (`0.0..=1.0`).
    pub flash: f32,
    /// Seconds until the authority considers the next lightning strike.
    pub strike_timer: f32,
    /// Queued delayed thunder claps as `(remaining_delay_secs, gain)`.
    pub thunder: Vec<(f32, f32)>,
}

/// Blocks that a direct lightning strike can briefly ignite.
pub fn is_flammable(b: Block) -> bool {
    matches!(
        b,
        world::LOG
            | world::PINE_LOG
            | world::SCRUB_LOG
            | world::PLANKS
            | world::PLANK_SLAB
            | world::FENCE
            | world::GATE
            | world::LEAVES
            | world::PINE_NEEDLES
            | world::FEN_LEAVES
            | world::SCRUB_LEAVES
            | world::KELP_BUNDLE
    )
}

/// Find the highest sky-exposed lightning rod within `ROD_SEARCH_RING` tiles of `center`.
pub fn find_lightning_rod(w: &World, center: u32) -> Option<(u32, i32)> {
    let layers = w.spec().layers;
    let mut best: Option<(u32, i32)> = None;
    for t in w.grid.ring(center, ROD_SEARCH_RING) {
        if !w.is_loaded(t) {
            continue;
        }
        let top = (w.height(t) as i32 + 24).min(layers - 2);
        let lo = (w.height(t) as i32 - 4).max(1);
        for k in (lo..=top).rev() {
            let b = w.get(t, k);
            if b == world::LIGHTNING_ROD || b == world::LIGHTNING_ROD_LIT {
                if w.sky_light(t, k + 1) >= 13 && best.is_none_or(|(_, bk)| k > bk) {
                    best = Some((t, k));
                }
                break;
            }
            if b.is_solid() {
                break;
            }
        }
    }
    best
}

impl StormFx {
    /// Emit glowing jagged sky bolts into `out` (zero extra draw calls).
    pub fn mesh_bolts(&self, out: &mut Vec<mesh::Vertex>) {
        if self.bolts.is_empty() {
            return;
        }
        let mat = world::LIGHTNING_ROD_LIT.material();
        for b in &self.bolts {
            let fade = (1.0 - b.age / BOLT_LIFE).clamp(0.0, 1.0);
            if fade <= 0.01 {
                continue;
            }
            let axis = b.top - b.pos;
            let len = axis.length();
            if len < 1.0 {
                continue;
            }
            let up = axis / len;
            let (e1, e2) = planet::tangent_frame(up);
            const SEGS: usize = 10;
            let mut prev = b.pos;
            for i in 1..=SEGS {
                let frac = i as f32 / SEGS as f32;
                let jitter = if i == SEGS { 0.0 } else { 2.4 * (1.0 - (frac - 0.5).abs() * 1.4).max(0.25) };
                let h1 = splitmix(b.seed ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                let h2 = splitmix(h1 ^ 0xBF58_476D_1CE4_E5B9);
                let jx = ((h1 >> 40) as f32 / 16_777_216.0 - 0.5) * 2.0 * jitter;
                let jz = ((h2 >> 40) as f32 / 16_777_216.0 - 0.5) * 2.0 * jitter;
                let next = b.pos + axis * frac + e1 * jx + e2 * jz;
                push_bolt_segment(out, prev, next, 0.14 + 0.14 * fade, mat);
                // Add two jagged side forks midway down the sky bolt.
                if i == 4 || i == 7 {
                    let side = (e1 * jz.signum() - e2 * jx.signum()).normalize_or(e1);
                    let fork_end = prev + (side * 3.8 - up * 4.5);
                    push_bolt_segment(out, prev, fork_end, 0.08 + 0.06 * fade, mat);
                }
                prev = next;
            }
        }
    }
}

fn push_bolt_segment(out: &mut Vec<mesh::Vertex>, a: Vec3, b: Vec3, half_w: f32, mat: crate::defs::looks::Material) {
    let diff = b - a;
    let len = diff.length();
    if len < 1e-4 {
        return;
    }
    let dir = diff / len;
    let ref_v = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let side = dir.cross(ref_v).normalize_or(Vec3::X) * half_w;
    let other = dir.cross(side).normalize_or(Vec3::Z) * half_w;
    mesh::push_cube(out, (a + b) * 0.5, [diff * 0.52, side, other], mat);
}

impl Game {
    /// Sample local weather at the local player's position in this realm.
    pub(super) fn local_weather(&self) -> world::weather::LocalWeather {
        let w = &self.realm.world;
        let tile = self.player.body.tile;
        let layer = self.player.body.y.floor() as i32;
        if !self.realm.id.def().weather {
            return world::weather::LocalWeather {
                wet: 0.0,
                storm: 0.0,
                precip: world::weather::Precip::None,
                wind_dir: planet::tangent_frame(self.player.up()).0,
                wind_strength: 0.0,
            };
        }
        self.realm.weather.sample(self.player.up(), w.biome(tile), layer, w.spec().sea_level)
    }

    /// Compute local fog bank or sand haze `(density 0..1, linear rgb tint)`
    /// for Mire Fen, dawn near water, and windy Sun Dunes.
    pub(super) fn local_haze(&self, lw: &world::weather::LocalWeather, sun: Vec3) -> (f32, Vec3) {
        if self.orbit
            || self.under_vault()
            || self.eye_fluid.is_some()
            || !self.realm.id.def().weather
            || self.settings.atmosphere == crate::settings::AtmosphereQuality::Simple
        {
            return (0.0, Vec3::ZERO);
        }
        let w = &self.realm.world;
        let tile = self.player.body.tile;
        let biome = w.biome(tile);
        let sea = w.spec().sea_level as f32;
        let y = self.player.body.y;
        let mut best_d = 0.0f32;
        let mut best_c = Vec3::new(0.5, 0.55, 0.52);

        // 1. Mire Fen low-lying mist bank.
        if biome == crate::defs::biomes::MIRE_FEN && y <= sea + 11.0 {
            let alt = (1.0 - ((y - sea - 2.0).max(0.0) / 9.0)).clamp(0.0, 1.0);
            let d = (0.58 + 0.20 * lw.wet) * alt;
            if d > best_d {
                best_d = d;
                best_c = Vec3::new(0.38, 0.48, 0.43);
            }
        }
        // 2. Sun Dunes blowing sand haze on windy days.
        if biome == crate::defs::biomes::SUN_DUNES && lw.wind_strength > 0.22 {
            let d = ((lw.wind_strength - 0.18) / 0.82).clamp(0.0, 1.0) * 0.72;
            if d > best_d {
                best_d = d;
                best_c = Vec3::new(0.68, 0.45, 0.21);
            }
        }
        // 3. Morning fog bank near water around dawn.
        let sun_up = self.player.up().dot(sun);
        if (-0.08..=0.22).contains(&sun_up) && y <= sea + 6.0 {
            let near_water = w.grid.ring(tile, 3).into_iter().any(|t| {
                w.is_loaded(t) && world::is_water_like(w.get(t, w.spec().sea_level))
            });
            if near_water {
                let x = (sun_up - 0.05) * 7.0;
                let dawn = (-x * x).exp();
                let d = 0.58 * dawn;
                if d > best_d {
                    best_d = d;
                    best_c = Vec3::new(0.62, 0.60, 0.56);
                }
            }
        }
        (best_d, best_c)
    }

    /// Step lightning bolt lifetimes, sky flash decay, delayed thunder, and
    /// host-side thunderstorm strike scheduling.
    pub(super) fn step_storm(&mut self, guest: bool, dt: f32) {
        self.storm.flash = (self.storm.flash - dt * 3.4).max(0.0);
        for b in &mut self.storm.bolts {
            b.age += dt;
        }
        self.storm.bolts.retain(|b| b.age < BOLT_LIFE);
        let mut i = 0;
        while i < self.storm.thunder.len() {
            self.storm.thunder[i].0 -= dt;
            if self.storm.thunder[i].0 <= 0.0 {
                let (_, gain) = self.storm.thunder.swap_remove(i);
                self.audio.play(Sfx::Thunder(gain));
            } else {
                i += 1;
            }
        }
        if guest || self.smoke || !self.realm.id.def().weather {
            return;
        }
        let lw = self.local_weather();
        if lw.storm < 0.35 || lw.precip != world::weather::Precip::Rain {
            self.storm.strike_timer = self.storm.strike_timer.min(2.5);
            return;
        }
        self.storm.strike_timer -= dt * (0.65 + 0.7 * lw.storm);
        if self.storm.strike_timer > 0.0 {
            return;
        }
        let h = splitmix(self.world_seed ^ self.sim_steps.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let u0 = (h >> 40) as f32 / 16_777_216.0;
        let u1 = ((h >> 16) & 0xff_ffff) as f32 / 16_777_216.0;
        self.storm.strike_timer = 5.0 + u0 * 6.0;
        let up = self.player.up();
        let (e1, e2) = planet::tangent_frame(up);
        let ang = u1 * std::f32::consts::TAU;
        let dist = 7.0 + u0 * 21.0;
        let target_dir = (up + (e1 * ang.cos() + e2 * ang.sin()) * (dist / self.realm.world.spec().r_sea)).normalize();
        let cand = self.realm.world.grid.locate_from(target_dir, self.player.body.tile);
        self.trigger_lightning(cand);
    }

    /// Execute one authoritative lightning strike near `candidate_tile`:
    /// redirects to any nearby lightning rod (charging it for a signal pulse),
    /// otherwise lights exposed wood and hurts nearby creatures and players.
    pub(super) fn trigger_lightning(&mut self, candidate_tile: u32) -> Option<(Vec3, Vec3, bool)> {
        if !self.realm.world.is_loaded(candidate_tile) {
            return None;
        }
        let spec = self.realm.world.spec().clone();
        let (pos, top, rod) = if let Some((rt, rk)) = find_lightning_rod(&self.realm.world, candidate_tile) {
            self.realm.world.set_edit(rt, rk, Voxel::new(world::LIGHTNING_ROD_LIT, 0));
            let dir = self.realm.world.grid.center(rt);
            let pos = dir * spec.radius(rk as f32 + 1.0);
            (pos, pos + dir * 44.0, true)
        } else {
            let k = self.realm.world.surface_height(candidate_tile);
            if k < 1 || k + 1 >= spec.layers || self.realm.world.sky_light(candidate_tile, k + 1) < 13 {
                return None;
            }
            let hit = self.realm.world.get(candidate_tile, k);
            if self.rules.on(2) && is_flammable(hit) && self.realm.world.get(candidate_tile, k + 1) == AIR {
                self.realm.world.set_edit(candidate_tile, k + 1, world::SPARK_FIRE);
            }
            let dir = self.realm.world.grid.center(candidate_tile);
            let pos = dir * spec.radius(k as f32 + 1.0);
            let top = pos + dir * 44.0;
            // Hurt local player, LAN guests, and mobs within `STRIKE_RADIUS`.
            let ppos = self.player.body.world_at(&spec, 0.9);
            if self.here() && ppos.distance(pos) <= STRIKE_RADIUS {
                let from = (ppos - pos).normalize_or(dir);
                self.strike(Blow { damage: STRIKE_DAMAGE, knockback: 6.5, from });
            }
            let mut guest_hits = Vec::new();
            if let Role::Host(h) = &self.role {
                let here = self.realm.id;
                for c in h.clients.iter().filter(|c| c.realm == here) {
                    if let Some(b) = &c.body {
                        let gp = b.world_at(&spec, 0.9);
                        if gp.distance(pos) <= STRIKE_RADIUS {
                            guest_hits.push((c.id, (gp - pos).normalize_or(dir)));
                        }
                    }
                }
            }
            for (gid, from) in guest_hits {
                self.hurt_guest(gid, Blow { damage: STRIKE_DAMAGE, knockback: 6.5, from });
            }
            for i in 0..self.realm.mobs.list.len() {
                let mp = self.realm.mobs.list[i].body.world_at(&spec, 0.5);
                if mp.distance(pos) <= STRIKE_RADIUS {
                    let from = (mp - pos).normalize_or(dir);
                    self.realm.mobs.strike(&spec, i, &Blow { damage: STRIKE_DAMAGE, knockback: 6.5, from });
                }
            }
            (pos, top, false)
        };
        self.receive_lightning(pos, top, rod);
        if let Role::Host(h) = &mut self.role {
            let msg = Msg::Lightning { pos: pos.into(), top: top.into(), rod };
            let here = self.realm.id;
            for c in h.clients.iter_mut().filter(|c| c.realm == here) {
                c.conn.send(&msg);
            }
        }
        Some((pos, top, rod))
    }

    /// Apply a lightning bolt's visual flash, spark particles, sky bolt, and
    /// distance-delayed thunder locally (used on both host and LAN guest).
    pub(super) fn receive_lightning(&mut self, pos: Vec3, top: Vec3, rod: bool) {
        let seed = self.world_seed ^ self.sim_steps.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (self.storm.bolts.len() as u64);
        self.storm.bolts.push(Bolt { pos, top, age: 0.0, seed });
        self.storm.flash = 1.0;
        let tile = self.realm.world.grid.locate(pos.normalize_or(Vec3::Y));
        self.particles.emit(
            ParticleKind::ItemPickup,
            pos,
            Some(if rod { [0.70, 0.96, 1.0] } else { [1.0, 0.92, 0.65] }),
            self.settings.particles,
            tile,
        );
        let eye = self.player.eye_world(self.realm.world.spec());
        let dist = eye.distance(pos);
        let delay = (dist / THUNDER_SPEED).clamp(0.05, 3.5);
        let gain = (1.0 - dist / 95.0).clamp(0.18, 1.0);
        self.storm.thunder.push((delay, gain));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_rod_attracts_nearby_strike_and_pulses_signal_wire() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        let center = g.player.body.tile;
        let nb = g.realm.world.grid.neighbors(center);
        let rod_t = nb[0];
        let wire_t = nb[1];
        // Place rod and wire beside each other on open ground.
        let rod_nb = g.realm.world.grid.neighbors(rod_t);
        let adj_wire = rod_nb.iter().copied().find(|&n| n != center && n != wire_t).unwrap();
        g.realm.world.set_edit(rod_t, 51, world::LIGHTNING_ROD);
        g.realm.world.set_edit(adj_wire, 51, world::WIRE);
        g.realm.world.settle_light();
        // Trigger a strike several tiles away; the rod must pull it in.
        let far = g.tiles_toward(center, planet::tangent_frame(g.player.up()).0, 6);
        let (_, _, rod) = g.trigger_lightning(far).expect("strike must succeed");
        assert!(rod, "nearby lightning rod must attract strike");
        assert_eq!(g.realm.world.get(rod_t, 51), world::LIGHTNING_ROD_LIT);
        // Signal tick propagates the pulse into adjacent wire, then clears after ROD_TICKS.
        for _ in 0..4 {
            g.step_signals();
        }
        assert_eq!(g.realm.world.get(adj_wire, 51), world::WIRE_LIT, "charged rod must power wire");
        for _ in 0..80 {
            g.step_signals();
        }
        assert_eq!(g.realm.world.get(rod_t, 51), world::LIGHTNING_ROD, "rod pulse must end cleanly");
        assert_eq!(g.realm.world.get(adj_wire, 51), world::WIRE, "wire must unpower after rod pulse");
    }

    #[test]
    fn lightning_ignites_wood_hurts_target_and_delays_thunder_by_distance() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        let center = g.player.body.tile;
        let strike_t = g.tiles_toward(center, planet::tangent_frame(g.player.up()).0, 10);
        g.realm.world.set_edit(strike_t, 50, world::PLANKS);
        g.realm.world.settle_light();
        let mob_dir = g.realm.world.grid.center(strike_t);
        let mi = g.realm.mobs.spawn(&g.realm.world, Kind::Cow, mob_dir, 51.01);
        let hp0 = g.realm.mobs.list[mi].state.health;
        let (_, _, rod) = g.trigger_lightning(strike_t).expect("strike must succeed");
        assert!(!rod);
        assert_eq!(g.realm.world.get(strike_t, 51), world::SPARK_FIRE, "lightning must ignite exposed wood");
        assert!(g.realm.mobs.list[mi].state.health < hp0, "lightning must hurt creatures at strike point");
        assert_eq!(g.storm.bolts.len(), 1);
        assert!(g.storm.flash > 0.9);
        assert_eq!(g.storm.thunder.len(), 1);
        let (delay, _) = g.storm.thunder[0];
        assert!(delay > 0.15, "thunder 10 blocks away must be delayed ({delay:.3} s)");
    }

    #[test]
    fn sleeping_through_the_night_clears_a_storm_and_wind_pushes_raft() {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::default_size()), 50);
        let dir = w.grid.center(100);
        let t = w.grid.locate(dir);
        for n in w.grid.ring(t, 4) {
            for k in 48..=50 {
                w.set_raw(n, k, world::WATER);
            }
        }
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.realm.weather.set_forced_storm();
        // Raft floating on water is gently pushed by storm wind even without paddling.
        let rdir = g.realm.world.grid.center(t);
        g.realm.rafts.spawn(&g.realm.world, rdir, 50.2, planet::tangent_frame(rdir).0);
        for _ in 0..90 {
            g.update_rafts(STEP);
        }
        let moved = g.realm.world.spec().blocks_between(rdir, g.realm.rafts.list[0].body.dir);
        assert!(moved > 0.3, "storm wind should gently push a floating raft ({moved:.3} blocks)");
        // Sleeping through the night clears the storm.
        let bed_t = g.player.body.tile;
        g.realm.world.set_edit(bed_t, 51, world::BED);
        g.time = noon_at(-g.player.up());
        g.use_bed((bed_t, 51));
        assert!(g.sleeping);
        for _ in 0..120 {
            g.update_sleep(Input::none(), STEP);
        }
        assert!(!g.sleeping);
        assert_eq!(g.realm.weather.storm, 0.0, "sleeping must clear thunderstorm");
        assert_eq!(g.realm.weather.wet, 0.0, "sleeping must clear rain");
    }

    #[test]
    fn fog_banks_and_dune_haze_respond_to_biome_dawn_wind_and_quality_setting() {
        let mut w = World::flat(Grid::new(planet::PlanetSpec::default_size()), 50);
        let sea = w.spec().sea_level;
        let center = w.grid.locate(Vec3::Y);
        w.set_biome(center, crate::defs::biomes::MIRE_FEN);
        let mut g = Game::new(w, GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(center), sea as f32 + 1.5);
        let lw = g.local_weather();
        let (fen_d, _) = g.local_haze(&lw, g.player.up());
        assert!(fen_d > 0.35, "Mire Fen should have a fog bank ({fen_d:.2})");
        // Simple atmosphere setting turns fog banks off.
        g.settings.atmosphere = crate::settings::AtmosphereQuality::Simple;
        assert_eq!(g.local_haze(&lw, g.player.up()).0, 0.0);
        g.settings.atmosphere = crate::settings::AtmosphereQuality::Full;
        // Windy Sun Dunes produces warm sand haze.
        g.realm.world.set_biome(center, crate::defs::biomes::SUN_DUNES);
        let windy = world::weather::LocalWeather { wind_strength: 0.85, ..lw };
        let (dune_d, dune_c) = g.local_haze(&windy, g.player.up());
        assert!(dune_d > 0.4 && dune_c.x > dune_c.z, "windy Sun Dunes must produce warm sand haze");
        // Dawn near water produces morning mist.
        g.realm.world.set_biome(center, crate::defs::biomes::MEADOW);
        let nb = g.realm.world.grid.neighbors(center)[0];
        g.realm.world.set_edit(nb, sea, world::WATER);
        let up = g.player.up();
        let east = planet::tangent_frame(up).0;
        let dawn_sun = (east + up * 0.06).normalize();
        let (dawn_d, _) = g.local_haze(&lw, dawn_sun);
        assert!(dawn_d > 0.3, "dawn near water should produce a mist bank ({dawn_d:.2})");
    }
}
