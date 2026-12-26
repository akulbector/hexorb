//! Batching of scattered quad runs and coarse patches into dynamic index buffers.
//!
//! Multiple non-contiguous small runs inside the same vertex slab are merged into
//! a single `draw_indexed` call using a shared dynamic `u32` index buffer capped
//! at `MAX_BATCH_QUADS`. Coarse slabs stay under 65,536 vertices (`159 * 411`),
//! so all visible patches in a coarse slab merge into one `u16` draw call and
//! stay cached across frames while the visible patch list is unchanged. Runs
//! larger than `BATCH_MAX_QUADS` (or single-run slabs) draw directly from the
//! static quad index buffer with zero extra CPU or memory cost.

use crate::coarse::{CoarseDraw, MAX_PATCH_VERTS};

/// Maximum quads in a single run merged into the dynamic `u32` batch index buffer.
pub(super) const BATCH_MAX_QUADS: u32 = 384;
/// Hard cap on batched quad indices per frame (24k quads = 576 KB of `u32`).
pub(super) const MAX_BATCH_QUADS: usize = 24_000;

/// One encoded draw: either a direct run using the static quad index buffer,
/// or a merged run of non-contiguous chunks in the same slab using `batch_idx_buf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BatchDraw {
    pub(super) slab: u16,
    /// `first_quad` when `!batched`, or starting index in `batch_idx_buf` when `batched`.
    pub(super) start: u32,
    /// `quads` when `!batched`, or index count (`quads * 6`) when `batched`.
    pub(super) count: u32,
    pub(super) batched: bool,
}

impl BatchDraw {
    #[inline]
    pub(super) fn quads(self) -> u32 {
        if self.batched { self.count / 6 } else { self.count }
    }
}

fn push_quad_indices(indices: &mut Vec<u32>, first_quad: u32, quads: u32) {
    let base = first_quad * 4;
    for q in 0..quads {
        let v = base + q * 4;
        indices.extend_from_slice(&[v, v + 1, v + 2, v, v + 2, v + 3]);
    }
}

/// Merge small non-contiguous runs sharing a slab in `runs` (which must be
/// sorted by `(slab, first_quad)`) into `out`, appending `u32` indices to `indices`.
/// Runs larger than `max_run_quads`, single-run slabs, and anything past the
/// `MAX_BATCH_QUADS` cap remain direct draws.
pub(super) fn batch_slab_runs(
    runs: &[(u16, u32, u32)],
    max_run_quads: u32,
    indices: &mut Vec<u32>,
    out: &mut Vec<BatchDraw>,
) {
    out.clear();
    let max_indices = MAX_BATCH_QUADS * 6;
    let mut i = 0;
    while i < runs.len() {
        let slab = runs[i].0;
        let mut end = i + 1;
        while end < runs.len() && runs[end].0 == slab {
            end += 1;
        }
        let mut small_count = 0usize;
        let mut small_quads = 0u32;
        for &(_, _, n) in &runs[i..end] {
            if n <= max_run_quads {
                small_count += 1;
                small_quads += n;
            }
        }
        let can_batch = small_count >= 2 && indices.len() + small_quads as usize * 6 <= max_indices;
        let mut batch_start = 0u32;
        if can_batch {
            batch_start = indices.len() as u32;
        }
        for &(_, q, n) in &runs[i..end] {
            if can_batch && n <= max_run_quads {
                push_quad_indices(indices, q, n);
            } else {
                out.push(BatchDraw { slab, start: q, count: n, batched: false });
            }
        }
        if can_batch {
            let count = indices.len() as u32 - batch_start;
            out.push(BatchDraw { slab, start: batch_start, count, batched: true });
        }
        i = end;
    }
}

/// Merge consecutive same-slab runs in `runs`, preserving exact draw order
/// (used for back-to-front far water chunks).
pub(super) fn batch_ordered_runs(
    runs: &[(u16, u32, u32)],
    indices: &mut Vec<u32>,
    out: &mut Vec<BatchDraw>,
) {
    out.clear();
    let max_indices = MAX_BATCH_QUADS * 6;
    let mut i = 0;
    while i < runs.len() {
        let slab = runs[i].0;
        let mut end = i + 1;
        let mut total_quads = runs[i].2;
        while end < runs.len() && runs[end].0 == slab {
            total_quads += runs[end].2;
            end += 1;
        }
        let group_len = end - i;
        if group_len >= 2 && indices.len() + total_quads as usize * 6 <= max_indices {
            let start = indices.len() as u32;
            for &(_, q, n) in &runs[i..end] {
                push_quad_indices(indices, q, n);
            }
            out.push(BatchDraw { slab, start, count: indices.len() as u32 - start, batched: true });
        } else {
            for &(_, q, n) in &runs[i..end] {
                out.push(BatchDraw { slab, start: q, count: n, batched: false });
            }
        }
        i = end;
    }
}

/// Group coarse patches by slab and build shifted `u16` triangle indices so
/// every visible coarse slab draws in a single `draw_indexed` call.
pub(super) fn batch_coarse_draws(
    coarse: &[CoarseDraw],
    slab_slots: usize,
    slab_count: usize,
    template: &[u16],
    indices: &mut Vec<u16>,
    out: &mut Vec<(u16, u32, u32)>,
) -> u64 {
    indices.clear();
    out.clear();
    if coarse.is_empty() || slab_count == 0 {
        return 0;
    }
    let mut tris = 0u64;
    for slab_idx in 0..slab_count {
        let start = indices.len() as u32;
        for d in coarse {
            if d.slot as usize / slab_slots != slab_idx {
                continue;
            }
            let local = d.slot as usize % slab_slots;
            let base = (local * MAX_PATCH_VERTS) as u16;
            let n = (d.index_count as usize).min(template.len());
            indices.extend(template[..n].iter().map(|&idx| idx + base));
            tris += (n / 3) as u64;
        }
        let count = indices.len() as u32 - start;
        if count > 0 {
            out.push((slab_idx as u16, start, count));
        }
    }
    tris
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_slab_runs_merges_small_runs_and_keeps_large_direct() {
        let runs = [(0, 0, 10), (0, 20, 15), (0, 50, 2000), (1, 0, 12)];
        let mut idx = Vec::new();
        let mut out = Vec::new();
        batch_slab_runs(&runs, BATCH_MAX_QUADS, &mut idx, &mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], BatchDraw { slab: 0, start: 50, count: 2000, batched: false });
        assert_eq!(out[1], BatchDraw { slab: 0, start: 0, count: 25 * 6, batched: true });
        assert_eq!(out[2], BatchDraw { slab: 1, start: 0, count: 12, batched: false });
        assert_eq!(&idx[0..6], &[0, 1, 2, 0, 2, 3]);
        assert_eq!(&idx[60..66], &[80, 81, 82, 80, 82, 83]);
    }

    #[test]
    fn batch_ordered_runs_preserves_back_to_front_order() {
        let runs = [(0, 10, 4), (0, 30, 6), (1, 0, 5), (0, 50, 3)];
        let mut idx = Vec::new();
        let mut out = Vec::new();
        batch_ordered_runs(&runs, &mut idx, &mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], BatchDraw { slab: 0, start: 0, count: 10 * 6, batched: true });
        assert_eq!(out[1], BatchDraw { slab: 1, start: 0, count: 5, batched: false });
        assert_eq!(out[2], BatchDraw { slab: 0, start: 50, count: 3, batched: false });
    }

    #[test]
    fn batch_coarse_draws_groups_by_slab_with_shifted_u16_indices() {
        let template = [0u16, 1, 2, 2, 1, 3];
        let draws = [
            CoarseDraw { slot: 0, index_count: 6, depth: 3 },
            CoarseDraw { slot: 160, index_count: 6, depth: 3 },
            CoarseDraw { slot: 2, index_count: 3, depth: 3 },
        ];
        let mut idx = Vec::new();
        let mut out = Vec::new();
        let tris = batch_coarse_draws(&draws, 159, 2, &template, &mut idx, &mut out);
        assert_eq!(tris, 5);
        assert_eq!(out, vec![(0, 0, 9), (1, 9, 6)]);
        assert_eq!(&idx[6..9], &[(2 * MAX_PATCH_VERTS) as u16, (2 * MAX_PATCH_VERTS + 1) as u16, (2 * MAX_PATCH_VERTS + 2) as u16]);
        assert_eq!(&idx[9..12], &[MAX_PATCH_VERTS as u16, (MAX_PATCH_VERTS + 1) as u16, (MAX_PATCH_VERTS + 2) as u16]);
    }
}
