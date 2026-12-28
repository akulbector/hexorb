//! One region's blocks: a square block of tiles stored together.

use super::*;
use super::cell_store::CellStore;
use super::light::LightStore;
use crate::planet::{GROUPS_PER_REGION, SLOTS};

/// The cells and column data of one loaded region, by tile slot.
#[derive(Clone)]
pub struct Region {
    pub sites: Vec<structures::Site>,
    /// centres of the ruined wells the generator left in this region
    pub ruins: Vec<(u32, i32)>,
    /// the ember hearth's centre and braziers that are in this region
    pub hearth: Vec<(u32, i32)>,
    /// the cell over the centre of each heart gate in this region, or over
    /// the centre of the Heartkeeper's keep
    pub heart: Vec<(u32, i32)>,
    /// generated structure loot crates in this region and their loot tables
    pub loot_crates: Vec<(u32, i32, crate::defs::loot::LootTable)>,
    /// generated pressure plates in this region for signal tracking
    pub plates: Vec<(u32, i32)>,
    /// generated creature nests in this region
    pub nests: Vec<(u32, i32)>,
    /// generated abandoned mine centres in this region `(tile, floor, radius_blocks)`
    pub mine_zones: Vec<(u32, i32, i32)>,
    /// `SLOTS * layers` cells, packed into 8-layer sections
    pub cells: CellStore,
    /// generated surface layer per slot
    pub heights: Vec<u8>,
    /// biome id per slot
    pub biomes: Vec<u8>,
    /// lowest surface (or edited air/fluid) layer among the tile and its neighbours
    pub min_nbr_height: Vec<u8>,
    /// lowest min_nbr_height across all tiles in each mesh group
    pub group_min_surface: [u8; GROUPS_PER_REGION],
    /// whether any block in or next to each mesh group has been edited
    pub group_edited: [bool; GROUPS_PER_REGION],
    /// hash of the cells as generated, before any edits; a LAN guest
    /// compares it with the host's to see that both made the same region
    pub gen_hash: u64,
    /// light of every cell, see `light`
    pub light: LightStore,
    /// whether `light` was worked out for these cells (a blank region is
    /// lit as open sky)
    pub lit: bool,
}

impl Region {
    pub fn blank(layers: usize) -> Region {
        Region {
            sites:Vec::new(),
            ruins: Vec::new(),
            hearth: Vec::new(),
            heart: Vec::new(),
            loot_crates: Vec::new(),
            plates: Vec::new(),
            nests: Vec::new(),
            mine_zones: Vec::new(),
            cells: CellStore::filled(layers, AIR.into()),
            heights: vec![0; SLOTS],
            biomes: vec![biomes::MEADOW.0; SLOTS],
            min_nbr_height: vec![0; SLOTS],
            group_min_surface: [0; GROUPS_PER_REGION],
            group_edited: [false; GROUPS_PER_REGION],
            gen_hash: 0,
            light: LightStore::filled(layers, super::light::OPEN_SKY),
            lit: false,
        }
    }

    /// Hash of `cells`, for `gen_hash`.
    pub fn hash_cells(cells: &[Voxel]) -> u64 {
        let mut h = crate::net::Hasher64::new();
        h.voxels(cells);
        h.finish()
    }
}

/// Slot of tile `t` within its region.
#[inline]
pub fn slot(t: u32) -> usize {
    t as usize % SLOTS
}
