use super::*;

struct RenderTarget<'a> {
    color: &'a wgpu::TextureView,
    depth_tex: &'a wgpu::Texture,
    depth: &'a wgpu::TextureView,
    size: (u32, u32),
}

struct DynamicCounts {
    crack_quads: u32,
    hand_quads: u32,
    line_count: u32,
    hud_len: usize,
    mob_quads: u32,
    particle_count: u32,
    draw_post: bool,
    draw_clouds: bool,
}

/// The left, right, bottom, top and near planes of a camera, normalised,
/// facing inward. The projection has no far plane.
fn view_planes(m: glam::Mat4) -> [Vec4; 5] {
    let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 - r2].map(|p| p / p.truncate().length())
}

/// Draw runs of quads `(slab, first quad, quads)` from one vertex arena.
fn draw_runs(rp: &mut wgpu::RenderPass<'_>, index: &wgpu::Buffer, arena: &VertexArena, runs: &[(u16, u32, u32)]) {
    rp.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
    let mut bound_slab: Option<u16> = None;
    for &(slab, first_quad, quads) in runs {
        if bound_slab != Some(slab) {
            rp.set_vertex_buffer(0, arena.slabs[slab as usize].buf.slice(..));
            bound_slab = Some(slab);
        }
        rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
    }
}

fn coalesce_runs(runs: &mut Vec<(u16, u32, u32)>) {
    if runs.len() <= 1 {
        return;
    }
    runs.sort_unstable_by_key(|&(s, q, _)| ((s as u64) << 32) | q as u64);
    let mut w = 0usize;
    for r in 1..runs.len() {
        let (ps, pq, pn) = runs[w];
        let (cs, cq, cn) = runs[r];
        if ps == cs && pq + pn == cq && pn + cn <= MAX_QUADS {
            runs[w].2 = pn + cn;
        } else {
            w += 1;
            runs[w] = runs[r];
        }
    }
    runs.truncate(w + 1);
}

fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &'static str,
    color: &'a wgpu::TextureView,
    depth: &'a wgpu::TextureView,
    clear: bool,
    ts_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load },
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load: if clear { wgpu::LoadOp::Clear(0.0) } else { wgpu::LoadOp::Load },
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: ts_writes,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl Renderer {
    pub fn read_gpu_times_ms(&self) -> Vec<f32> {
        let (Some(resolve_buf), true) = (&self.ts_resolve_buf, self.ts_slot > 0) else {
            return Vec::new();
        };
        let n = self.ts_slot;
        let byte_len = n as u64 * 256;
        let read_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ts_read"),
            size: byte_len,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        enc.copy_buffer_to_buffer(resolve_buf, 0, &read_buf, 0, byte_len);
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        read_buf.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        if rx.recv().ok().and_then(|r| r.ok()).is_none() {
            return Vec::new();
        }
        let data = read_buf.get_mapped_range(..).unwrap();
        let mut out = Vec::with_capacity(n as usize);
        let scale = self.ts_period_ns as f64 / 1_000_000.0;
        for i in 0..n as usize {
            let off = i * 256;
            let t0 = u64::from_le_bytes(data[off..off + 8].try_into().unwrap());
            let t1 = u64::from_le_bytes(data[off + 8..off + 16].try_into().unwrap());
            if t1 >= t0 {
                out.push(((t1 - t0) as f64 * scale) as f32);
            } else {
                out.push(0.0);
            }
        }
        drop(data);
        read_buf.unmap();
        out
    }

    fn upload_dynamic(&mut self, frame: &Frame) -> DynamicCounts {
        self.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&frame.uniforms));
        let crack_quads = (frame.crack.len() / 4).min(CRACK_QUADS) as u32;
        if crack_quads > 0 {
            self.queue.write_buffer(&self.crack_buf, 0, bytemuck::cast_slice(&frame.crack[..crack_quads as usize * 4]));
        }
        let hand_quads = (frame.hand.len() / 4).min(256) as u32;
        if hand_quads > 0 {
            self.queue.write_buffer(&self.hand_buf, 0, bytemuck::cast_slice(&frame.hand[..hand_quads as usize * 4]));
        }
        let line_count = frame.outline.len().min(64) as u32;
        if line_count > 0 {
            self.queue.write_buffer(&self.line_buf, 0, bytemuck::cast_slice(&frame.outline[..line_count as usize]));
        }
        if frame.hud.len() > self.hud_cap {
            self.hud_buf.destroy();
            self.hud_cap = frame.hud.len().next_power_of_two();
            self.hud_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hud"),
                size: (self.hud_cap * std::mem::size_of::<HudVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        let hud_len = frame.hud.len();
        if hud_len > 0 {
            self.queue.write_buffer(&self.hud_buf, 0, bytemuck::cast_slice(frame.hud));
        }
        if frame.mobs.len() > self.mob_cap {
            self.mob_buf.destroy();
            self.mob_cap = frame.mobs.len().next_power_of_two();
            self.mob_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mobs"),
                size: (self.mob_cap * std::mem::size_of::<Vertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        let mob_quads = (frame.mobs.len() / 4) as u32;
        if mob_quads > 0 {
            self.queue.write_buffer(&self.mob_buf, 0, bytemuck::cast_slice(frame.mobs));
        }
        let particle_count = frame.particles.len().min(MAX_PARTICLES) as u32;
        if particle_count > 0 {
            self.queue.write_buffer(&self.particle_buf, 0, bytemuck::cast_slice(&frame.particles[..particle_count as usize]));
        }
        let draw_post = frame.uniforms.fx[0] > 0.001 || frame.uniforms.fx[1] > 0.001;
        let draw_clouds = frame.uniforms.sky_fx[0] > 0.5;
        DynamicCounts { crack_quads, hand_quads, line_count, hud_len, mob_quads, particle_count, draw_post, draw_clouds }
    }

    fn cull_and_coalesce(&mut self, frame: &Frame) -> (usize, u64) {
        let planes = view_planes(frame.view_proj);
        // Horizon culling: use deeper occluder when underwater/underground, tighter above sea level.
        let rc = frame.cam.length();
        let cam_dir = frame.cam / rc.max(1e-3);
        let high_alt = rc > self.horizon_radii[0];
        let ro = if high_alt { self.horizon_radii[1] } else { self.horizon_radii[2] };
        let use_horizon = rc > ro * 1.005;
        let (theta_c, cos_tc, sin_tc) = if use_horizon {
            let ct = (ro / rc).clamp(-1.0, 1.0);
            (ct.acos(), ct, (1.0 - ct * ct).max(0.0).sqrt())
        } else {
            (0.0, 1.0, 0.0)
        };
        self.opaque_runs.clear();
        self.cutout_runs.clear();
        self.water_runs.clear();
        self.far_water_chunks.clear();
        self.near_water_chunks.clear();
        let full_water = frame.uniforms.fx[3] > 0.5;
        let sort_r = if full_water { trans::SORT_RADIUS } else { 24.0 };
        let mut drawn_chunks = 0usize;
        let mut drawn_quads = 0u64;
        for (idx, (_, c)) in self.chunks.iter().enumerate() {
            let (ctr, rad) = (c.center, c.radius);
            if planes.iter().any(|p| p.truncate().dot(ctr) + p.w <= -rad) {
                continue;
            }
            if use_horizon {
                let (h_ang, cos_h, sin_h) = if high_alt {
                    (c.horizon_ang_hi, c.cos_h_hi, c.sin_h_hi)
                } else {
                    (c.horizon_ang_lo, c.cos_h_lo, c.sin_h_lo)
                };
                if theta_c + h_ang < std::f32::consts::PI && cam_dir.dot(c.dir) < cos_tc * cos_h - sin_tc * sin_h {
                    continue;
                }
            }
            if let Some(a) = c.opaque {
                self.opaque_runs.push((a.slab, a.first_quad, a.quads));
                drawn_chunks += 1;
                drawn_quads += a.quads as u64;
            }
            if let Some(a) = c.cutout {
                self.cutout_runs.push((a.slab, a.first_quad, a.quads));
                drawn_quads += a.quads as u64;
            }
            if let Some(a) = c.water {
                let d2 = ctr.distance_squared(frame.cam);
                let limit = if c.has_pane { trans::PANE_SORT_RADIUS + rad } else { sort_r + rad };
                if !c.water_cpu.is_empty() && d2 <= limit * limit {
                    self.near_water_chunks.push(idx);
                } else {
                    self.far_water_chunks.push((!d2.max(0.0).to_bits(), a.slab, a.first_quad, a.quads));
                }
                drawn_quads += a.quads as u64;
            }
        }
        coalesce_runs(&mut self.opaque_runs);
        coalesce_runs(&mut self.cutout_runs);
        self.far_water_chunks.sort_unstable_by_key(|k| k.0);
        for &(_, s, q, n) in &self.far_water_chunks {
            if let Some(last) = self.water_runs.last_mut()
                && last.0 == s
                && last.1 + last.2 == q
                && last.2 + n <= MAX_QUADS
            {
                last.2 += n;
            } else {
                self.water_runs.push((s, q, n));
            }
        }
        if !self.near_water_chunks.is_empty() {
            let sources: Vec<&[Vertex]> = self.near_water_chunks.iter().map(|&i| self.chunks[i].1.water_cpu.as_slice()).collect();
            trans::sort_transparent_quads(frame.cam, &sources, &mut self.sort_keys, &mut self.sorted_water_verts, trans::MAX_SORTED_QUADS);
            let n = self.sorted_water_verts.len();
            if n > self.sorted_water_cap {
                self.sorted_water_buf.destroy();
                self.sorted_water_cap = n.next_power_of_two();
                self.sorted_water_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sorted_water"),
                    size: (self.sorted_water_cap * std::mem::size_of::<Vertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if n > 0 {
                self.queue.write_buffer(&self.sorted_water_buf, 0, bytemuck::cast_slice(&self.sorted_water_verts));
            }
        } else {
            self.sorted_water_verts.clear();
        }
        (drawn_chunks, drawn_quads)
    }

    fn draw_opaque_slice(&self, rp: &mut wgpu::RenderPass<'_>, slice: &[(u16, u32, u32)]) {
        rp.set_pipeline(&self.block_pipeline);
        draw_runs(rp, &self.index_buf, &self.opaque_arena, slice);
    }

    /// Plant cards, after the solid blocks so hidden ones fail the depth test early.
    fn draw_cutouts(&self, rp: &mut wgpu::RenderPass<'_>) -> u64 {
        if self.cutout_runs.is_empty() {
            return 0;
        }
        rp.set_pipeline(&self.cutout_pipeline);
        draw_runs(rp, &self.index_buf, &self.cutout_arena, &self.cutout_runs);
        self.cutout_runs.len() as u64
    }

    fn draw_coarse(&self, rp: &mut wgpu::RenderPass<'_>, coarse: &[CoarseDraw]) -> (usize, u64) {
        if coarse.is_empty() || self.coarse_slabs.is_empty() {
            return (0, 0);
        }
        rp.set_pipeline(&self.coarse_pipeline);
        rp.set_index_buffer(self.coarse_index_buf.slice(..), wgpu::IndexFormat::Uint32);
        let mut bound_slab: Option<usize> = None;
        let mut calls = 0usize;
        let mut tris = 0u64;
        for d in coarse {
            let slab_idx = d.slot as usize / COARSE_SLAB_SLOTS;
            let Some(buf) = self.coarse_slabs.get(slab_idx) else { continue };
            let local = d.slot as usize % COARSE_SLAB_SLOTS;
            if bound_slab != Some(slab_idx) {
                rp.set_vertex_buffer(0, buf.slice(..));
                bound_slab = Some(slab_idx);
            }
            rp.draw_indexed(0..d.index_count, (local * MAX_PATCH_VERTS) as i32, 0..1);
            calls += 1;
            tris += (d.index_count / 3) as u64;
        }
        (calls, tris)
    }

    fn draw_opaque_tail(
        &self,
        rp: &mut wgpu::RenderPass<'_>,
        dc: &DynamicCounts,
        coarse: &[CoarseDraw],
        drawn_chunks: &mut usize,
        drawn_quads: &mut u64,
    ) -> (usize, usize, u64) {
        let mut mob_draw = self.draw_cutouts(rp) as usize;
        if dc.mob_quads > 0 {
            let n = dc.mob_quads.min(MAX_QUADS);
            // figures and held items can show plants
            rp.set_pipeline(&self.cutout_pipeline);
            rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            rp.set_vertex_buffer(0, self.mob_buf.slice(..));
            rp.draw_indexed(0..n * 6, 0, 0..1);
            *drawn_chunks += 1;
            mob_draw += 1;
            *drawn_quads += n as u64;
        }
        let (coarse_calls, coarse_tris) = self.draw_coarse(rp, coarse);
        if dc.crack_quads > 0 {
            rp.set_pipeline(&self.crack_pipeline);
            rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            rp.set_vertex_buffer(0, self.crack_buf.slice(..));
            rp.draw_indexed(0..dc.crack_quads * 6, 0, 0..1);
        }
        (mob_draw, coarse_calls, coarse_tris)
    }

    fn draw_trans_and_ui(&self, rp: &mut wgpu::RenderPass<'_>, dc: &DynamicCounts) -> usize {
        let mut trans_calls = 0usize;
        if dc.draw_clouds {
            rp.set_pipeline(&self.cloud_pipeline);
            rp.draw(0..3, 0..1);
            trans_calls += 1;
        }
        let has_sorted = !self.sorted_water_verts.is_empty();
        if !self.water_runs.is_empty() || has_sorted {
            rp.set_pipeline(&self.water_pipeline);
            rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            let mut bound_wslab: Option<u16> = None;
            for &(slab, first_quad, quads) in &self.water_runs {
                if bound_wslab != Some(slab) {
                    rp.set_vertex_buffer(0, self.water_arena.slabs[slab as usize].buf.slice(..));
                    bound_wslab = Some(slab);
                }
                rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
                trans_calls += 1;
            }
            if has_sorted {
                let q = ((self.sorted_water_verts.len() / 4) as u32).min(MAX_QUADS);
                rp.set_vertex_buffer(0, self.sorted_water_buf.slice(..));
                rp.draw_indexed(0..q * 6, 0, 0..1);
                trans_calls += 1;
            }
        }
        if dc.particle_count > 0 {
            rp.set_pipeline(&self.particle_pipeline);
            rp.set_vertex_buffer(0, self.particle_buf.slice(..));
            rp.draw(0..6, 0..dc.particle_count);
            trans_calls += 1;
        }
        if dc.line_count > 0 {
            rp.set_pipeline(&self.line_pipeline);
            rp.set_vertex_buffer(0, self.line_buf.slice(..));
            rp.draw(0..dc.line_count, 0..1);
        }
        trans_calls
    }

    fn draw_ui_tail(&self, rp: &mut wgpu::RenderPass<'_>, dc: &DynamicCounts) {
        if dc.draw_post {
            rp.set_pipeline(&self.post_pipeline);
            rp.draw(0..3, 0..1);
        }
        if dc.hud_len > 0 {
            rp.set_pipeline(&self.hud_pipeline);
            rp.set_vertex_buffer(0, self.hud_buf.slice(..));
            rp.draw(0..dc.hud_len as u32, 0..1);
        }
    }

    fn ts_writes(&self, want: bool, begin: bool, end: bool) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        if !want || (!begin && !end) {
            return None;
        }
        self.ts_query_set.as_ref().map(|qs| wgpu::RenderPassTimestampWrites {
            query_set: qs,
            beginning_of_pass_write_index: begin.then_some(0),
            end_of_pass_write_index: end.then_some(1),
        })
    }

    fn rebuild_scene_bg(&mut self) {
        self.scene_bg = pipelines::build_scene_bind_group(
            &self.device,
            &self.scene_bgl,
            &self.shadow_res.array_view,
            &self.shadow_sampler,
            &self.scene_depth_view,
            &self.noise_view,
            &self.noise_sampler,
        );
    }

    pub(super) fn ensure_scene_depth(&mut self, w: u32, h: u32) {
        let size = (w.max(1), h.max(1));
        if self.scene_depth_size == size {
            return;
        }
        self.scene_depth_tex.destroy();
        let (t, v) = scene_depth_texture(&self.device, size.0, size.1);
        self.scene_depth_tex = t;
        self.scene_depth_view = v;
        self.scene_depth_size = size;
        self.rebuild_scene_bg();
    }

    fn ensure_shadow_resources(&mut self, quality: crate::settings::ShadowQuality) {
        if self.shadow_res.quality == quality {
            return;
        }
        self.shadow_res.texture.destroy();
        self.shadow_res = shadows::ShadowResources::new(&self.device, quality);
        self.rebuild_scene_bg();
    }

    fn encode_shadows(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &Frame, mob_quads: u32) -> usize {
        self.ensure_shadow_resources(frame.shadow.quality);
        let fit = shadows::fit_cascades(&frame.shadow);
        self.queue.write_buffer(&self.shadow_uniform_buf, 0, bytemuck::bytes_of(&fit.uniforms));
        if !fit.enabled || !frame.draw_chunks {
            return 0;
        }
        let mut calls = 0usize;
        let view = view_planes(frame.view_proj);
        let light = Vec3::from_slice(&fit.uniforms.light_dir[..3]);
        let reach = shadows::caster_reach(frame.shadow.eye.normalize_or(Vec3::Y), light);
        for c in 0..shadows::SHADOW_CASCADES {
            let planes = shadows::cascade_planes(fit.matrices[c]);
            let max_d = fit.radii[c] + reach;
            let slice = shadows::cascade_slice_planes(&view, frame.shadow.eye, frame.shadow.forward, frame.shadow.fov_y, frame.shadow.aspect, c);
            self.shadow_runs.clear();
            for (_, ch) in &self.chunks {
                let Some(a) = ch.opaque else { continue };
                let (ctr, rad) = (ch.center, ch.radius);
                if ctr.distance_squared(fit.centers[c]) > (max_d + rad) * (max_d + rad) {
                    continue;
                }
                if planes.iter().any(|p| p.truncate().dot(ctr) + p.w <= -rad) || !shadows::caster_can_shade_view(&slice, light, reach, ctr, rad) {
                    continue;
                }
                self.shadow_runs.push((a.slab, a.first_quad, a.quads));
            }
            coalesce_runs(&mut self.shadow_runs);
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_res.layer_views[c],
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_pipeline(if c == 0 { &self.shadow_c0_pipeline } else { &self.shadow_c1_pipeline });
            rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            let mut bound_slab: Option<u16> = None;
            for &(slab, first_quad, quads) in &self.shadow_runs {
                if bound_slab != Some(slab) {
                    rp.set_vertex_buffer(0, self.opaque_arena.slabs[slab as usize].buf.slice(..));
                    bound_slab = Some(slab);
                }
                rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
                calls += 1;
            }
            if mob_quads > 0 {
                let n = mob_quads.min(MAX_QUADS);
                rp.set_vertex_buffer(0, self.mob_buf.slice(..));
                rp.draw_indexed(0..n * 6, 0, 0..1);
                calls += 1;
            }
        }
        calls
    }

    fn encode_multi_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: (&wgpu::TextureView, &wgpu::TextureView),
        dc: &DynamicCounts,
        coarse: &[CoarseDraw],
        pass_cfg: (bool, u32, bool),
        stats: &mut (usize, u64),
    ) -> (usize, usize, u64) {
        let (want_ts, max_pass_quads, _) = pass_cfg;
        let mut tail = (0usize, 0usize, 0u64);
        let mut idx = 0usize;
        let mut pass_no = 0usize;
        while idx < self.opaque_runs.len() {
            let first_pass = pass_no == 0;
            let start_idx = idx;
            let mut acc = 0u32;
            while idx < self.opaque_runs.len() && (idx == start_idx || acc + self.opaque_runs[idx].2 <= max_pass_quads) {
                acc += self.opaque_runs[idx].2;
                idx += 1;
            }
            let is_last = idx == self.opaque_runs.len();
            let ts = self.ts_writes(want_ts, first_pass, is_last && !pass_cfg.2);
            let mut rp = begin_pass(encoder, "main_split", targets.0, targets.1, first_pass, ts);
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_bind_group(1, &self.scene_bg, &[]);
            if first_pass {
                rp.set_pipeline(&self.sky_pipeline);
                rp.draw(0..3, 0..1);
            }
            self.draw_opaque_slice(&mut rp, &self.opaque_runs[start_idx..idx]);
            if is_last {
                tail = self.draw_opaque_tail(&mut rp, dc, coarse, &mut stats.0, &mut stats.1);
                if !pass_cfg.2 {
                    self.draw_trans_and_ui(&mut rp, dc);
                    if dc.hand_quads == 0 {
                        self.draw_ui_tail(&mut rp, dc);
                    }
                }
            }
            pass_no += 1;
        }
        tail
    }

    fn encode(&mut self, encoder: &mut wgpu::CommandEncoder, rt: RenderTarget<'_>, frame: &Frame, record_ts: bool) {
        let RenderTarget { color, depth_tex, depth, size } = rt;
        let dc = self.upload_dynamic(frame);
        let shadow_calls = self.encode_shadows(encoder, frame, dc.mob_quads);
        let mut stats = if frame.draw_chunks {
            self.cull_and_coalesce(frame)
        } else {
            self.opaque_runs.clear();
            self.cutout_runs.clear();
            self.water_runs.clear();
            self.sorted_water_verts.clear();
            (0, 0)
        };

        let has_trans = !self.water_runs.is_empty() || !self.sorted_water_verts.is_empty();
        let split_water = (frame.uniforms.fx[3] > 0.5 && has_trans) || dc.draw_clouds;
        if split_water {
            self.ensure_scene_depth(size.0, size.1);
        }

        // Split large opaque frames (> 280k quads, e.g. orbit view) across sub-passes
        // so Metal's TBDR parameter buffer stays bounded without splitting ground frames.
        const MAX_PASS_QUADS: u32 = 280_000;
        let opaque_total_quads: u32 = self.opaque_runs.iter().map(|r| r.2).sum();
        let want_ts = record_ts && self.ts_slot < self.ts_cap && self.ts_query_set.is_some();

        let has_hand = dc.hand_quads > 0;
        let (mob_draw, coarse_calls, coarse_tris) = if opaque_total_quads <= MAX_PASS_QUADS {
            let ts = self.ts_writes(want_ts, true, !split_water && !has_hand);
            let mut rp = begin_pass(encoder, "main", color, depth, true, ts);
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_bind_group(1, &self.scene_bg, &[]);
            rp.set_pipeline(&self.sky_pipeline);
            rp.draw(0..3, 0..1);
            if !self.opaque_runs.is_empty() {
                self.draw_opaque_slice(&mut rp, &self.opaque_runs);
            }
            let tail = self.draw_opaque_tail(&mut rp, &dc, frame.coarse, &mut stats.0, &mut stats.1);
            if !split_water {
                self.draw_trans_and_ui(&mut rp, &dc);
                if !has_hand {
                    self.draw_ui_tail(&mut rp, &dc);
                }
            }
            tail
        } else {
            self.encode_multi_pass(encoder, (color, depth), &dc, frame.coarse, (want_ts, MAX_PASS_QUADS, split_water || has_hand), &mut stats)
        };

        if split_water {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: depth_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::DepthOnly,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &self.scene_depth_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::DepthOnly,
                },
                wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
            );
            let ts = self.ts_writes(want_ts, false, !has_hand);
            let mut rp = begin_pass(encoder, "main_trans", color, depth, false, ts);
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_bind_group(1, &self.scene_bg, &[]);
            self.draw_trans_and_ui(&mut rp, &dc);
            if !has_hand {
                self.draw_ui_tail(&mut rp, &dc);
            }
        }

        if has_hand {
            let ts = self.ts_writes(want_ts, false, true);
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hand_ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_bind_group(1, &self.scene_bg, &[]);
            rp.set_pipeline(&self.cutout_pipeline);
            rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            rp.set_vertex_buffer(0, self.hand_buf.slice(..));
            rp.draw_indexed(0..dc.hand_quads * 6, 0, 0..1);
            self.draw_ui_tail(&mut rp, &dc);
        }

        if want_ts
            && let (Some(qs), Some(rb)) = (&self.ts_query_set, &self.ts_resolve_buf)
        {
            encoder.resolve_query_set(qs, 0..2, rb, self.ts_slot as u64 * 256);
            self.ts_slot += 1;
        }
        let trans_calls = self.water_runs.len() + (!self.sorted_water_verts.is_empty()) as usize + dc.draw_clouds as usize;
        self.drawn_chunks = stats.0;
        self.drawn_quads = stats.1;
        self.drawn_coarse_tris = coarse_tris;
        self.draw_calls = shadow_calls
            + self.opaque_runs.len()
            + mob_draw
            + coarse_calls
            + trans_calls
            + 1
            + (dc.particle_count > 0) as usize
            + (dc.line_count > 0) as usize
            + (dc.crack_quads > 0) as usize
            + has_hand as usize
            + dc.draw_post as usize
            + (dc.hud_len > 0) as usize;
    }

    /// Render to the window (or offscreen when `uncapped` is set). Returns false if no frame was presented.
    pub fn render(&mut self, frame: &Frame) -> bool {
        autorelease_pool(|| self.render_inner(frame))
    }

    fn render_inner(&mut self, frame: &Frame) -> bool {
        let size = (self.config.width.max(1), self.config.height.max(1));
        if let Some(view) = self.offscreen_view.clone() {
            self.last_acquire_ms = 0.0;
            let t1 = std::time::Instant::now();
            let depth_tex = self.depth_tex.clone();
            let depth = self.depth_view.clone();
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            self.encode(&mut enc, RenderTarget { color: &view, depth_tex: &depth_tex, depth: &depth, size }, frame, true);
            self.queue.submit([enc.finish()]);
            self.last_encode_ms = t1.elapsed().as_secs_f32() * 1000.0;
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            return true;
        }
        let t0 = std::time::Instant::now();
        let Some(surface) = &self.surface else { return false };
        let acquired = surface.get_current_texture();
        self.last_acquire_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let t1 = std::time::Instant::now();
        let tex = match acquired {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                // still usable; reconfigure next frame
                let cfg = self.config.clone();
                let out = t;
                let view = out.texture.create_view(&wgpu::TextureViewDescriptor::default());
                let depth_tex = self.depth_tex.clone();
                let depth = self.depth_view.clone();
                let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
                self.encode(&mut enc, RenderTarget { color: &view, depth_tex: &depth_tex, depth: &depth, size }, frame, true);
                self.queue.submit([enc.finish()]);
                self.queue.present(out);
                if let Some(sf) = &self.surface {
                    sf.configure(&self.device, &cfg);
                }
                return true;
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                let cfg = self.config.clone();
                if let Some(sf) = &self.surface {
                    sf.configure(&self.device, &cfg);
                }
                return false;
            }
            _ => return false,
        };
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_tex = self.depth_tex.clone();
        let depth = self.depth_view.clone();
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.encode(&mut enc, RenderTarget { color: &view, depth_tex: &depth_tex, depth: &depth, size }, frame, true);
        self.queue.submit([enc.finish()]);
        self.last_encode_ms = t1.elapsed().as_secs_f32() * 1000.0;
        self.queue.present(tex);
        true
    }

    /// Render one frame offscreen and save it as a PNG.
    pub fn screenshot(&mut self, frame: &Frame, w: u32, h: u32, path: &str) -> Result<(), String> {
        autorelease_pool(|| self.screenshot_inner(frame, w, h, path))
    }

    fn screenshot_inner(&mut self, frame: &Frame, w: u32, h: u32, path: &str) -> Result<(), String> {
        let format = self.config.format;
        let reuse = self.offscreen_tex.is_some() && w == self.config.width && h == self.config.height;
        let tmp = (!reuse).then(|| {
            let t = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shot"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            let (dt, dv) = depth_texture(&self.device, w, h);
            (t, v, dt, dv)
        });
        let bpr = (w * 4).div_ceil(256) * 256;
        let need = (bpr * h) as u64;
        if self.shot_read_buf.as_ref().is_none_or(|(cap, _)| *cap < need) {
            if let Some((_, old)) = self.shot_read_buf.take() {
                old.destroy();
            }
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shot buf"),
                size: need,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.shot_read_buf = Some((need, buf));
        }
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let (tex, view, dtex, dview) = match &tmp {
            Some((t, v, dt, dv)) => (t.clone(), v.clone(), dt.clone(), dv.clone()),
            None => (
                self.offscreen_tex.clone().unwrap(),
                self.offscreen_view.clone().unwrap(),
                self.depth_tex.clone(),
                self.depth_view.clone(),
            ),
        };
        self.encode(&mut enc, RenderTarget { color: &view, depth_tex: &dtex, depth: &dview, size: (w, h) }, frame, false);
        let (_, buf) = self.shot_read_buf.as_ref().unwrap();
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..need).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("{e:?}"))?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("{e:?}"))?;
        let data = buf.slice(..need).get_mapped_range().map_err(|e| format!("{e:?}"))?;
        let bgra = matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let row = &data[(y * bpr) as usize..(y * bpr + w * 4) as usize];
            for px in row.chunks(4) {
                if bgra {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                } else {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
        }
        drop(data);
        buf.unmap();
        if let Some((t, _, dt, _)) = tmp {
            t.destroy();
            dt.destroy();
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        Ok(())
    }
}
