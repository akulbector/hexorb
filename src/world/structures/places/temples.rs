//! Generated trap temples (generator v17+; from v19 their doors are wide
//! enough to walk through, a trench leads to each from open ground, and
//! only the Moss Vault's lever lock opens its vault):
//! - Sun Crypt (`PlaceKind::DuneTemple`) in Sun Dunes: pressure-plate arrow
//!   dropper corridor + pressure-plate pit hatch over limestone fangs guarding
//!   two vault crates.
//! - Moss Vault (`PlaceKind::MossTemple`) in forested biomes: pressure-plate
//!   arrow dropper trip trap + a working three-lever signal lock (`A=ON,
//!   B=OFF, C=ON`) opening the vault shutter to two loot crates.

use super::*;
use crate::defs::loot::LootTable;

/// Offsets of the three levers in a Moss Vault: flipping `A` (0) and `C` (2)
/// on while leaving `B` (1) off opens the vault shutter at `MOSS_SHUTTER`.
pub const MOSS_LEVERS: [Hex; 3] = [(1, 1), (-1, 1), (0, -2)];
/// Offset of the vault shutter unlocked by `MOSS_LEVERS`.
pub const MOSS_SHUTTER: Hex = (-2, 0);
/// Offset of the entry pressure plate in both temples.
pub const TEMPLE_PLATE: Hex = (2, 0);
/// Offset of the arrow-firing trap dropper in both temples.
pub const TEMPLE_DROPPER: Hex = (1, -1);
/// Offset of the Sun Crypt pit trigger plate and pit hatch.
pub const DUNE_PIT_PLATE: Hex = (1, 0);
pub const DUNE_PIT_HATCH: Hex = (0, 0);

impl PlaceBuilder<'_> {
    pub(super) fn put_voxel(&mut self, at: Hex, k: i32, v: Voxel) {
        if k < 1 || k >= self.ctx.spec.layers {
            return;
        }
        if let Some(col) = self.column(at) {
            col[k as usize] = v;
        }
    }

    /// Which neighbor side of `from` points to adjacent hex `to`.
    fn side_between(&self, from: Hex, to: Hex) -> u8 {
        let a = self.tile(from);
        let b = self.tile(to);
        let g = crate::planet::tile_geometry(&self.ctx.lat, a);
        g.nbr[..g.sides as usize].iter().position(|&n| n == b).unwrap_or(0) as u8
    }

    /// Place a pressure plate and register it with the region so stepping on
    /// it triggers the temple's signal circuit immediately after load.
    fn put_plate(&mut self, at: Hex, k: i32) {
        if k < 1 || k >= self.ctx.spec.layers {
            return;
        }
        let t = self.tile(at);
        if Grid::region_of(t) != self.region {
            return;
        }
        let n = self.ctx.spec.layers as usize;
        self.cells[slot(t) * n + k as usize] = PLATE.into();
        self.out.plates.push((t, k));
    }

    /// Place an arrow-firing trap dropper at `at, k` aimed toward `aim`,
    /// stocked on first trigger or open from `LootTable::TrapArrows`.
    fn put_arrow_dropper(&mut self, at: Hex, k: i32, aim: Hex) {
        if k < 1 || k >= self.ctx.spec.layers {
            return;
        }
        let t = self.tile(at);
        if Grid::region_of(t) != self.region {
            return;
        }
        let facing = self.side_between(at, aim);
        let n = self.ctx.spec.layers as usize;
        self.cells[slot(t) * n + k as usize] = Voxel::new(DROPPER, facing);
        self.out.loot_crates.push((t, k, LootTable::TrapArrows));
    }

    /// The surface height of the column at `at`, if it is in this region.
    fn top_at(&mut self, at: Hex) -> Option<i32> {
        let col = self.column(at)?;
        col.iter().rposition(|v| v.block().is_solid()).map(|k| k as i32)
    }

    /// A path two tiles wide from the door at `(4, 0)` out along the row,
    /// floored at layer `k`, cut through rises and filled over dips until
    /// the ground outside is within one step of it.
    fn approach(&mut self, k: i32, top: Block, fill: Block) {
        for q in 5..=10 {
            let row = [(q, 0), (q, -1)];
            let off_level = row.iter().any(|&p| self.top_at(p).is_some_and(|h| (h - k).abs() > 1));
            for p in row {
                self.level(p, k, top, fill);
            }
            if !off_level {
                break;
            }
        }
    }

    /// Stepped sandstone crypt in Sun Dunes with an arrow-dropper corridor
    /// and a hatch pit trap guarding two sanctum crates.
    pub(super) fn build_dune_temple(&mut self) {
        let k = self.ps.site.floor;
        let wide = self.ctx.gen_version >= 19;
        if wide {
            self.approach(k, SANDSTONE, SANDSTONE);
        }
        // Solid sandstone base terrace (`disk(4)`), with no posts in front of the door.
        for p in disk(4) {
            self.level(p, k, SANDSTONE, SANDSTONE);
            let d = hex_dist(p);
            let front = wide && p.0 == 4 && p.1 >= -1;
            if d == 4 && (p.0.abs() == 4 || p.1.abs() == 4) && !front {
                self.put(p, k + 1, SANDSTONE);
                self.put(p, k + 2, SUN_TILE);
            }
        }
        // Stepped sandstone pyramid enclosure (`disk(3)` walls, roof layers `k+4..=k+6`).
        for p in disk(3) {
            let d = hex_dist(p);
            if d == 3 {
                for dy in 1..=4 {
                    self.put(p, k + dy, if dy == 4 { SUN_TILE } else { SANDSTONE });
                }
            } else {
                for dy in 1..=3 {
                    self.put(p, k + dy, AIR);
                }
                self.put(p, k + 4, SANDSTONE);
            }
            if d <= 2 {
                self.put(p, k + 5, SANDSTONE);
            }
            if d <= 1 {
                self.put(p, k + 6, if d == 0 { SUN_TILE } else { SANDSTONE });
            }
        }
        // Open doorway on `(3, 0)` facing outward, flanked by lanterns. The
        // wall at `(2, 1)` is open too: between `(3, 0)` and `(2, 0)` a hex
        // edge alone is narrower than a player.
        let door: &[Hex] = if wide { &[(3, 0), (2, 1)] } else { &[(3, 0)] };
        for &p in door {
            self.put(p, k + 1, AIR);
            self.put(p, k + 2, AIR);
        }
        self.put((3, -1), k + 3, LANTERN);
        self.put((2, 1), k + 3, LANTERN);

        // Trap 1: entry pressure plate -> wire -> arrow-firing dropper aimed across `(1, 0)`.
        self.put_plate(TEMPLE_PLATE, k + 1);
        self.put((2, -1), k + 1, WIRE);
        self.put_arrow_dropper(TEMPLE_DROPPER, k + 1, (1, 0));

        // Trap 2: 4-deep fang pit at `(0, 0)` bridged by a signal hatch wired to `(1, 0)` plate.
        for dy in 1..=4 {
            self.put(DUNE_PIT_HATCH, k - dy, if dy == 4 { FLOOR_FANG } else { AIR });
            // Line pit walls so it stays enclosed even on hilly dunes.
            for arm in 0..6 {
                let wall = rotate((1, 0), arm);
                self.put(wall, k - dy, SANDSTONE);
            }
        }
        self.put(DUNE_PIT_HATCH, k - 5, SANDSTONE);
        self.put_voxel(DUNE_PIT_HATCH, k, Voxel::new(HATCH, 0));
        self.put_plate(DUNE_PIT_PLATE, k + 1);
        self.put((0, 1), k + 1, WIRE);
        self.put((-1, 1), k, WIRE);
        self.put((-1, 1), k - 1, SANDSTONE);

        // Rear sanctum loot crates and dim torchlight.
        self.put_crate((-2, 0), k + 1);
        self.put_crate((-2, 1), k + 1);
        self.put((-2, 1), k + 3, LAMP);
    }

    /// Mossy stone forest vault with an entry arrow trap and a working
    /// three-lever combination lock guarding two loot crates.
    pub(super) fn build_moss_temple(&mut self) {
        let k = self.ps.site.floor;
        let wide = self.ctx.gen_version >= 19;
        if wide {
            self.approach(k, STONE, STONE);
        }
        // Solid stone foundation across `disk(4)` so the concealed logic duct sits on stone.
        for p in disk(4) {
            self.level(p, k, STONE, STONE);
        }
        // Build solid mossy stone shell across `disk(4)` (height 4) then carve interior + duct.
        for p in disk(4) {
            let d = hex_dist(p);
            for dy in 1..=3 {
                let mat = if (p.0 + p.1 + dy) % 3 == 0 { BRICK } else { STONE };
                self.put(p, k + dy, mat);
            }
            if d <= 3 {
                self.put(p, k + 4, if d == 3 { RAINMOSS } else { STONE });
            }
            if d <= 2 {
                self.put(p, k + 5, if (p.0 + p.1) % 2 == 0 { LEAVES } else { RAINMOSS });
            }
        }

        // Carve main entry + lever chamber (`k+1..=k+2`, ceiling at `k+3`).
        const CHAMBER: &[Hex] = &[
            (4, 0), (3, 0), (2, 0), (1, 0), (0, 0), (-1, 0),
            (1, 1), (0, 1), (-1, 1),
            (0, -1), (0, -2),
        ];
        // From v19 the entry is two tiles wide up to the plate, since a
        // hex edge alone between two walls is narrower than a player.
        let entry: &[Hex] = if wide { &[(3, 1), (2, 1)] } else { &[] };
        for &p in CHAMBER.iter().chain(entry) {
            self.put(p, k + 1, AIR);
            self.put(p, k + 2, AIR);
        }
        // Vault room behind `MOSS_SHUTTER` (`(-2, 0)`): holds two loot crates.
        // From v19 it is one layer high, lit from its ceiling, so the crates
        // cannot be reached over the closed shutter.
        for p in [(-3, 0), (-3, 1)] {
            self.put(p, k + 1, AIR);
            self.put(p, k + 2, if wide { STONE } else { AIR });
        }
        self.put((-3, 0), if wide { k + 2 } else { k + 3 }, LAMP);
        self.put_crate((-3, 0), k + 1);
        self.put_crate((-3, 1), k + 1);

        // Vault shutter at `(-2, 0)` with solid ceiling at `k+3` (blocks passage until opened).
        // From v19 it opens only by signal, not by hand.
        let shutter = if wide { VAULT_SHUTTER } else { SHUTTER };
        self.put_voxel(MOSS_SHUTTER, k + 1, Voxel::new(shutter, 0));
        self.put(MOSS_SHUTTER, k + 2, AIR);

        // Trap 1: entry pressure plate -> wire -> arrow-firing dropper aimed across `(1, 0)`.
        self.put((2, -1), k + 1, WIRE);
        self.put((2, -1), k + 2, AIR);
        self.put_plate(TEMPLE_PLATE, k + 1);
        self.put_arrow_dropper(TEMPLE_DROPPER, k + 1, (1, 0));

        // Puzzle of three levers: `A` at `(1, 1)`, `B` at `(-1, 1)`, `C` at `(0, -2)`.
        // Solution: `A = ON, B = OFF, C = ON` turns off the bus and lights the vault torch.
        for &lv in &MOSS_LEVERS {
            self.put_voxel(lv, k + 1, Voxel::new(LEVER, 0));
        }

        // Concealed logic duct: Torch A at `(1, 2)` reading `(1, 1)`, Torch C at `(-1, -2)`
        // reading `(0, -2)`, collector bus around the back rim to `(-3, 2)`, and final
        // inverter torch at `(-2, 1)` reading `(-3, 2)` to drive `MOSS_SHUTTER` (`(-2, 0)`).
        // Before v19 the duct was open above, which let players reach the
        // crates past the shutter and let daylight into the vault.
        let side_a = self.side_between((1, 2), MOSS_LEVERS[0]);
        self.put_voxel((1, 2), k + 1, Voxel::new(SIGNAL_TORCH, side_a));
        if !wide {
            self.put((1, 2), k + 2, AIR);
        }

        let side_c = self.side_between((-1, -2), MOSS_LEVERS[2]);
        self.put_voxel((-1, -2), k + 1, Voxel::new(SIGNAL_TORCH, side_c));
        if !wide {
            self.put((-1, -2), k + 2, AIR);
        }

        // Pre-lit wire bus at initial state (all levers off -> Torch A & Torch C are ON).
        const BUS: &[(Hex, u8)] = &[
            ((0, 3), 12),
            ((-1, 3), 11),
            ((-1, 2), 10),
            ((-2, 3), 10),
            ((-3, 3), 9),
            ((-3, 2), 8),
            ((-2, -2), 12),
            ((-3, -1), 11),
            ((-4, 0), 10),
            ((-4, 1), 9),
            ((-4, 2), 8),
        ];
        for &(p, strength) in BUS {
            self.put_voxel(p, k + 1, Voxel::new(WIRE_LIT, strength));
            if !wide {
                self.put(p, k + 2, AIR);
            }
        }
        // Seal the outer side of the duct where it runs round the rim.
        if wide {
            for &(p, _) in BUS.iter().filter(|b| hex_dist(b.0) == 4) {
                for arm in 0..6 {
                    let n = (p.0 + rotate((1, 0), arm).0, p.1 + rotate((1, 0), arm).1);
                    if hex_dist(n) == 5 {
                        self.level(n, k, STONE, STONE);
                        self.put(n, k + 1, STONE);
                        self.put(n, k + 2, STONE);
                    }
                }
            }
        }

        // Final inverter torch: unlit initially because bus `(-3, 2)` is powered.
        let side_out = self.side_between((-2, 1), (-3, 2));
        self.put_voxel((-2, 1), k + 1, Voxel::new(SIGNAL_TORCH_OFF, side_out));
        if !wide {
            self.put((-2, 1), k + 2, AIR);
        }

        // Soft lantern light inside the chamber so players can see the levers.
        self.put((0, 0), k + 3, LAMP);
    }
}
