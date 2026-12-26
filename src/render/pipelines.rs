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
            source: wgpu::ShaderSource::Wgsl(include_str!("../shader.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // block and figure looks, built once from the definition tables
        let look_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("looks"),
            contents: bytemuck::cast_slice(&crate::defs::looks::palette()),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let uniform_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("bgl"), entries: &[uniform_entry(0), uniform_entry(1)] });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: look_buf.as_entire_binding() },
            ],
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
}
