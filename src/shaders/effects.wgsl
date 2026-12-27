// ---------------------------------------------------------------- instanced particles

struct ParticleOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color_alpha: vec4<f32>,
    @location(2) @interpolate(flat) flags: u32,
    @location(3) wpos: vec3<f32>,
};

@vertex
fn vs_particle(
    @builtin(vertex_index) vi: u32,
    @location(0) pos_size: vec4<f32>,
    @location(1) vel_flags: vec4<f32>,
    @location(2) color_alpha: vec4<f32>,
) -> ParticleOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let c = quad[vi];
    let pos = pos_size.xyz;
    let size = pos_size.w;
    let flags = bitcast<u32>(vel_flags.w);
    let shape = (flags >> 16u) & 15u;

    let to_cam = normalize(u.cam.xyz - pos);
    let up = normalize(pos);
    var world_p: vec3<f32>;
    if shape == 3u {
        // Streak aligned along particle velocity (raindrops).
        let vlen = length(vel_flags.xyz);
        let axis = select(up, vel_flags.xyz / max(vlen, 1e-4), vlen > 0.1);
        let side = normalize(cross(axis, to_cam));
        world_p = pos + side * (c.x * size * 0.85) + axis * (c.y * size * 10.0);
    } else {
        let right = normalize(cross(up, to_cam));
        let bill_up = cross(to_cam, right);
        world_p = pos + (right * c.x + bill_up * c.y) * size;
    }

    var o: ParticleOut;
    o.clip = u.view_proj * vec4<f32>(world_p, 1.0);
    o.local = c;
    o.color_alpha = color_alpha;
    o.flags = flags;
    o.wpos = pos;
    return o;
}

@fragment
fn fs_particle(i: ParticleOut) -> @location(0) vec4<f32> {
    let shape = (i.flags >> 16u) & 15u;
    let emissive = ((i.flags >> 20u) & 1u) == 1u;
    let r = length(i.local);
    var mask = 1.0;
    if shape == 1u {
        // Soft round puff / snowflake.
        mask = smoothstep(1.0, 0.25, r);
    } else if shape == 2u {
        // Bright diamond spark / ember.
        let d = abs(i.local.x) + abs(i.local.y);
        mask = smoothstep(1.0, 0.2, d);
    } else if shape == 3u {
        // Tapered rain streak.
        let sx = 1.0 - smoothstep(0.30, 1.0, abs(i.local.x));
        let sy = 1.0 - smoothstep(0.55, 1.0, abs(i.local.y));
        mask = sx * sy * 0.82;
    }
    if shape == 4u {
        let p = vec2<f32>(abs(i.local.x), i.local.y);
        if length(p - vec2<f32>(0.43, 0.33)) > 0.48 && (p.y > 0.34 || p.x > 0.74 * (p.y + 0.9)) { discard; }
    } else if shape == 5u {
        let p = i.local;
        let stem = abs(p.x - 0.12) < 0.12 && p.y > -0.58 && p.y < 0.9;
        let flag = p.x > 0.1 && p.x < 0.75 && abs(p.y + p.x * 0.44 - 0.82) < 0.15;
        if !stem && !flag && length(p - vec2<f32>(-0.19, -0.54)) > 0.4 { discard; }
    }
    let alpha = mask * i.color_alpha.a;
    if alpha < 0.02 {
        discard;
    }

    let lv = vec2<f32>(f32(i.flags & 255u), f32((i.flags >> 8u) & 255u)) / 255.0;
    let up = normalize(i.wpos);
    let diff = i.wpos - u.cam.xyz;
    let dist = length(diff);
    let base_lin = lin(i.color_alpha.rgb);
    var col: vec3<f32>;
    if emissive {
        col = base_lin * 1.75;
    } else {
        // Particles scatter light isotropically: never flip the normal downward when above eye level.
        let sky_lv = pow(level(lv.x), 1.5);
        let sp = open_sky_parts(up, up, 1.0);
        let blk_lv = pow(level(lv.y), 1.5);
        let blk = vec3<f32>(1.65, 0.94, 0.38) * blk_lv;
        // Soft sky scatter keeps snow and rain bright and readable even under overcast skies.
        let scatter = sky_color_lin(up) * 0.55 * sky_lv;
        let light = (sp.ambient * 1.35 + sp.direct) * sky_lv + scatter + blk + vec3<f32>(0.012, 0.015, 0.022);
        col = base_lin * light;
    }
    col = apply_atmosphere(col, diff, dist, lv.x);
    return vec4<f32>(tone_map(col), alpha);
}
