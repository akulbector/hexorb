//! Back-to-front sorting for see-through faces (water, glass, windows).
//!
//! Why CPU hybrid sorting instead of WBOIT: window blocks draw an opaque wooden
//! frame (`alpha = 1.0`) and a tinted glass pane (`alpha ~ 0.22`) in the same
//! quad. Exact back-to-front sorting composites overlapping panes, frames and
//! water in strict depth order with zero frame bleed and no extra MRT targets.
//! Distant ocean-only chunks are sorted at chunk granularity from static slabs,
//! while nearby chunks and any chunk containing glass/windows are sorted per
//! quad into one reusable dynamic buffer.

use crate::mesh::Vertex;
use glam::Vec3;

/// Chunks within this distance (blocks) are sorted per quad.
pub const SORT_RADIUS: f32 = 56.0;
/// Chunks with glass/window panes are sorted per quad out to this distance.
pub const PANE_SORT_RADIUS: f32 = 128.0;
/// Hard cap on per-quad sorted vertices per frame (32k quads = 2.6 MB).
pub const MAX_SORTED_QUADS: usize = 32_768;

/// Sort quads from `count` sources provided by `source(si)` strictly back-to-front
/// relative to `cam`, writing vertices into `out` without per-frame heap allocations.
pub fn sort_transparent_by<'a>(
    cam: Vec3,
    count: usize,
    source: impl Fn(usize) -> &'a [Vertex],
    keys: &mut Vec<(u32, u32, u32)>,
    out: &mut Vec<Vertex>,
    max_quads: usize,
) {
    keys.clear();
    out.clear();
    for si in 0..count {
        let verts = source(si);
        let qn = verts.len() / 4;
        for qi in 0..qn {
            let b = qi * 4;
            let p0 = Vec3::from(verts[b].pos);
            let p1 = Vec3::from(verts[b + 1].pos);
            let p2 = Vec3::from(verts[b + 2].pos);
            let p3 = Vec3::from(verts[b + 3].pos);
            let c = (p0 + p1 + p2 + p3) * 0.25;
            let d2 = c.distance_squared(cam).max(0.0);
            // Invert IEEE-754 bits of non-negative f32 so ascending sort yields farthest-first.
            keys.push((!d2.to_bits(), si as u32, qi as u32));
        }
    }
    if keys.is_empty() {
        return;
    }
    keys.sort_unstable_by_key(|k| k.0);
    // If over budget, keep the nearest `max_quads` quads (at the tail of farthest-first order).
    let start = keys.len().saturating_sub(max_quads);
    out.reserve((keys.len() - start) * 4);
    for &(_, si, qi) in &keys[start..] {
        let b = qi as usize * 4;
        out.extend_from_slice(&source(si as usize)[b..b + 4]);
    }
}

/// Sort quads from `sources` strictly back-to-front relative to `cam`, writing
/// vertices into `out`. Reuses `keys` and `out` to avoid per-frame allocations.
#[cfg(test)]
pub fn sort_transparent_quads(
    cam: Vec3,
    sources: &[&[Vertex]],
    keys: &mut Vec<(u32, u32, u32)>,
    out: &mut Vec<Vertex>,
    max_quads: usize,
) {
    sort_transparent_by(cam, sources.len(), |si| sources[si], keys, out, max_quads);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad_at(z: f32, mat: u8) -> [Vertex; 4] {
        let d = mat as u32;
        [
            Vertex { pos: [-0.5, -0.5, z], data: d, light: 255 },
            Vertex { pos: [0.5, -0.5, z], data: d, light: 255 },
            Vertex { pos: [0.5, 0.5, z], data: d, light: 255 },
            Vertex { pos: [-0.5, 0.5, z], data: d, light: 255 },
        ]
    }

    #[test]
    fn sorts_glass_windows_and_water_back_to_front_across_chunks() {
        let mut chunk_a = Vec::new();
        chunk_a.extend_from_slice(&quad_at(3.0, 58)); // near glass
        chunk_a.extend_from_slice(&quad_at(10.0, 5)); // far water

        let mut chunk_b = Vec::new();
        chunk_b.extend_from_slice(&quad_at(6.0, 59)); // mid window
        chunk_b.extend_from_slice(&quad_at(1.5, 59)); // closest window

        let mut keys = Vec::new();
        let mut out = Vec::new();
        sort_transparent_quads(Vec3::ZERO, &[&chunk_a, &chunk_b], &mut keys, &mut out, MAX_SORTED_QUADS);

        let zs: Vec<f32> = out.chunks_exact(4).map(|q| q[0].pos[2]).collect();
        let mats: Vec<u16> = out.chunks_exact(4).map(|q| crate::defs::looks::unpack_material(q[0].data)).collect();
        assert_eq!(zs, vec![10.0, 6.0, 3.0, 1.5], "must draw farthest to nearest");
        assert_eq!(mats, vec![5, 59, 58, 59]);

        // Viewing from the opposite side reverses the exact draw order.
        sort_transparent_quads(Vec3::new(0.0, 0.0, 20.0), &[&chunk_a, &chunk_b], &mut keys, &mut out, MAX_SORTED_QUADS);
        let zs_rev: Vec<f32> = out.chunks_exact(4).map(|q| q[0].pos[2]).collect();
        assert_eq!(zs_rev, vec![1.5, 3.0, 6.0, 10.0]);
    }

    #[test]
    fn budget_cap_keeps_nearest_quads_in_back_to_front_order() {
        let mut v = Vec::new();
        for i in 1..=6 {
            v.extend_from_slice(&quad_at(i as f32, i as u8));
        }
        let mut keys = Vec::new();
        let mut out = Vec::new();
        sort_transparent_quads(Vec3::ZERO, &[&v], &mut keys, &mut out, 3);
        let zs: Vec<f32> = out.chunks_exact(4).map(|q| q[0].pos[2]).collect();
        assert_eq!(zs, vec![3.0, 2.0, 1.0]);
    }
}
