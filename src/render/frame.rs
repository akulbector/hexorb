use super::*;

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

    fn encode(&mut self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, depth: &wgpu::TextureView, frame: &Frame, record_ts: bool) {
        self.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&frame.uniforms));
        let crack_quads = (frame.crack.len() / 4).min(CRACK_QUADS) as u32;
        if crack_quads > 0 {
            self.queue.write_buffer(&self.crack_buf, 0, bytemuck::cast_slice(&frame.crack[..crack_quads as usize * 4]));
        }
        let line_count = frame.outline.len().min(64) as u32;
        if line_count > 0 {
            self.queue.write_buffer(&self.line_buf, 0, bytemuck::cast_slice(&frame.outline[..line_count as usize]));
        }
        if frame.hud.len() > self.hud_cap {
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

        // frustum planes (4 side planes + near plane; far plane is at infinity)
        let m = frame.view_proj;
        let r0 = m.row(0);
        let r1 = m.row(1);
        let r2 = m.row(2);
        let r3 = m.row(3);
        let planes: [Vec4; 5] = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 - r2].map(|p| p / p.truncate().length());
        // Horizon culling: use deeper occluder when underwater/underground, tighter occluder above sea level.
        let rc = frame.cam.length();
        let cam_dir = frame.cam / rc.max(1e-3);
        let high_alt = rc > planet::layer_radius(planet::SEA_LEVEL + 1);
        let ro = if high_alt {
            planet::layer_radius(planet::SEA_LEVEL - 4)
        } else {
            planet::layer_radius(planet::SEA_LEVEL - 28)
        };
        let use_horizon = rc > ro * 1.005;
        let (theta_c, cos_tc, sin_tc) = if use_horizon {
            let ct = (ro / rc).clamp(-1.0, 1.0);
            (ct.acos(), ct, (1.0 - ct * ct).max(0.0).sqrt())
        } else {
            (0.0, 1.0, 0.0)
        };
        self.opaque_runs.clear();
        self.water_runs.clear();
        let mut drawn_chunks = 0usize;
        let mut drawn_quads = 0u64;
        for &id in &self.loaded_ids {
            let Some(c) = &self.chunks[id as usize] else { continue };
            let ctr = c.center;
            let rad = c.radius;
            if planes[0].truncate().dot(ctr) + planes[0].w <= -rad
                || planes[1].truncate().dot(ctr) + planes[1].w <= -rad
                || planes[2].truncate().dot(ctr) + planes[2].w <= -rad
                || planes[3].truncate().dot(ctr) + planes[3].w <= -rad
                || planes[4].truncate().dot(ctr) + planes[4].w <= -rad
            {
                continue;
            }
            if use_horizon {
                let (h_ang, cos_h, sin_h) = if high_alt {
                    (c.horizon_ang_hi, c.cos_h_hi, c.sin_h_hi)
                } else {
                    (c.horizon_ang_lo, c.cos_h_lo, c.sin_h_lo)
                };
                let lim = theta_c + h_ang;
                if lim < std::f32::consts::PI {
                    let cos_lim = cos_tc * cos_h - sin_tc * sin_h;
                    if cam_dir.dot(c.dir) < cos_lim {
                        continue;
                    }
                }
            }
            if let Some(a) = c.opaque {
                self.opaque_runs.push((a.slab, a.first_quad, a.quads));
                drawn_chunks += 1;
                drawn_quads += a.quads as u64;
            }
            if let Some(a) = c.water {
                self.water_runs.push((a.slab, a.first_quad, a.quads));
                drawn_quads += a.quads as u64;
            }
        }
        // Sort by (slab, first_quad) and coalesce adjacent visible chunks into single draws
        let coalesce = |runs: &mut Vec<(u16, u32, u32)>| {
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
        };
        coalesce(&mut self.opaque_runs);
        coalesce(&mut self.water_runs);

        // Split large opaque frames (> 280k quads, e.g. orbit view) across sub-passes
        // so Metal's TBDR parameter buffer stays bounded without splitting ground frames.
        const MAX_PASS_QUADS: u32 = 280_000;
        let opaque_total_quads: u32 = self.opaque_runs.iter().map(|r| r.2).sum();
        let multi_pass = opaque_total_quads > MAX_PASS_QUADS;
        let want_ts = record_ts && self.ts_slot < self.ts_cap && self.ts_query_set.is_some();

        let mut mob_draw = 0usize;
        if !multi_pass {
            let ts_writes = if want_ts {
                self.ts_query_set.as_ref().map(|qs| wgpu::RenderPassTimestampWrites {
                    query_set: qs,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                })
            } else {
                None
            };
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_pipeline(&self.sky_pipeline);
            rp.draw(0..3, 0..1);

            rp.set_pipeline(&self.block_pipeline);
            rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            let mut bound_slab: Option<u16> = None;
            for &(slab, first_quad, quads) in &self.opaque_runs {
                if bound_slab != Some(slab) {
                    rp.set_vertex_buffer(0, self.opaque_arena.slabs[slab as usize].buf.slice(..));
                    bound_slab = Some(slab);
                }
                rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
            }
            if mob_quads > 0 {
                rp.set_vertex_buffer(0, self.mob_buf.slice(..));
                rp.draw_indexed(0..mob_quads.min(MAX_QUADS) * 6, 0, 0..1);
                drawn_chunks += 1;
                mob_draw = 1;
                drawn_quads += mob_quads.min(MAX_QUADS) as u64;
            }
            if crack_quads > 0 {
                rp.set_pipeline(&self.crack_pipeline);
                rp.set_vertex_buffer(0, self.crack_buf.slice(..));
                rp.draw_indexed(0..crack_quads * 6, 0, 0..1);
            }
            rp.set_pipeline(&self.water_pipeline);
            let mut bound_wslab: Option<u16> = None;
            for &(slab, first_quad, quads) in &self.water_runs {
                if bound_wslab != Some(slab) {
                    rp.set_vertex_buffer(0, self.water_arena.slabs[slab as usize].buf.slice(..));
                    bound_wslab = Some(slab);
                }
                rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
            }
            if line_count > 0 {
                rp.set_pipeline(&self.line_pipeline);
                rp.set_vertex_buffer(0, self.line_buf.slice(..));
                rp.draw(0..line_count, 0..1);
            }
            if hud_len > 0 {
                rp.set_pipeline(&self.hud_pipeline);
                rp.set_vertex_buffer(0, self.hud_buf.slice(..));
                rp.draw(0..hud_len as u32, 0..1);
            }
        } else {
            let mut idx = 0usize;
            let mut pass_no = 0usize;
            while idx < self.opaque_runs.len() {
                let first_pass = pass_no == 0;
                let mut acc = 0u32;
                let start_idx = idx;
                while idx < self.opaque_runs.len() && (idx == start_idx || acc + self.opaque_runs[idx].2 <= MAX_PASS_QUADS) {
                    acc += self.opaque_runs[idx].2;
                    idx += 1;
                }
                let is_last = idx == self.opaque_runs.len();
                let ts_writes = if want_ts && (first_pass || is_last) {
                    self.ts_query_set.as_ref().map(|qs| wgpu::RenderPassTimestampWrites {
                        query_set: qs,
                        beginning_of_pass_write_index: if first_pass { Some(0) } else { None },
                        end_of_pass_write_index: if is_last { Some(1) } else { None },
                    })
                } else {
                    None
                };
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("main_split"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if first_pass { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: Some(wgpu::Operations {
                            load: if first_pass { wgpu::LoadOp::Clear(0.0) } else { wgpu::LoadOp::Load },
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: ts_writes,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                rp.set_bind_group(0, &self.bind_group, &[]);
                if first_pass {
                    rp.set_pipeline(&self.sky_pipeline);
                    rp.draw(0..3, 0..1);
                }
                rp.set_pipeline(&self.block_pipeline);
                rp.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                let mut bound_slab: Option<u16> = None;
                for &(slab, first_quad, quads) in &self.opaque_runs[start_idx..idx] {
                    if bound_slab != Some(slab) {
                        rp.set_vertex_buffer(0, self.opaque_arena.slabs[slab as usize].buf.slice(..));
                        bound_slab = Some(slab);
                    }
                    rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
                }
                if is_last {
                    if mob_quads > 0 {
                        rp.set_vertex_buffer(0, self.mob_buf.slice(..));
                        rp.draw_indexed(0..mob_quads.min(MAX_QUADS) * 6, 0, 0..1);
                        drawn_chunks += 1;
                        mob_draw = 1;
                        drawn_quads += mob_quads.min(MAX_QUADS) as u64;
                    }
                    if crack_quads > 0 {
                        rp.set_pipeline(&self.crack_pipeline);
                        rp.set_vertex_buffer(0, self.crack_buf.slice(..));
                        rp.draw_indexed(0..crack_quads * 6, 0, 0..1);
                    }
                    rp.set_pipeline(&self.water_pipeline);
                    let mut bound_wslab: Option<u16> = None;
                    for &(slab, first_quad, quads) in &self.water_runs {
                        if bound_wslab != Some(slab) {
                            rp.set_vertex_buffer(0, self.water_arena.slabs[slab as usize].buf.slice(..));
                            bound_wslab = Some(slab);
                        }
                        rp.draw_indexed(0..quads * 6, (first_quad * 4) as i32, 0..1);
                    }
                    if line_count > 0 {
                        rp.set_pipeline(&self.line_pipeline);
                        rp.set_vertex_buffer(0, self.line_buf.slice(..));
                        rp.draw(0..line_count, 0..1);
                    }
                    if hud_len > 0 {
                        rp.set_pipeline(&self.hud_pipeline);
                        rp.set_vertex_buffer(0, self.hud_buf.slice(..));
                        rp.draw(0..hud_len as u32, 0..1);
                    }
                }
                pass_no += 1;
            }
        }
        if want_ts {
            if let (Some(qs), Some(rb)) = (&self.ts_query_set, &self.ts_resolve_buf) {
                encoder.resolve_query_set(qs, 0..2, rb, self.ts_slot as u64 * 256);
                self.ts_slot += 1;
            }
        }
        self.drawn_chunks = drawn_chunks;
        self.drawn_quads = drawn_quads;
        self.draw_calls = self.opaque_runs.len()
            + mob_draw
            + self.water_runs.len()
            + 1
            + (line_count > 0) as usize
            + (crack_quads > 0) as usize
            + (hud_len > 0) as usize;
    }

    /// Render to the window (or offscreen when `uncapped` is set). Returns false if no frame was presented.
    pub fn render(&mut self, frame: &Frame) -> bool {
        if let Some(view) = self.offscreen_view.clone() {
            self.last_acquire_ms = 0.0;
            let t1 = std::time::Instant::now();
            let depth = self.depth_view.clone();
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            self.encode(&mut enc, &view, &depth, frame, true);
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
                let depth = self.depth_view.clone();
                let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
                self.encode(&mut enc, &view, &depth, frame, true);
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
        let depth = self.depth_view.clone();
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.encode(&mut enc, &view, &depth, frame, true);
        self.queue.submit([enc.finish()]);
        self.last_encode_ms = t1.elapsed().as_secs_f32() * 1000.0;
        self.queue.present(tex);
        true
    }

    /// Render one frame offscreen and save it as a PNG.
    pub fn screenshot(&mut self, frame: &Frame, w: u32, h: u32, path: &str) -> Result<(), String> {
        let format = self.config.format;
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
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
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = depth_texture(&self.device, w, h);
        let bpr = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot buf"),
            size: (bpr * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.encode(&mut enc, &view, &depth, frame, false);
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("{e:?}"))?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("{e:?}"))?;
        let data = buf.get_mapped_range(..).map_err(|e| format!("{e:?}"))?;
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
        buf.destroy();
        tex.destroy();
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        Ok(())
    }
}
