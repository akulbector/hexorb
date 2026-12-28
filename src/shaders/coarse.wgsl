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
    o.clip = to_clip(wpos);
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

const COARSE_ATM_DAY: vec3<f32> = vec3<f32>(0.105649, 0.400864, 1.0);
const COARSE_ATM_DUSK: vec3<f32> = vec3<f32>(1.0, 0.181162, 0.028991);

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
    let db_x = (sun_up - 0.03) * 5.5;
    let dusk_band = exp(-db_x * db_x) * u.coarse.z;
    let terminator_tint = mix(vec3<f32>(1.0), vec3<f32>(1.28, 0.82, 0.62), dusk_band * 0.65);

    let sp = open_sky_parts(n, up, night_scale);
    var csh = 1.0;
    if (dist < 200.0 || u.coarse.z > 0.05) && (sp.direct.x + sp.direct.y + sp.direct.z) > 0.001 {
        csh = cloud_ground_shadow(wpos, up);
    }
    var light = (sp.ambient + sp.direct * csh) * terminator_tint * i.color.a;
    if i.flags.y > 0.5 {
        let glow_floor = mix(1.20, 0.24, u.coarse.z);
        light = max(light, vec3<f32>(glow_floor));
    }

    var base = lin(i.color.rgb);
    if i.flags.x > 0.5 {
        // Subtle wave variation and sun specular glint on distant ocean water.
        let t = u.cam.w;
        let wp = wpos * 0.18;
        let wave = 0.5 + 0.5 * sin(wp.x + t * 1.1) * cos(wp.z - t * 0.85);
        base = mix(base * 0.90, base * 1.12, wave);
    }

    var col = base * light;
    if i.flags.x > 0.5 && !under_vault() {
        let sun_vis = smoothstep(0.0, 0.14, sun_up) * smoothstep(0.0, 0.08, dot(n, u.sun.xyz)) * (1.0 - u.sky_fx.y * 0.85);
        if sun_vis > 0.001 {
            let h_raw = to_cam + u.sun.xyz;
            let h_len = length(h_raw);
            if h_len > 1e-4 {
                let h_vec = h_raw / h_len;
                let exp_s = mix(640.0, 56.0, u.coarse.z);
                let amp_s = mix(0.42, 0.18, u.coarse.z);
                let ls_x = (sun_up - 0.04) * 5.5;
                let low_sun = exp(-ls_x * ls_x);
                let sun_c = mix(vec3<f32>(1.08, 0.98, 0.82), vec3<f32>(1.25, 0.62, 0.22), low_sun * 0.85);
                let spec = pow(max(dot(n, h_vec), 0.0), exp_s) * amp_s * sun_vis;
                col += sun_c * spec;
            }
        }
    }

    // Thin atmospheric Fresnel rim across the sphere's lit limb from high altitude / orbit.
    if u.coarse.z > 0.01 {
        let f_rim = 1.0 - max(dot(up, to_cam), 0.0);
        let rim = f_rim * f_rim * f_rim;
        let lit_rim = smoothstep(-0.18, 0.35, sun_up);
        let dr_x = sun_up * 4.5;
        let dusk_rim = exp(-dr_x * dr_x);
        let atm_col = COARSE_ATM_DAY * lit_rim * 0.85 + COARSE_ATM_DUSK * dusk_rim * 0.62;
        col += atm_col * rim * u.coarse.z;
    }

    // Grazing-angle horizon haze at low-to-mid altitudes; reuse the sky sample in atmosphere fog.
    var has_sky = false;
    var sky_fog = vec3<f32>(0.0);
    if u.params.w > 0.0 && u.params.x < 0.85 {
        let graze = pow(1.0 - max(dot(up, to_cam), 0.0), 3.2);
        let limb_fog = graze * (1.0 - u.params.x) * 0.72 * smoothstep(140.0, 620.0, dist);
        if limb_fog > 0.001 {
            sky_fog = sky_color_lin(diff / max(dist, 1e-6));
            has_sky = true;
            col = mix(col, sky_fog, clamp(limb_fog, 0.0, 0.82));
        }
    }

    col = apply_atmosphere_sky(col, diff, dist, 1.0, has_sky, sky_fog);
    return vec4<f32>(tone_map(col), 1.0);
}
