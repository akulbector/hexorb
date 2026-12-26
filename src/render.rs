//! wgpu renderer: sky, chunk meshes, water, selection box and HUD.

use crate::mesh::{ChunkKey, MeshData, Vertex};
use crate::planet;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

const SLAB_QUADS: u32 = 65_536; // 4 MB per slab (262,144 x 16B vertices)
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
    pub params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct HudVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Copy)]
struct SlabAlloc {
    slab: u16,
    first_quad: u32,
    quads: u32,
    cap_quads: u32,
}

struct Slab {
    buf: wgpu::Buffer,
    cap: u32,
    used: u32,
    free: Vec<(u32, u32)>,
}

struct VertexArena {
    slabs: Vec<Slab>,
    label: &'static str,
    bulk_verts: Vec<Vertex>,
    unflushed_slabs: usize,
}

impl VertexArena {
    fn new(label: &'static str) -> Self {
        VertexArena { slabs: Vec::new(), label, bulk_verts: Vec::new(), unflushed_slabs: 0 }
    }

    fn flush_bulk_slab(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, exact_fit: bool) {
        if self.bulk_verts.is_empty() {
            return;
        }
        let used_quads = (self.bulk_verts.len() / 4) as u32;
        let cap = if exact_fit { used_quads.max(1024).min(SLAB_QUADS) } else { SLAB_QUADS };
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

    fn alloc_bulk(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, verts: &[Vertex]) -> Option<SlabAlloc> {
        let quads = (verts.len() / 4) as u32;
        if quads == 0 {
            return None;
        }
        let quads = quads.min(SLAB_QUADS);
        let cur_quads = (self.bulk_verts.len() / 4) as u32;
        if cur_quads + quads > SLAB_QUADS {
            self.flush_bulk_slab(device, queue, false);
        }
        let slab_idx = self.slabs.len();
        let first_quad = (self.bulk_verts.len() / 4) as u32;
        self.bulk_verts.extend_from_slice(&verts[..quads as usize * 4]);
        Some(SlabAlloc { slab: slab_idx as u16, first_quad, quads, cap_quads: quads })
    }

    fn finish_bulk(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.flush_bulk_slab(device, queue, true);
        if self.unflushed_slabs > 0 {
            queue.submit([]);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            self.unflushed_slabs = 0;
        }
        self.bulk_verts.shrink_to_fit();
    }

    fn alloc_and_write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, verts: &[Vertex]) -> Option<SlabAlloc> {
        let quads = (verts.len() / 4) as u32;
        if quads == 0 {
            return None;
        }
        let quads = quads.min(SLAB_QUADS);
        // 1. Try free list (best-fit across slabs)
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
            let cap = SLAB_QUADS;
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

    fn free(&mut self, a: SlabAlloc) {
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
        if let Some(&(fs, fl)) = s.free.last() {
            if fs + fl == s.used {
                s.used = fs;
                s.free.pop();
            }
        }
    }
}

struct GpuChunk {
    opaque: Option<SlabAlloc>,
    water: Option<SlabAlloc>,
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
    depth_view: wgpu::TextureView,
    offscreen_view: Option<wgpu::TextureView>,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    block_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    crack_pipeline: wgpu::RenderPipeline,
    hud_pipeline: wgpu::RenderPipeline,
    index_buf: wgpu::Buffer,
    line_buf: wgpu::Buffer,
    hud_buf: wgpu::Buffer,
    hud_cap: usize,
    mob_buf: wgpu::Buffer,
    crack_buf: wgpu::Buffer,
    mob_cap: usize,
    chunks: Vec<Option<GpuChunk>>,
    loaded_ids: Vec<u32>,
    loaded_pos: Vec<u32>,
    opaque_arena: VertexArena,
    water_arena: VertexArena,
    opaque_runs: Vec<(u16, u32, u32)>,
    water_runs: Vec<(u16, u32, u32)>,
    pub drawn_chunks: usize,
    pub draw_calls: usize,
    pub drawn_quads: u64,
    pub total_quads: u64,
    pub last_acquire_ms: f32,
    pub last_encode_ms: f32,
    ts_query_set: Option<wgpu::QuerySet>,
    ts_resolve_buf: Option<wgpu::Buffer>,
    ts_slot: u32,
    ts_cap: u32,
    ts_period_ns: f32,
}

fn depth_texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

pub struct Frame<'a> {
    pub uniforms: Uniforms,
    pub view_proj: Mat4,
    pub cam: Vec3,
    pub outline: &'a [[f32; 3]],
    pub mobs: &'a [Vertex],
    /// dig damage overlay on one block (quads, at most CRACK_QUADS)
    pub crack: &'a [Vertex],
    pub hud: &'a [HudVertex],
}

/// Backends to try, in order. macOS uses Metal. Linux tries Vulkan first and
/// falls back to OpenGL when no Vulkan driver is installed. Windows lets wgpu
/// choose. `WGPU_BACKEND=vulkan` (or `gl`, `metal`, `dx12`) overrides this.
fn backend_order() -> Vec<wgpu::Backends> {
    if let Some(b) = wgpu::Backends::from_env() {
        return vec![b];
    }
    if cfg!(target_os = "macos") {
        vec![wgpu::Backends::METAL]
    } else if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        vec![wgpu::Backends::VULKAN, wgpu::Backends::GL]
    } else {
        vec![wgpu::Backends::all()]
    }
}

/// An adapter with no window or surface, for headless runs.
fn pick_headless_adapter() -> (wgpu::Instance, wgpu::Adapter) {
    for backends in backend_order() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        if let Ok(a) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        })) {
            return (instance, a);
        }
    }
    panic!("no GPU adapter");
}

fn pick_adapter(window: &Arc<Window>) -> (wgpu::Instance, wgpu::Surface<'static>, wgpu::Adapter) {
    let mut errors = Vec::new();
    for backends in backend_order() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        if backends.contains(wgpu::Backends::GL) {
            // EGL on Wayland needs the display connection up front
            desc = desc.with_display_handle(Box::new(window.clone()));
        }
        let instance = wgpu::Instance::new(desc);
        let surface = match instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(e) => {
                errors.push(format!("{backends:?}: cannot create a surface: {e}"));
                continue;
            }
        };
        match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        })) {
            Ok(a) => return (instance, surface, a),
            Err(e) => errors.push(format!("{backends:?}: {e}")),
        }
    }
    eprintln!("No usable GPU found. Tried:");
    for e in &errors {
        eprintln!("  {e}");
    }
    eprintln!("On Linux, install a Vulkan driver (mesa-vulkan-drivers, or the NVIDIA driver) and try again.");
    panic!("no GPU adapter");
}

impl Renderer {
    /// `window` None renders headless into an offscreen target of
    /// `headless_size`; nothing appears on screen.
    pub fn new(window: Option<Arc<Window>>, headless_size: (u32, u32), chunk_count: usize, smoke: bool, uncapped: bool) -> Renderer {
        let (instance, surface, adapter) = match &window {
            Some(w) => {
                let (i, s, a) = pick_adapter(w);
                (i, Some(s), a)
            }
            None => {
                let (i, a) = pick_headless_adapter();
                (i, None, a)
            }
        };
        let uncapped = uncapped || surface.is_none();
        let avail = adapter.features();
        let gpu_timestamps = smoke && avail.contains(wgpu::Features::TIMESTAMP_QUERY);
        let has_mdi = avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT);
        let mut req_features = wgpu::Features::empty();
        if gpu_timestamps {
            req_features |= wgpu::Features::TIMESTAMP_QUERY;
        }
        let info = adapter.get_info();
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("device"),
            required_features: req_features,
            // the OpenGL fallback may not reach the WebGPU defaults
            required_limits: if adapter.get_info().backend == wgpu::Backend::Gl {
                wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
            } else {
                wgpu::Limits::default()
            },
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .expect("request device");

        let (config, caps_modes) = match (&surface, &window) {
            (Some(surface), Some(window)) => {
                let size = window.inner_size();
                let caps = surface.get_capabilities(&adapter);
                let format = caps.formats.iter().copied().find(|f| f.has_srgb_suffix()).unwrap_or(caps.formats[0]);
                let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).expect("surface config");
                config.format = format;
                config.present_mode = wgpu::PresentMode::AutoVsync;
                config.desired_maximum_frame_latency = 2;
                surface.configure(&device, &config);
                (config, caps.present_modes)
            }
            _ => (
                wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    // the format Metal picks for a window, so screenshots match
                    format: wgpu::TextureFormat::Bgra8UnormSrgb,
                    width: headless_size.0.max(1),
                    height: headless_size.1.max(1),
                    present_mode: wgpu::PresentMode::AutoVsync,
                    desired_maximum_frame_latency: 2,
                    alpha_mode: wgpu::CompositeAlphaMode::Auto,
                    view_formats: vec![],
                    color_space: Default::default(),
                },
                Vec::new(),
            ),
        };
        let format = config.format;
        let has_immediate = caps_modes.contains(&wgpu::PresentMode::Immediate);
        if smoke {
            println!(
                "gpu: {} ({:?}), max_buf={}MB, ts={}, mdi={}, mdi_count={}, immediate={}, modes={:?}, window={}",
                info.name,
                info.backend,
                limits.max_buffer_size / (1024 * 1024),
                gpu_timestamps,
                has_mdi,
                avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT),
                has_immediate,
                caps_modes,
                surface.is_some()
            );
        }
        let _ = &instance;
        let depth_view = depth_texture(&device, config.width, config.height);
        let offscreen_view = if uncapped {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen"),
                size: wgpu::Extent3d { width: config.width.max(1), height: config.height.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            Some(t.create_view(&wgpu::TextureViewDescriptor::default()))
        } else {
            None
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let block_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32];
        let block_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &block_attrs,
        };
        let line_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let line_vbl = wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &line_attrs,
        };
        let hud_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let hud_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<HudVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &hud_attrs,
        };

        let make = |label: &str,
                    vs: &str,
                    fs: &str,
                    buffers: &[Option<wgpu::VertexBufferLayout>],
                    topology: wgpu::PrimitiveTopology,
                    cull: Option<wgpu::Face>,
                    depth: Option<(bool, wgpu::CompareFunction)>,
                    blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: cull,
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: depth.map(|(write, cmp)| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(cmp),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::CompareFunction as C;
        use wgpu::PrimitiveTopology as T;
        let block_pipeline = make(
            "blocks",
            "vs_block",
            "fs_block",
            &[Some(block_vbl.clone())],
            T::TriangleList,
            Some(wgpu::Face::Back),
            Some((true, C::Greater)),
            None,
        );
        let water_pipeline = make(
            "water",
            "vs_block",
            "fs_water",
            &[Some(block_vbl.clone())],
            T::TriangleList,
            None,
            Some((false, C::Greater)),
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let crack_pipeline = make(
            "crack",
            "vs_block",
            "fs_crack",
            &[Some(block_vbl.clone())],
            T::TriangleList,
            None,
            Some((false, C::GreaterEqual)),
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let sky_pipeline = make("sky", "vs_sky", "fs_sky", &[], T::TriangleList, None, Some((false, C::Always)), None);
        let line_pipeline = make(
            "lines",
            "vs_line",
            "fs_line",
            &[Some(line_vbl)],
            T::LineList,
            None,
            Some((false, C::GreaterEqual)),
            None,
        );
        let hud_pipeline = make(
            "hud",
            "vs_hud",
            "fs_hud",
            &[Some(hud_vbl)],
            T::TriangleList,
            None,
            Some((false, C::Always)),
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );

        let mut indices: Vec<u32> = Vec::with_capacity(MAX_QUADS as usize * 6);
        for q in 0..MAX_QUADS {
            let b = q * 4;
            indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let line_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lines"),
            size: 64 * 12,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hud_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hud"),
            size: 65536 * std::mem::size_of::<HudVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mob_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mobs"),
            size: 16384 * std::mem::size_of::<Vertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let crack_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("crack"),
            size: (CRACK_QUADS * 4 * std::mem::size_of::<Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut chunks = Vec::with_capacity(chunk_count);
        chunks.resize_with(chunk_count, || None);
        let ts_cap = 600u32;
        let (ts_query_set, ts_resolve_buf) = if gpu_timestamps {
            let qs = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("ts"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            });
            let rb = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ts_resolve"),
                size: ts_cap as u64 * 256,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            (Some(qs), Some(rb))
        } else {
            (None, None)
        };
        let ts_period_ns = queue.get_timestamp_period();
        Renderer {
            surface,
            device,
            queue,
            config,
            depth_view,
            offscreen_view,
            uniform_buf,
            bind_group,
            block_pipeline,
            water_pipeline,
            sky_pipeline,
            line_pipeline,
            crack_pipeline,
            hud_pipeline,
            index_buf,
            line_buf,
            hud_buf,
            hud_cap: 65536,
            mob_buf,
            crack_buf,
            mob_cap: 16384,
            chunks,
            loaded_ids: Vec::with_capacity(2048),
            loaded_pos: vec![u32::MAX; chunk_count],
            opaque_arena: VertexArena::new("opaque_slab"),
            water_arena: VertexArena::new("water_slab"),
            opaque_runs: Vec::with_capacity(2048),
            water_runs: Vec::with_capacity(1024),
            drawn_chunks: 0,
            draw_calls: 0,
            drawn_quads: 0,
            total_quads: 0,
            last_acquire_ms: 0.0,
            last_encode_ms: 0.0,
            ts_query_set,
            ts_resolve_buf,
            ts_slot: 0,
            ts_cap,
            ts_period_ns,
        }
    }

    pub fn set_chunk_count(&mut self, chunk_count: usize) {
        self.chunks.resize_with(chunk_count, || None);
        self.loaded_pos.resize(chunk_count, u32::MAX);
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        let Some(surface) = &self.surface else { return };
        self.config.width = w;
        self.config.height = h;
        surface.configure(&self.device, &self.config);
        self.depth_view = depth_texture(&self.device, w, h);
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height.max(1) as f32
    }

    pub fn unload_all(&mut self) {
        for id in 0..self.chunks.len() {
            self.unload_chunk(ChunkKey::from_id(id));
        }
    }

    pub fn unload_chunk(&mut self, key: ChunkKey) {
        let id = key.id();
        if let Some(old) = self.chunks[id].take() {
            if let Some(m) = old.opaque {
                self.total_quads -= m.quads as u64;
                self.opaque_arena.free(m);
            }
            if let Some(m) = old.water {
                self.total_quads -= m.quads as u64;
                self.water_arena.free(m);
            }
            let pos = self.loaded_pos[id] as usize;
            if pos < self.loaded_ids.len() {
                let last_id = self.loaded_ids.pop().unwrap();
                if pos < self.loaded_ids.len() {
                    self.loaded_ids[pos] = last_id;
                    self.loaded_pos[last_id as usize] = pos as u32;
                }
                self.loaded_pos[id] = u32::MAX;
            }
        }
    }

    fn store_chunk_meta(&mut self, id: usize, opaque: Option<SlabAlloc>, water: Option<SlabAlloc>, mesh: &MeshData) {
        if opaque.is_none() && water.is_none() {
            return;
        }
        if let Some(m) = opaque {
            self.total_quads += m.quads as u64;
        }
        if let Some(m) = water {
            self.total_quads += m.quads as u64;
        }
        let ro_lo = planet::layer_radius(planet::SEA_LEVEL - 28);
        let theta_lo = if mesh.max_r > ro_lo { (ro_lo / mesh.max_r).clamp(-1.0, 1.0).acos() } else { 0.0 };
        let horizon_ang_lo = (theta_lo + mesh.ang_r).min(std::f32::consts::PI);
        let (sin_h_lo, cos_h_lo) = horizon_ang_lo.sin_cos();

        let ro_hi = planet::layer_radius(planet::SEA_LEVEL - 4);
        let theta_hi = if mesh.max_r > ro_hi { (ro_hi / mesh.max_r).clamp(-1.0, 1.0).acos() } else { 0.0 };
        let horizon_ang_hi = (theta_hi + mesh.ang_r).min(std::f32::consts::PI);
        let (sin_h_hi, cos_h_hi) = horizon_ang_hi.sin_cos();

        let dir = mesh.center.normalize_or(Vec3::Y);
        self.chunks[id] = Some(GpuChunk {
            opaque,
            water,
            center: mesh.center,
            radius: mesh.radius,
            dir,
            horizon_ang_lo,
            cos_h_lo,
            sin_h_lo,
            horizon_ang_hi,
            cos_h_hi,
            sin_h_hi,
        });
        if self.loaded_pos[id] == u32::MAX {
            self.loaded_pos[id] = self.loaded_ids.len() as u32;
            self.loaded_ids.push(id as u32);
        }
    }

    pub fn upload_chunk_bulk(&mut self, key: ChunkKey, mesh: MeshData) {
        let id = key.id();
        let opaque = self.opaque_arena.alloc_bulk(&self.device, &self.queue, &mesh.opaque);
        let water = self.water_arena.alloc_bulk(&self.device, &self.queue, &mesh.water);
        self.store_chunk_meta(id, opaque, water, &mesh);
    }

    pub fn finish_bulk_upload(&mut self) {
        self.opaque_arena.finish_bulk(&self.device, &self.queue);
        self.water_arena.finish_bulk(&self.device, &self.queue);
    }

    pub fn upload_chunk(&mut self, key: ChunkKey, mesh: MeshData) {
        self.unload_chunk(key);
        let id = key.id();
        let opaque = self.opaque_arena.alloc_and_write(&self.device, &self.queue, &mesh.opaque);
        let water = self.water_arena.alloc_and_write(&self.device, &self.queue, &mesh.water);
        self.store_chunk_meta(id, opaque, water, &mesh);
    }

    pub fn slab_counts(&self) -> (usize, usize) {
        (self.opaque_arena.slabs.len(), self.water_arena.slabs.len())
    }

    pub fn loaded_chunks(&self) -> usize {
        self.loaded_ids.len()
    }

    pub fn layer_stats(&self) -> [(usize, u64, u64); 8] {
        let mut out = [(0usize, 0u64, 0u64); 8];
        for (id, ch) in self.chunks.iter().enumerate() {
            if let Some(c) = ch {
                let cy = id % (crate::mesh::CHUNKS_Y as usize);
                out[cy].0 += 1;
                if let Some(m) = &c.opaque {
                    out[cy].1 += m.quads as u64;
                }
                if let Some(m) = &c.water {
                    out[cy].2 += m.quads as u64;
                }
            }
        }
        out
    }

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
