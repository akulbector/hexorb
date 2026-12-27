//! Table-driven particle system with a hard budget and instanced GPU output.
//!
//! To add a new particle effect: append a variant to `ParticleKind` and a
//! matching row to `PARTICLE_TABLE`, then call `Particles::emit(...)`.

use crate::defs::items::{Model, Item};
use crate::planet;
use crate::settings::ParticleAmount;
use crate::world::{self, World};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;

pub const MAX_PARTICLES: usize = 2048;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum ParticleShape {
    /// Crisp square block chip or crumb.
    Chip = 0,
    /// Soft rounded puff or snowflake.
    Soft = 1,
    /// Bright diamond spark or ember.
    Spark = 2,
    /// Velocity-aligned rain streak.
    Streak = 3,
    Heart = 4,
    Note = 5,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParticleLight {
    /// Lit by stored sky and block light at the particle's cell.
    WorldLit,
    /// Self-lit bright spark or ember.
    Emissive,
}

/// Colour source for a row in `PARTICLE_TABLE`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ParticleLook {
    Fixed([f32; 3]),
    /// Caller provides an sRGB colour (e.g. broken block or food tint).
    Dynamic([f32; 3]),
}

/// One row of the particle table.
#[derive(Clone, Copy, Debug)]
pub struct ParticleSpec {
    pub look: ParticleLook,
    pub count: u16,
    /// (sideways spread speed, radial upward speed) in blocks/s; negative radial falls.
    pub speed: (f32, f32),
    /// Radial gravity in blocks/s² (negative rises).
    pub gravity: f32,
    /// (min, max) lifetime in seconds.
    pub lifetime: (f32, f32),
    /// (start, end) half-size in blocks.
    pub size: (f32, f32),
    pub light: ParticleLight,
    pub shape: ParticleShape,
    /// Stops immediately when entering a solid block or a roofed cell (sky light < 13).
    pub roof_stop: bool,
    /// Ambient particles may be evicted first when the budget is full.
    pub ambient: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum ParticleKind {
    DigChip = 0,
    BlockBreak = 1,
    Footstep = 2,
    Splash = 3,
    MobHit = 4,
    ShardBurst = 5,
    LavaEmber = 6,
    TorchEmber = 7,
    CropGrow = 8,
    EatCrumb = 9,
    ItemPickup = 10,
    Rain = 11,
    Snow = 12,
    /// glowing ash drifting up through the air of the core
    AshMote = 13,
    /// steam rising from a scald vent
    VentSteam = 14,
    /// sparks rising out of a lit well
    WellGlow = 15,
    /// dark ink burst released by an ink squid
    InkCloud = 16,
    /// rising underwater bubbles from players and brine vents
    Bubble = 17,
}

impl ParticleKind {
    pub const ALL: [ParticleKind; 18] = [
        Self::DigChip,
        Self::BlockBreak,
        Self::Footstep,
        Self::Splash,
        Self::MobHit,
        Self::ShardBurst,
        Self::LavaEmber,
        Self::TorchEmber,
        Self::CropGrow,
        Self::EatCrumb,
        Self::ItemPickup,
        Self::Rain,
        Self::Snow,
        Self::AshMote,
        Self::VentSteam,
        Self::WellGlow,
        Self::InkCloud,
        Self::Bubble,
    ];

    #[inline]
    pub fn spec(self) -> &'static ParticleSpec {
        &PARTICLE_TABLE[self as usize]
    }
}

pub const PARTICLE_TABLE: &[ParticleSpec] = &[
    // DigChip
    ParticleSpec {
        look: ParticleLook::Dynamic([0.6, 0.6, 0.6]),
        count: 3,
        speed: (1.4, 2.2),
        gravity: 18.0,
        lifetime: (0.22, 0.42),
        size: (0.048, 0.016),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Chip,
        roof_stop: false,
        ambient: false,
    },
    // BlockBreak
    ParticleSpec {
        look: ParticleLook::Dynamic([0.6, 0.6, 0.6]),
        count: 14,
        speed: (2.6, 3.8),
        gravity: 20.0,
        lifetime: (0.40, 0.72),
        size: (0.078, 0.022),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Chip,
        roof_stop: false,
        ambient: false,
    },
    // Footstep
    ParticleSpec {
        look: ParticleLook::Dynamic([0.7, 0.65, 0.55]),
        count: 4,
        speed: (0.75, 0.85),
        gravity: 3.2,
        lifetime: (0.26, 0.46),
        size: (0.062, 0.018),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Soft,
        roof_stop: false,
        ambient: true,
    },
    // Splash
    ParticleSpec {
        look: ParticleLook::Fixed([0.74, 0.90, 1.00]),
        count: 16,
        speed: (2.5, 4.2),
        gravity: 18.0,
        lifetime: (0.34, 0.62),
        size: (0.068, 0.018),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Soft,
        roof_stop: false,
        ambient: false,
    },
    // MobHit
    ParticleSpec {
        look: ParticleLook::Fixed([1.00, 0.36, 0.24]),
        count: 10,
        speed: (2.8, 2.6),
        gravity: 12.0,
        lifetime: (0.22, 0.42),
        size: (0.072, 0.016),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: false,
    },
    // ShardBurst
    ParticleSpec {
        look: ParticleLook::Fixed([0.55, 0.96, 1.00]),
        count: 28,
        speed: (5.2, 5.4),
        gravity: 15.0,
        lifetime: (0.45, 0.88),
        size: (0.115, 0.024),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: false,
    },
    // LavaEmber
    ParticleSpec {
        look: ParticleLook::Fixed([1.00, 0.50, 0.10]),
        count: 2,
        speed: (0.95, 2.8),
        gravity: 5.5,
        lifetime: (0.55, 1.10),
        size: (0.058, 0.014),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: true,
    },
    // TorchEmber
    ParticleSpec {
        look: ParticleLook::Fixed([1.00, 0.78, 0.26]),
        count: 1,
        speed: (0.24, 0.85),
        gravity: -0.5,
        lifetime: (0.42, 0.80),
        size: (0.042, 0.010),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Soft,
        roof_stop: false,
        ambient: true,
    },
    // CropGrow
    ParticleSpec {
        look: ParticleLook::Fixed([0.44, 0.96, 0.38]),
        count: 9,
        speed: (0.65, 1.35),
        gravity: -1.1,
        lifetime: (0.55, 0.95),
        size: (0.072, 0.016),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: false,
    },
    // EatCrumb
    ParticleSpec {
        look: ParticleLook::Dynamic([0.85, 0.55, 0.30]),
        count: 4,
        speed: (1.0, 1.1),
        gravity: 16.0,
        lifetime: (0.22, 0.38),
        size: (0.044, 0.014),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Chip,
        roof_stop: false,
        ambient: false,
    },
    // ItemPickup
    ParticleSpec {
        look: ParticleLook::Fixed([1.00, 0.94, 0.62]),
        count: 8,
        speed: (1.2, 1.8),
        gravity: -2.4,
        lifetime: (0.26, 0.46),
        size: (0.058, 0.012),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: false,
    },
    // Rain
    ParticleSpec {
        look: ParticleLook::Fixed([0.68, 0.80, 0.96]),
        count: 1,
        speed: (0.45, -18.5),
        gravity: 4.0,
        lifetime: (0.55, 0.90),
        size: (0.032, 0.032),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Streak,
        roof_stop: true,
        ambient: true,
    },
    // Snow
    ParticleSpec {
        look: ParticleLook::Fixed([0.95, 0.98, 1.00]),
        count: 1,
        speed: (0.85, -2.4),
        gravity: 0.15,
        lifetime: (1.80, 3.20),
        size: (0.068, 0.045),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Soft,
        roof_stop: true,
        ambient: true,
    },
    // AshMote
    ParticleSpec {
        look: ParticleLook::Fixed([1.00, 0.56, 0.22]),
        count: 1,
        speed: (0.35, 0.25),
        gravity: -0.12,
        lifetime: (2.5, 4.5),
        size: (0.032, 0.018),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: true,
    },
    // VentSteam
    ParticleSpec {
        look: ParticleLook::Fixed([0.88, 0.84, 0.82]),
        count: 2,
        speed: (0.45, 2.2),
        gravity: -0.8,
        lifetime: (0.9, 1.6),
        size: (0.12, 0.34),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Soft,
        roof_stop: false,
        ambient: true,
    },
    // WellGlow
    ParticleSpec {
        look: ParticleLook::Fixed([0.45, 1.00, 0.82]),
        count: 3,
        speed: (0.25, 1.6),
        gravity: -0.6,
        lifetime: (0.8, 1.6),
        size: (0.045, 0.02),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Spark,
        roof_stop: false,
        ambient: true,
    },
    // InkCloud
    ParticleSpec {
        look: ParticleLook::Fixed([0.08, 0.06, 0.14]),
        count: 20,
        speed: (1.8, 0.6),
        gravity: -0.2,
        lifetime: (0.9, 1.8),
        size: (0.14, 0.42),
        light: ParticleLight::WorldLit,
        shape: ParticleShape::Soft,
        roof_stop: false,
        ambient: false,
    },
    // Bubble
    ParticleSpec {
        look: ParticleLook::Fixed([0.78, 0.96, 1.00]),
        count: 1,
        speed: (0.25, 1.8),
        gravity: -1.6,
        lifetime: (0.8, 1.9),
        size: (0.055, 0.032),
        light: ParticleLight::Emissive,
        shape: ParticleShape::Soft,
        roof_stop: false,
        ambient: true,
    },
];

/// GPU instance record for one particle billboard or streak (48 bytes).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ParticleInstance {
    /// xyz world position, w half-size in blocks
    pub pos_size: [f32; 4],
    /// xyz velocity, w bitcast u32: sky | (block << 8) | (shape << 16) | (emissive << 20)
    pub vel_flags: [f32; 4],
    /// rgb sRGB base colour, w alpha
    pub color_alpha: [f32; 4],
}

#[derive(Clone, Copy)]
struct LiveParticle {
    kind: ParticleKind,
    pos: Vec3,
    vel: Vec3,
    age: f32,
    max_life: f32,
    color: [f32; 3],
    tile_hint: u32,
}

pub struct Particles {
    list: Vec<LiveParticle>,
    rng: u64,
    pub gpu: Vec<ParticleInstance>,
    /// Ordinary particles that can make room for a heart or note this frame.
    replaceable: usize,
}

impl Particles {
    pub fn new(seed: u64) -> Self {
        Self {
            list: Vec::with_capacity(MAX_PARTICLES),
            rng: seed ^ 0x9E37_79B9_7F4A_7C15,
            gpu: Vec::with_capacity(MAX_PARTICLES),
            replaceable: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.gpu.clear();
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        self.rng = crate::noise::splitmix(self.rng);
        ((self.rng >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    /// Emit `kind` at `center` using its table row, optionally overriding count or colour.
    pub fn emit(
        &mut self,
        kind: ParticleKind,
        center: Vec3,
        color_override: Option<[f32; 3]>,
        amount: ParticleAmount,
        tile_hint: u32,
    ) {
        let budget = amount.budget().min(MAX_PARTICLES);
        if budget == 0 {
            return;
        }
        let spec = kind.spec();
        let raw_count = (spec.count as f32 * amount.scale()).round().max(1.0) as usize;
        let up = center.normalize_or(Vec3::Y);
        let (e1, e2) = planet::tangent_frame(up);
        let base_col = match (spec.look, color_override) {
            (ParticleLook::Dynamic(_), Some(c)) => c,
            (ParticleLook::Dynamic(c), None) | (ParticleLook::Fixed(c), _) => c,
        };
        for _ in 0..raw_count {
            if self.list.len() >= budget {
                if spec.ambient {
                    break;
                }
                // Evict one ambient particle if available, else the oldest entry.
                let victim = self
                    .list
                    .iter()
                    .position(|p| p.kind.spec().ambient)
                    .unwrap_or(0);
                self.list.swap_remove(victim);
            }
            let ang = self.next_f32() * std::f32::consts::TAU;
            let r = self.next_f32();
            let side = e1 * ang.cos() + e2 * ang.sin();
            let spread = spec.speed.0 * (0.35 + 0.85 * r);
            let radial = spec.speed.1 * (0.65 + 0.70 * self.next_f32());
            let jitter = 0.88 + 0.24 * self.next_f32();
            let color = [
                (base_col[0] * jitter).clamp(0.0, 1.0),
                (base_col[1] * jitter).clamp(0.0, 1.0),
                (base_col[2] * jitter).clamp(0.0, 1.0),
            ];
            let max_life = spec.lifetime.0 + (spec.lifetime.1 - spec.lifetime.0) * self.next_f32();
            let pos = center + side * (0.20 * r) + up * (0.12 * (self.next_f32() - 0.5));
            self.list.push(LiveParticle {
                kind,
                pos,
                vel: side * spread + up * radial,
                age: 0.0,
                max_life,
                color,
                tile_hint,
            });
        }
    }

    /// Spawn rain or snow around `eye` where open sky reaches the cell (sky light >= 13).
    pub fn emit_weather(
        &mut self,
        world: &World,
        eye: Vec3,
        center_tile: u32,
        wet: f32,
        snow: bool,
        amount: ParticleAmount,
    ) {
        let lw = world::weather::LocalWeather {
            wet,
            storm: 0.0,
            precip: if snow { world::weather::Precip::Snow } else { world::weather::Precip::Rain },
            wind_dir: Vec3::ZERO,
            wind_strength: 0.0,
        };
        self.emit_weather_local(world, eye, center_tile, &lw, amount);
    }

    /// Spawn rain or snow using local regional weather (heavier in storms, tilted by wind).
    pub fn emit_weather_local(
        &mut self,
        world: &World,
        eye: Vec3,
        center_tile: u32,
        lw: &world::weather::LocalWeather,
        amount: ParticleAmount,
    ) {
        let budget = amount.budget().min(MAX_PARTICLES);
        if budget == 0 || lw.wet <= 0.05 || lw.precip == world::weather::Precip::None {
            return;
        }
        let snow = lw.precip == world::weather::Precip::Snow;
        let kind = if snow { ParticleKind::Snow } else { ParticleKind::Rain };
        let heavy = if snow { 1.0 + 0.35 * lw.storm } else { 1.0 + 0.85 * lw.storm };
        let tries = ((if snow { 14.0 } else { 28.0 }) * lw.wet * heavy * amount.scale()).round() as usize;
        let up = eye.normalize_or(Vec3::Y);
        let (e1, e2) = planet::tangent_frame(up);
        let spec = world.spec();
        let wind = lw.wind_dir * lw.wind_strength;
        let wind_tang = wind - up * wind.dot(up);
        for _ in 0..tries {
            if self.list.len() >= budget {
                break;
            }
            let ang = self.next_f32() * std::f32::consts::TAU;
            let rad = self.next_f32().sqrt() * 17.0;
            let h = if snow { 4.0 + self.next_f32() * 11.0 } else { 7.0 + self.next_f32() * 11.0 };
            let pos = eye + (e1 * ang.cos() + e2 * ang.sin()) * rad + up * h;
            let tile = world.grid.locate_from(pos.normalize_or(up), center_tile);
            let k = spec.layer_of_radius(pos.length()).floor() as i32;
            if k < 0 || k >= spec.layers || world.sky_light(tile, k) < 13 || world.get(tile, k).is_solid() {
                continue;
            }
            let row = kind.spec();
            let drift_a = self.next_f32() * std::f32::consts::TAU;
            let side = e1 * drift_a.cos() + e2 * drift_a.sin();
            let max_life = row.lifetime.0 + (row.lifetime.1 - row.lifetime.0) * self.next_f32();
            let col = match row.look {
                ParticleLook::Fixed(c) | ParticleLook::Dynamic(c) => c,
            };
            let wind_push = wind_tang * if snow { 3.2 } else { 5.8 };
            self.list.push(LiveParticle {
                kind,
                pos,
                vel: side * row.speed.0 + wind_push + up * row.speed.1,
                age: 0.0,
                max_life,
                color: col,
                tile_hint: tile,
            });
        }
    }

    /// Spawn drifting warm sand motes in windy Sun Dunes.
    pub fn emit_sand_haze(
        &mut self,
        world: &World,
        eye: Vec3,
        center_tile: u32,
        wind: Vec3,
        amount: ParticleAmount,
    ) {
        let budget = amount.budget().min(MAX_PARTICLES);
        if budget == 0 || self.list.len() >= budget {
            return;
        }
        let tries = (6.0 * wind.length().clamp(0.0, 1.0) * amount.scale()).round() as usize;
        let up = eye.normalize_or(Vec3::Y);
        let (e1, e2) = planet::tangent_frame(up);
        let wind_tang = wind - up * wind.dot(up);
        for _ in 0..tries {
            if self.list.len() >= budget {
                break;
            }
            let ang = self.next_f32() * std::f32::consts::TAU;
            let rad = 2.0 + self.next_f32() * 13.0;
            let h = (self.next_f32() - 0.35) * 6.0;
            let pos = eye + (e1 * ang.cos() + e2 * ang.sin()) * rad + up * h;
            let tile = world.grid.locate_from(pos.normalize_or(up), center_tile);
            let max_life = 0.9 + self.next_f32() * 0.9;
            self.list.push(LiveParticle {
                kind: ParticleKind::Snow,
                pos,
                vel: wind_tang * 6.5 + up * 0.15,
                age: 0.0,
                max_life,
                color: [0.88, 0.72, 0.44],
                tile_hint: tile,
            });
        }
    }

    /// Sample a few nearby cells each step to spawn lava and torch embers without scanning the world.
    pub fn emit_ambient_embers(
        &mut self,
        world: &World,
        eye: Vec3,
        center_tile: u32,
        amount: ParticleAmount,
    ) {
        if amount == ParticleAmount::Off || self.list.len() >= amount.budget().min(MAX_PARTICLES) {
            return;
        }
        let up = eye.normalize_or(Vec3::Y);
        let (e1, e2) = planet::tangent_frame(up);
        let spec = world.spec();
        for _ in 0..10 {
            let ang = self.next_f32() * std::f32::consts::TAU;
            let rad = self.next_f32().sqrt() * 11.0;
            let dy = (self.next_f32() - 0.45) * 10.0;
            let p = eye + (e1 * ang.cos() + e2 * ang.sin()) * rad + up * dy;
            let tile = world.grid.locate_from(p.normalize_or(up), center_tile);
            let k = spec.layer_of_radius(p.length()).floor() as i32;
            if k < 1 || k + 1 >= spec.layers {
                continue;
            }
            let b = world.get(tile, k);
            if b == world::LAVA && !world.get(tile, k + 1).is_solid() && self.next_f32() < 0.28 {
                let c = world.grid.center(tile) * spec.radius(k as f32 + 0.92);
                self.emit(ParticleKind::LavaEmber, c, None, amount, tile);
            } else if b == crate::defs::SCALD_VENT
                && !world.get(tile, k + 1).is_solid()
                && self.next_f32() < 0.5
            {
                let c = world.grid.center(tile) * spec.radius(k as f32 + 1.05);
                self.emit(ParticleKind::VentSteam, c, None, amount, tile);
            } else if b == world::BRINE_VENT
                && world::is_water_like(world.get(tile, k + 1))
                && self.next_f32() < 0.65
            {
                let c = world.grid.center(tile) * spec.radius(k as f32 + 1.05);
                self.emit(ParticleKind::Bubble, c, None, amount, tile);
            } else if (b == world::PITCH_TORCH || b == world::LANTERN) && self.next_f32() < 0.35 {
                let c = world.grid.center(tile) * spec.radius(k as f32 + 0.82);
                self.emit(ParticleKind::TorchEmber, c, None, amount, tile);
            }
        }
    }

    /// Glowing ash in the open air around `eye`, under a realm's vault.
    pub fn emit_ash_motes(
        &mut self,
        world: &World,
        eye: Vec3,
        center_tile: u32,
        amount: ParticleAmount,
    ) {
        if amount == ParticleAmount::Off
            || self.list.len() >= amount.budget().min(MAX_PARTICLES) / 2
            || self.next_f32() > 0.35
        {
            return;
        }
        let up = eye.normalize_or(Vec3::Y);
        let (e1, e2) = planet::tangent_frame(up);
        let ang = self.next_f32() * std::f32::consts::TAU;
        let rad = 2.0 + self.next_f32() * 14.0;
        let p = eye + (e1 * ang.cos() + e2 * ang.sin()) * rad + up * (self.next_f32() * 8.0 - 3.0);
        let tile = world.grid.locate_from(p.normalize_or(up), center_tile);
        let k = world.spec().layer_of_radius(p.length()).floor() as i32;
        if world.get(tile, k) == world::AIR {
            self.emit(ParticleKind::AshMote, p, None, amount, tile);
        }
    }

    /// Step all particles and enforce roof stopping and budget.
    pub fn update(&mut self, world: &World, dt: f32, amount: ParticleAmount) {
        let budget = amount.budget().min(MAX_PARTICLES);
        if budget == 0 {
            self.list.clear();
            return;
        }
        if self.list.len() > budget {
            self.list.truncate(budget);
        }
        let spec = world.spec();
        let mut i = 0;
        while i < self.list.len() {
            let p = &mut self.list[i];
            p.age += dt;
            if p.age >= p.max_life {
                self.list.swap_remove(i);
                continue;
            }
            let row = p.kind.spec();
            let up = p.pos.normalize_or(Vec3::Y);
            p.vel -= up * row.gravity * dt;
            if p.kind == ParticleKind::Snow {
                // Gentle lateral sway for falling snowflakes.
                let (e1, e2) = planet::tangent_frame(up);
                let sway = (p.age * 2.8 + p.tile_hint as f32).sin() * 0.45 * dt;
                p.vel += (e1 * sway + e2 * (sway * 0.6)) - up * (p.vel.dot(up) - row.speed.1) * dt * 2.0;
            }
            p.pos += p.vel * dt;
            if p.kind == ParticleKind::Bubble {
                let tile = world.grid.locate_from(p.pos.normalize_or(up), p.tile_hint);
                p.tile_hint = tile;
                let k = spec.layer_of_radius(p.pos.length()).floor() as i32;
                if k < 0 || k >= spec.layers || !world::is_water_like(world.get(tile, k)) {
                    self.list.swap_remove(i);
                    continue;
                }
            }
            if row.roof_stop {
                let tile = world.grid.locate_from(p.pos.normalize_or(up), p.tile_hint);
                p.tile_hint = tile;
                let k = spec.layer_of_radius(p.pos.length()).floor() as i32;
                if k < 0 || k >= spec.layers || world.get(tile, k).is_solid() || world.sky_light(tile, k) < 13 {
                    self.list.swap_remove(i);
                    continue;
                }
            }
            i += 1;
        }
    }

    /// Feedback survives even when ambient particles are off or the buffer is full.
    pub fn sign(&mut self, pos: Vec3, size: f32, rgb: [f32; 3], shape: ParticleShape) {
        if self.gpu.len() == MAX_PARTICLES {
            if self.replaceable == 0 { return; }
            self.replaceable -= 1;
            self.gpu.swap_remove(self.replaceable);
        }
        let flags = 0xffff | ((shape as u32) << 16) | (1 << 20);
        self.gpu.push(ParticleInstance {
            pos_size: [pos.x, pos.y, pos.z, size],
            vel_flags: [0., 0., 0., f32::from_bits(flags)],
            color_alpha: [rgb[0], rgb[1], rgb[2], 1.],
        });
    }

    /// Pack live particles into `self.gpu` for one instanced draw call (zero alloc).
    pub fn build_instances(&mut self, world: &World) {
        self.gpu.clear();
        self.replaceable = self.list.len();
        let spec = world.spec();
        for p in &mut self.list {
            let row = p.kind.spec();
            let frac = (p.age / p.max_life).clamp(0.0, 1.0);
            let size = row.size.0 + (row.size.1 - row.size.0) * frac;
            let fade_in = (frac * 8.0).min(1.0);
            let fade_out = ((1.0 - frac) * 3.2).min(1.0);
            let alpha = (fade_in * fade_out).clamp(0.0, 1.0);
            let emissive = row.light == ParticleLight::Emissive;
            let (sky, blk) = if emissive {
                (255u32, 255u32)
            } else {
                let tile = world.grid.locate_from(p.pos.normalize_or(Vec3::Y), p.tile_hint);
                p.tile_hint = tile;
                let k = spec.layer_of_radius(p.pos.length()).floor() as i32;
                let lv = world.light(tile, k);
                (world::light::sky(lv) as u32 * 17, world::light::block(lv) as u32 * 17)
            };
            let flags = sky | (blk << 8) | ((row.shape as u32) << 16) | ((emissive as u32) << 20);
            self.gpu.push(ParticleInstance {
                pos_size: [p.pos.x, p.pos.y, p.pos.z, size],
                vel_flags: [p.vel.x, p.vel.y, p.vel.z, f32::from_bits(flags)],
                color_alpha: [p.color[0], p.color[1], p.color[2], alpha],
            });
        }
    }
}

/// Representative sRGB colour for any item (used by eating crumbs & pickup hints).
pub fn item_color(item: Item) -> [f32; 3] {
    if let Some(b) = item.def().places {
        return b.def().colour;
    }
    match item.def().model {
        Model::Block => [0.7, 0.7, 0.7],
        Model::Stick => [0.55, 0.38, 0.22],
        Model::Pick(c)
        | Model::Shovel(c)
        | Model::Axe(c)
        | Model::Sword(c)
        | Model::Gem(c)
        | Model::Chunk(c)
        | Model::Ingot(c)
        | Model::Sling(c)
        | Model::Seed(c)
        | Model::Armour(_, c)
        | Model::Raft(c) => c,
    }
}

/// Consistency check run at startup and in unit tests.
pub fn check_table() -> Result<(), String> {
    if PARTICLE_TABLE.len() != ParticleKind::ALL.len() {
        return Err("PARTICLE_TABLE length must match ParticleKind::ALL".into());
    }
    for kind in ParticleKind::ALL {
        let s = kind.spec();
        if s.count == 0 {
            return Err(format!("{kind:?}: count must be positive"));
        }
        if !s.lifetime.0.is_finite() || !s.lifetime.1.is_finite() || s.lifetime.0 <= 0.0 || s.lifetime.0 > s.lifetime.1 {
            return Err(format!("{kind:?}: invalid lifetime {:?}", s.lifetime));
        }
        if !s.size.0.is_finite() || !s.size.1.is_finite() || s.size.0 <= 0.0 || s.size.1 < 0.0 {
            return Err(format!("{kind:?}: invalid size {:?}", s.size));
        }
        if !s.gravity.is_finite() || !s.speed.0.is_finite() || !s.speed.1.is_finite() {
            return Err(format!("{kind:?}: non-finite physics"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::{Grid, PlanetSpec};

    #[test]
    fn particle_table_is_consistent() {
        assert_eq!(check_table(), Ok(()));
    }

    #[test]
    fn hard_budget_is_enforced_for_every_setting() {
        let mut ps = Particles::new(123);
        let pos = Vec3::Y * 135.0;
        for _ in 0..300 {
            ps.emit(ParticleKind::BlockBreak, pos, None, ParticleAmount::Full, 0);
        }
        assert!(ps.len() <= ParticleAmount::Full.budget());
        assert_eq!(ps.len(), ParticleAmount::Full.budget());

        let world = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        ps.update(&world, 1.0 / 60.0, ParticleAmount::Low);
        assert!(ps.len() <= ParticleAmount::Low.budget());

        ps.update(&world, 1.0 / 60.0, ParticleAmount::Off);
        assert_eq!(ps.len(), 0);
        ps.emit(ParticleKind::ShardBurst, pos, None, ParticleAmount::Off, 0);
        assert_eq!(ps.len(), 0);
    }

    #[test]
    fn rain_and_snow_stop_under_a_roof() {
        let mut world = World::flat(Grid::new(PlanetSpec::new(40)), 50);
        let center = world.grid.locate(Vec3::Y);
        // Build a solid roof at layer 58 over a 7-tile ring around `center`.
        for t in world.grid.ring(center, 7) {
            world.set_raw(t, 58, world::STONE);
        }
        world.relight();
        assert!(world.sky_light(center, 54) < 13, "roofed cell should be shaded from sky");

        let mut ps = Particles::new(77);
        let under_roof = world.grid.center(center) * world.spec().radius(54.5);
        ps.emit(ParticleKind::Rain, under_roof, None, ParticleAmount::Full, center);
        assert!(ps.len() > 0);
        ps.update(&world, 1.0 / 60.0, ParticleAmount::Full);
        assert_eq!(ps.len(), 0, "rain under a roof must stop immediately");

        // Open sky above the roof keeps rain alive.
        let above_roof = world.grid.center(center) * world.spec().radius(66.0);
        ps.emit(ParticleKind::Rain, above_roof, None, ParticleAmount::Full, center);
        ps.update(&world, 1.0 / 60.0, ParticleAmount::Full);
        assert!(ps.len() > 0, "rain under open sky should continue falling");
    }
}

#[test]
fn three_hearts_make_room_at_the_particle_limit() {
    let mut p = Particles::new(42);
    p.gpu.resize(MAX_PARTICLES, ParticleInstance::zeroed());
    p.replaceable = MAX_PARTICLES;
    for _ in 0..3 {
        p.sign(Vec3::Y, 0.1, [1., 0., 0.], ParticleShape::Heart);
    }
    assert_eq!(p.gpu.len(), MAX_PARTICLES);
    assert_eq!(p.gpu.iter().filter(|v| v.color_alpha[0] == 1.).count(), 3);
}
