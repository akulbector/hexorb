use super::*;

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

struct GpuContext {
    surface: Option<wgpu::Surface<'static>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    gpu_timestamps: bool,
}

fn init_device(window: Option<Arc<Window>>, headless_size: (u32, u32), smoke: bool) -> GpuContext {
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
    let avail = adapter.features();
    let gpu_timestamps = smoke && avail.contains(wgpu::Features::TIMESTAMP_QUERY);
    let has_mdi = avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT);
    let req_features = if gpu_timestamps { wgpu::Features::TIMESTAMP_QUERY } else { wgpu::Features::empty() };
    let info = adapter.get_info();
    let limits = adapter.limits();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("device"),
        required_features: req_features,
        // the OpenGL fallback may not reach the WebGPU defaults, but needs room for the 512-entry look palette
        required_limits: if info.backend == wgpu::Backend::Gl {
            let mut l = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
            l.max_uniform_buffer_binding_size = l.max_uniform_buffer_binding_size.max(32768).min(adapter.limits().max_uniform_buffer_binding_size);
            l
        } else {
            wgpu::Limits::default()
        },
        memory_hints: wgpu::MemoryHints::MemoryUsage,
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
            #[cfg(target_os = "macos")]
            {
                // macOS WindowServer always composites CAMetalLayer tear-free at
                // vsync. Using Immediate with our refresh-rate pacer avoids
                // 20-46 ms stalls inside CAMetalLayer::nextDrawable().
                config.present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
                    wgpu::PresentMode::Immediate
                } else {
                    wgpu::PresentMode::AutoVsync
                };
            }
            #[cfg(not(target_os = "macos"))]
            {
                config.present_mode = wgpu::PresentMode::AutoVsync;
            }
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
    if smoke {
        let has_immediate = caps_modes.contains(&wgpu::PresentMode::Immediate);
        println!(
            "gpu: {} ({:?}), max_buf={}MB, ts={}, mdi={}, mdi_count={}, immediate={}, modes={:?}, window={}",
            info.name,
            info.backend,
            limits.max_buffer_size / (1024 * 1024),
            gpu_timestamps,
            has_mdi,
            has_mdi,
            has_immediate,
            caps_modes,
            surface.is_some()
        );
    }
    let _ = &instance;
    GpuContext { surface, device, queue, config, gpu_timestamps }
}

struct PipelineSpec<'a> {
    label: &'a str,
    vs: &'a str,
    fs: &'a str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    topology: wgpu::PrimitiveTopology,
    cull: Option<wgpu::Face>,
    depth: Option<(bool, wgpu::CompareFunction)>,
    blend: Option<wgpu::BlendState>,
}

fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    spec: PipelineSpec<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(spec.vs),
            compilation_options: Default::default(),
            buffers: spec.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: spec.topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: spec.cull,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: spec.depth.map(|(write, cmp)| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(cmp),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(spec.fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: spec.blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

struct Pipelines {
    uniform_buf: wgpu::Buffer,
    shadow_uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    scene_bgl: wgpu::BindGroupLayout,
    scene_bg: wgpu::BindGroup,
    shadow_sampler: wgpu::Sampler,
    noise_view: wgpu::TextureView,
    noise_sampler: wgpu::Sampler,
    shadow_res: shadows::ShadowResources,
    shadow_c0: wgpu::RenderPipeline,
    shadow_c1: wgpu::RenderPipeline,
    block: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    coarse: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    cloud: wgpu::RenderPipeline,
    particle: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    crack: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
    hud: wgpu::RenderPipeline,
    map: wgpu::RenderPipeline,
    map_tex: wgpu::Texture,
    map_bg: wgpu::BindGroup,
}

pub(super) fn build_scene_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shadow_view: &wgpu::TextureView,
    shadow_sampler: &wgpu::Sampler,
    scene_depth_view: &wgpu::TextureView,
    noise_view: &wgpu::TextureView,
    noise_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(shadow_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(scene_depth_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(noise_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(noise_sampler) },
        ],
    })
}

const NOISE_DIM: u32 = 64;

fn hash3_unit(x: u32, y: u32, z: u32, salt: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393)
        ^ y.wrapping_mul(668_265_263)
        ^ z.wrapping_mul(2_147_483_647)
        ^ salt.wrapping_mul(1_597_334_677);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn periodic_noise3(x: f32, y: f32, z: f32, period: u32, salt: u32) -> f32 {
    let p = period as i32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let w = |v: i32| v.rem_euclid(p) as u32;
    let (x0, x1) = (w(ix), w(ix + 1));
    let (y0, y1) = (w(iy), w(iy + 1));
    let (z0, z1) = (w(iz), w(iz + 1));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(hash3_unit(x0, y0, z0, salt), hash3_unit(x1, y0, z0, salt), ux);
    let c10 = lerp(hash3_unit(x0, y1, z0, salt), hash3_unit(x1, y1, z0, salt), ux);
    let c01 = lerp(hash3_unit(x0, y0, z1, salt), hash3_unit(x1, y0, z1, salt), ux);
    let c11 = lerp(hash3_unit(x0, y1, z1, salt), hash3_unit(x1, y1, z1, salt), ux);
    lerp(lerp(c00, c10, uy), lerp(c01, c11, uy), uz)
}

/// Tileable 64^3 3D Rg8Unorm noise volume (512 KB): R holds 1-octave noise at
/// period 64; G holds pre-blended octave 2 (period 32, weight 0.682) and
/// octave 3 (period 64, weight 0.318) so 3-octave FBM needs only 2 fetches.
fn build_noise_data() -> Vec<u8> {
    let n = NOISE_DIM as usize;
    let mut out = vec![0u8; n * n * n * 2];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let r = hash3_unit(x as u32, y as u32, z as u32, 1);
                let n32 = periodic_noise3(x as f32 * 0.5, y as f32 * 0.5, z as f32 * 0.5, 32, 2);
                let n64 = hash3_unit(x as u32, y as u32, z as u32, 3);
                let g = ((30.0 * n32 + 14.0 * n64) / 44.0).clamp(0.0, 1.0);
                let idx = ((z * n + y) * n + x) * 2;
                out[idx] = (r * 255.0).round() as u8;
                out[idx + 1] = (g * 255.0).round() as u8;
            }
        }
    }
    out
}

fn create_noise_resources(device: &wgpu::Device, queue: &wgpu::Queue) -> (wgpu::TextureView, wgpu::Sampler) {
    let data = build_noise_data();
    let size = wgpu::Extent3d { width: NOISE_DIM, height: NOISE_DIM, depth_or_array_layers: NOISE_DIM };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("noise_3d"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(NOISE_DIM * 2), rows_per_image: Some(NOISE_DIM) },
        size,
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        label: Some("noise_3d_view"),
        dimension: Some(wgpu::TextureViewDimension::D3),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("noise_sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    (view, sampler)
}

fn build_shadow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    vs: &str,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(vs),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.01 },
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}

struct UniformResources {
    uniform_buf: wgpu::Buffer,
    shadow_uniform_buf: wgpu::Buffer,
    bgl: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
}

fn create_uniform_resources(device: &wgpu::Device) -> UniformResources {
    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let look_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("looks"),
        contents: bytemuck::cast_slice(&crate::defs::looks::palette()),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let shadow_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("shadow_uniforms"),
        contents: bytemuck::bytes_of(&ShadowUniforms::default()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let uniform_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    };
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("bgl"),
        entries: &[uniform_entry(0), uniform_entry(1), uniform_entry(2)],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: look_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: shadow_uniform_buf.as_entire_binding() },
        ],
    });
    UniformResources { uniform_buf, shadow_uniform_buf, bgl, bind_group }
}

struct SceneResources {
    scene_bgl: wgpu::BindGroupLayout,
    scene_bg: wgpu::BindGroup,
    shadow_sampler: wgpu::Sampler,
    noise_view: wgpu::TextureView,
    noise_sampler: wgpu::Sampler,
    shadow_res: shadows::ShadowResources,
}

fn create_scene_resources(device: &wgpu::Device, queue: &wgpu::Queue, scene_depth_view: &wgpu::TextureView) -> SceneResources {
    let frag_entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let tex_ty = |sample_type, view_dimension| wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false };
    let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene_bgl"),
        entries: &[
            frag_entry(0, tex_ty(wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2Array)),
            frag_entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            frag_entry(2, tex_ty(wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2)),
            frag_entry(3, tex_ty(wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D3)),
            frag_entry(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ],
    });
    let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    });
    let (noise_view, noise_sampler) = create_noise_resources(device, queue);
    let shadow_res = shadows::ShadowResources::new(device, crate::settings::ShadowQuality::Off);
    let scene_bg = build_scene_bind_group(device, &scene_bgl, &shadow_res.array_view, &shadow_sampler, scene_depth_view, &noise_view, &noise_sampler);
    SceneResources { scene_bgl, scene_bg, shadow_sampler, noise_view, noise_sampler, shadow_res }
}

fn create_pipelines(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, scene_depth_view: &wgpu::TextureView) -> Pipelines {
    let shader_src = concat!(
        include_str!("../shaders/common.wgsl"),
        "\n",
        include_str!("../shaders/blocks.wgsl"),
        "\n",
        include_str!("../shaders/water.wgsl"),
        "\n",
        include_str!("../shaders/sky.wgsl"),
        "\n",
        include_str!("../shaders/coarse.wgsl"),
        "\n",
        include_str!("../shaders/effects.wgsl"),
        "\n",
        include_str!("../shaders/hud.wgsl"),
    );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shader"),
        source: wgpu::ShaderSource::Wgsl(shader_src.into()),
    });
    let ures = create_uniform_resources(device);
    let sres = create_scene_resources(device, queue, scene_depth_view);

    let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow_layout"),
        bind_group_layouts: &[Some(&ures.bgl)],
        immediate_size: 0,
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("layout"),
        bind_group_layouts: &[Some(&ures.bgl), Some(&sres.scene_bgl)],
        immediate_size: 0,
    });

    let block_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Uint32];
    let block_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &block_attrs };
    let coarse_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Uint32, 3 => Float32];
    let coarse_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<CoarseVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &coarse_attrs };
    let line_attrs = wgpu::vertex_attr_array![0 => Float32x3];
    let line_vbl = wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &line_attrs };
    let hud_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
    let hud_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<HudVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &hud_attrs };
    let map_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32];
    let map_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<MapVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &map_attrs };
    let map_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("map_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let map_dim = crate::world::maps::MAP_SIZE as u32;
    let map_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("held_map"),
        size: wgpu::Extent3d { width: map_dim, height: map_dim, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let map_view = map_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let map_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("held_map_sampler"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let map_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("map_bg"),
        layout: &map_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&map_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&map_sampler) },
        ],
    });
    let map_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("map_layout"),
        bind_group_layouts: &[Some(&ures.bgl), Some(&map_bgl)],
        immediate_size: 0,
    });
    let part_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
    let part_vbl = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<ParticleInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &part_attrs };

    use wgpu::CompareFunction as C;
    use wgpu::PrimitiveTopology as T;
    let alpha = Some(wgpu::BlendState::ALPHA_BLENDING);
    let make = |spec| build_pipeline(device, &layout, &shader, format, spec);
    let (block_buf, coarse_buf, line_buf, hud_buf, part_buf) = ([Some(block_vbl)], [Some(coarse_vbl)], [Some(line_vbl)], [Some(hud_vbl)], [Some(part_vbl)]);
    let shadow_c0 = build_shadow_pipeline(device, &shadow_layout, &shader, "vs_shadow_c0", &block_buf);
    let shadow_c1 = build_shadow_pipeline(device, &shadow_layout, &shader, "vs_shadow_c1", &block_buf);
    let map_buf = [Some(map_vbl)];
    let map = build_pipeline(
        device,
        &map_layout,
        &shader,
        format,
        PipelineSpec { label: "map", vs: "vs_map", fs: "fs_map", buffers: &map_buf, topology: T::TriangleList, cull: None, depth: Some((true, C::GreaterEqual)), blend: None },
    );
    Pipelines {
        uniform_buf: ures.uniform_buf,
        shadow_uniform_buf: ures.shadow_uniform_buf,
        bind_group: ures.bind_group,
        scene_bgl: sres.scene_bgl,
        scene_bg: sres.scene_bg,
        shadow_sampler: sres.shadow_sampler,
        noise_view: sres.noise_view,
        noise_sampler: sres.noise_sampler,
        shadow_res: sres.shadow_res,
        shadow_c0,
        shadow_c1,
        block: make(PipelineSpec { label: "blocks", vs: "vs_block", fs: "fs_block", buffers: &block_buf, topology: T::TriangleList, cull: Some(wgpu::Face::Back), depth: Some((true, C::Greater)), blend: None }),
        cutout: make(PipelineSpec { label: "cutout", vs: "vs_block", fs: "fs_cutout", buffers: &block_buf, topology: T::TriangleList, cull: Some(wgpu::Face::Back), depth: Some((true, C::Greater)), blend: None }),
        coarse: make(PipelineSpec { label: "coarse", vs: "vs_coarse", fs: "fs_coarse", buffers: &coarse_buf, topology: T::TriangleList, cull: Some(wgpu::Face::Back), depth: Some((true, C::Greater)), blend: None }),
        water: make(PipelineSpec { label: "water", vs: "vs_block", fs: "fs_water", buffers: &block_buf, topology: T::TriangleList, cull: None, depth: Some((false, C::Greater)), blend: alpha }),
        crack: make(PipelineSpec { label: "crack", vs: "vs_block", fs: "fs_crack", buffers: &block_buf, topology: T::TriangleList, cull: None, depth: Some((false, C::GreaterEqual)), blend: alpha }),
        sky: make(PipelineSpec { label: "sky", vs: "vs_sky", fs: "fs_sky", buffers: &[], topology: T::TriangleList, cull: None, depth: Some((false, C::Equal)), blend: None }),
        cloud: make(PipelineSpec { label: "clouds", vs: "vs_cloud", fs: "fs_cloud", buffers: &[], topology: T::TriangleList, cull: None, depth: Some((false, C::GreaterEqual)), blend: alpha }),
        particle: make(PipelineSpec { label: "particles", vs: "vs_particle", fs: "fs_particle", buffers: &part_buf, topology: T::TriangleList, cull: None, depth: Some((false, C::Greater)), blend: alpha }),
        line: make(PipelineSpec { label: "lines", vs: "vs_line", fs: "fs_line", buffers: &line_buf, topology: T::LineList, cull: None, depth: Some((false, C::GreaterEqual)), blend: alpha }),
        post: make(PipelineSpec { label: "post", vs: "vs_post", fs: "fs_post", buffers: &[], topology: T::TriangleList, cull: None, depth: Some((false, C::Always)), blend: alpha }),
        hud: make(PipelineSpec { label: "hud", vs: "vs_hud", fs: "fs_hud", buffers: &hud_buf, topology: T::TriangleList, cull: None, depth: Some((false, C::Always)), blend: alpha }),
        map,
        map_tex,
        map_bg,
    }
}

struct DynamicBuffers {
    index_buf: wgpu::Buffer,
    coarse_template: Vec<u16>,
    line_buf: wgpu::Buffer,
    hud_buf: wgpu::Buffer,
    mob_buf: wgpu::Buffer,
    crack_buf: wgpu::Buffer,
    hand_buf: wgpu::Buffer,
    map_vb: wgpu::Buffer,
    particle_buf: wgpu::Buffer,
    sorted_water_buf: wgpu::Buffer,
}

fn create_buffers(device: &wgpu::Device) -> DynamicBuffers {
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
    let coarse_template: Vec<u16> = crate::coarse::coarse_indices().into_iter().map(|i| i as u16).collect();
    let vb = |label, size| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };
    DynamicBuffers {
        index_buf,
        coarse_template,
        line_buf: vb("lines", 64 * 12),
        hud_buf: vb("hud", 65536 * std::mem::size_of::<HudVertex>() as u64),
        mob_buf: vb("mobs", 16384 * std::mem::size_of::<Vertex>() as u64),
        crack_buf: vb("crack", (CRACK_QUADS * 4 * std::mem::size_of::<Vertex>()) as u64),
        hand_buf: vb("hand", (256 * 4 * std::mem::size_of::<Vertex>()) as u64),
        map_vb: vb("map_vb", (4 * std::mem::size_of::<MapVertex>()) as u64),
        particle_buf: vb("particles", (MAX_PARTICLES * std::mem::size_of::<ParticleInstance>()) as u64),
        sorted_water_buf: vb("sorted_water", 16384 * std::mem::size_of::<Vertex>() as u64),
    }
}

fn create_timestamps(device: &wgpu::Device, enabled: bool, cap: u32) -> (Option<wgpu::QuerySet>, Option<wgpu::Buffer>) {
    if !enabled {
        return (None, None);
    }
    let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("ts"), ty: wgpu::QueryType::Timestamp, count: 2 });
    let rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ts_resolve"),
        size: cap as u64 * 256,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    (Some(qs), Some(rb))
}

impl Renderer {
    /// `window` None renders headless into an offscreen target of
    /// `headless_size`; nothing appears on screen.
    pub fn new(window: Option<Arc<Window>>, headless_size: (u32, u32), smoke: bool, uncapped: bool) -> Renderer {
        let GpuContext { surface, device, queue, config, gpu_timestamps } = init_device(window, headless_size, smoke);
        let uncapped = uncapped || surface.is_none();
        let (depth_tex, depth_view) = depth_texture(&device, config.width, config.height);
        let (scene_depth_tex, scene_depth_view) = scene_depth_texture(&device, config.width, config.height);
        let scene_depth_size = (config.width.max(1), config.height.max(1));
        let (offscreen_tex, offscreen_view) = if uncapped {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen"),
                size: wgpu::Extent3d { width: config.width.max(1), height: config.height.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(t), Some(v))
        } else {
            (None, None)
        };
        let pipes = create_pipelines(&device, &queue, config.format, &scene_depth_view);
        let bufs = create_buffers(&device);
        let ts_cap = 600u32;
        let (ts_query_set, ts_resolve_buf) = create_timestamps(&device, gpu_timestamps, ts_cap);
        let ts_period_ns = queue.get_timestamp_period();
        let coarse_batch_buf = Some((
            524_288,
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("coarse_batch_idx"),
                size: 524_288 * 2,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        ));
        let batch_idx_buf = Some((
            147_456,
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("batch_idx"),
                size: 147_456 * 4,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        ));
        Renderer {
            surface,
            device,
            queue,
            config,
            depth_tex,
            depth_view,
            scene_depth_tex,
            scene_depth_view,
            scene_depth_size,
            offscreen_tex,
            offscreen_view,
            shot_read_buf: None,
            uniform_buf: pipes.uniform_buf,
            shadow_uniform_buf: pipes.shadow_uniform_buf,
            bind_group: pipes.bind_group,
            scene_bgl: pipes.scene_bgl,
            scene_bg: pipes.scene_bg,
            shadow_sampler: pipes.shadow_sampler,
            noise_view: pipes.noise_view,
            noise_sampler: pipes.noise_sampler,
            shadow_res: pipes.shadow_res,
            shadow_c0_pipeline: pipes.shadow_c0,
            shadow_c1_pipeline: pipes.shadow_c1,
            block_pipeline: pipes.block,
            cutout_pipeline: pipes.cutout,
            coarse_pipeline: pipes.coarse,
            water_pipeline: pipes.water,
            sky_pipeline: pipes.sky,
            cloud_pipeline: pipes.cloud,
            particle_pipeline: pipes.particle,
            line_pipeline: pipes.line,
            crack_pipeline: pipes.crack,
            post_pipeline: pipes.post,
            hud_pipeline: pipes.hud,
            map_pipeline: pipes.map,
            map_tex: pipes.map_tex,
            map_bg: pipes.map_bg,
            map_vb: bufs.map_vb,
            has_map: false,
            index_buf: bufs.index_buf,
            coarse_template: bufs.coarse_template,
            coarse_slabs: Vec::new(),
            coarse_sig: Vec::new(),
            coarse_batch_indices: Vec::new(),
            coarse_batch_draws: Vec::new(),
            coarse_batch_tris: 0,
            coarse_batch_buf,
            batch_indices: Vec::new(),
            batch_idx_buf,
            line_buf: bufs.line_buf,
            hud_buf: bufs.hud_buf,
            hud_cap: 65536,
            mob_buf: bufs.mob_buf,
            crack_buf: bufs.crack_buf,
            hand_buf: bufs.hand_buf,
            particle_buf: bufs.particle_buf,
            sorted_water_buf: bufs.sorted_water_buf,
            sorted_water_cap: 16384,
            mob_cap: 16384,
            chunks: Vec::with_capacity(2048),
            chunk_pos: std::collections::HashMap::new(),
            horizon_radii: [0.0; 3],
            opaque_arena: VertexArena::new("opaque_slab", SLAB_QUADS),
            cutout_arena: VertexArena::new("cutout_slab", CUTOUT_SLAB_QUADS),
            water_arena: VertexArena::new("water_slab", WATER_SLAB_QUADS),
            opaque_runs: Vec::with_capacity(2048),
            cutout_runs: Vec::with_capacity(1024),
            water_runs: Vec::with_capacity(1024),
            shadow_draws: [Vec::with_capacity(256), Vec::with_capacity(256)],
            opaque_draws: Vec::with_capacity(512),
            cutout_draws: Vec::with_capacity(128),
            water_draws: Vec::with_capacity(128),
            far_water_chunks: Vec::with_capacity(512),
            near_water_chunks: Vec::with_capacity(128),
            sort_keys: Vec::with_capacity(8192),
            sorted_water_verts: Vec::with_capacity(16384),
            shadow_runs: Vec::with_capacity(1024),
            drawn_chunks: 0,
            draw_calls: 0,
            drawn_quads: 0,
            drawn_coarse_tris: 0,
            total_quads: 0,
            last_acquire_ms: 0.0,
            last_encode_ms: 0.0,
            last_timings: RenderTimings::default(),
            ts_query_set,
            ts_resolve_buf,
            ts_slot: 0,
            ts_cap,
            ts_period_ns,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_volume_is_periodic_and_well_distributed() {
        let data = build_noise_data();
        assert_eq!(data.len(), (NOISE_DIM as usize).pow(3) * 2);
        let r_mean = data.iter().step_by(2).map(|&v| v as f64).sum::<f64>() / (NOISE_DIM as f64).powi(3);
        let g_mean = data.iter().skip(1).step_by(2).map(|&v| v as f64).sum::<f64>() / (NOISE_DIM as f64).powi(3);
        assert!((110.0..145.0).contains(&r_mean), "r_mean={r_mean}");
        assert!((110.0..145.0).contains(&g_mean), "g_mean={g_mean}");
        // Periodic wrap: offset by period must match identically.
        let a = periodic_noise3(3.25, 7.5, 11.75, 32, 2);
        let b = periodic_noise3(35.25, 39.5, 43.75, 32, 2);
        assert!((a - b).abs() < 1e-6, "a={a} b={b}");
    }
}
