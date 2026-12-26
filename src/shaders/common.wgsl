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
    realm: vec4<f32>,    // x 1 under a vault (no sun, moon or stars), y seam glow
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

fn hash3(p: vec3<f32>) -> f32 {
    let h = dot(p, vec3<f32>(127.1, 311.7, 74.7));
    return fract(sin(h) * 43758.5453123);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let n000 = hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash3(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    return mix(mix(nx00, nx10, u.y), mix(nx01, nx11, u.y), u.z);
}

// Cloud shell radii (layer 0 lower cumulus, layer 1 higher wisps).
fn cloud_radii() -> vec2<f32> {
    let r_sea = max(u.coarse.w, 32.0);
    let alt0 = mix(30.0, 56.0, clamp((r_sea - 40.0) / 400.0, 0.0, 1.0));
    return vec2<f32>(r_sea + alt0, r_sea + alt0 + 16.0);
}

// Smooth drifting cloud density (0..1) on the planet sphere at unit direction `sdir`.
fn cloud_density_dir(sdir: vec3<f32>, layer: f32, wet: f32) -> f32 {
    let r_sea = max(u.coarse.w, 32.0);
    let freq = clamp(r_sea * 0.052, 3.4, 46.0) * select(1.0, 1.38, layer > 0.5);
    let drift_a = u.cam.w * select(0.0042, 0.0026, layer > 0.5) * (145.0 / max(r_sea, 36.0));
    let ca = cos(drift_a);
    let sa = sin(drift_a);
    let rot_dir = vec3<f32>(sdir.x * ca - sdir.z * sa, sdir.y, sdir.x * sa + sdir.z * ca);
    let p = rot_dir * freq + vec3<f32>(layer * 17.3, layer * 5.7, layer * 11.1);
    let n1 = noise3(p);
    let n2 = noise3(p * 2.13 + vec3<f32>(4.1, 2.3, 7.9));
    let n3 = noise3(p * 4.35 - vec3<f32>(1.7, 6.2, 3.4));
    let fbm = n1 * 0.56 + n2 * 0.30 + n3 * 0.14;
    let cover = select(0.51, 0.60, layer > 0.5) - wet * select(0.20, 0.14, layer > 0.5);
    return smoothstep(cover, cover + 0.22, fbm);
}

// Cheap 1-tap ground cloud shadow factor (0.76..1.0) along the sun ray.
fn cloud_ground_shadow(wpos: vec3<f32>, up: vec3<f32>) -> f32 {
    if u.sky_fx.x < 0.5 {
        return 1.0;
    }
    let sun_up = dot(up, u.sun.xyz);
    if sun_up <= 0.04 {
        return 1.0;
    }
    let r_c = cloud_radii().x;
    let b = dot(wpos, u.sun.xyz);
    let c = dot(wpos, wpos) - r_c * r_c;
    let disc = b * b - c;
    if disc <= 0.0 {
        return 1.0;
    }
    let t = -b + sqrt(disc);
    if t <= 0.0 {
        return 1.0;
    }
    let hit = normalize(wpos + u.sun.xyz * t);
    let d = cloud_density_dir(hit, 0.0, u.sky_fx.y);
    return mix(1.0, 0.76, d * smoothstep(0.04, 0.22, sun_up));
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

fn under_vault() -> bool {
    return u.realm.x > 0.5;
}

// Haze under a vault: dark rock warmed by the seams, tinted by the biome.
fn vault_haze(elev: f32) -> vec3<f32> {
    let low = lin(vec3<f32>(0.30, 0.13, 0.08));
    let high = lin(vec3<f32>(0.16, 0.07, 0.06));
    return mix(low, high, clamp(elev, 0.0, 1.0)) * lin(u.fog_tint.rgb) * (0.7 + 0.4 * u.realm.y);
}

// The vault overhead: rock crossed by glowing seams that slowly pulse.
fn vault_color(dir: vec3<f32>, elev: f32) -> vec3<f32> {
    let p = dir * 12.0;
    let n = noise3(p) * 0.65 + noise3(p * 2.7 + vec3<f32>(3.1, 1.7, 5.3)) * 0.35;
    let seam = 1.0 - smoothstep(0.0, 0.012, abs(n - 0.5));
    let halo = 1.0 - smoothstep(0.0, 0.06, abs(n - 0.5));
    let rock = lin(vec3<f32>(0.13, 0.075, 0.06)) * (0.7 + 0.6 * noise3(p * 4.0));
    let glow = lin(vec3<f32>(1.0, 0.62, 0.28)) * (seam * 1.1 + halo * 0.18) * u.realm.y;
    let col = rock + glow * smoothstep(-0.1, 0.4, elev);
    return mix(vault_haze(elev), col, smoothstep(0.02, 0.45, elev));
}

// Returns sky colour in linear light.
fn sky_color_lin(dir: vec3<f32>) -> vec3<f32> {
    let up = normalize(u.cam.xyz);
    if under_vault() {
        return vault_color(dir, dot(dir, up));
    }
    let elev = dot(dir, up);
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.18, 0.24, sun_up);
    let atm = 1.0 - u.params.x;
    let zenith = lin(vec3<f32>(0.22, 0.48, 0.90));
    let horizon = lin(vec3<f32>(0.68, 0.83, 0.97));
    let t = clamp(elev, 0.0, 1.0);
    var day_col = mix(horizon, zenith, pow(t, 0.55)) * lin(u.fog_tint.rgb);

    // Rich dawn/dusk twilight: golden-amber horizon near sun, coral band, twilight violet zenith.
    let twilight = exp(-pow((sun_up - 0.01) * 5.0, 2.0));
    let sun_glow = max(dot(dir, u.sun.xyz), 0.0);
    let low_band = exp(-pow(max(elev, 0.0) * 3.8, 1.4));
    let warm_hor = mix(lin(vec3<f32>(0.92, 0.44, 0.30)), lin(vec3<f32>(1.15, 0.64, 0.24)), sun_glow * sun_glow);
    let twi_zen = lin(vec3<f32>(0.24, 0.20, 0.46));
    let dusk_col = mix(twi_zen, warm_hor, low_band);
    day_col = mix(day_col, dusk_col, clamp(twilight * (0.48 + 0.48 * sun_glow), 0.0, 0.92));

    let night_zenith = lin(vec3<f32>(0.018, 0.032, 0.082));
    let night_horizon = lin(vec3<f32>(0.056, 0.088, 0.175));
    let night_col = mix(night_horizon, night_zenith, sqrt(t));
    var col = mix(night_col, day_col, day);

    // Weather overcast darkens and cools the sky.
    let wet = u.sky_fx.y;
    if wet > 0.001 {
        let storm_day = mix(lin(vec3<f32>(0.34, 0.38, 0.44)), lin(vec3<f32>(0.18, 0.22, 0.28)), sqrt(t));
        let storm_night = lin(vec3<f32>(0.018, 0.024, 0.042));
        let storm_col = mix(storm_night, storm_day, day);
        col = mix(col, storm_col, wet * 0.72);
    }
    return mix(vec3<f32>(0.0), col, atm);
}

fn apply_atmosphere(col_in: vec3<f32>, diff: vec3<f32>, dist: f32, sky_open: f32) -> vec3<f32> {
    var col = col_in;
    let density = u.params.w;
    if density > 0.0 || u.fog_tint.w > 0.0 || u.params.y > 0.5 {
        let dir = diff / max(dist, 1e-6);
        var sky_fog = sky_color_lin(dir);
        if under_vault() {
            sky_fog = vault_haze(dot(dir, normalize(u.cam.xyz)));
        }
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
    if under_vault() {
        // warm light from every side of the vault, a little more from above
        let hemi_v = 0.5 + 0.5 * dot(n, up);
        var v: SkyParts;
        v.ambient = vec3<f32>(0.62, 0.42, 0.32) * (0.6 + 0.4 * hemi_v) * u.realm.y;
        v.direct = vec3<f32>(0.0);
        return v;
    }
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
    let wet = u.sky_fx.y;
    var out: SkyParts;
    out.ambient = mix(night_amb, day_amb, day) * amb_warm * mix(1.0, 0.62, wet);
    out.direct = mix(night_dir, day_dir, day) * mix(1.0, 0.28, wet);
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
    let csh = cloud_ground_shadow(wpos, up);
    let sky = (sp.ambient + sp.direct * shadow * csh) * sky_lv;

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

    var base_lin = lin(base_srgb);
    // Cheap weather ground finish on exposed top surfaces (wet sheen in rain, frost dusting in snow).
    if u.sky_fx.y > 0.05 && !emissive && lv.x > 0.82 {
        let top_mask = smoothstep(0.55, 0.90, dot(n, up)) * u.sky_fx.y;
        if u.sky_fx.z > 0.5 {
            base_lin = mix(base_lin, lin(vec3<f32>(0.90, 0.94, 0.98)), top_mask * 0.42);
        } else {
            base_lin *= mix(1.0, 0.76, top_mask);
            let h_wet = normalize(to_cam + up * 0.8 + u.sun.xyz * 0.2);
            let sheen = pow(max(dot(n, h_wet), 0.0), 28.0) * top_mask * 0.16 * sky_lv;
            light += vec3<f32>(0.7, 0.82, 0.95) * sheen;
        }
    }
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
