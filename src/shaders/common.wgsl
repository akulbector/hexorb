struct U {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam: vec4<f32>,      // xyz camera position, w time
    sun: vec4<f32>,      // xyz sun direction, w light of the item the player holds (0..15)
    params: vec4<f32>,   // x altitude (0 surface .. 1 space), y camera under water (1) or lava (2), z r_sea, w fog_density
    fog_tint: vec4<f32>, // rgb biome sky/fog tint, w view_fade_dist (0 = disabled)
    coarse: vec4<f32>,   // x split_threshold, y base_face_blocks (freq), z orbit_rim_strength, w sea_radius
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

// colours below are authored as sRGB values; the render target is sRGB,
// so convert to linear on output.
fn lin(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453);
}

fn sky_color(dir: vec3<f32>) -> vec3<f32> {
    let up = normalize(u.cam.xyz);
    let elev = dot(dir, up);
    let day = smoothstep(-0.2, 0.25, dot(up, u.sun.xyz));
    let atm = 1.0 - u.params.x;
    let zenith = vec3<f32>(0.30, 0.52, 0.90);
    let horizon = vec3<f32>(0.72, 0.83, 0.96);
    let t = clamp(elev, 0.0, 1.0);
    var day_col = mix(horizon, zenith, sqrt(t)) * u.fog_tint.rgb;
    // warm tint near the sun at dusk
    let dusk = (1.0 - abs(dot(up, u.sun.xyz))) * max(dot(dir, u.sun.xyz), 0.0);
    day_col = mix(day_col, vec3<f32>(1.0, 0.55, 0.3), clamp(dusk * dusk * 0.8, 0.0, 1.0));
    let night_zenith = vec3<f32>(0.025, 0.04, 0.095);
    let night_horizon = vec3<f32>(0.075, 0.11, 0.21);
    let night_col = mix(night_horizon, night_zenith, sqrt(t));
    return mix(vec3<f32>(0.0), mix(night_col, day_col, day), atm);
}

fn apply_atmosphere(col_in: vec3<f32>, diff: vec3<f32>, dist: f32, sky_open: f32) -> vec3<f32> {
    var col = col_in;
    let density = u.params.w;
    if density > 0.0 || u.fog_tint.w > 0.0 || u.params.y > 0.5 {
        let dir = diff / max(dist, 1e-6);
        let sky_fog = sky_color(dir);
        let fogc = mix(vec3<f32>(0.02, 0.025, 0.035), sky_fog, sky_open);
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
            col = mix(col, vec3<f32>(0.55, 0.18, 0.02), clamp(dist * 0.5, 0.0, 0.95));
        } else if u.params.y > 0.5 {
            col = mix(col, vec3<f32>(0.05, 0.15, 0.35), clamp(dist * 0.06, 0.0, 0.9));
        }
    }
    return col;
}

// Brightness of a light level given as 0..1 for 0..15: each level is 80%
// of the one above, and level 0 is black.
fn level(l: f32) -> f32 {
    return max(pow(0.8, (1.0 - l) * 15.0) - 0.035, 0.0) / 0.965;
}

// Light the open sky gives a surface facing `n` at direction `up` from the
// planet centre: sunlight by day, cool moonlight by night, warmer around
// sunrise and sunset. `night_scale` dims the night side (from orbit).
// Blocks (scaled by their sky light) and far terrain both use it, so the
// change from one to the other does not show.
fn open_sky_light(n: vec3<f32>, up: vec3<f32>, night_scale: f32) -> vec3<f32> {
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.12, 0.2, sun_up);
    let sun_diff = max(dot(n, u.sun.xyz), 0.0) * day;
    let day_light = vec3<f32>(0.45 + 0.62 * sun_diff);
    let moon_dir = normalize(-u.sun.xyz + up * 0.55);
    let moon_diff = max(dot(n, moon_dir), 0.0);
    let hemi = 0.5 + 0.5 * dot(n, up);
    let night_light = vec3<f32>(0.76, 0.86, 1.08) * (0.28 + 0.07 * hemi + 0.17 * moon_diff) * night_scale;
    let low_sun = exp(-pow((sun_up - 0.04) * 6.0, 2.0));
    let warm = mix(vec3<f32>(1.0), vec3<f32>(1.22, 0.9, 0.7), low_sun * 0.7);
    return mix(night_light, day_light, day) * warm;
}

fn shade(wpos: vec3<f32>, n_in: vec3<f32>, base: vec3<f32>, ao: f32, emissive: bool, lv: vec2<f32>) -> vec3<f32> {
    var n = n_in;
    let diff = wpos - u.cam.xyz;
    let dist = length(diff);
    let to_cam = -diff / max(dist, 1e-6);
    if dot(n, to_cam) < 0.0 { n = -n; }
    let up = normalize(wpos);
    let ao_mul = 0.5 + 0.5 * ao / 3.0;
    let sky = open_sky_light(n, up, 1.0) * level(lv.x);
    // a held light (u.sun.w, 0..15) lights what is near the player, fading one level a block
    let held = clamp((u.sun.w - dist) / 15.0, 0.0, 1.0);
    let blk = vec3<f32>(1.25, 0.9, 0.55) * level(max(lv.y, held));
    // block light adds less where daylight already lights a surface, but
    // all of it under moonlight, so lamps show at night
    let sky_luma = dot(sky, vec3<f32>(0.3, 0.5, 0.2));
    var light = sky + blk * (1.0 - 0.6 * clamp(sky_luma - 0.45, 0.0, 1.0));
    // never pure black: a faint floor everywhere and a little more right around the player
    let near = exp(-dist * 0.22) * (0.4 + 0.6 * max(dot(n, to_cam), 0.0));
    light = max(light, vec3<f32>(0.03, 0.032, 0.04) + vec3<f32>(0.07, 0.075, 0.09) * near);
    light = light * ao_mul;
    if emissive { light = vec3<f32>(1.25); }
    return apply_atmosphere(base * light, diff, dist, lv.x);
}
