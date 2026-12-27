// ---------------------------------------------------------------- screen edge vignette & damage flash

struct PostOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) vi: u32) -> PostOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: PostOut;
    o.clip = vec4<f32>(p[vi], 0.0, 1.0);
    o.ndc = p[vi];
    return o;
}

@fragment
fn fs_post(i: PostOut) -> @location(0) vec4<f32> {
    let r = length(i.ndc * vec2<f32>(0.82, 1.0));
    let vig = smoothstep(0.62, 1.38, r) * u.fx.x;
    let dmg = smoothstep(0.36, 1.15, r) * u.fx.y * 0.62;
    let a = clamp(vig + dmg - vig * dmg, 0.0, 0.82);
    if a < 0.002 {
        discard;
    }
    let dmg_share = dmg / max(vig + dmg, 1e-4);
    let col = mix(vec3<f32>(0.01, 0.015, 0.03), vec3<f32>(0.78, 0.04, 0.02), dmg_share);
    return vec4<f32>(col, a);
}

// ---------------------------------------------------------------- HUD

struct HudOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_hud(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> HudOut {
    var o: HudOut;
    o.clip = vec4<f32>(pos, 0.0, 1.0);
    o.color = color;
    return o;
}

@fragment
fn fs_hud(i: HudOut) -> @location(0) vec4<f32> {
    return vec4<f32>(lin(i.color.rgb), i.color.a);
}

// ---------------------------------------------------------------- held map quad

@group(1) @binding(0) var map_tex: texture_2d<f32>;
@group(1) @binding(1) var map_sampler: sampler;

struct MapOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) shade: f32,
};

@vertex
fn vs_map(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) shade: f32) -> MapOut {
    var o: MapOut;
    o.clip = u.view_proj * vec4<f32>(pos, 1.0);
    o.uv = uv;
    o.shade = shade;
    return o;
}

@fragment
fn fs_map(i: MapOut) -> @location(0) vec4<f32> {
    let c = textureSample(map_tex, map_sampler, i.uv).rgb * i.shade;
    return vec4<f32>(tone_map(c), 1.0);
}
