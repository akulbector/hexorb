struct U {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam: vec4<f32>,      // xyz camera position, w time
    sun: vec4<f32>,      // xyz sun direction, w light of the item the player holds (0..15)
    moon: vec4<f32>,     // xyz moon direction, w lunar phase (0..1)
    params: vec4<f32>,   // x altitude (0 surface .. 1 space), y camera under water (1) or lava (2), z r_sea, w fog_density
    fog_tint: vec4<f32>, // rgb biome sky/fog tint, w view_fade_dist (0 = disabled)
    coarse: vec4<f32>,   // x split_threshold, y base_face_blocks (freq), z orbit_rim_strength, w sea_radius
    fx: vec4<f32>,       // x vignette, y damage_flash, z sprint_blend, w water_full
    sky_fx: vec4<f32>,   // x clouds_on, y weather_wet, z weather_snow, w star_angle
};

@group(0) @binding(0) var<uniform> u: U;

// Per-material look, filled from the block table and the figure part
// table (see defs/looks.rs). `pattern` numbers match `Pattern` there.
struct Look {
    a: vec4<f32>,     // rgb, w: speckle base
    b: vec4<f32>,     // rgb, w: speckle amount
    c: vec4<f32>,     // rgb
    info: vec4<u32>,  // x pattern, y glow
};

@group(0) @binding(1) var<uniform> looks: array<Look, 256>;

struct ShadowU {
    vp: array<mat4x4<f32>, 2>,
    params: vec4<f32>,    // x c0_far, y c1_far, z strength, w mode (0 off, 1 low, 2 high)
    texel: vec4<f32>,     // x c0_texel, y c1_texel, z inv_res
    light_dir: vec4<f32>, // xyz active caster direction
};

@group(0) @binding(2) var<uniform> shadow_u: ShadowU;
@group(1) @binding(0) var shadow_map: texture_depth_2d_array;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
@group(1) @binding(2) var scene_depth: texture_depth_2d;

// Convert authored sRGB colour to linear light.
fn lin(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

// Khronos PBR Neutral tone mapper in linear light: preserves crisp hue and
// saturation in midtones while gently compressing bright noon and lamp highlights.
fn tone_map(color_in: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.76;
    let desaturation = 0.16;
    let x = min(color_in.r, min(color_in.g, color_in.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    var color = max(color_in - offset, vec3<f32>(0.0));
    let peak = max(color.r, max(color.g, color.b));
    if peak < start_compression {
        return color;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    color *= new_peak / max(peak, 1e-6);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(color, vec3<f32>(new_peak), g);
}

fn hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453);
}

fn pcf_cascade(wpos: vec3<f32>, n: vec3<f32>, cascade: i32, frag_xy: vec2<f32>) -> f32 {
    let texel_w = select(shadow_u.texel.y, shadow_u.texel.x, cascade == 0);
    let ndotl = max(dot(n, shadow_u.light_dir.xyz), 0.0);
    let n_bias = texel_w * (1.25 + 1.85 * (1.0 - ndotl));
    let p = wpos + n * n_bias;
    let clip = shadow_u.vp[cascade] * vec4<f32>(p, 1.0);
    let ndc = clip.xyz / max(clip.w, 1e-6);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let z = ndc.z - 0.00035;
    let in_bounds = uv.x > 0.002 && uv.x < 0.998 && uv.y > 0.002 && uv.y < 0.998 && z > 0.0 && z < 1.0;
    if !in_bounds {
        return 1.0;
    }
    let inv_res = shadow_u.texel.z;
    if shadow_u.params.w < 1.5 {
        // Low: fast 4-tap PCF
        let o = inv_res * 0.85;
        let s0 = textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(-o, -o), cascade, z);
        let s1 = textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>( o, -o), cascade, z);
        let s2 = textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(-o,  o), cascade, z);
        let s3 = textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>( o,  o), cascade, z);
        return (s0 + s1 + s2 + s3) * 0.25;
    }
    // High: 9-tap rotated Poisson disk PCF for smooth, band-free edges
    let ang = hash2(floor(frag_xy)) * 6.2831853;
    let ca = cos(ang);
    let sa = sin(ang);
    let r = inv_res * 1.65;
    var taps = array<vec2<f32>, 9>(
        vec2<f32>( 0.000,  0.000),
        vec2<f32>( 0.420,  0.220),
        vec2<f32>(-0.380,  0.340),
        vec2<f32>(-0.190, -0.490),
        vec2<f32>( 0.540, -0.360),
        vec2<f32>( 0.880,  0.140),
        vec2<f32>(-0.840, -0.220),
        vec2<f32>( 0.160,  0.910),
        vec2<f32>(-0.280, -0.890),
    );
    var sum = 0.0;
    for (var k = 0; k < 9; k++) {
        let t = taps[k];
        let rot = vec2<f32>(t.x * ca - t.y * sa, t.x * sa + t.y * ca) * r;
        sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + rot, cascade, z);
    }
    return sum / 9.0;
}

fn sample_shadow(wpos: vec3<f32>, n: vec3<f32>, dist: f32, frag_xy: vec2<f32>) -> f32 {
    let strength = shadow_u.params.z;
    if strength <= 0.001 || shadow_u.params.w < 0.5 || dist >= shadow_u.params.y {
        return 1.0;
    }
    let c0_far = shadow_u.params.x;
    let c1_far = shadow_u.params.y;
    var vis = 1.0;
    if dist < c0_far - 3.5 {
        vis = pcf_cascade(wpos, n, 0, frag_xy);
    } else if dist < c0_far {
        let a = pcf_cascade(wpos, n, 0, frag_xy);
        let b = pcf_cascade(wpos, n, 1, frag_xy);
        vis = mix(a, b, smoothstep(c0_far - 3.5, c0_far, dist));
    } else {
        vis = pcf_cascade(wpos, n, 1, frag_xy);
    }
    let dist_fade = smoothstep(c1_far * 0.80, c1_far, dist);
    return mix(1.0, vis, strength * (1.0 - dist_fade));
}

// Returns sky colour in linear light.
fn sky_color_lin(dir: vec3<f32>) -> vec3<f32> {
    let up = normalize(u.cam.xyz);
    let elev = dot(dir, up);
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.18, 0.24, sun_up);
    let atm = 1.0 - u.params.x;
    let zenith = lin(vec3<f32>(0.26, 0.50, 0.90));
    let horizon = lin(vec3<f32>(0.70, 0.83, 0.96));
    let t = clamp(elev, 0.0, 1.0);
    var day_col = mix(horizon, zenith, sqrt(t)) * lin(u.fog_tint.rgb);
    let twilight = exp(-pow((sun_up - 0.02) * 5.2, 2.0));
    let sun_glow = max(dot(dir, u.sun.xyz), 0.0);
    let dusk_col = mix(lin(vec3<f32>(0.98, 0.50, 0.24)), lin(vec3<f32>(0.42, 0.26, 0.54)), sqrt(t));
    day_col = mix(day_col, dusk_col, clamp(twilight * (0.35 + 0.55 * sun_glow * sun_glow), 0.0, 0.88));
    let night_zenith = lin(vec3<f32>(0.022, 0.036, 0.088));
    let night_horizon = lin(vec3<f32>(0.062, 0.095, 0.185));
    let night_col = mix(night_horizon, night_zenith, sqrt(t));
    return mix(vec3<f32>(0.0), mix(night_col, day_col, day), atm);
}

fn apply_atmosphere(col_in: vec3<f32>, diff: vec3<f32>, dist: f32, sky_open: f32) -> vec3<f32> {
    var col = col_in;
    let density = u.params.w;
    if density > 0.0 || u.fog_tint.w > 0.0 || u.params.y > 0.5 {
        let dir = diff / max(dist, 1e-6);
        let sky_fog = sky_color_lin(dir);
        let fogc = mix(lin(vec3<f32>(0.02, 0.025, 0.035)), sky_fog, sky_open);
        var fog = 0.0;
        if density > 0.0 {
            fog = clamp(1.0 - exp(-dist * density), 0.0, 0.85);
        }
        if u.fog_tint.w > 0.0 {
            let cutoff = smoothstep(u.fog_tint.w * 0.72, u.fog_tint.w * 0.98, dist);
            fog = max(fog, cutoff);
        }
        if fog > 0.0 {
            col = mix(col, fogc, fog);
        }
        if u.params.y > 1.5 {
            col = mix(col, lin(vec3<f32>(0.72, 0.22, 0.03)), clamp(dist * 0.52, 0.0, 0.96));
        } else if u.params.y > 0.5 {
            let up = normalize(u.cam.xyz);
            let day = smoothstep(-0.14, 0.22, dot(up, u.sun.xyz));
            let uw_day = lin(vec3<f32>(0.05, 0.24, 0.42));
            let uw_night = lin(vec3<f32>(0.015, 0.06, 0.14));
            let uw_fog = mix(uw_night, uw_day, day);
            let f = clamp(1.0 - exp(-dist * 0.075), 0.0, 0.94);
            col = mix(col, uw_fog, f);
            // Soft upward sun-shaft glow when looking toward the sun from underwater.
            let shaft = pow(max(dot(dir, u.sun.xyz), 0.0), 6.0) * max(dot(dir, up), 0.0);
            col += lin(vec3<f32>(0.20, 0.55, 0.72)) * shaft * day * 0.45 * f;
        }
    }
    return col;
}

// Brightness of a light level given as 0..1 for 0..15: each level is 80%
// of the one above, and level 0 is black.
fn level(l: f32) -> f32 {
    return max(pow(0.8, (1.0 - l) * 15.0) - 0.035, 0.0) / 0.965;
}

struct SkyParts {
    ambient: vec3<f32>,
    direct: vec3<f32>,
};

// Split open-sky lighting (in linear light) into hemisphere ambient and direct
// sun/moon diffuse so shadows multiply only the direct component.
fn open_sky_parts(n: vec3<f32>, up: vec3<f32>, night_scale: f32) -> SkyParts {
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.12, 0.20, sun_up);
    let hemi = 0.5 + 0.5 * dot(n, up);
    let low_sun = exp(-pow((sun_up - 0.04) * 5.5, 2.0));

    // Daylight: cool sky hemisphere ambient + warm direct sunlight.
    let day_amb = mix(vec3<f32>(0.15, 0.19, 0.28), vec3<f32>(0.24, 0.30, 0.40), hemi);
    let sun_tint = mix(vec3<f32>(1.04, 0.99, 0.91), vec3<f32>(1.38, 0.68, 0.34), low_sun * 0.78);
    let sun_diff = max(dot(n, u.sun.xyz), 0.0) * smoothstep(-0.04, 0.14, sun_up);
    let day_dir = sun_tint * (0.94 * sun_diff);

    // Moonlight: readable cool indigo, intentionally low enough that lamps and
    // torches carve out clear warm pools of light at midnight.
    let moon_up = dot(up, u.moon.xyz);
    let moon_vis = smoothstep(-0.08, 0.20, moon_up);
    let moon_diff = max(dot(n, u.moon.xyz), 0.0) * moon_vis;
    let night_amb = vec3<f32>(0.022, 0.034, 0.064) * (0.72 + 0.36 * hemi) * night_scale;
    let night_dir = vec3<f32>(0.042, 0.060, 0.108) * moon_diff * night_scale;

    let amb_warm = mix(vec3<f32>(1.0), vec3<f32>(1.18, 0.86, 0.72), low_sun * 0.55);
    var out: SkyParts;
    out.ambient = mix(night_amb, day_amb, day) * amb_warm;
    out.direct = mix(night_dir, day_dir, day);
    return out;
}

fn open_sky_light(n: vec3<f32>, up: vec3<f32>, night_scale: f32) -> vec3<f32> {
    let p = open_sky_parts(n, up, night_scale);
    return p.ambient + p.direct;
}

// Shade a surface without distance fog and return linear HDR colour.
fn shade_surface(
    wpos: vec3<f32>,
    n_in: vec3<f32>,
    base_srgb: vec3<f32>,
    ao: f32,
    emissive: bool,
    lv: vec2<f32>,
    shadow: f32,
) -> vec3<f32> {
    var n = n_in;
    let diff = wpos - u.cam.xyz;
    let dist = length(diff);
    let to_cam = -diff / max(dist, 1e-6);
    if dot(n, to_cam) < 0.0 { n = -n; }
    let up = normalize(wpos);
    let ao_mul = 0.42 + 0.58 * (ao / 3.0);
    let sky_lv = pow(level(lv.x), 1.75);
    let sp = open_sky_parts(n, up, 1.0);
    let sky = (sp.ambient + sp.direct * shadow) * sky_lv;

    // A held light (u.sun.w, 0..15) lights what is near the player, fading one level a block.
    let held = clamp((u.sun.w - dist) / 15.0, 0.0, 1.0);
    let blk_lv = pow(level(max(lv.y, held)), 1.55);
    let blk = vec3<f32>(1.65, 0.94, 0.38) * blk_lv;

    // Block light adds less in bright noon sun, but at full strength under moonlight.
    let sky_luma = dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722));
    var light = sky + blk * (1.0 - 0.55 * clamp((sky_luma - 0.16) / 0.65, 0.0, 1.0));

    // Faint visibility floor so dark caves never crush to featureless zero.
    let near = exp(-dist * 0.22) * (0.4 + 0.6 * max(dot(n, to_cam), 0.0));
    light = max(light, vec3<f32>(0.0025, 0.0030, 0.0045) + vec3<f32>(0.014, 0.016, 0.022) * near);
    light = light * ao_mul;

    let base_lin = lin(base_srgb);
    if emissive {
        light = vec3<f32>(1.65);
    }
    return base_lin * light;
}

// Shade a surface and apply distance fog, returning linear HDR colour.
fn shade_shadowed(
    wpos: vec3<f32>,
    n_in: vec3<f32>,
    base_srgb: vec3<f32>,
    ao: f32,
    emissive: bool,
    lv: vec2<f32>,
    shadow: f32,
) -> vec3<f32> {
    let diff = wpos - u.cam.xyz;
    let dist = length(diff);
    let col = shade_surface(wpos, n_in, base_srgb, ao, emissive, lv, shadow);
    return apply_atmosphere(col, diff, dist, lv.x);
}

fn shade(wpos: vec3<f32>, n_in: vec3<f32>, base: vec3<f32>, ao: f32, emissive: bool, lv: vec2<f32>) -> vec3<f32> {
    return shade_shadowed(wpos, n_in, base, ao, emissive, lv, 1.0);
}
