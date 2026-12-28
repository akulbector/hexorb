//! The shadow map passes: which chunks cast into each cascade, and drawing them.
use super::frame::{coalesce_runs, draw_batched, draw_quad_buf, view_planes, HorizonCull};
use super::*;

impl Renderer {
    fn ensure_shadow_resources(&mut self, quality: crate::settings::ShadowQuality) {
        if self.shadow_res.quality == quality {
            return;
        }
        self.shadow_res.texture.destroy();
        self.shadow_res = shadows::ShadowResources::new(&self.device, quality);
        self.rebuild_scene_bg();
    }

    pub(super) fn prepare_shadows(&mut self, frame: &Frame, vis_min_d: f32) -> [bool; shadows::SHADOW_CASCADES] {
        self.ensure_shadow_resources(frame.shadow.quality);
        let fit = shadows::fit_cascades(&frame.shadow);
        self.queue.write_buffer(&self.shadow_uniform_buf, 0, bytemuck::bytes_of(&fit.uniforms));
        for d in &mut self.shadow_draws {
            d.clear();
        }
        if !fit.enabled || !frame.draw_chunks {
            return [false; shadows::SHADOW_CASCADES];
        }
        let view = view_planes(frame.view_proj);
        let horizon = HorizonCull::new(frame.cam, self.horizon_radii);
        let light = Vec3::from_slice(&fit.uniforms.light_dir[..3]);
        let reach = shadows::caster_reach(frame.shadow.eye.normalize_or(Vec3::Y), light);
        let sea_r = frame.uniforms.coarse[3];
        let mut active = [false; shadows::SHADOW_CASCADES];
        for (c, act) in active.iter_mut().enumerate() {
            // If every visible chunk lies past this cascade's far split, no fragment samples it.
            if vis_min_d > fit.splits[c] + 1.0 {
                continue;
            }
            *act = true;
            let planes = shadows::cascade_planes(fit.matrices[c]);
            let max_d = fit.radii[c] + reach;
            let slice = shadows::cascade_slice_planes_far(&view, frame.shadow.eye, frame.shadow.forward, frame.shadow.fov_y, frame.shadow.aspect, c, fit.splits[c]);
            self.shadow_runs.clear();
            for (_, ch) in &self.chunks {
                if !ch.casts_shadow {
                    continue;
                }
                let Some(a) = ch.opaque else { continue };
                let (ctr, rad) = (ch.center, ch.radius);
                if sea_r > 1.0 && ctr.length() + rad < sea_r - 2.0 {
                    continue;
                }
                if horizon.hides(ch) {
                    continue;
                }
                if ctr.distance_squared(fit.centers[c]) > (max_d + rad) * (max_d + rad) {
                    continue;
                }
                if planes.iter().any(|p| p.truncate().dot(ctr) + p.w <= -rad) || !shadows::caster_can_shade_view(&slice, light, reach, ctr, rad) {
                    continue;
                }
                self.shadow_runs.push((a.slab, a.first_quad, a.quads));
            }
            coalesce_runs(&mut self.shadow_runs);
            batch::batch_slab_runs(&self.shadow_runs, BATCH_MAX_QUADS, &mut self.batch_indices, &mut self.shadow_draws[c]);
        }
        active
    }

    pub(super) fn encode_shadows(&self, encoder: &mut wgpu::CommandEncoder, mob_quads: u32, active: [bool; shadows::SHADOW_CASCADES]) -> usize {
        let mut calls = 0usize;
        let batch_ib = self.batch_idx_buf.as_ref().map(|(_, b)| b);
        for (c, &act) in active.iter().enumerate() {
            if !act {
                continue;
            }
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
            draw_batched(&mut rp, &self.index_buf, batch_ib, &self.opaque_arena, &self.shadow_draws[c]);
            calls += self.shadow_draws[c].len();
            if mob_quads > 0 {
                calls += draw_quad_buf(&mut rp, &self.index_buf, &self.mob_buf, mob_quads);
            }
        }
        calls
    }
}
