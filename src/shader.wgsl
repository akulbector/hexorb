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
    // x sky light, y block light, both 0..1 for light 0..15
    @location(3) light: vec2<f32>,
};

@vertex
fn vs_block(@location(0) pos: vec3<f32>, @location(1) data: u32, @location(2) light: u32) -> VOut {
    var o: VOut;
    o.clip = u.view_proj * vec4<f32>(pos, 1.0);
    o.wpos_ao = vec4<f32>(pos, f32((data >> 10u) & 3u));
    o.uv = vec2<f32>(f32((data >> 12u) & 255u), f32((data >> 20u) & 255u)) / 255.0;
    o.data = data;
    o.light = vec2<f32>(f32(light & 255u), f32((light >> 8u) & 255u)) / 255.0;
    return o;
}

fn hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453);
}

// Per-material look, filled from the block table and the figure part
// table (see defs/looks.rs). `pattern` numbers match `Pattern` there.
struct Look {
    a: vec4<f32>,     // rgb, w: speckle base
    b: vec4<f32>,     // rgb, w: speckle amount
    c: vec4<f32>,     // rgb
    info: vec4<u32>,  // x pattern, y glow
};

@group(0) @binding(1) var<uniform> looks: array<Look, 256>;

fn block_base(m: u32, kind: u32, uv: vec2<f32>) -> vec3<f32> {
    let px = floor(uv * 8.0);
    let n = hash2(px + vec2<f32>(f32(m) * 13.0, f32(kind) * 7.0));
    let l = looks[m];
    let speck = l.a.w + l.b.w * n;
    var c = l.a.rgb * speck;
    switch l.info.x {
        case 1u: {
            if kind == 2u && uv.y > 0.78 - 0.12 * hash2(vec2<f32>(px.x, 3.0)) {
                c = l.b.rgb * speck;
            } else if kind != 0u {
                c = l.c.rgb * speck;
            }
        }
        case 2u: {
            if kind == 2u {
                let stripe = 0.8 + 0.2 * step(0.5, fract(uv.x * 4.0 + 0.3 * n));
                c = l.a.rgb * stripe;
            } else {
                let d = length(uv - vec2<f32>(0.5));
                c = mix(l.b.rgb, l.c.rgb, step(0.5, fract(d * 6.0)));
            }
        }
        case 3u: {
            let line = step(0.92, fract(uv.y * 4.0));
            c = l.a.rgb * speck * (1.0 - 0.35 * line);
        }
        case 4u: {
            let row = floor(uv.y * 4.0);
            let off = select(0.0, 0.5, (u32(row) & 1u) == 1u);
            let mortar = max(step(0.85, fract(uv.y * 4.0)), step(0.9, fract(uv.x * 2.0 + off)));
            c = mix(l.a.rgb * speck, l.b.rgb, mortar);
        }
        case 5u: {
            if n > 0.78 { c = l.b.rgb; }
        }
        case 6u: {
            let t = u.cam.w;
            let w = 0.5 + 0.5 * sin(uv.x * 9.0 + t * 0.9 + n * 2.0) * sin(uv.y * 7.0 - t * 0.7);
            c = mix(l.a.rgb, l.b.rgb, w * (0.7 + 0.3 * n));
        }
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

fn plant_pixel(l: Look, uv: vec2<f32>, m: u32) -> vec4<f32> {
    let x = i32(floor(uv.x * 8.0));
    let y = i32(floor(uv.y * 8.0));
    let n = hash2(vec2<f32>(f32(x), f32(y)) + vec2<f32>(f32(m) * 11.0, 5.0));
    let speck = l.a.w + l.b.w * n;
    let variant = u32(round(l.c.r));
    var keep = false;
    var accent = false;
    switch variant {
        case 0u: {
            // Tall grass: uneven tuft of swaying blades
            let h = select(select(select(0, 5, x == 1 || x == 6), 7, x == 3 || x == 4), 6, x == 2 || x == 5);
            keep = y < h && (y < 4 || ((x + y) & 1) == 0 || x == 3 || x == 5);
            accent = y >= h - 2;
        }
        case 1u: {
            // Flower: two slender green stems with colourful blossom heads
            let stem = (x == 2 && y <= 4) || (x == 5 && y <= 5) || (y == 2 && (x == 1 || x == 6));
            let bloom_a = (abs(x - 2) + abs(y - 5)) <= 1;
            let bloom_b = (abs(x - 5) + abs(y - 6)) <= 1;
            keep = stem || bloom_a || bloom_b;
            accent = bloom_a || bloom_b;
        }
        case 2u: {
            // Reeds: tall vertical stalks with feathery tips
            let stalk = x == 1 || x == 4 || x == 6;
            keep = stalk && y <= 7 || (y == 5 && (x == 2 || x == 5));
            accent = stalk && y >= 6;
        }
        case 3u: {
            // Thornbush: branching dry scrub twigs
            let trunk = (x == 3 || x == 4) && y <= 2;
            let branch = (y == 2 && (x == 2 || x == 5))
                || (y == 3 && (x == 1 || x == 3 || x == 5 || x == 6))
                || (y == 4 && (x == 1 || x == 4 || x == 6))
                || (y == 5 && (x == 2 || x == 5));
            keep = trunk || branch;
            accent = y >= 4;
        }
        case 4u: {
            // Frost tuft: low hardy frosted cushion rosette
            let d = abs(x - 3) + abs(y - 1);
            keep = (y == 0 && x >= 1 && x <= 6) || (y == 1 && x >= 1 && x <= 6) || (y == 2 && (x == 2 || x == 3 || x == 5)) || (y == 3 && (x == 3 || x == 4)) || d == 0;
            accent = y >= 2;
        }
        case 6u: {
            let h = select(6, 8, x == 4);
            keep = (x == 1 || x == 4 || x == 6) && y < h || (y == 3 && x == 3);
            accent = y >= h - 3;
        }
        case 7u: {
            accent = abs(x-3) + abs(y-1) < 3;
            keep = accent || (y >= 2 && abs(x-3) <= 3 && (x == 3 || y == abs(x-3)+2));
        }
        case 8u: {
            accent = (x == 2 || x == 5) && y >= 4 && y <= 6;
            keep = accent || ((x == 3 || x == 4) && y <= 6) || (y == 2 && abs(x-3)<3);
        }
        case 9u: {
            accent = abs(x-5)+abs(y-4)<=2;
            keep = accent || (x == 2 && y <= 6) || (y == 3 && x < 4);
        }
        case 10u: {
            accent = abs(x-3)+abs(y-5)<3 || (y == 3 && x >= 1 && x <= 6);
            keep = accent || (x == 3 && y <= 4);
        }
        default: {
            // Prism sprout: angled crystal shards rising from base
            let s1 = x == 2 && y <= 4;
            let s2 = (x == 3 || x == 4) && y <= 6;
            let s3 = x == 5 && y <= 5;
            keep = s1 || s2 || s3;
            accent = (s1 && y >= 3) || (s2 && y >= 4) || (s3 && y >= 3);
        }
    }
    let col = select(l.a.rgb * speck, l.b.rgb * speck, accent);
    return vec4<f32>(col, select(0.0, 1.0, keep));
}

@fragment
fn fs_block(i: VOut) -> @location(0) vec4<f32> {
    let m = i.data & 255u;
    let kind = (i.data >> 8u) & 3u;
    let wpos = i.wpos_ao.xyz;
    var base: vec3<f32>;
    var n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    if looks[m].info.x == 7u {
        let p = plant_pixel(looks[m], i.uv, m);
        if p.a < 0.5 { discard; }
        base = p.rgb;
        // Blend card normal toward local up so crossed blades shade evenly from every angle.
        n = normalize(mix(n, normalize(wpos), 0.75));
    } else {
        base = block_base(m, kind, i.uv);
    }
    let col = shade(wpos, n, base, i.wpos_ao.w, looks[m].info.y == 1u, i.light);
    return vec4<f32>(lin(col), 1.0);
}

// Glass and windows (pattern 8): a pale see-through pane `a` in a frame of
// `b` that is c.x of the face wide, with a cross of bars when c.y is 1.
fn pane(i: VOut, m: u32, n: vec3<f32>) -> vec4<f32> {
    let l = looks[m];
    let e = min(min(i.uv.x, 1.0 - i.uv.x), min(i.uv.y, 1.0 - i.uv.y));
    let bar = l.c.y * step(min(abs(i.uv.x - 0.5), abs(i.uv.y - 0.5)), l.c.x * 0.5);
    let frame = max(step(e, l.c.x), bar);
    // a faint diagonal sheen so clear glass still reads as a surface
    let sheen = 0.08 * step(0.85, fract((i.uv.x + i.uv.y) * 1.5));
    let base = mix(l.a.rgb + sheen, l.b.rgb, frame);
    let col = shade(i.wpos_ao.xyz, n, base, 3.0, false, i.light);
    return vec4<f32>(lin(col), mix(0.2, 1.0, frame));
}

// Everything in the blended pass: water, and see-through blocks by pattern.
@fragment
fn fs_water(i: VOut) -> @location(0) vec4<f32> {
    let wpos = i.wpos_ao.xyz;
    let n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    let m = i.data & 255u;
    if looks[m].info.x == 8u {
        return pane(i, m, n);
    }
    let t = u.cam.w;
    let w = 0.5 + 0.5 * sin(i.uv.x * 6.28 + t * 1.5) * sin(i.uv.y * 6.28 + t * 1.1);
    let base = mix(vec3<f32>(0.14, 0.32, 0.70), vec3<f32>(0.22, 0.45, 0.85), w);
    var col = shade(wpos, n, base, 3.0, false, i.light);
    // sun glint
    let up = normalize(wpos);
    let day = smoothstep(-0.12, 0.2, dot(up, u.sun.xyz));
    let sky_open = level(i.light.x);
    let v = normalize(u.cam.xyz - wpos);
    var nn = n;
    if dot(nn, v) < 0.0 { nn = -nn; }
    let h = normalize(v + u.sun.xyz);
    col += vec3<f32>(1.0, 0.95, 0.8) * pow(max(dot(nn, h), 0.0), 80.0) * 0.6 * day * sky_open;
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
    // Thin outer atmosphere rim halo around the lit limb when seen from high altitude or orbit.
    if u.coarse.z > 0.01 && u.coarse.w > 1.0 {
        let cam_p = u.cam.xyz;
        let proj_t = dot(-cam_p, dir);
        if proj_t > 0.0 {
            let closest = cam_p + dir * proj_t;
            let b = length(closest);
            let r_sea = u.coarse.w;
            let band = r_sea * 0.055;
            if b >= r_sea * 0.99 && b < r_sea + band {
                let h = max(b - r_sea, 0.0) / band;
                let limb_dir = closest / max(b, 1e-4);
                let sun_l = dot(limb_dir, u.sun.xyz);
                let lit = smoothstep(-0.22, 0.35, sun_l);
                let dusk = exp(-pow(sun_l * 4.5, 2.0));
                let glow = exp(-h * 4.2) * (1.0 - h);
                let halo = vec3<f32>(0.34, 0.65, 1.0) * lit * 0.85 + vec3<f32>(1.0, 0.48, 0.22) * dusk * 0.60;
                col += halo * glow * u.coarse.z;
            }
        }
    }
    return vec4<f32>(lin(col), 1.0);
}

// ---------------------------------------------------------------- coarse distant terrain

struct CoarseOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) flags: vec4<f32>, // x water, y emissive, z skirt, w crown
};

@vertex
fn vs_coarse(
    @location(0) pos: vec3<f32>,
    @location(1) normal_flags: u32,
    @location(2) color: u32,
    @location(3) morph_dr: f32,
) -> CoarseOut {
    let depth = f32((normal_flags >> 24u) & 15u);
    let edge_blocks = u.coarse.y / exp2(depth);
    let split_t = max(u.coarse.x, 0.05);
    let dist = length(pos - u.cam.xyz);
    let split_dist = edge_blocks / split_t;
    let morph = select(smoothstep(split_dist * 1.35, split_dist * 2.05, dist), 0.0, depth < 0.5);
    let up = normalize(pos);
    let wpos = pos + up * (morph_dr * morph);

    let nx = f32(bitcast<i32>(normal_flags << 24u) >> 24u) / 127.0;
    let ny = f32(bitcast<i32>(normal_flags << 16u) >> 24u) / 127.0;
    let nz = f32(bitcast<i32>(normal_flags << 8u) >> 24u) / 127.0;

    let r = f32(color & 255u) / 255.0;
    let g = f32((color >> 8u) & 255u) / 255.0;
    let b = f32((color >> 16u) & 255u) / 255.0;
    let ao = f32((color >> 24u) & 255u) / 255.0;

    var o: CoarseOut;
    o.clip = u.view_proj * vec4<f32>(wpos, 1.0);
    o.wpos = wpos;
    o.normal = normalize(vec3<f32>(nx, ny, nz));
    o.color = vec4<f32>(r, g, b, ao);
    o.flags = vec4<f32>(
        f32((normal_flags >> 28u) & 1u),
        f32((normal_flags >> 29u) & 1u),
        f32((normal_flags >> 30u) & 1u),
        f32((normal_flags >> 31u) & 1u),
    );
    return o;
}

@fragment
fn fs_coarse(i: CoarseOut) -> @location(0) vec4<f32> {
    let wpos = i.wpos;
    let diff = wpos - u.cam.xyz;
    let dist = length(diff);
    let to_cam = -diff / max(dist, 1e-6);
    let up = normalize(wpos);
    let n = normalize(i.normal);

    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.12, 0.2, sun_up);

    // Night hemisphere: readable from ground, darker deep indigo when seen from orbit.
    let night_scale = mix(1.0, 0.18, u.coarse.z);

    // Warm golden tint along the planet's twilight terminator when viewed from high up / orbit.
    let dusk_band = exp(-pow((sun_up - 0.03) * 5.5, 2.0)) * u.coarse.z;
    let terminator_tint = mix(vec3<f32>(1.0), vec3<f32>(1.28, 0.82, 0.62), dusk_band * 0.65);

    var light = open_sky_light(n, up, night_scale) * terminator_tint * i.color.a;
    if i.flags.y > 0.5 {
        let glow_floor = mix(0.92, 0.30, u.coarse.z);
        light = max(light, vec3<f32>(glow_floor));
    }

    var base = i.color.rgb;
    if i.flags.x > 0.5 {
        // Subtle wave variation and sun specular glint on distant ocean water.
        let t = u.cam.w;
        let wp = wpos * 0.18;
        let wave = 0.5 + 0.5 * sin(wp.x + t * 1.1) * cos(wp.z - t * 0.85);
        base = mix(base * 0.94, base * 1.08, wave);
    }

    var col = base * light;
    if i.flags.x > 0.5 {
        let h_vec = normalize(to_cam + u.sun.xyz);
        let exp_s = mix(64.0, 28.0, u.coarse.z);
        let amp_s = mix(0.45, 0.18, u.coarse.z);
        let spec = pow(max(dot(n, h_vec), 0.0), exp_s) * amp_s * day;
        col += vec3<f32>(1.0, 0.94, 0.80) * spec;
    }

    // Thin atmospheric Fresnel rim across the sphere's lit limb from high altitude / orbit.
    if u.coarse.z > 0.01 {
        let rim = pow(1.0 - max(dot(up, to_cam), 0.0), 3.0);
        let lit_rim = smoothstep(-0.18, 0.35, sun_up);
        let dusk_rim = exp(-pow(sun_up * 4.5, 2.0));
        let atm_col = vec3<f32>(0.36, 0.66, 1.0) * lit_rim * 0.72 + vec3<f32>(1.0, 0.46, 0.20) * dusk_rim * 0.52;
        col += atm_col * rim * u.coarse.z;
    }

    // Grazing-angle horizon haze at low-to-mid altitudes so the curved limb blends smoothly into sky.
    if u.params.w > 0.0 && u.params.x < 0.85 {
        let graze = pow(1.0 - max(dot(up, to_cam), 0.0), 3.2);
        let limb_fog = graze * (1.0 - u.params.x) * 0.72 * smoothstep(140.0, 620.0, dist);
        let sky_fog = sky_color(diff / max(dist, 1e-6));
        col = mix(col, sky_fog, clamp(limb_fog, 0.0, 0.82));
    }

    col = apply_atmosphere(col, diff, dist, 1.0);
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
