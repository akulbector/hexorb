//! How blocks and figure parts are drawn. The shader has one small function
//! per `Pattern`; each block row picks a pattern and gives its colours.
//!
//! Every vertex carries a 9-bit material index into one palette that the
//! shader reads from a uniform buffer:
//! - 0 to 255: blocks, by block id (so block ids must stay below 256);
//! - 256 to 399: creature, player, armour and projectile parts, from
//!   `FIGURE_LOOKS`;
//! - 340 to 363: hexcanvas paints, from `sprites::canvas::PAINT`;
//! - 400 to 405: companion collars, one per dye colour;
//! - 406 to 479: shared item icon colours, for loose items;
//! - 480 to 489: dig damage stages, drawn by their own shader entry point;
//! - 490 to 511: more figure parts, from `FIGURE_LOOKS`.
//!
//! The index also seeds the per-pixel noise, so changing a block's id or a
//! figure part's index changes its speckle.

use bytemuck::{Pod, Zeroable};

/// Index into the shader's material palette (9-bit: 0..512).
pub type Material = u16;
pub const PALETTE_SIZE: usize = 512;
pub const FIGURE_MATERIAL_BASE: usize = 256;
pub const CRACK_MATERIAL_BASE: usize = 480;

/// Pack a 9-bit material index into `Vertex::data` (low 8 bits in bits 0..7,
/// bit 8 in bit 29).
#[inline]
pub const fn pack_material(m: Material) -> u32 {
    (m as u32 & 255) | (((m as u32 >> 8) & 1) << 29)
}

/// Unpack a 9-bit material index from `Vertex::data`.
#[inline]
pub const fn unpack_material(data: u32) -> Material {
    ((data & 255) | (((data >> 29) & 1) << 8)) as Material
}

/// Pattern kinds known to `block_base` in shader.wgsl. The numbers must
/// match the `switch` there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Pattern {
    /// `a` scaled per 8x8 pixel by `lo + amp * noise`.
    Speckle = 0,
    /// Top `a`, a ragged band of `b` at the top of the sides, `c` below and
    /// underneath, all speckled.
    Capped = 1,
    /// Sides striped `a`, ends with rings of `b` and `c`.
    Rings = 2,
    /// Speckled `a` with dark lines across.
    Boards = 3,
    /// Speckled `a` in offset rows with `b` mortar.
    Bricks = 4,
    /// Speckled `a` with bright flecks of `b`.
    Flecks = 5,
    /// Moving glow between `a` and `b`.
    Molten = 6,
    /// Crossed plant cutout: `a` stem/blade, `b` blossom/tip, `c.r` shape id (0..5).
    Plant = 7,
    /// See-through `a` in a frame of `b`, drawn in the blended pass: `c.r`
    /// frame width as a fraction of the face, `c.g` 1 for a cross of bars.
    Pane = 8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub pattern: Pattern,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub c: [f32; 3],
    /// speckle brightness is `lo + amp * noise`, noise in 0..1
    pub lo: f32,
    pub amp: f32,
    /// drawn at full brightness, ignoring sun and shade
    pub glow: bool,
}

const MAGENTA: [f32; 3] = [1.0, 0.0, 1.0];

impl Look {
    pub const fn speckle(a: [f32; 3], lo: f32, amp: f32) -> Look {
        Look {
            pattern: Pattern::Speckle,
            a,
            b: MAGENTA,
            c: MAGENTA,
            lo,
            amp,
            glow: false,
        }
    }
    pub const fn flat(a: [f32; 3]) -> Look {
        Look::speckle(a, 1.0, 0.0)
    }
    pub const fn with(self, pattern: Pattern, b: [f32; 3], c: [f32; 3]) -> Look {
        Look { pattern, b, c, ..self }
    }
    pub const fn glowing(self) -> Look {
        Look { glow: true, ..self }
    }

    /// Average top-face sRGB colour matching `block_base` in `shader.wgsl`.
    /// Used for coarse distant terrain so any new block works automatically.
    pub fn coarse_color(&self) -> [f32; 3] {
        let speck = self.lo + 0.5 * self.amp;
        let scale = |c: [f32; 3], s: f32| [c[0] * s, c[1] * s, c[2] * s];
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
        };
        let base = scale(self.a, speck);
        match self.pattern {
            Pattern::Speckle | Pattern::Capped => base,
            Pattern::Rings => mix(self.b, self.c, 0.5),
            Pattern::Boards => scale(base, 0.972),
            Pattern::Bricks => mix(base, self.b, 0.25),
            Pattern::Flecks => mix(base, self.b, 0.22),
            Pattern::Molten => mix(self.a, self.b, 0.5),
            Pattern::Plant => mix(scale(self.a, speck), scale(self.b, speck), 0.35),
            Pattern::Pane => mix(self.a, self.b, self.c[0] * 4.),
        }
    }

    /// Pixel (x, y) of an 8 by 8 picture of a side face, row 0 at the top,
    /// following `block_base` in blocks.wgsl at that size (Molten is still).
    /// None where a plant leaves the face empty. `seed` varies the speckle.
    pub fn side_pixel(&self, x: u32, y: u32, seed: u32) -> Option<[f32; 3]> {
        let n = crate::noise::hash01(x as i64, y as i64, seed as i64, 0x1C0);
        let scale = |c: [f32; 3], s: f32| [(c[0] * s).min(1.0), (c[1] * s).min(1.0), (c[2] * s).min(1.0)];
        let speck = self.lo + self.amp * n;
        let base = scale(self.a, speck);
        Some(match self.pattern {
            Pattern::Speckle => base,
            // a ragged band at the top, as on a grass side
            Pattern::Capped => {
                let band = 2 + (crate::noise::hash01(x as i64, 3, seed as i64, 0x1C1) > 0.5) as u32;
                scale(if y < band { self.b } else { self.c }, speck)
            }
            // the grain of a log's side
            Pattern::Rings => scale(self.a, if (x + (n > 0.7) as u32).is_multiple_of(2) { 0.8 } else { 1.0 }),
            Pattern::Boards => scale(base, if y % 2 == 1 { 0.8 } else { 1.0 }),
            Pattern::Bricks => {
                let joint = if (y / 4).is_multiple_of(2) { 3 } else { 7 };
                if y % 4 == 3 || x == joint { self.b } else { base }
            }
            Pattern::Flecks => {
                if n > 0.78 {
                    self.b
                } else {
                    base
                }
            }
            Pattern::Molten => {
                let t = crate::noise::hash01(x as i64 / 2, y as i64 / 2, seed as i64, 0x1C2);
                let mix = |a: f32, b: f32| a + (b - a) * t;
                [mix(self.a[0] * 0.5, self.b[0]), mix(self.a[1] * 0.5, self.b[1]), mix(self.a[2] * 0.5, self.b[2])]
            }
            // a tuft of stems with tips of the second colour
            Pattern::Plant => {
                let height = [0, 5, 3, 7, 6, 3, 5, 0][x as usize];
                let top = 8 - height;
                if y < top {
                    return None;
                }
                scale(if y < top + 2 { self.b } else { self.a }, speck)
            }
            Pattern::Pane => {
                let edge = x == 0 || x == 7 || y == 0 || y == 7;
                let bar = self.c[1] > 0.0 && (x == 3 || x == 4 || y == 3 || y == 4);
                if edge || bar {
                    self.b
                } else {
                    self.a
                }
            }
        })
    }

    /// Average side-face sRGB colour matching `block_base` in `shader.wgsl`,
    /// used on steep coarse terrain slopes so terraced hillsides match hex walls.
    pub fn coarse_side_color(&self) -> [f32; 3] {
        let speck = self.lo + 0.5 * self.amp;
        match self.pattern {
            Pattern::Capped => [self.c[0] * speck, self.c[1] * speck, self.c[2] * speck],
            Pattern::Rings => [self.a[0] * 0.9, self.a[1] * 0.9, self.a[2] * 0.9],
            _ => self.coarse_color(),
        }
    }
}

pub const PEAT_HIDE: Material = 256;
pub const MIRE_MOSS: Material = 257;
pub const LICHEN: Material = 258;
pub const MIRE_EYE: Material = 259;
pub const MIRE_FACE: Material = 260;
pub const BLOOM_MOSS: Material = 261;
pub const BLOOM_SKIN: Material = 262;
pub const SHARD_GLOW: Material = 263;
pub const BLOOM_EYE: Material = 264;
pub const PEBBLE: Material = 265;
pub const STILT_THROAT: Material = 266;
pub const STILT_ASH: Material = 267;
pub const STILT_CHAR: Material = 268;
pub const STILT_EYE: Material = 269;
pub const CINDER_GLOW: Material = 270;
pub const LEATHER_WORN: Material = 271;
pub const IRON_WORN: Material = 272;
pub const GLIMMER_WORN: Material = 273;
pub const CORE_WORN: Material = 274;
pub const HARE_FUR: Material = 275;
pub const SHELL: Material = 276;
pub const MOSS: Material = 277;
pub const BEAK: Material = 278;
pub const HOOF: Material = 279;
pub const EYE: Material = 280;
pub const DUSK: Material = 281;
pub const SPINE: Material = 282;
pub const EMBER: Material = 283;
pub const FLASH: Material = 284;
pub const SHIRT: Material = 285;
pub const TROUSERS: Material = 286;
pub const SKIN: Material = 287;
pub const BOOT_HIDE: Material = 288;
pub const TUNIC: Material = 289;

pub const FLEECE: Material = 293;
pub const PATCH: Material = 294;
pub const ROSE: Material = 295;
pub const SNOUT: Material = 296;
pub const GOLD: Material = 297;
pub const COMB: Material = 298;
pub const SLATE: Material = 299;
pub const CREAM: Material = 300;
pub const DUNE_SHELL: Material = 301;
pub const DUNE_CREST: Material = 302;
pub const HEART_WORN: Material = 303;
pub const RAM_HIDE: Material = 304;
pub const SEAM_GLOW: Material = 305;
pub const DIVING_WORN: Material = 306;
pub const FIN_SILVER: Material = 307;
pub const FIN_TEAL: Material = 308;
pub const SQUID_MANTLE: Material = 309;
pub const SQUID_TENTACLE: Material = 310;
pub const TURTLE_SHELL: Material = 311;
pub const TURTLE_SKIN: Material = 312;
pub const DOLPHIN_BACK: Material = 313;
pub const DOLPHIN_BELLY: Material = 314;
pub const MAW_SCALE: Material = 315;
pub const MAW_LURE: Material = 316;
pub const MAW_FIN: Material = 317;
pub const BEE_WING: Material = 318;
/// A wild hive full of honey is drawn with this look.
pub const HIVE_FULL: Material = 319;
/// A hive box full of honey is drawn with this look.
pub const BOX_FULL: Material = 320;
/// Plant matter in a compost bin that is filling.
pub const BIN_FILL: Material = 321;
/// The compost in a ready bin.
pub const BIN_RIPE: Material = 322;
pub const MURK_HIDE: Material = 323;
pub const MURK_GLASS: Material = 324;
pub const EMBER_WORN: Material = 325;
/// Player look customization colours (6 each: skin, hair, tunic, trousers).
pub const LOOK_SKIN_BASE: Material = 366;
pub const LOOK_HAIR_BASE: Material = 372;
pub const LOOK_SHIRT_BASE: Material = 378;
pub const LOOK_PANTS_BASE: Material = 384;
/// The first figure look past the dig damage stages.
pub const LATE_FIGURE_BASE: usize = 490;
pub const CHALK_HIDE: Material = LATE_FIGURE_BASE as Material;
pub const LUMEN_GLOW: Material = (LATE_FIGURE_BASE + 1) as Material;
pub const VEIL: Material = (LATE_FIGURE_BASE + 2) as Material;
pub const KEEPER_PLATE: Material = (LATE_FIGURE_BASE + 3) as Material;
pub const KEEPER_CORE: Material = (LATE_FIGURE_BASE + 4) as Material;
pub const SAIL_WORN: Material = (LATE_FIGURE_BASE + 5) as Material;
pub const QUAKE_HIDE: Material = (LATE_FIGURE_BASE + 6) as Material;
pub const QUAKE_SHELL: Material = (LATE_FIGURE_BASE + 7) as Material;
pub const QUAKE_SEAM: Material = (LATE_FIGURE_BASE + 8) as Material;
pub const QUAKE_CORE: Material = (LATE_FIGURE_BASE + 9) as Material;
pub const QUAKE_IVORY: Material = (LATE_FIGURE_BASE + 10) as Material;
pub const QUAKE_MARK: Material = (LATE_FIGURE_BASE + 11) as Material;
/// Creature and player body parts, by material index from
/// `FIGURE_MATERIAL_BASE` on. mobs.rs refers to them by index.
pub const FIGURE_LOOKS: &[(Material, Look)] = &[
    (PEAT_HIDE, Look::speckle([0.34, 0.25, 0.16], 0.72, 0.42)), // Mirehulk body and limbs
    (MIRE_FACE, Look::speckle([0.40, 0.39, 0.27], 0.8, 0.3)),   // Mirehulk head
    (MIRE_MOSS, Look::speckle([0.25, 0.33, 0.13], 0.6, 0.55)), // Mirehulk back
    (LICHEN, Look::flat([0.62, 0.95, 0.72]).glowing()),       // Mirehulk lichen spots
    (MIRE_EYE, Look::flat([0.95, 0.62, 0.18]).glowing()),     // Mirehulk eyes
    (BLOOM_MOSS, Look::speckle([0.27, 0.47, 0.2], 0.75, 0.4)), // Shardbloom mound, close to grass
    (BLOOM_SKIN, Look::speckle([0.36, 0.27, 0.42], 0.8, 0.3)), // Shardbloom bulb and feet
    (SHARD_GLOW, Look::flat([0.6, 0.95, 1.0]).glowing()),     // Shardbloom shards
    (BLOOM_EYE, Look::flat([0.92, 0.62, 1.0]).glowing()),     // Shardbloom eyes
    (PEBBLE, Look::speckle([0.58, 0.57, 0.6], 0.8, 0.3)),     // sling stones in flight
    (STILT_THROAT, Look::flat([1.0, 0.55, 0.12]).glowing()),       // Cinderstilt throat and its spit
    (STILT_ASH, Look::speckle([0.6, 0.55, 0.5], 0.8, 0.25)), // Cinderstilt legs
    (STILT_CHAR, Look::speckle([0.42, 0.33, 0.28], 0.7, 0.4)), // Cinderstilt body
    (STILT_EYE, Look::flat([1.0, 0.95, 0.75]).glowing()),     // Cinderstilt eyes
    (CINDER_GLOW, Look::speckle([0.85, 0.3, 0.08], 0.7, 0.5).glowing()), // cinder shot in flight
    (LEATHER_WORN, Look::speckle([0.5, 0.29, 0.15], 0.75, 0.3)), // leather armour
    (IRON_WORN, Look::speckle([0.72, 0.74, 0.78], 0.85, 0.2)),   // iron armour
    (GLIMMER_WORN, Look::speckle([0.4, 0.8, 0.92], 0.8, 0.3)),   // glimmer armour
    (CORE_WORN, Look::speckle([0.86, 0.48, 0.94], 0.85, 0.25)),  // corestone armour
    (HEART_WORN, Look::speckle([0.78, 0.16, 0.20], 0.85, 0.25).glowing()), // heartstone armour
    (HARE_FUR, Look::speckle([0.92, 0.96, 1.0], 0.92, 0.10)),    // frosthare coat
    (DUNE_SHELL, Look::speckle([0.84, 0.58, 0.30], 0.88, 0.18)), // dunestrider carapace
    (DUNE_CREST, Look::speckle([0.96, 0.78, 0.36], 0.90, 0.14)), // dunestrider crest
    (SHELL, Look::speckle([0.72, 0.62, 0.45], 0.9, 0.15)), // Mossback body
    (MOSS, Look::speckle([0.30, 0.55, 0.22], 0.75, 0.4)),  // Mossback moss
    (BEAK, Look::flat([0.58, 0.48, 0.34])),                // Mossback head
    (HOOF, Look::flat([0.40, 0.32, 0.22])),                // Mossback legs
    (EYE, Look::flat([0.05, 0.05, 0.05])),                 // eyes
    (DUSK, Look::speckle([0.20, 0.12, 0.28], 0.85, 0.25)), // Gloomstalker body and limbs
    (SPINE, Look::flat([0.70, 0.55, 0.95])),               // Gloomstalker spines
    (EMBER, Look::flat([1.0, 0.25, 0.15]).glowing()),      // Gloomstalker eyes
    (FLASH, Look::flat([0.95, 0.25, 0.2])),                // any creature while hurt
    (SHIRT, Look::flat([0.21, 0.32, 0.50])),               // player shirt
    (TROUSERS, Look::flat([0.36, 0.26, 0.18])),            // player trousers
    (SKIN, Look::flat([0.86, 0.68, 0.52])),                // player skin
    (BOOT_HIDE, Look::flat([0.08, 0.08, 0.10])),               // shoes and belt
    (TUNIC, Look::flat([0.90, 0.20, 0.20])),                 // player shirts, one per player id
    (TUNIC + 1, Look::flat([0.95, 0.80, 0.20])),
    (TUNIC + 2, Look::flat([0.25, 0.80, 0.35])),
    (FLEECE, Look::speckle([0.98, 0.92, 0.8], 0.91, 0.14)),
    (PATCH, Look::speckle([0.2, 0.105, 0.06], 0.91, 0.14)),
    (ROSE, Look::speckle([0.98, 0.55, 0.46], 0.91, 0.14)),
    (SNOUT, Look::speckle([0.78, 0.31, 0.32], 0.91, 0.14)),
    (GOLD, Look::speckle([1., 0.62, 0.09], 0.91, 0.14)),
    (COMB, Look::speckle([0.94, 0.13, 0.08], 0.91, 0.14)),
    (SLATE, Look::speckle([0.25, 0.23, 0.27], 0.91, 0.14)),
    (CREAM, Look::speckle([1., 0.94, 0.83], 0.91, 0.14)),
    (TUNIC + 3, Look::flat([0.85, 0.40, 0.90])),
    (RAM_HIDE, Look::speckle([0.36, 0.31, 0.29], 0.7, 0.4)),    // slag ram hide
    (SEAM_GLOW, Look::flat([1.0, 0.76, 0.34]).glowing()),      // seams and eyes of core creatures
    (CHALK_HIDE, Look::speckle([0.88, 0.84, 0.82], 0.88, 0.16)), // Hollowheart creatures' hides
    (LUMEN_GLOW, Look::flat([0.52, 0.98, 0.86]).glowing()),     // their glowing marks and eyes
    (VEIL, Look::speckle([0.72, 0.62, 0.94], 0.82, 0.25)),      // veilback sails, hushhound plates
    (KEEPER_PLATE, Look::speckle([0.22, 0.18, 0.40], 0.8, 0.3)), // the Heartkeeper's plates
    (KEEPER_CORE, Look::flat([1.0, 0.92, 0.66]).glowing()),     // the Heartkeeper's core and trim
    (SAIL_WORN, Look::speckle([0.92, 0.90, 0.98], 0.9, 0.12)),  // the sailwing worn
    (QUAKE_HIDE, Look::speckle([0.30, 0.25, 0.23], 0.72, 0.36)),  // the Quakeback's legs, head and belly
    (QUAKE_SHELL, Look::speckle([0.56, 0.54, 0.52], 0.72, 0.38)), // the Quakeback's stone plates
    (QUAKE_SEAM, Look::flat([1.0, 0.56, 0.18]).glowing()),        // its glowing seams and eyes
    (QUAKE_CORE, Look::flat([1.0, 0.36, 0.10]).with(Pattern::Molten, [1.0, 0.86, 0.42], [0.0; 3]).glowing()), // its bare molten back
    (QUAKE_IVORY, Look::speckle([0.92, 0.87, 0.77], 0.88, 0.14)), // its tusks
    (QUAKE_MARK, Look::flat([1.0, 0.24, 0.12]).glowing()),        // the marks on the ground before its attacks
    (DIVING_WORN, Look::speckle([0.78, 0.50, 0.24], 0.85, 0.22)), // bronze diving helm worn
    (FIN_SILVER, Look::speckle([0.62, 0.82, 0.94], 0.88, 0.18)),  // shoal fin body
    (FIN_TEAL, Look::speckle([0.20, 0.72, 0.78], 0.85, 0.20)),    // shoal fin dorsal and tail
    (SQUID_MANTLE, Look::speckle([0.42, 0.20, 0.46], 0.82, 0.24)),// ink squid mantle
    (SQUID_TENTACLE, Look::speckle([0.64, 0.36, 0.60], 0.84, 0.20)), // ink squid tentacles
    (TURTLE_SHELL, Look::speckle([0.24, 0.48, 0.30], 0.80, 0.26)),// sand turtle carapace
    (TURTLE_SKIN, Look::speckle([0.46, 0.68, 0.42], 0.85, 0.20)), // sand turtle flippers and head
    (DOLPHIN_BACK, Look::speckle([0.34, 0.56, 0.76], 0.86, 0.18)),// tide runner upper body
    (DOLPHIN_BELLY, Look::speckle([0.84, 0.92, 0.96], 0.92, 0.10)), // tide runner belly
    (MAW_SCALE, Look::speckle([0.12, 0.16, 0.24], 0.76, 0.28)),   // trench maw carapace
    (MAW_LURE, Look::flat([0.36, 1.00, 0.82]).glowing()),         // trench maw glowing lure and fangs
    (MAW_FIN, Look::speckle([0.18, 0.44, 0.52], 0.82, 0.22)),     // trench maw fins
    (BEE_WING, Look::speckle([0.86, 0.92, 0.96], 0.92, 0.08)),    // bee wings
    (HIVE_FULL, Look::speckle([0.98, 0.70, 0.14], 0.85, 0.22).with(Pattern::Bricks, [0.62, 0.34, 0.06], [0.0; 3])), // a full wild hive
    (BOX_FULL, Look::speckle([0.96, 0.72, 0.30], 0.9, 0.18).with(Pattern::Boards, [0.0; 3], [0.0; 3])), // a full hive box
    (BIN_FILL, Look::speckle([0.36, 0.50, 0.20], 0.6, 0.6)), // leaves and stalks in a compost bin
    (BIN_RIPE, Look::speckle([0.30, 0.20, 0.12], 0.7, 0.45)), // ready compost
    (MURK_HIDE, Look::speckle([0.30, 0.34, 0.36], 0.72, 0.35)), // murkbrewer hide
    (MURK_GLASS, Look::flat([0.46, 0.62, 0.95]).glowing()),     // murkbrewer flasks, glowing with Drag
    (EMBER_WORN, Look::speckle([0.24, 0.19, 0.27], 0.80, 0.26).with(Pattern::Flecks, [1.0, 0.52, 0.16], [0.0; 3])), // embersteel armour
    (LOOK_SKIN_BASE, Look::flat([0.86, 0.68, 0.52])),
    (LOOK_SKIN_BASE + 1, Look::flat([0.95, 0.83, 0.72])),
    (LOOK_SKIN_BASE + 2, Look::flat([0.78, 0.58, 0.40])),
    (LOOK_SKIN_BASE + 3, Look::flat([0.64, 0.47, 0.34])),
    (LOOK_SKIN_BASE + 4, Look::flat([0.48, 0.32, 0.21])),
    (LOOK_SKIN_BASE + 5, Look::flat([0.31, 0.20, 0.14])),
    (LOOK_HAIR_BASE, Look::flat([0.20, 0.11, 0.06])),
    (LOOK_HAIR_BASE + 1, Look::flat([0.10, 0.10, 0.13])),
    (LOOK_HAIR_BASE + 2, Look::flat([0.62, 0.25, 0.12])),
    (LOOK_HAIR_BASE + 3, Look::flat([0.86, 0.72, 0.34])),
    (LOOK_HAIR_BASE + 4, Look::flat([0.84, 0.86, 0.90])),
    (LOOK_HAIR_BASE + 5, Look::flat([0.24, 0.32, 0.66])),
    (LOOK_SHIRT_BASE, Look::flat([0.21, 0.32, 0.50])),
    (LOOK_SHIRT_BASE + 1, Look::flat([0.76, 0.22, 0.22])),
    (LOOK_SHIRT_BASE + 2, Look::flat([0.22, 0.54, 0.30])),
    (LOOK_SHIRT_BASE + 3, Look::flat([0.82, 0.58, 0.18])),
    (LOOK_SHIRT_BASE + 4, Look::flat([0.52, 0.26, 0.58])),
    (LOOK_SHIRT_BASE + 5, Look::flat([0.18, 0.58, 0.58])),
    (LOOK_PANTS_BASE, Look::flat([0.36, 0.26, 0.18])),
    (LOOK_PANTS_BASE + 1, Look::flat([0.18, 0.24, 0.38])),
    (LOOK_PANTS_BASE + 2, Look::flat([0.22, 0.22, 0.25])),
    (LOOK_PANTS_BASE + 3, Look::flat([0.26, 0.36, 0.22])),
    (LOOK_PANTS_BASE + 4, Look::flat([0.68, 0.58, 0.42])),
    (LOOK_PANTS_BASE + 5, Look::flat([0.46, 0.18, 0.22])),
];

/// One palette entry as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuLook {
    /// rgb and `lo`
    a: [f32; 4],
    /// rgb and `amp`
    b: [f32; 4],
    c: [f32; 4],
    /// pattern, glow (0 or 1), unused, unused
    info: [u32; 4],
}

impl GpuLook {
    fn of(l: &Look) -> GpuLook {
        let [ar, ag, ab] = l.a;
        let [br, bg, bb] = l.b;
        let [cr, cg, cb] = l.c;
        GpuLook {
            a: [ar, ag, ab, l.lo],
            b: [br, bg, bb, l.amp],
            c: [cr, cg, cb, 0.0],
            info: [l.pattern as u32, l.glow as u32, 0, 0],
        }
    }
}

/// The look of the first hexcanvas paint; the others follow in the order
/// of `sprites::canvas::PAINT`.
pub const PAINT_BASE: usize = 340;

/// The material of paint `n` of `sprites::canvas::PAINT`.
pub fn paint_material(n: usize) -> Material {
    (PAINT_BASE + n) as Material
}

/// The first of six collar looks, one per dye colour in `MARKER_COLORS`.
pub const COLLAR: Material = 400;
// Loose items share a palette entry whenever their icon colours match.
const DROP_BASE: usize = 406;
static DROP_COLOURS: std::sync::LazyLock<(Vec<Material>, Vec<Look>)> = std::sync::LazyLock::new(|| {
    use super::items::{Model::*, ITEMS};
    let mut colours = Vec::new();
    let mut ids = Vec::new();
    for item in ITEMS {
        let rgb = match item.model {
            Block | Stick => {
                ids.push(HOOF);
                continue;
            }
            Pick(c) | Shovel(c) | Axe(c) | Sword(c) | Gem(c) | Chunk(c) | Ingot(c) | Sling(c) | Seed(c) | Armour(_, c) | Raft(c) => c,
        };
        let index = colours.iter().position(|&c| c == rgb).unwrap_or_else(|| {
            // Ground items are tiny. Reuse the nearest tint once all drop
            // slots are occupied, preserving the full colours on the HUD.
            if DROP_BASE + colours.len() >= CRACK_MATERIAL_BASE {
                let distance = |c: &[f32;3]| c.iter().zip(rgb).map(|(a,b)|(a-b).powi(2)).sum::<f32>();
                return colours.iter().enumerate().min_by(|(_,a),(_,b)|distance(a).total_cmp(&distance(b))).map_or(0,|(i,_)|i);
            }
            colours.push(rgb);
            colours.len() - 1
        });
        ids.push((DROP_BASE + index) as Material);
    }
    assert!(DROP_BASE + colours.len() <= CRACK_MATERIAL_BASE);
    (ids, colours.into_iter().map(|c| Look::speckle(c, 0.9, 0.15)).collect())
});

pub fn drop_material(item: super::items::Item) -> Material {
    DROP_COLOURS.0[item.0 as usize]
}

/// The whole palette, from the block table and `FIGURE_LOOKS`; unused
/// entries are magenta so a missing look is easy to spot.
pub fn palette() -> Vec<GpuLook> {
    let mut p = vec![GpuLook::of(&Look::flat(MAGENTA)); PALETTE_SIZE];
    for (entry, def) in p.iter_mut().zip(super::BLOCKS) {
        *entry = GpuLook::of(&def.look);
    }
    for (slot, look) in p[DROP_BASE..].iter_mut().zip(&DROP_COLOURS.1) {
        *slot = GpuLook::of(look);
    }
    for (m, look) in FIGURE_LOOKS {
        p[*m as usize] = GpuLook::of(look);
    }
    for (slot, &(_, c)) in p[PAINT_BASE..].iter_mut().zip(super::sprites::canvas::PAINT) {
        let rgb = [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0];
        *slot = GpuLook::of(&Look::speckle(rgb, 0.94, 0.08));
    }
    for (i, colour) in super::blocks::MARKER_COLORS.iter().enumerate() {
        p[COLLAR as usize + i] = GpuLook::of(&Look::speckle(*colour, 0.85, 0.2));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_and_unpack_material_round_trips_all_nine_bits() {
        for m in 0..PALETTE_SIZE as Material {
            let other = (3u32 << 8) | (3u32 << 10) | (255u32 << 12) | (255u32 << 20) | 0x1000_0000;
            let packed = pack_material(m) | other;
            assert_eq!(unpack_material(packed), m);
            assert_eq!(packed & other, other);
        }
    }

    #[test]
    fn figure_looks_fit_their_palette_range_once_each() {
        assert_eq!(palette().len(),PALETTE_SIZE);
        for i in 0..crate::craft::ITEMS.len() {
            assert!((drop_material(crate::craft::Item(i as u16)) as usize)<CRACK_MATERIAL_BASE);
        }
        for (i, (m, _)) in FIGURE_LOOKS.iter().enumerate() {
            let m_at = *m as usize;
            assert!((FIGURE_MATERIAL_BASE..COLLAR as usize).contains(&m_at) || m_at >= LATE_FIGURE_BASE, "figure look {m} outside its range");
            assert!(FIGURE_LOOKS[..i].iter().all(|(o, _)| o != m), "figure look {m} listed twice");
        }
        let paints = PAINT_BASE..PAINT_BASE + super::super::sprites::canvas::PAINT.len();
        assert!(paints.end <= COLLAR as usize && FIGURE_LOOKS.iter().all(|(m, _)| !paints.contains(&(*m as usize))), "paints overlap figure looks");
        assert!(super::super::BLOCKS.len() <= FIGURE_MATERIAL_BASE);
    }

    #[test]
    fn icon_pictures_keep_flecks_grain_and_plant_gaps() {
        let picture = |look: &Look, seed: u32| -> Vec<Option<[f32; 3]>> { (0..64).map(|i| look.side_pixel(i % 8, i / 8, seed)).collect() };
        let mut seen = Vec::new();
        for (id, def) in super::super::BLOCKS.iter().enumerate() {
            let p = picture(&def.look, id as u32);
            match def.look.pattern {
                Pattern::Flecks | Pattern::Bricks => assert!(p.contains(&Some(def.look.b)), "{} shows its flecks or mortar", def.name),
                Pattern::Plant => assert!(p.contains(&None) && p.iter().any(Option::is_some), "{} is a tuft", def.name),
                Pattern::Rings => {
                    let shades: std::collections::HashSet<[u32; 3]> = p.iter().flatten().map(|c| c.map(f32::to_bits)).collect();
                    assert!(shades.len() > 1, "{} shows its grain", def.name);
                }
                _ => {}
            }
            if def.look != Look::flat([1.0, 0.0, 1.0]) {
                seen.push((def.look, p));
            }
        }
        for (i, (look, p)) in seen.iter().enumerate() {
            assert!(seen[..i].iter().all(|(l, q)| l == look || q != p), "two different looks give one picture");
        }
    }
}
