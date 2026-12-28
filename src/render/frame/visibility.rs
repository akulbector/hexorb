use super::*;

pub(crate) struct HorizonCull {
    cam_dir: Vec3,
    high_alt: bool,
    active: bool,
    theta_c: f32,
    cos_tc: f32,
    sin_tc: f32,
}

impl HorizonCull {
    pub(crate) fn new(cam: Vec3, horizon_radii: [f32; 3]) -> Self {
        let rc = cam.length();
        let cam_dir = cam / rc.max(1e-3);
        let high_alt = rc > horizon_radii[0];
        let ro = if high_alt { horizon_radii[1] } else { horizon_radii[2] };
        let active = rc > ro * 1.005;
        let (theta_c, cos_tc, sin_tc) = if active {
            let ct = (ro / rc).clamp(-1.0, 1.0);
            (ct.acos(), ct, (1.0 - ct * ct).max(0.0).sqrt())
        } else {
            (0.0, 1.0, 0.0)
        };
        Self { cam_dir, high_alt, active, theta_c, cos_tc, sin_tc }
    }

    pub(crate) fn hides(&self, c: &GpuChunk) -> bool {
        if !self.active {
            return false;
        }
        let (h_ang, cos_h, sin_h) = if self.high_alt {
            (c.horizon_ang_hi, c.cos_h_hi, c.sin_h_hi)
        } else {
            (c.horizon_ang_lo, c.cos_h_lo, c.sin_h_lo)
        };
        self.theta_c + h_ang < std::f32::consts::PI && self.cam_dir.dot(c.dir) < self.cos_tc * cos_h - self.sin_tc * sin_h
    }
}

impl Renderer {
    fn sort_and_upload_near_water(&mut self, cam: Vec3) {
        if self.near_water_chunks.is_empty() {
            self.sorted_water_verts.clear();
            return;
        }
        let chunks = &self.chunks;
        let near = &self.near_water_chunks;
        trans::sort_transparent_by(
            cam,
            near.len(),
            |si| chunks[near[si]].1.water_cpu.as_slice(),
            &mut self.sort_keys,
            &mut self.sorted_water_verts,
            trans::MAX_SORTED_QUADS,
        );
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
    }

    pub(super) fn cull_and_coalesce(&mut self, frame: &Frame) -> (usize, u64, f32) {
        let planes = view_planes(frame.view_proj);
        let horizon = HorizonCull::new(frame.cam, self.horizon_radii);
        // inside out, every chunk is in view of the centre and none is
        // behind a horizon, and the frustum holds the chunks' images
        let hollow = frame.uniforms.hollow[3];
        self.opaque_runs.clear();
        self.cutout_runs.clear();
        self.water_runs.clear();
        self.far_water_chunks.clear();
        self.near_water_chunks.clear();
        let sort_r = if frame.uniforms.fx[3] > 0.5 { trans::SORT_RADIUS } else { 24.0 };
        let mut drawn_chunks = 0usize;
        let mut drawn_quads = 0u64;
        let mut vis_min_d = f32::INFINITY;
        for (idx, (_, c)) in self.chunks.iter().enumerate() {
            let hidden = if hollow > 0.0 {
                hollow::invert_sphere(c.center, c.radius, hollow).is_some_and(|(ctr, rad)| planes.iter().any(|p| p.truncate().dot(ctr) + p.w <= -rad))
            } else {
                planes.iter().any(|p| p.truncate().dot(c.center) + p.w <= -c.radius) || horizon.hides(c)
            };
            if hidden {
                continue;
            }
            let ctr = c.center;
            let rad = c.radius;
            let d2 = ctr.distance_squared(frame.cam);
            let near_d = (d2.sqrt() - rad).max(0.0);
            if near_d < vis_min_d {
                vis_min_d = near_d;
            }
            if let Some(a) = c.opaque {
                self.opaque_runs.push((a.slab, a.first_quad, a.quads));
                drawn_chunks += 1;
                drawn_quads += a.quads as u64;
            }
            if let Some(a) = c.cutout {
                // Skip far plant/kelp cutout chunks where small crossed blades are invisible
                // (tighter underwater where ocean fog hides distant sea plants completely).
                let sea_r = frame.uniforms.coarse[3];
                let under_sea = ctr.length_squared() < sea_r * sea_r;
                let max_d = if under_sea { 64.0 + rad } else { 84.0 + rad };
                if hollow > 0.0 || d2 <= max_d * max_d {
                    self.cutout_runs.push((a.slab, a.first_quad, a.quads));
                    drawn_quads += a.quads as u64;
                }
            }
            if let Some(a) = c.water {
                let limit = if c.has_pane { trans::PANE_SORT_RADIUS + rad } else { sort_r + rad };
                if !c.water_cpu.is_empty() && d2 <= limit * limit {
                    self.near_water_chunks.push(idx);
                } else {
                    // Quantize distance into ~6% bands so far ocean chunks sharing a slab
                    // coalesce and batch instead of issuing one draw call per chunk.
                    let band = (!d2.max(0.0).to_bits()) >> 20;
                    self.far_water_chunks.push((band, a.slab, a.first_quad, a.quads));
                }
                drawn_quads += a.quads as u64;
            }
        }
        coalesce_runs(&mut self.opaque_runs);
        coalesce_runs(&mut self.cutout_runs);
        self.far_water_chunks.sort_unstable_by_key(|&(b, s, q, _)| ((b as u64) << 48) | ((s as u64) << 32) | q as u64);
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
        self.sort_and_upload_near_water(frame.cam);
        (drawn_chunks, drawn_quads, vis_min_d)
    }
}
