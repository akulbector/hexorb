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
    var col = sky_color_lin(dir);
    let up = normalize(u.cam.xyz);
    let day = smoothstep(-0.2, 0.25, dot(up, u.sun.xyz)) * (1.0 - u.params.x);
    // stars
    let q = floor(dir * 300.0);
    let s = fract(sin(dot(q, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
    if s > 0.9975 {
        col += vec3<f32>(0.85) * smoothstep(0.5, 0.95, 1.0 - day);
    }
    // sun
    let sd = dot(dir, u.sun.xyz);
    if sd > 0.9993 {
        col = vec3<f32>(2.4, 2.2, 1.6);
    } else {
        col += vec3<f32>(1.1, 0.72, 0.34) * pow(max(sd, 0.0), 180.0) * 0.75;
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
    return vec4<f32>(tone_map(col), 1.0);
}
