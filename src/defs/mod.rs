//! Definition tables for blocks, and how they are drawn.
//!
//! To add a block: add one row at the end of the `blocks!` table in
//! `blocks.rs` with the next free id. Give it a name, its physical
//! properties, what it drops, its sound and a `Look`. If none of the
//! patterns in `looks.rs` fits, add a `Pattern` variant there and a case
//! for it in `block_base` in shader.wgsl. Nothing else needs to change:
//! meshing, collision, digging, the HUD and the shader palette all read
//! the table.

pub mod blocks;
pub mod looks;

pub use blocks::*;
