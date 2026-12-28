//! wgpu renderer: sky, chunk meshes, water, selection box and HUD.

use crate::coarse::{CoarseDraw, CoarseVertex, MAX_PATCH_VERTS};
use crate::mesh::{ChunkKey, MeshData, Vertex};
use crate::particles::{ParticleInstance, MAX_PARTICLES};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

mod batch;
mod buffers;
mod capture;
pub(crate) use capture::write_png;
mod frame;
mod pipelines;
mod shadow_pass;
pub mod hollow;
pub mod shadows;
pub mod trans;

use batch::{BatchDraw, BATCH_MAX_QUADS};
use buffers::{SlabAlloc, VertexArena};
pub use shadows::{ShadowUniforms, ShadowView};

const SLAB_QUADS: u32 = 65_536; // 5 MB per opaque slab (262,144 x 20B vertices)
const CUTOUT_SLAB_QUADS: u32 = 16_384; // 1.25 MB per cutout slab
const WATER_SLAB_QUADS: u32 = 32_768; // 2.5 MB per water slab
const COARSE_SLAB_SLOTS: usize = 159; // 1.56 MB per coarse slab (65,349 verts, fits in u16; 6 slabs = 954 slots = 9.4 MB max)
const MAX_QUADS: u32 = SLAB_QUADS;
const CRACK_QUADS: usize = 16;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Uniforms {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub cam: [f32; 4],
    pub sun: [f32; 4],
    pub moon: [f32; 4],
    pub params: [f32; 4],
    pub fog_tint: [f32; 4],
    pub coarse: [f32; 4],
    pub fx: [f32; 4],
    pub sky_fx: [f32; 4],
    /// x: 1 under a realm's vault, 0 under open sky; y: brightness of the
    /// vault's glowing seams
    pub realm: [f32; 4],
    /// xyz: the camera in the inside-out picture of a hollow realm; w: the
    /// inversion constant, 0 when the realm is drawn as stored (hollow.rs)
    pub hollow: [f32; 4],
    /// x: camera underwater depth (blocks below sea surface), y: wind gust
    /// strength (0..1), z: lightning flash (0..1), w: local fog bank density (0..1)
    pub atm_fx: [f32; 4],
    /// rgb: linear fog bank / sand haze tint, w: atmosphere full (1) or simple (0)
    pub fog_bank: [f32; 4],
    pub lights: [[f32; 4]; 8],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct HudVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MapVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub shade: f32,
}

pub struct MapDraw<'a> {
    pub verts: [MapVertex; 4],
    pub rgba: &'a [u8],
}

struct GpuChunk {
    opaque: Option<SlabAlloc>,
    cutout: Option<SlabAlloc>,
    water: Option<SlabAlloc>,
    /// CPU copy of translucent quads for exact near/pane back-to-front sorting;
    /// empty for far chunks of water alone, which are never sorted.
    water_cpu: Vec<Vertex>,
    /// True if any quad in `water_cpu` is a non-water see-through block (glass/window).
    has_pane: bool,
    casts_shadow: bool,
    center: Vec3,
    radius: f32,
    dir: Vec3,
    horizon_ang_lo: f32,
    cos_h_lo: f32,
    sin_h_lo: f32,
    horizon_ang_hi: f32,
    cos_h_hi: f32,
    sin_h_hi: f32,
}

pub struct Renderer {
    /// None when running headless (no window at all)
    pub surface: Option<wgpu::Surface<'static>>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    scene_depth_tex: wgpu::Texture,
    scene_depth_view: wgpu::TextureView,
    scene_depth_size: (u32, u32),
    offscreen_tex: Option<wgpu::Texture>,
    offscreen_view: Option<wgpu::TextureView>,
    shot_read_buf: Option<(u64, wgpu::Buffer)>,
    uniform_buf: wgpu::Buffer,
    shadow_uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    scene_bgl: wgpu::BindGroupLayout,
    scene_bg: wgpu::BindGroup,
    shadow_sampler: wgpu::Sampler,
    noise_view: wgpu::TextureView,
    noise_sampler: wgpu::Sampler,
    shadow_res: shadows::ShadowResources,
    shadow_c0_pipeline: wgpu::RenderPipeline,
    shadow_c1_pipeline: wgpu::RenderPipeline,
    block_pipeline: wgpu::RenderPipeline,
    /// like `block_pipeline`, with gaps cut out of plant cards
    cutout_pipeline: wgpu::RenderPipeline,
    coarse_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    cloud_pipeline: wgpu::RenderPipeline,
    particle_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    crack_pipeline: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,
    hud_pipeline: wgpu::RenderPipeline,
    map_pipeline: wgpu::RenderPipeline,
    map_tex: wgpu::Texture,
    map_bg: wgpu::BindGroup,
    map_vb: wgpu::Buffer,
    has_map: bool,
    index_buf: wgpu::Buffer,
    coarse_template: Vec<u16>,
    coarse_slabs: Vec<wgpu::Buffer>,
    coarse_sig: Vec<(u32, u32)>,
    coarse_batch_indices: Vec<u16>,
    coarse_batch_draws: Vec<(u16, u32, u32)>,
    coarse_batch_tris: u64,
    coarse_batch_buf: Option<(usize, wgpu::Buffer)>,
    batch_indices: Vec<u32>,
    batch_idx_buf: Option<(usize, wgpu::Buffer)>,
    line_buf: wgpu::Buffer,
    hud_buf: wgpu::Buffer,
    hud_cap: usize,
    mob_buf: wgpu::Buffer,
    crack_buf: wgpu::Buffer,
    hand_buf: wgpu::Buffer,
    particle_buf: wgpu::Buffer,
    sorted_water_buf: wgpu::Buffer,
    sorted_water_cap: usize,
    mob_cap: usize,
    /// meshes on the GPU, packed so drawing walks one list, with their chunk ids
    chunks: Vec<(u32, GpuChunk)>,
    /// place of each chunk id in `chunks`
    chunk_pos: std::collections::HashMap<u32, u32>,
    /// radii of the layers that hide what is behind the horizon: just above
    /// the sea, a little below it and deep below it
    horizon_radii: [f32; 3],
    opaque_arena: VertexArena,
    cutout_arena: VertexArena,
    water_arena: VertexArena,
    opaque_runs: Vec<(u16, u32, u32)>,
    cutout_runs: Vec<(u16, u32, u32)>,
    water_runs: Vec<(u16, u32, u32)>,
    shadow_draws: [Vec<BatchDraw>; 2],
    opaque_draws: Vec<BatchDraw>,
    cutout_draws: Vec<BatchDraw>,
    water_draws: Vec<BatchDraw>,
    far_water_chunks: Vec<(u32, u16, u32, u32)>,
    near_water_chunks: Vec<usize>,
    sort_keys: Vec<(u32, u32, u32)>,
    sorted_water_verts: Vec<Vertex>,
    shadow_runs: Vec<(u16, u32, u32)>,
    pub drawn_chunks: usize,
    pub draw_calls: usize,
    pub drawn_quads: u64,
    pub drawn_coarse_tris: u64,
    pub total_quads: u64,
    pub last_acquire_ms: f32,
    pub last_encode_ms: f32,
    pub last_timings: RenderTimings,
    ts_query_set: Option<wgpu::QuerySet>,
    ts_resolve_buf: Option<wgpu::Buffer>,
    ts_slot: u32,
    ts_cap: u32,
    ts_period_ns: f32,
}

fn depth_texture(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let v = t.create_view(&wgpu::TextureViewDescriptor::default());
    (t, v)
}

fn scene_depth_texture(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene_depth"),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let v = t.create_view(&wgpu::TextureViewDescriptor::default());
    (t, v)
}

#[derive(Clone, Copy, Default, Debug)]
pub struct RenderTimings {
    pub acquire_ms: f32,
    pub encode_ms: f32,
    pub submit_ms: f32,
    pub present_ms: f32,
    pub poll_ms: f32,
}

pub struct Frame<'a> {
    pub uniforms: Uniforms,
    pub view_proj: Mat4,
    pub cam: Vec3,
    pub outline: &'a [[f32; 3]],
    pub mobs: &'a [Vertex],
    /// dig damage overlay on one block (quads, at most CRACK_QUADS)
    pub crack: &'a [Vertex],
    /// first-person arm and held item (quads, drawn with cleared depth so it never clips walls)
    pub hand: &'a [Vertex],
    /// instanced particles for this frame
    pub particles: &'a [ParticleInstance],
    pub hud: &'a [HudVertex],
    /// coarse distant terrain patches to draw this frame
    pub coarse: &'a [CoarseDraw],
    /// whether full-detail voxel chunks should be drawn (false at high altitude / orbit on big planets)
    pub draw_chunks: bool,
    /// camera and sun/moon setup for cascaded shadows
    pub shadow: ShadowView,
}

/// Drain autoreleased Metal/Cocoa objects after a frame or screenshot so
/// temporary GPU allocations do not pile up inside tight offscreen loops.
#[cfg(target_os = "macos")]
pub(crate) fn autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
    unsafe extern "C" {
        fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
        fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
    }
    struct Guard(*mut std::ffi::c_void);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { objc_autoreleasePoolPop(self.0) };
        }
    }
    let _g = Guard(unsafe { objc_autoreleasePoolPush() });
    f()
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
    f()
}

impl Renderer {
    pub fn shadow_gpu_bytes(&self) -> u64 {
        self.shadow_res.bytes
    }

    pub fn particle_gpu_bytes(&self) -> u64 {
        (MAX_PARTICLES * std::mem::size_of::<ParticleInstance>()) as u64
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        let Some(surface) = &self.surface else { return };
        self.config.width = w;
        self.config.height = h;
        surface.configure(&self.device, &self.config);
        self.depth_tex.destroy();
        let (dt, dv) = depth_texture(&self.device, w, h);
        self.depth_tex = dt;
        self.depth_view = dv;
        self.ensure_scene_depth(w, h);
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height.max(1) as f32
    }
}
