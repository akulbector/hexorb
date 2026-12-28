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
    var p = pos;
    let uv = vec2<f32>(f32((data >> 12u) & 255u), f32((data >> 20u) & 255u)) / 255.0;
    if ((data >> 8u) & 3u) == 3u && uv.y > 0.05 {
        let m = unpack_mat(data);
        let base_sway = looks[m].c.g;
        let wind = u.atm_fx.y;
        let sway = base_sway + wind * 0.14;
        if sway > 0.001 {
            let up = normalize(pos);
            let ref_u = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(up.y) > 0.9);
            let side = normalize(cross(up, ref_u));
            let fwd = cross(up, side);
            let speed = 2.1 + wind * 3.2;
            let phase = dot(pos, vec3<f32>(1.7, 1.3, 2.1)) + u.cam.w * speed;
            p += (side * sin(phase) + fwd * cos(phase * 0.77)) * (sway * uv.y);
        }
    }
    var o: VOut;
    o.clip = to_clip(p);
    o.wpos_ao = vec4<f32>(p, f32((data >> 10u) & 3u));
    o.uv = uv;
    o.data = data;
    o.light = vec2<f32>(f32(light & 255u), f32((light >> 8u) & 255u)) / 255.0;
    return o;
}

fn block_base(m: u32, kind: u32, uv: vec2<f32>, wpos: vec3<f32>) -> vec3<f32> {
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
            // Viscous glowing lava: drifting dark crust plates over pulsing molten veins.
            let t = u.cam.w * 0.38;
            let p = wpos * 1.45;
            let f1 = sin(p.x * 1.3 + t + 0.7 * sin(p.z * 1.1 - t * 0.6)) * cos(p.y * 1.2 + p.z * 1.4 - t * 0.8);
            let f2 = sin((p.x - p.z) * 2.4 - t * 1.1 + uv.x * 3.0) * sin((p.y + p.x) * 2.1 + t * 0.7);
            let vein = clamp(0.5 + 0.38 * f1 + 0.26 * f2, 0.0, 1.0);
            let crust = smoothstep(0.18, 0.48, vein);
            let hot = smoothstep(0.68, 0.96, vein);
            let dark_crust = l.a.rgb * vec3<f32>(0.36, 0.24, 0.18);
            let glow_col = mix(l.a.rgb, l.b.rgb, 0.45 + 0.55 * hot);
            let pulse = 0.92 + 0.12 * sin(t * 2.6 + f1 * 3.0);
            c = mix(dark_crust, glow_col * pulse, crust);
        }
        case 8u: {
            // Held glass or window block drawn in the opaque hand pass shows its frame and sheen.
            let e = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
            let bar = l.c.y * step(min(abs(uv.x - 0.5), abs(uv.y - 0.5)), l.c.x * 0.5);
            let frame = max(step(e, l.c.x), bar);
            let sheen = 0.08 * step(0.85, fract((uv.x + uv.y) * 1.5));
            c = mix(l.a.rgb + sheen, l.b.rgb, frame);
        }
        default: {}
    }
    return c;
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
            accent = abs(x - 3) + abs(y - 1) < 3;
            keep = accent || (y >= 2 && abs(x - 3) <= 3 && (x == 3 || y == abs(x - 3) + 2));
        }
        case 8u: {
            accent = (x == 2 || x == 5) && y >= 4 && y <= 6;
            keep = accent || ((x == 3 || x == 4) && y <= 6) || (y == 2 && abs(x - 3) < 3);
        }
        case 9u: {
            accent = abs(x - 5) + abs(y - 4) <= 2;
            keep = accent || (x == 2 && y <= 6) || (y == 3 && x < 4);
        }
        case 10u: {
            accent = abs(x - 3) + abs(y - 5) < 3 || (y == 3 && x >= 1 && x <= 6);
            keep = accent || (x == 3 && y <= 4);
        }
        case 11u: {
            // Sea grass: wavy underwater ribbon blades
            let wave = select(0, 1, y >= 4);
            let b1 = x == 1 + wave && y <= 5;
            let b2 = x == 3 + wave && y <= 7;
            let b3 = x == 5 + (1 - wave) && y <= 6;
            keep = b1 || b2 || b3 || (y == 0 && x >= 1 && x <= 6);
            accent = y >= 5;
        }
        case 12u: {
            // Kelp: continuous wavy stalk with alternating leaf blades
            let cx = select(3, 4, (y & 2) != 0);
            let frond = (y % 2 == 1 && (x == cx - 2 || x == cx - 1 || x == cx + 1 || x == cx + 2));
            keep = abs(x - cx) <= 1 || frond;
            accent = frond && (x <= 1 || x >= 6);
        }
        case 13u: {
            // Brine bulb: slender stalk crowned with a glowing deep-sea orb
            let orb = abs(x - 3) + abs(y - 5) <= 2 || (x == 4 && y >= 4 && y <= 6);
            let stem = (x == 3 || x == 4) && y <= 3;
            keep = orb || stem;
            accent = orb;
        }
        case 14u: {
            // Storm fire: jagged crackling flames with bright yellow core
            let h = select(select(select(0, 4, x == 1 || x == 6), 7, x == 3 || x == 4), 5, x == 2 || x == 5);
            keep = y < h && (y < 3 || ((x + y) & 1) == 0 || x == 3 || x == 4);
            accent = y >= 1 && y <= 4 && x >= 2 && x <= 5;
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

@vertex
fn vs_shadow_c0(@location(0) pos: vec3<f32>, @location(1) data: u32, @location(2) _light: u32) -> @builtin(position) vec4<f32> {
    if (data & 0x300u) == 0x300u {
        return vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    return shadow_u.vp[0] * vec4<f32>(pos, 1.0);
}

@vertex
fn vs_shadow_c1(@location(0) pos: vec3<f32>, @location(1) data: u32, @location(2) _light: u32) -> @builtin(position) vec4<f32> {
    if (data & 0x300u) == 0x300u {
        return vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    return shadow_u.vp[1] * vec4<f32>(pos, 1.0);
}

// Lights a block fragment of colour `base` with surface normal `n`.
fn lit_block(i: VOut, base: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    let m = unpack_mat(i.data);
    let emissive = looks[m].info.y == 1u;
    let wpos = i.wpos_ao.xyz;
    let diff = wpos - u.cam.xyz;
    let dist = length(diff);
    let to_cam = -diff / max(dist, 1e-6);
    var sn = n;
    if dot(sn, to_cam) < 0.0 { sn = -sn; }
    // Skip shadow PCF on dark-cave, emissive, or light-facing-away surfaces where direct light is zero.
    var sh = 1.0;
    if !emissive && i.light.x > 0.001 && dot(sn, shadow_u.light_dir.xyz) > 0.0 {
        sh = sample_shadow(wpos, sn, dist, i.clip.xy);
    }
    var lit = shade_surface_view(wpos, diff, dist, to_cam, sn, base, i.wpos_ao.w, emissive, i.light, sh);
    // Shimmering underwater caustics on sunlit seabed surfaces below sea level.
    if u.fx.w > 0.5 && !emissive && i.light.x > 0.10 && dist < 90.0 {
        let sea_top = u.coarse.w + 0.92;
        let r2 = dot(wpos, wpos);
        if r2 < sea_top * sea_top {
            let r_len = sqrt(r2);
            let sub_depth = sea_top - r_len;
            if sub_depth > 0.05 && sub_depth < 14.0 {
                let up_s = wpos / max(r_len, 1e-6);
                let sun_up_c = smoothstep(0.02, 0.24, dot(up_s, u.sun.xyz));
                if sun_up_c > 0.01 {
                    let top_c = smoothstep(0.08, 0.72, dot(sn, up_s));
                    let depth_fade = (1.0 - smoothstep(1.5, 13.5, sub_depth)) * smoothstep(0.05, 0.55, sub_depth);
                    let t_c = u.cam.w * 1.45;
                    let p1 = wpos * 2.05 + vec3<f32>(t_c * 0.55, t_c * 0.35, -t_c * 0.45);
                    let p2 = wpos * 3.05 - vec3<f32>(t_c * 0.42, -t_c * 0.28, t_c * 0.60);
                    let w1 = sin(p1.x + sin(p1.z * 1.3 + t_c * 0.4)) * cos(p1.z + cos(p1.y * 1.2 - t_c * 0.3));
                    let w2 = sin(p2.x - p2.z + cos(p2.y * 1.1 + t_c * 0.5)) * sin(p2.z + p2.y);
                    let ridge = pow(clamp(1.0 - abs(w1 + w2 * 0.65), 0.0, 1.0), 4.0);
                    lit += vec3<f32>(0.22, 0.56, 0.74) * (ridge * top_c * depth_fade * sun_up_c * sh * i.light.x * 0.78);
                }
            }
        }
    }
    let col = apply_atmosphere(lit, diff, dist, i.light.x);
    var rgb = tone_map(col);
    if (i.data & 0x10000000u) != 0u {
        let wave = sin(dot(i.clip.xy, vec2<f32>(0.035,0.045)) - u.cam.w * 3.0);
        rgb = mix(rgb, vec3<f32>(0.77,0.68,1.0), 0.27 * smoothstep(0.45,1.0,wave));
    }
    return vec4<f32>(rgb, 1.0);
}

// Solid blocks. This shader must never discard: a shader that can discard
// stops the GPU from skipping fragments hidden behind nearer ones.
@fragment
fn fs_block(i: VOut) -> @location(0) vec4<f32> {
    let m = unpack_mat(i.data);
    let kind = (i.data >> 8u) & 3u;
    let wpos = i.wpos_ao.xyz;
    let n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    return lit_block(i, block_base(m, kind, i.uv, wpos), n);
}

// Plant cards (and figures and held items, which can show plants), with
// the gaps between leaves and blades cut out.
@fragment
fn fs_cutout(i: VOut) -> @location(0) vec4<f32> {
    let m = unpack_mat(i.data);
    let kind = (i.data >> 8u) & 3u;
    let wpos = i.wpos_ao.xyz;
    var n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    if looks[m].info.x == 7u {
        let p = plant_pixel(looks[m], i.uv, m);
        if p.a < 0.5 { discard; }
        // Blend card normal toward local up so crossed blades shade evenly from every angle.
        n = normalize(mix(n, normalize(wpos), 0.75));
        return lit_block(i, p.rgb, n);
    }
    return lit_block(i, block_base(m, kind, i.uv, wpos), n);
}

// ---------------------------------------------------------------- dig damage

// Cracks drawn over the faces of the block being dug. Material ids 480..489
// are stages 0..9: the cracks spread out from the middle of each face and
// the face darkens as the stage grows.
@fragment
fn fs_crack(i: VOut) -> @location(0) vec4<f32> {
    let stage = f32(unpack_mat(i.data) - 480u);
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

// ---------------------------------------------------------------- lines (selection box)

@vertex
fn vs_line(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
    return to_clip(pos);
}

@fragment
fn fs_line() -> @location(0) vec4<f32> {
    let up = normalize(u.cam.xyz);
    let night = 1.0 - smoothstep(-0.15, 0.12, dot(up, u.sun.xyz));
    let c = mix(vec3<f32>(0.02, 0.02, 0.03), vec3<f32>(0.72, 0.78, 0.88), night * 0.65);
    return vec4<f32>(lin(c), 0.78);
}
