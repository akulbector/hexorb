struct U {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam: vec4<f32>,     // xyz camera position, w time
    sun: vec4<f32>,     // xyz sun direction, w unused
    params: vec4<f32>,  // x altitude (0 surface .. 1 space), y camera under water (1) or lava (2), z surface radius
};

@group(0) @binding(0) var<uniform> u: U;

// colours below are authored as sRGB values; the render target is sRGB,
// so convert to linear on output.
fn lin(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

// ---------------------------------------------------------------- blocks

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos_ao: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) data: u32,
};

@vertex
fn vs_block(@location(0) pos: vec3<f32>, @location(1) data: u32) -> VOut {
    var o: VOut;
    o.clip = u.view_proj * vec4<f32>(pos, 1.0);
    o.wpos_ao = vec4<f32>(pos, f32((data >> 10u) & 3u));
    o.uv = vec2<f32>(f32((data >> 12u) & 255u), f32((data >> 20u) & 255u)) / 255.0;
    o.data = data;
    return o;
}

fn hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453);
}

fn block_base(b: u32, kind: u32, uv: vec2<f32>) -> vec3<f32> {
    let px = floor(uv * 8.0);
    let n = hash2(px + vec2<f32>(f32(b) * 13.0, f32(kind) * 7.0));
    var c = vec3<f32>(1.0, 0.0, 1.0);
    switch b {
        case 1u: { c = vec3<f32>(0.50, 0.50, 0.52) * (0.85 + 0.25 * n); }
        case 2u: { c = vec3<f32>(0.47, 0.33, 0.22) * (0.85 + 0.25 * n); }
        case 3u: {
            if kind == 0u {
                c = vec3<f32>(0.33, 0.62, 0.25) * (0.85 + 0.25 * n);
            } else if kind == 2u && uv.y > 0.78 - 0.12 * hash2(vec2<f32>(px.x, 3.0)) {
                c = vec3<f32>(0.33, 0.60, 0.25) * (0.85 + 0.25 * n);
            } else {
                c = vec3<f32>(0.47, 0.33, 0.22) * (0.85 + 0.25 * n);
            }
        }
        case 4u: { c = vec3<f32>(0.86, 0.80, 0.55) * (0.92 + 0.12 * n); }
        case 6u: {
            if kind == 2u {
                let stripe = 0.8 + 0.2 * step(0.5, fract(uv.x * 4.0 + 0.3 * n));
                c = vec3<f32>(0.42, 0.30, 0.17) * stripe;
            } else {
                let d = length(uv - vec2<f32>(0.5));
                c = mix(vec3<f32>(0.72, 0.56, 0.34), vec3<f32>(0.55, 0.40, 0.22), step(0.5, fract(d * 6.0)));
            }
        }
        case 7u: { c = vec3<f32>(0.20, 0.48, 0.18) * (0.6 + 0.5 * n); }
        case 8u: { c = vec3<f32>(0.93, 0.95, 0.98) * (0.95 + 0.06 * n); }
        case 9u: { c = vec3<f32>(0.15, 0.15, 0.16) * (0.6 + 0.6 * n); }
        case 10u: {
            let line = step(0.92, fract(uv.y * 4.0));
            c = vec3<f32>(0.74, 0.58, 0.36) * (0.9 + 0.15 * n) * (1.0 - 0.35 * line);
        }
        case 11u: {
            let row = floor(uv.y * 4.0);
            let off = select(0.0, 0.5, (u32(row) & 1u) == 1u);
            let mortar = max(step(0.85, fract(uv.y * 4.0)), step(0.9, fract(uv.x * 2.0 + off)));
            c = mix(vec3<f32>(0.66, 0.28, 0.22) * (0.9 + 0.15 * n), vec3<f32>(0.75, 0.73, 0.68), mortar);
        }
        case 12u: {
            c = vec3<f32>(0.50, 0.50, 0.52) * (0.85 + 0.25 * n);
            if n > 0.78 { c = vec3<f32>(0.45, 0.88, 0.98); }
        }
        case 14u, 24u, 25u, 26u: {
            let t = u.cam.w;
            let w = 0.5 + 0.5 * sin(uv.x * 9.0 + t * 0.9 + n * 2.0) * sin(uv.y * 7.0 - t * 0.7);
            c = mix(vec3<f32>(0.85, 0.22, 0.03), vec3<f32>(1.0, 0.75, 0.2), w * (0.7 + 0.3 * n));
        }
        case 200u: { c = vec3<f32>(0.72, 0.62, 0.45) * (0.9 + 0.15 * n); }
        case 201u: { c = vec3<f32>(0.30, 0.55, 0.22) * (0.75 + 0.4 * n); }
        case 202u: { c = vec3<f32>(0.58, 0.48, 0.34); }
        case 203u: { c = vec3<f32>(0.40, 0.32, 0.22); }
        case 204u: { c = vec3<f32>(0.05, 0.05, 0.05); }
        case 205u: { c = vec3<f32>(0.20, 0.12, 0.28) * (0.85 + 0.25 * n); }
        case 206u: { c = vec3<f32>(0.70, 0.55, 0.95); }
        case 207u: { c = vec3<f32>(1.0, 0.25, 0.15); }
        case 208u: { c = vec3<f32>(0.95, 0.25, 0.2); }
        case 209u: { c = vec3<f32>(0.18, 0.36, 0.72); }
        case 210u: { c = vec3<f32>(0.36, 0.26, 0.18); }
        case 211u: { c = vec3<f32>(0.86, 0.68, 0.52); }
        case 212u: { c = vec3<f32>(0.08, 0.08, 0.10); }
        case 213u: { c = vec3<f32>(0.90, 0.20, 0.20); }
        case 214u: { c = vec3<f32>(0.95, 0.80, 0.20); }
        case 215u: { c = vec3<f32>(0.25, 0.80, 0.35); }
        case 216u: { c = vec3<f32>(0.85, 0.40, 0.90); }
        case 13u: { c = vec3<f32>(1.0, 0.86, 0.45) * (0.9 + 0.1 * n); }
        default: {}
    }
    return c;
}

fn sky_color(dir: vec3<f32>) -> vec3<f32> {
    let up = normalize(u.cam.xyz);
    let elev = dot(dir, up);
    let day = smoothstep(-0.2, 0.25, dot(up, u.sun.xyz));
    let atm = 1.0 - u.params.x;
    let zenith = vec3<f32>(0.30, 0.52, 0.90);
    let horizon = vec3<f32>(0.72, 0.83, 0.96);
    let t = clamp(elev, 0.0, 1.0);
    var day_col = mix(horizon, zenith, sqrt(t));
    // warm tint near the sun at dusk
    let dusk = (1.0 - abs(dot(up, u.sun.xyz))) * max(dot(dir, u.sun.xyz), 0.0);
    day_col = mix(day_col, vec3<f32>(1.0, 0.55, 0.3), clamp(dusk * dusk * 0.8, 0.0, 1.0));
    let night_col = vec3<f32>(0.01, 0.015, 0.04);
    return mix(vec3<f32>(0.0), mix(night_col, day_col, day), atm);
}

fn shade(wpos: vec3<f32>, n_in: vec3<f32>, base: vec3<f32>, ao: f32, emissive: bool) -> vec3<f32> {
    var n = n_in;
    if dot(n, u.cam.xyz - wpos) < 0.0 { n = -n; }
    let up = normalize(wpos);
    let day = smoothstep(-0.12, 0.2, dot(up, u.sun.xyz));
    let diffuse = max(dot(n, u.sun.xyz), 0.0) * day;
    let sky = 0.09 + 0.36 * day;
    var light = (sky + 0.62 * diffuse) * (0.5 + 0.5 * ao / 3.0);
    if emissive { light = 1.25; }
    var col = base * light;
    // fog near the surface only
    let density = 0.0035 * (1.0 - u.params.x);
    if density > 0.0 || u.params.y > 0.5 {
        let diff = wpos - u.cam.xyz;
        let dist = length(diff);
        if density > 0.0 {
            let fog = 1.0 - exp(-dist * density);
            let fogc = sky_color(diff / max(dist, 1e-6));
            col = mix(col, fogc, clamp(fog, 0.0, 0.85));
        }
        if u.params.y > 1.5 {
            col = mix(col, vec3<f32>(0.55, 0.18, 0.02), clamp(dist * 0.5, 0.0, 0.95));
        } else if u.params.y > 0.5 {
            col = mix(col, vec3<f32>(0.05, 0.15, 0.35), clamp(dist * 0.06, 0.0, 0.9));
        }
    }
    return col;
}

@fragment
fn fs_block(i: VOut) -> @location(0) vec4<f32> {
    let b = i.data & 255u;
    let kind = (i.data >> 8u) & 3u;
    let base = block_base(b, kind, i.uv);
    let wpos = i.wpos_ao.xyz;
    let n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    let glow = b == 13u || b == 14u || (b >= 24u && b <= 26u) || b == 207u;
    let col = shade(wpos, n, base, i.wpos_ao.w, glow);
    return vec4<f32>(lin(col), 1.0);
}

@fragment
fn fs_water(i: VOut) -> @location(0) vec4<f32> {
    let t = u.cam.w;
    let w = 0.5 + 0.5 * sin(i.uv.x * 6.28 + t * 1.5) * sin(i.uv.y * 6.28 + t * 1.1);
    let base = mix(vec3<f32>(0.14, 0.32, 0.70), vec3<f32>(0.22, 0.45, 0.85), w);
    let wpos = i.wpos_ao.xyz;
    let n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    var col = shade(wpos, n, base, 3.0, false);
    // sun glint
    let v = normalize(u.cam.xyz - wpos);
    var nn = n;
    if dot(nn, v) < 0.0 { nn = -nn; }
    let h = normalize(v + u.sun.xyz);
    col += vec3<f32>(1.0, 0.95, 0.8) * pow(max(dot(nn, h), 0.0), 80.0) * 0.6;
    return vec4<f32>(lin(col), 0.68);
}

// ---------------------------------------------------------------- dig damage

// Cracks drawn over the faces of the block being dug. Block ids 240..249
// are stages 0..9: the cracks spread out from the middle of each face and
// the face darkens as the stage grows.
@fragment
fn fs_crack(i: VOut) -> @location(0) vec4<f32> {
    let stage = f32((i.data & 255u) - 240u);
    let amount = (stage + 1.0) / 10.0;
    // pixelated like the block textures
    let p = (floor(i.uv * 16.0) + 0.5) / 16.0;
    // edges of a random cell pattern make the crack lines
    let g = p * 3.0;
    let cell = floor(g);
    var f1 = 9.0;
    var f2 = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = cell + vec2<f32>(f32(x), f32(y));
            let r = o + vec2<f32>(hash2(o), hash2(o + vec2<f32>(17.3, 5.1)));
            let d = length(g - r);
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    let reach = length(p - vec2<f32>(0.5)) * 1.5;
    let line = step(f2 - f1, 0.10 + 0.08 * amount) * step(reach, amount * 1.1);
    let a = max(line * 0.9, 0.06 + 0.3 * amount);
    return vec4<f32>(lin(vec3<f32>(0.04, 0.03, 0.03)), a);
}

// ---------------------------------------------------------------- sky

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: SkyOut;
    o.clip = vec4<f32>(p[vi], 0.0, 1.0);
    o.ndc = p[vi];
    return o;
}

@fragment
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let wp = u.inv_view_proj * vec4<f32>(i.ndc, 0.5, 1.0);
    let dir = normalize(wp.xyz / wp.w - u.cam.xyz);
    var col = sky_color(dir);
    let up = normalize(u.cam.xyz);
    let day = smoothstep(-0.2, 0.25, dot(up, u.sun.xyz)) * (1.0 - u.params.x);
    // stars
    let q = floor(dir * 300.0);
    let s = fract(sin(dot(q, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
    if s > 0.9975 {
        col += vec3<f32>(0.9) * smoothstep(0.5, 0.95, 1.0 - day);
    }
    // sun
    let sd = dot(dir, u.sun.xyz);
    if sd > 0.9993 {
        col = vec3<f32>(1.0, 0.97, 0.85) * 1.5;
    } else {
        col += vec3<f32>(1.0, 0.8, 0.5) * pow(max(sd, 0.0), 200.0) * 0.6;
    }
    return vec4<f32>(lin(col), 1.0);
}

// ---------------------------------------------------------------- lines (selection box)

@vertex
fn vs_line(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
    return u.view_proj * vec4<f32>(pos, 1.0);
}

@fragment
fn fs_line() -> @location(0) vec4<f32> {
    return vec4<f32>(0.05, 0.05, 0.05, 1.0);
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
