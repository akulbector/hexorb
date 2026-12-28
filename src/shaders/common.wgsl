struct U {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam: vec4<f32>,      // xyz camera position, w time
    sun: vec4<f32>,      // xyz sun direction, w light of the item the player holds (0..15)
    moon: vec4<f32>,     // xyz moon direction, w lunar phase (0..1)
    params: vec4<f32>,   // x altitude (0 surface .. 1 space), y camera under water (1) or lava (2), z r_sea, w fog_density
    fog_tint: vec4<f32>, // rgb linear biome sky/fog tint, w view_fade_dist (0 = disabled)
    coarse: vec4<f32>,   // x split_threshold, y base_face_blocks (freq), z orbit_rim_strength, w sea_radius
    fx: vec4<f32>,       // x vignette, y damage_flash, z sprint_blend, w water_full
    sky_fx: vec4<f32>,   // x clouds_on, y weather_wet, z weather_snow, w star_angle
    realm: vec4<f32>,    // x 1 under a vault, y seam glow, z cos(cloud0_drift), w sin(cloud0_drift)
    hollow: vec4<f32>,   // xyz camera in the inside-out picture, w inversion constant (0 = drawn as stored)
    atm_fx: vec4<f32>,   // x underwater depth (blocks), y wind strength, z lightning flash, w fog bank density
    fog_bank: vec4<f32>, // rgb linear fog bank / sand haze tint, w atmosphere full (1) or simple (0)
    lights: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var<uniform> u: U;

// A realm with a hollow sky is drawn inside out (see render/hollow.rs).
fn in_hollow() -> bool {
    return u.hollow.w > 0.0;
}

// Clip position of world point `p`, inside out in a hollow realm.
fn to_clip(p: vec3<f32>) -> vec4<f32> {
    if in_hollow() {
        return u.view_proj * vec4<f32>(p * (u.hollow.w / max(dot(p, p), 1e-6)), 1.0);
    }
    return u.view_proj * vec4<f32>(p, 1.0);
}

// Per-material look, filled from the block table and the figure part
// table (see defs/looks.rs). `pattern` numbers match `Pattern` there.
struct Look {
    a: vec4<f32>,     // rgb, w: speckle base
    b: vec4<f32>,     // rgb, w: speckle amount
    c: vec4<f32>,     // rgb
    info: vec4<u32>,  // x pattern, y glow
};

@group(0) @binding(1) var<uniform> looks: array<Look, 512>;

fn unpack_mat(data: u32) -> u32 {
    return (data & 255u) | (((data >> 29u) & 1u) << 8u);
}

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
@group(1) @binding(3) var noise_tex: texture_3d<f32>;
@group(1) @binding(4) var noise_sampler: sampler;

// Convert authored sRGB colour to linear light (accurate cubic polynomial, no transcendentals).
fn lin(c_in: vec3<f32>) -> vec3<f32> {
    let c = max(c_in, vec3<f32>(0.0));
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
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
    return textureSampleLevel(noise_tex, noise_sampler, p * 0.015625, 0.0).r;
}

// Cloud shell radii (layer 0 lower cumulus, layer 1 higher wisps).
fn cloud_radii() -> vec2<f32> {
    let r_sea = max(u.coarse.w, 32.0);
    let alt0 = mix(30.0, 56.0, clamp((r_sea - 40.0) / 400.0, 0.0, 1.0));
    return vec2<f32>(r_sea + alt0, r_sea + alt0 + 16.0);
}

// Smooth drifting cloud density (0..1) on the planet sphere at unit direction `sdir`.
// Uses two hardware trilinear fetches from the 64^3 tileable 3D noise volume
// (R = octave 1 at period 64, G = pre-blended octaves 2 + 3).
fn cloud_density_dir(sdir: vec3<f32>, layer: f32, wet: f32) -> f32 {
    let r_sea = max(u.coarse.w, 32.0);
    let freq = clamp(r_sea * 0.052, 3.4, 46.0) * select(1.0, 1.38, layer > 0.5);
    var ca = u.realm.z;
    var sa = u.realm.w;
    if layer > 0.5 {
        let drift_a = u.cam.w * 0.0026 * (145.0 / max(r_sea, 36.0));
        ca = cos(drift_a);
        sa = sin(drift_a);
    }
    let rot_dir = vec3<f32>(sdir.x * ca - sdir.z * sa, sdir.y, sdir.x * sa + sdir.z * ca);
    let p = rot_dir * freq + vec3<f32>(layer * 17.3, layer * 5.7, layer * 11.1);
    let n1 = textureSampleLevel(noise_tex, noise_sampler, p * 0.015625, 0.0).r;
    let n23 = textureSampleLevel(noise_tex, noise_sampler, p * 0.0665625 + vec3<f32>(0.13, 0.07, 0.21), 0.0).g;
    let fbm = n1 * 0.56 + n23 * 0.44;
    let cover = select(0.51, 0.60, layer > 0.5) - wet * select(0.20, 0.14, layer > 0.5);
    return smoothstep(cover, cover + 0.22, fbm);
}

// Fast 1-tap cloud density using only octave 1 for soft ground shadows and sun self-shadowing.
fn cloud_density_coarse(sdir: vec3<f32>, layer: f32, wet: f32) -> f32 {
    let r_sea = max(u.coarse.w, 32.0);
    let freq = clamp(r_sea * 0.052, 3.4, 46.0) * select(1.0, 1.38, layer > 0.5);
    var ca = u.realm.z;
    var sa = u.realm.w;
    if layer > 0.5 {
        let drift_a = u.cam.w * 0.0026 * (145.0 / max(r_sea, 36.0));
        ca = cos(drift_a);
        sa = sin(drift_a);
    }
    let rot_dir = vec3<f32>(sdir.x * ca - sdir.z * sa, sdir.y, sdir.x * sa + sdir.z * ca);
    let p = rot_dir * freq + vec3<f32>(layer * 17.3, layer * 5.7, layer * 11.1);
    let n1 = textureSampleLevel(noise_tex, noise_sampler, p * 0.015625, 0.0).r;
    let cover = select(0.51, 0.60, layer > 0.5) - wet * select(0.20, 0.14, layer > 0.5);
    return smoothstep(cover, cover + 0.24, n1);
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
    let d = cloud_density_coarse(hit, 0.0, u.sky_fx.y);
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

const VAULT_LOW: vec3<f32> = vec3<f32>(0.07074, 0.011238, 0.003862);
const VAULT_HIGH: vec3<f32> = vec3<f32>(0.017745, 0.002879, 0.002051);
const VAULT_ROCK: vec3<f32> = vec3<f32>(0.011238, 0.003351, 0.002051);
const VAULT_GLOW: vec3<f32> = vec3<f32>(1.0, 0.349351, 0.060778);
const SKY_ZENITH: vec3<f32> = vec3<f32>(0.035754, 0.198944, 0.79311);
const SKY_HORIZON: vec3<f32> = vec3<f32>(0.428075, 0.6637, 0.935186);
const WARM_HOR_A: vec3<f32> = vec3<f32>(0.832402, 0.164284, 0.07074);
const WARM_HOR_B: vec3<f32> = vec3<f32>(1.359989, 0.374624, 0.043298);
const TWI_ZEN: vec3<f32> = vec3<f32>(0.043298, 0.028991, 0.181162);
const NIGHT_ZEN: vec3<f32> = vec3<f32>(0.000145, 0.000514, 0.004077);
const NIGHT_HOR: vec3<f32> = vec3<f32>(0.001762, 0.004763, 0.021611);
const STORM_DAY_A: vec3<f32> = vec3<f32>(0.093165, 0.118994, 0.164284);
const STORM_DAY_B: vec3<f32> = vec3<f32>(0.022993, 0.035754, 0.060778);
const STORM_NIGHT: vec3<f32> = vec3<f32>(0.000145, 0.000273, 0.000936);
const DARK_FOG: vec3<f32> = vec3<f32>(0.000183, 0.000299, 0.000627);
const LAVA_FOG: vec3<f32> = vec3<f32>(0.485435, 0.035754, 0.000446);
const UW_SHALLOW: vec3<f32> = vec3<f32>(0.011, 0.145, 0.225);
const UW_DAY: vec3<f32> = vec3<f32>(0.0018, 0.048, 0.155);
const UW_DEEP: vec3<f32> = vec3<f32>(0.00035, 0.0075, 0.042);
const UW_NIGHT: vec3<f32> = vec3<f32>(0.000097, 0.002051, 0.013228);
const UW_SHAFT: vec3<f32> = vec3<f32>(0.028991, 0.26841, 0.485435);
const SNOW_DUST: vec3<f32> = vec3<f32>(0.79311, 0.872733, 0.956527);

// Haze under a vault: dark rock warmed by the seams, tinted by the biome.
fn vault_haze(elev: f32) -> vec3<f32> {
    return mix(VAULT_LOW, VAULT_HIGH, clamp(elev, 0.0, 1.0)) * u.fog_tint.rgb * (0.7 + 0.4 * u.realm.y);
}

// The vault overhead: rock crossed by glowing seams that slowly pulse.
fn vault_color(dir: vec3<f32>, elev: f32) -> vec3<f32> {
    let p = dir * 12.0;
    let n = noise3(p) * 0.65 + noise3(p * 2.7 + vec3<f32>(3.1, 1.7, 5.3)) * 0.35;
    let seam = 1.0 - smoothstep(0.0, 0.012, abs(n - 0.5));
    let halo = 1.0 - smoothstep(0.0, 0.06, abs(n - 0.5));
    let rock = VAULT_ROCK * (0.7 + 0.6 * noise3(p * 4.0));
    let glow = VAULT_GLOW * (seam * 1.1 + halo * 0.18) * u.realm.y;
    let col = rock + glow * smoothstep(-0.1, 0.4, elev);
    return mix(vault_haze(elev), col, smoothstep(0.02, 0.45, elev));
}

const HOLLOW_HAZE: vec3<f32> = vec3<f32>(0.16, 0.15, 0.26);
const HOLLOW_LIGHT: vec3<f32> = vec3<f32>(1.0, 0.86, 0.56);

// Haze inside a hollow realm: pale violet air lit by the light at the centre.
fn hollow_haze() -> vec3<f32> {
    return HOLLOW_HAZE * u.fog_tint.rgb * (0.8 + 0.3 * u.realm.y);
}

// Returns sky colour in linear light.
fn sky_color_lin(dir: vec3<f32>) -> vec3<f32> {
    let up = normalize(u.cam.xyz);
    if in_hollow() {
        return hollow_haze() + HOLLOW_LIGHT * 0.35 * max(dot(dir, up), 0.0) * u.realm.y;
    }
    if under_vault() {
        return vault_color(dir, dot(dir, up));
    }
    let elev = dot(dir, up);
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.18, 0.24, sun_up);
    let atm = 1.0 - u.params.x;
    let t = clamp(elev, 0.0, 1.0);
    let st = sqrt(t);
    var col = vec3<f32>(0.0);
    if day > 0.001 {
        let pt = mix(st, t, 0.10);
        var day_col = mix(SKY_HORIZON, SKY_ZENITH, pt) * u.fog_tint.rgb;
        // Rich dawn/dusk twilight: golden-amber horizon near sun, coral band, twilight violet zenith.
        let twi_x = (sun_up - 0.01) * 5.0;
        let twilight = exp(-twi_x * twi_x);
        if twilight > 0.002 {
            let sun_glow = max(dot(dir, u.sun.xyz), 0.0);
            let low_band = exp(-pow(max(elev, 0.0) * 3.8, 1.4));
            let warm_hor = mix(WARM_HOR_A, WARM_HOR_B, sun_glow * sun_glow);
            let dusk_col = mix(TWI_ZEN, warm_hor, low_band);
            day_col = mix(day_col, dusk_col, clamp(twilight * (0.48 + 0.48 * sun_glow), 0.0, 0.92));
        }
        col = day_col;
    }
    if day < 0.999 {
        let night_col = mix(NIGHT_HOR, NIGHT_ZEN, st);
        col = mix(night_col, col, day);
    }

    // Weather overcast darkens and cools the sky; thunderstorms darken it further,
    // and lightning flashes illuminate the clouds briefly.
    let wet = u.sky_fx.y;
    let wind_storm = u.atm_fx.y;
    if wet > 0.001 {
        let storm_day = mix(STORM_DAY_A, STORM_DAY_B, sqrt(t)) * mix(1.0, 0.42, wind_storm * wet);
        let storm_col = mix(STORM_NIGHT, storm_day, day);
        col = mix(col, storm_col, clamp(wet * (0.72 + 0.24 * wind_storm), 0.0, 0.96));
    }
    let flash = u.atm_fx.z;
    if flash > 0.001 {
        col += vec3<f32>(0.55, 0.66, 0.92) * flash * (0.55 + 0.45 * t);
    }
    return col * atm;
}

fn apply_atmosphere_sky(col_in: vec3<f32>, diff: vec3<f32>, dist: f32, sky_open: f32, has_sky: bool, sky_in: vec3<f32>) -> vec3<f32> {
    var col = col_in;
    let density = u.params.w;
    if density > 0.0 || u.fog_tint.w > 0.0 || u.params.y > 0.5 || u.atm_fx.w > 0.001 {
        var fog = 0.0;
        if density > 0.0 {
            fog = clamp(1.0 - exp(-dist * density), 0.0, 0.85);
        }
        if u.fog_tint.w > 0.0 {
            let cutoff = smoothstep(u.fog_tint.w * 0.72, u.fog_tint.w * 0.98, dist);
            fog = max(fog, cutoff);
        }
        let dir = diff / max(dist, 1e-6);
        if fog > 0.0 {
            var sky_fog = sky_in;
            if !has_sky {
                if in_hollow() {
                    sky_fog = hollow_haze();
                } else if under_vault() {
                    sky_fog = vault_haze(dot(dir, normalize(u.cam.xyz)));
                } else {
                    sky_fog = sky_color_lin(dir);
                }
            }
            let fogc = mix(DARK_FOG, sky_fog, sky_open);
            col = mix(col, fogc, fog);
        }
        if u.params.y < 0.5 && u.atm_fx.w > 0.001 && !in_hollow() && !under_vault() {
            let up = normalize(u.cam.xyz);
            let day = smoothstep(-0.16, 0.22, dot(up, u.sun.xyz));
            let low_band = 1.0 - smoothstep(-0.04, 0.44, dot(dir, up));
            let bank = clamp(1.0 - exp(-dist * 0.036 * u.atm_fx.w), 0.0, 0.84) * low_band * sky_open;
            let haze_col = u.fog_bank.rgb * (0.14 + 0.86 * day) * mix(1.0, 0.55, u.sky_fx.y);
            col = mix(col, haze_col, bank);
        }
        if u.params.y > 1.5 {
            col = mix(col, LAVA_FOG, clamp(dist * 0.52, 0.0, 0.96));
        } else if u.params.y > 0.5 {
            let up = normalize(u.cam.xyz);
            let day = smoothstep(-0.14, 0.22, dot(up, u.sun.xyz));
            let depth_t = clamp(u.atm_fx.x / 12.0, 0.0, 1.0);
            let uw_day = mix(
                mix(UW_SHALLOW, UW_DAY, smoothstep(0.0, 0.45, depth_t)),
                UW_DEEP,
                smoothstep(0.38, 1.0, depth_t),
            );
            let uw_fog = mix(UW_NIGHT, uw_day, day);
            let uw_k = mix(0.052, 0.095, depth_t);
            let f = clamp(1.0 - exp(-dist * uw_k), 0.0, 0.95);
            col = mix(col, uw_fog, f);
            // Soft upward sun-shaft glow and shimmering diagonal light rays underwater.
            let sd = max(dot(dir, u.sun.xyz), 0.0);
            let sd2 = sd * sd;
            let shaft = sd2 * sd2 * sd2 * max(dot(dir, up), 0.0);
            var ray_mul = 1.0;
            if u.fx.w > 0.5 {
                let s_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(u.sun.y) > 0.9);
                let s1 = normalize(cross(u.sun.xyz, s_ref));
                let s2 = cross(u.sun.xyz, s1);
                let mid = u.cam.xyz + dir * min(dist * 0.5, 9.0);
                let a = dot(mid, s1) * 0.65 + u.cam.w * 0.45;
                let b = dot(mid, s2) * 0.65 - u.cam.w * 0.35;
                let beams = pow(0.5 + 0.5 * sin(a + sin(b * 0.9)), 3.0) * (0.65 + 0.35 * cos(b * 1.4 - a * 0.5));
                let ray_vis = smoothstep(0.8, 9.0, dist) * (1.0 - 0.72 * depth_t);
                col += UW_SHAFT * (beams * ray_vis * day * 0.24 * (0.35 + 0.65 * sd));
                ray_mul = 1.25 - 0.5 * depth_t;
            }
            col += UW_SHAFT * shaft * day * 0.48 * ray_mul * f;
        }
    }
    return col;
}

fn apply_atmosphere(col_in: vec3<f32>, diff: vec3<f32>, dist: f32, sky_open: f32) -> vec3<f32> {
    return apply_atmosphere_sky(col_in, diff, dist, sky_open, false, vec3<f32>(0.0));
}

// Brightness of a light level given as 0..1 for 0..15: each level is 80%
// of the one above, and level 0 is black.
fn level(l: f32) -> f32 {
    return max(exp2((1.0 - l) * -3.4828922) - 0.035, 0.0) / 0.965;
}

struct SkyParts {
    ambient: vec3<f32>,
    direct: vec3<f32>,
};

// Split open-sky lighting (in linear light) into hemisphere ambient and direct
// sun/moon diffuse so shadows multiply only the direct component.
fn open_sky_parts(n: vec3<f32>, up: vec3<f32>, night_scale: f32) -> SkyParts {
    if in_hollow() {
        // the light at the centre is overhead everywhere, and the air glows
        let hemi_h = 0.5 + 0.5 * dot(n, up);
        var h: SkyParts;
        h.ambient = vec3<f32>(0.26, 0.27, 0.38) * (0.55 + 0.45 * hemi_h);
        h.direct = HOLLOW_LIGHT * 0.78 * max(dot(n, up), 0.0) * u.realm.y;
        return h;
    }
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
    let ls_x = (sun_up - 0.04) * 5.5;
    let low_sun = exp(-ls_x * ls_x);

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
    let storm_dim = mix(1.0, 0.58, u.atm_fx.y * wet);
    var out: SkyParts;
    out.ambient = mix(night_amb, day_amb, day) * amb_warm * mix(1.0, 0.62, wet) * storm_dim;
    out.direct = mix(night_dir, day_dir, day) * mix(1.0, 0.28, wet) * storm_dim;
    if u.atm_fx.z > 0.001 {
        out.ambient += vec3<f32>(0.36, 0.44, 0.65) * u.atm_fx.z;
    }
    return out;
}

fn open_sky_light(n: vec3<f32>, up: vec3<f32>, night_scale: f32) -> vec3<f32> {
    let p = open_sky_parts(n, up, night_scale);
    return p.ambient + p.direct;
}

// Shade a surface without distance fog and return linear HDR colour.
fn shade_surface_view(
    wpos: vec3<f32>,
    diff: vec3<f32>,
    dist: f32,
    to_cam: vec3<f32>,
    n_in: vec3<f32>,
    base_srgb: vec3<f32>,
    ao: f32,
    emissive: bool,
    lv: vec2<f32>,
    shadow: f32,
) -> vec3<f32> {
    var n = n_in;
    if dot(n, to_cam) < 0.0 { n = -n; }
    let up = normalize(wpos);
    let ao_mul = 0.42 + 0.58 * (ao / 3.0);
    var sky_lv = 0.0;
    if lv.x >= 0.999 {
        sky_lv = 1.0;
    } else if lv.x > 0.001 {
        sky_lv = pow(level(lv.x), 1.75);
    }
    let sp = open_sky_parts(n, up, 1.0);
    var csh = 1.0;
    if dist < 145.0 && sky_lv > 0.001 && shadow > 0.001 && (sp.direct.x + sp.direct.y + sp.direct.z) > 0.001 {
        csh = cloud_ground_shadow(wpos, up);
    }
    let sky = (sp.ambient + sp.direct * shadow * csh) * sky_lv;

    // A held light (u.sun.w, 0..15) lights what is near the player, fading one level a block.
    let held = clamp((u.sun.w - dist) / 15.0, 0.0, 1.0);
    var blk_in = max(lv.y, held);
    for (var i = 0u; i < 8u; i++) {
        let point = u.lights[i];
        if point.w <= 0.0 { break; }
        blk_in = max(blk_in, (point.w - distance(wpos, point.xyz)) / 15.0);
    }
    var blk_lv = 0.0;
    if blk_in > 0.001 {
        blk_lv = pow(level(blk_in), 1.55);
    }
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
            base_lin = mix(base_lin, SNOW_DUST, top_mask * 0.42);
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

fn shade_surface(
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
    let to_cam = -diff / max(dist, 1e-6);
    return shade_surface_view(wpos, diff, dist, to_cam, n_in, base_srgb, ao, emissive, lv, shadow);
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
    let to_cam = -diff / max(dist, 1e-6);
    let col = shade_surface_view(wpos, diff, dist, to_cam, n_in, base_srgb, ao, emissive, lv, shadow);
    return apply_atmosphere(col, diff, dist, lv.x);
}

fn shade(wpos: vec3<f32>, n_in: vec3<f32>, base: vec3<f32>, ao: f32, emissive: bool, lv: vec2<f32>) -> vec3<f32> {
    return shade_shadowed(wpos, n_in, base, ao, emissive, lv, 1.0);
}
