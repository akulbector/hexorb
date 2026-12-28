use super::*;

#[derive(Clone, Copy)]
pub(super) struct SlabAlloc {
    pub(super) slab: u16,
    pub(super) first_quad: u32,
    pub(super) quads: u32,
    cap_quads: u32,
}

pub(super) struct Slab {
    pub(super) buf: wgpu::Buffer,
    cap: u32,
    used: u32,
    free: Vec<(u32, u32)>,
}

pub(super) struct VertexArena {
    pub(super) slabs: Vec<Slab>,
    label: &'static str,
    slab_quads: u32,
    bulk_verts: Vec<Vertex>,
    unflushed_slabs: usize,
}

impl VertexArena {
    pub(super) fn new(label: &'static str, slab_quads: u32) -> Self {
        VertexArena { slabs: Vec::new(), label, slab_quads, bulk_verts: Vec::new(), unflushed_slabs: 0 }
    }

    fn flush_bulk_slab(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, exact_fit: bool) {
        if self.bulk_verts.is_empty() {
            return;
        }
        let used_quads = (self.bulk_verts.len() / 4) as u32;
        let cap = if exact_fit { used_quads.clamp(1024, self.slab_quads) } else { self.slab_quads };
        let byte_size = cap as u64 * 4 * std::mem::size_of::<Vertex>() as u64;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(self.label),
            size: byte_size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: true,
        });
        {
            let bytes = bytemuck::cast_slice(&self.bulk_verts);
            let mut view = buf.slice(..bytes.len() as u64).get_mapped_range_mut().expect("map slab");
            view.copy_from_slice(bytes);
        }
        buf.unmap();
        self.slabs.push(Slab { buf, cap, used: used_quads, free: Vec::new() });
        self.bulk_verts.clear();
        self.unflushed_slabs += 1;
        if exact_fit || self.unflushed_slabs >= 2 {
            queue.submit([]);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            self.unflushed_slabs = 0;
        }
    }

    pub(super) fn alloc_bulk(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, verts: &[Vertex]) -> Option<SlabAlloc> {
        let quads = (verts.len() / 4) as u32;
        if quads == 0 {
            return None;
        }
        let quads = quads.min(self.slab_quads);
        let cur_quads = (self.bulk_verts.len() / 4) as u32;
        if cur_quads + quads > self.slab_quads {
            self.flush_bulk_slab(device, queue, false);
        }
        let slab_idx = self.slabs.len();
        let first_quad = (self.bulk_verts.len() / 4) as u32;
        self.bulk_verts.extend_from_slice(&verts[..quads as usize * 4]);
        Some(SlabAlloc { slab: slab_idx as u16, first_quad, quads, cap_quads: quads })
    }

    pub(super) fn finish_bulk(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.flush_bulk_slab(device, queue, true);
        if self.unflushed_slabs > 0 {
            queue.submit([]);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            self.unflushed_slabs = 0;
        }
        self.bulk_verts.shrink_to_fit();
    }

    pub(super) fn alloc_and_write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, verts: &[Vertex]) -> Option<SlabAlloc> {
        let quads = (verts.len() / 4) as u32;
        if quads == 0 {
            return None;
        }
        let quads = quads.min(self.slab_quads);
        // 1. Try free list: prefer lowest-index slab first (best-fit within that slab)
        // so live chunks pack toward front slabs and trailing slabs can empty and be freed.
        let mut best: Option<(usize, usize, u32)> = None;
        for (si, s) in self.slabs.iter().enumerate() {
            for (fi, &(_, len)) in s.free.iter().enumerate() {
                if len >= quads && best.is_none_or(|(_, _, bl)| len < bl) {
                    best = Some((si, fi, len));
                    if len == quads {
                        break;
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        let (slab_idx, first_quad, cap_quads) = if let Some((si, fi, len)) = best {
            let s = &mut self.slabs[si];
            let (start, _) = s.free.remove(fi);
            if len - quads >= 64 {
                s.free.insert(fi, (start + quads, len - quads));
                (si, start, quads)
            } else {
                (si, start, len)
            }
        } else if let Some((si, start)) = self
            .slabs
            .iter_mut()
            .enumerate()
            .find_map(|(si, s)| (s.used + quads <= s.cap).then(|| { let st = s.used; s.used += quads; (si, st) }))
        {
            (si, start, quads)
        } else {
            let cap = self.slab_quads;
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: cap as u64 * 4 * std::mem::size_of::<Vertex>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let si = self.slabs.len();
            self.slabs.push(Slab { buf, cap, used: quads, free: Vec::new() });
            (si, 0, quads)
        };
        let byte_off = first_quad as u64 * 4 * std::mem::size_of::<Vertex>() as u64;
        queue.write_buffer(&self.slabs[slab_idx].buf, byte_off, bytemuck::cast_slice(&verts[..quads as usize * 4]));
        Some(SlabAlloc { slab: slab_idx as u16, first_quad, quads, cap_quads })
    }

    pub(super) fn free(&mut self, a: SlabAlloc) {
        let s = &mut self.slabs[a.slab as usize];
        let start = a.first_quad;
        let mut len = a.cap_quads;
        let pos = s.free.partition_point(|&(fs, _)| fs < start);
        if pos < s.free.len() && start + len == s.free[pos].0 {
            len += s.free[pos].1;
            s.free.remove(pos);
        }
        if pos > 0 && s.free[pos - 1].0 + s.free[pos - 1].1 == start {
            s.free[pos - 1].1 += len;
        } else {
            s.free.insert(pos, (start, len));
        }
        if let Some(&(fs, fl)) = s.free.last()
            && fs + fl == s.used
        {
            s.used = fs;
            s.free.pop();
        }
        // Keep one spare trailing empty slab so streaming flight does not thrash buffer create/destroy.
        while self.slabs.len() > 2
            && self.slabs[self.slabs.len() - 1].used == 0
            && self.slabs[self.slabs.len() - 1].free.is_empty()
            && self.slabs[self.slabs.len() - 2].used == 0
            && self.slabs[self.slabs.len() - 2].free.is_empty()
        {
            if let Some(slab) = self.slabs.pop() {
                slab.buf.destroy();
            }
        }
    }

    pub(super) fn clear_all(&mut self) {
        for slab in self.slabs.drain(..) {
            slab.buf.destroy();
        }
        self.bulk_verts = Vec::new();
    }
}

impl Renderer {
    /// Get ready to draw a planet of `spec`.
    pub fn set_planet(&mut self, spec: &crate::planet::PlanetSpec) {
        let sea = spec.sea_level;
        self.horizon_radii = [spec.layer_radius(sea + 1), spec.layer_radius(sea - 4), spec.layer_radius(sea - 28)];
    }

    pub fn unload_all(&mut self) {
        self.chunks.clear();
        self.chunk_pos.clear();
        self.total_quads = 0;
        self.opaque_arena.clear_all();
        self.cutout_arena.clear_all();
        self.water_arena.clear_all();
        for buf in self.coarse_slabs.drain(..) {
            buf.destroy();
        }
        if let Some((_, buf)) = self.coarse_batch_buf.take() {
            buf.destroy();
        }
        self.coarse_sig.clear();
        self.coarse_batch_draws.clear();
        self.coarse_batch_indices.clear();
        self.coarse_batch_tris = 0;
    }

    /// Write one coarse terrain patch's vertices into its fixed-stride GPU slot.
    /// Coarse slabs are created lazily so Small and Standard worlds allocate zero bytes.
    pub fn upload_coarse_patch(&mut self, slot: u32, verts: &[CoarseVertex]) {
        if verts.is_empty() {
            return;
        }
        let slab_idx = slot as usize / COARSE_SLAB_SLOTS;
        let local = slot as usize % COARSE_SLAB_SLOTS;
        let stride_bytes = (MAX_PATCH_VERTS * std::mem::size_of::<CoarseVertex>()) as u64;
        while self.coarse_slabs.len() <= slab_idx {
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("coarse_slab"),
                size: COARSE_SLAB_SLOTS as u64 * stride_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.coarse_slabs.push(buf);
        }
        let n = verts.len().min(MAX_PATCH_VERTS);
        self.queue.write_buffer(&self.coarse_slabs[slab_idx], local as u64 * stride_bytes, bytemuck::cast_slice(&verts[..n]));
    }

    pub fn coarse_slab_count(&self) -> usize {
        self.coarse_slabs.len()
    }

    pub fn unload_chunk(&mut self, key: ChunkKey) {
        let Some(pos) = self.chunk_pos.remove(&(key.id() as u32)) else { return };
        let (_, old) = self.chunks.swap_remove(pos as usize);
        if let Some(&(moved, _)) = self.chunks.get(pos as usize) {
            self.chunk_pos.insert(moved, pos);
        }
        if let Some(m) = old.opaque {
            self.total_quads -= m.quads as u64;
            self.opaque_arena.free(m);
        }
        if let Some(m) = old.cutout {
            self.total_quads -= m.quads as u64;
            self.cutout_arena.free(m);
        }
        if let Some(m) = old.water {
            self.total_quads -= m.quads as u64;
            self.water_arena.free(m);
        }
    }

    fn store_chunk_meta(&mut self, id: usize, [opaque, cutout, water]: [Option<SlabAlloc>; 3], mesh: MeshData) {
        if opaque.is_none() && water.is_none() && cutout.is_none() {
            return;
        }
        for m in [opaque, cutout].into_iter().flatten() {
            self.total_quads += m.quads as u64;
        }
        if let Some(m) = water {
            self.total_quads += m.quads as u64;
        }
        let ro_lo = self.horizon_radii[2];
        let theta_lo = if mesh.max_r > ro_lo { (ro_lo / mesh.max_r).clamp(-1.0, 1.0).acos() } else { 0.0 };
        let horizon_ang_lo = (theta_lo + mesh.ang_r).min(std::f32::consts::PI);
        let (sin_h_lo, cos_h_lo) = horizon_ang_lo.sin_cos();

        let ro_hi = self.horizon_radii[1];
        let theta_hi = if mesh.max_r > ro_hi { (ro_hi / mesh.max_r).clamp(-1.0, 1.0).acos() } else { 0.0 };
        let horizon_ang_hi = (theta_hi + mesh.ang_r).min(std::f32::consts::PI);
        let (sin_h_hi, cos_h_hi) = horizon_ang_hi.sin_cos();

        let water_mat = crate::world::WATER.material();
        let has_pane = mesh.water.iter().step_by(4).any(|v| crate::defs::looks::unpack_material(v.data) != water_mat);
        let dir = mesh.center.normalize_or(Vec3::Y);
        let chunk = GpuChunk {
            opaque,
            cutout,
            water,
            // only near chunks are ever sorted; far ones draw from the GPU copy alone
            water_cpu: if has_pane || mesh.near { mesh.water.into_boxed_slice().into_vec() } else { Vec::new() },
            has_pane,
            casts_shadow: mesh.casts_shadow,
            center: mesh.center,
            radius: mesh.radius,
            dir,
            horizon_ang_lo,
            cos_h_lo,
            sin_h_lo,
            horizon_ang_hi,
            cos_h_hi,
            sin_h_hi,
        };
        match self.chunk_pos.get(&(id as u32)) {
            Some(&pos) => self.chunks[pos as usize].1 = chunk,
            None => {
                self.chunk_pos.insert(id as u32, self.chunks.len() as u32);
                self.chunks.push((id as u32, chunk));
            }
        }
    }

    pub fn upload_chunk_bulk(&mut self, key: ChunkKey, mesh: MeshData) {
        let id = key.id();
        let opaque = self.opaque_arena.alloc_bulk(&self.device, &self.queue, &mesh.opaque);
        let cutout = self.cutout_arena.alloc_bulk(&self.device, &self.queue, &mesh.cutout);
        let water = self.water_arena.alloc_bulk(&self.device, &self.queue, &mesh.water);
        self.store_chunk_meta(id, [opaque, cutout, water], mesh);
    }

    pub fn finish_bulk_upload(&mut self) {
        self.opaque_arena.finish_bulk(&self.device, &self.queue);
        self.cutout_arena.finish_bulk(&self.device, &self.queue);
        self.water_arena.finish_bulk(&self.device, &self.queue);
    }

    pub fn finish_transfers(&self) {
        autorelease_pool(|| {
            self.queue.submit([]);
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        });
    }

    pub fn upload_chunk(&mut self, key: ChunkKey, mesh: MeshData) {
        self.unload_chunk(key);
        let id = key.id();
        let opaque = self.opaque_arena.alloc_and_write(&self.device, &self.queue, &mesh.opaque);
        let cutout = self.cutout_arena.alloc_and_write(&self.device, &self.queue, &mesh.cutout);
        let water = self.water_arena.alloc_and_write(&self.device, &self.queue, &mesh.water);
        self.store_chunk_meta(id, [opaque, cutout, water], mesh);
    }

    pub fn slab_counts(&self) -> (usize, usize) {
        (self.opaque_arena.slabs.len(), self.water_arena.slabs.len())
    }

    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    pub fn layer_stats(&self) -> [(usize, u64, u64); crate::mesh::MAX_CHUNKS_Y] {
        let mut out = [(0usize, 0u64, 0u64); crate::mesh::MAX_CHUNKS_Y];
        for (id, c) in &self.chunks {
            let cy = *id as usize % crate::mesh::MAX_CHUNKS_Y;
            out[cy].0 += 1;
            for m in [&c.opaque, &c.cutout].into_iter().flatten() {
                out[cy].1 += m.quads as u64;
            }
            if let Some(m) = &c.water {
                out[cy].2 += m.quads as u64;
            }
        }
        out
    }
}
