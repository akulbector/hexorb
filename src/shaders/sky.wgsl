// ---------------------------------------------------------------- sky, moon, stars, and spherical clouds

const ORBIT_HALO_DAY: vec3<f32> = vec3<f32>(0.093165, 0.387623, 1.0);
const ORBIT_HALO_DUSK: vec3<f32> = vec3<f32>(1.0, 0.198944, 0.035754);
const CLOUD_DAY_TOP_A: vec3<f32> = vec3<f32>(0.935186, 0.956527, 1.0);
const CLOUD_DAY_TOP_B: vec3<f32> = vec3<f32>(1.0, 0.428075, 0.148302);
const CLOUD_DAY_BOT_A: vec3<f32> = vec3<f32>(0.237251, 0.325037, 0.515596);
const CLOUD_DAY_BOT_B: vec3<f32> = vec3<f32>(0.279263, 0.118994, 0.25779);
const CLOUD_STORM_TOP: vec3<f32> = vec3<f32>(0.148302, 0.181162, 0.237251);
const CLOUD_STORM_BOT: vec3<f32> = vec3<f32>(0.035754, 0.051635, 0.081532);
const CLOUD_FWD: vec3<f32> = vec3<f32>(1.0, 0.717623, 0.400864);
const CLOUD_NIGHT_A: vec3<f32> = vec3<f32>(0.000383, 0.000936, 0.004077);
const CLOUD_NIGHT_B: vec3<f32> = vec3<f32>(0.009423, 0.017745, 0.051635);
const CLOUD_TWI: vec3<f32> = vec3<f32>(0.035754, 0.013228, 0.028991);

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

// One layer of crisp round stars turning with the planet's day rotation.
fn star_layer(sdir: vec3<f32>, scale: f32, threshold: f32, t: f32) -> vec3<f32> {
    let p = sdir * scale;
    let cell = floor(p);
    let f = fract(p);
    let r0 = hash3(cell);
    if r0 < threshold {
        return vec3<f32>(0.0);
    }
    let jitter = vec3<f32>(
        hash3(cell + vec3<f32>(13.1, 2.7, 5.3)),
        hash3(cell + vec3<f32>(4.9, 19.3, 8.1)),
        hash3(cell + vec3<f32>(9.2, 6.4, 23.7)),
    );
    let center = 0.2 + 0.6 * jitter;
    let d = length(f - center);
    let bright = smoothstep(0.26, 0.04, d);
    let twinkle = 0.78 + 0.22 * sin(t * (2.2 + 2.5 * jitter.x) + r0 * 80.0);
    let temp = hash3(cell + vec3<f32>(31.0, 11.0, 7.0));
    let tint = mix(vec3<f32>(0.75, 0.86, 1.0), vec3<f32>(1.0, 0.90, 0.72), temp);
    return tint * bright * twinkle * ((r0 - threshold) / (1.0 - threshold));
}

// Inside a hollow realm: the light at the centre, a slowly turning ball
// with a soft halo, seen from the camera of the inside-out picture.
fn hollow_sky(ndc: vec2<f32>) -> vec3<f32> {
    let wp = u.inv_view_proj * vec4<f32>(ndc, 0.5, 1.0);
    let o = u.hollow.xyz;
    let d = normalize(wp.xyz / wp.w - o);
    let radius = sqrt(u.hollow.w) * 0.2;
    let t = max(-dot(o, d), 0.0);
    let miss = length(o + d * t) / radius;
    var col = hollow_haze() + HOLLOW_LIGHT * (0.5 * exp(-miss * 0.9) + 0.6 * exp(-miss * miss * 1.6)) * u.realm.y;
    if miss < 1.0 {
        let hit = normalize(o + d * (t - radius * sqrt(1.0 - miss * miss)));
        let a = u.cam.w * 0.02;
        let turned = vec3<f32>(hit.x * cos(a) - hit.z * sin(a), hit.y, hit.x * sin(a) + hit.z * cos(a));
        let bands = noise3(turned * 9.0) * 0.6 + noise3(turned * 23.0) * 0.4;
        let limb = sqrt(1.0 - miss * miss);
        let surface = mix(vec3<f32>(1.6, 1.15, 0.62), vec3<f32>(2.2, 2.0, 1.6), smoothstep(0.35, 0.7, bands));
        col = mix(col, surface * (0.55 + 0.45 * limb) * u.realm.y, smoothstep(1.0, 0.96, miss));
    }
    return col;
}

@fragment
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    if in_hollow() {
        let h = hollow_sky(i.ndc);
        return vec4<f32>(max(tone_map(h) + (hash2(i.clip.xy) - 0.5) / 255.0, vec3<f32>(0.0)), 1.0);
    }
    let wp = u.inv_view_proj * vec4<f32>(i.ndc, 0.5, 1.0);
    let dir = normalize(wp.xyz / wp.w - u.cam.xyz);
    var col = sky_color_lin(dir);
    if under_vault() {
        return vec4<f32>(max(tone_map(col) + (hash2(i.clip.xy) - 0.5) / 255.0, vec3<f32>(0.0)), 1.0);
    }
    let up = normalize(u.cam.xyz);
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.18, 0.22, sun_up) * (1.0 - u.params.x);
    let wet = u.sky_fx.y;

    // Stars turning with the planet's apparent rotation.
    let star_vis = smoothstep(0.35, 0.95, 1.0 - day) * (1.0 - wet * 0.85 * (1.0 - u.params.x));
    if star_vis > 0.01 {
        let ang = -u.sky_fx.w;
        let ca = cos(ang);
        let sa = sin(ang);
        let sdir = vec3<f32>(dir.x * ca - dir.z * sa, dir.y, dir.x * sa + dir.z * ca);
        let stars = star_layer(sdir, 145.0, 0.986, u.cam.w) * 1.15
            + star_layer(sdir, 78.0, 0.992, u.cam.w) * 1.85;
        col += stars * star_vis;
    }

    // Sun disc + corona (softened in rain).
    let sd = dot(dir, u.sun.xyz);
    let sun_clear = 1.0 - wet * 0.78 * (1.0 - u.params.x);
    let sun_disc = smoothstep(0.9988, 0.99935, sd);
    let sun_halo = pow(max(sd, 0.0), 160.0) * 0.85 + pow(max(sd, 0.0), 18.0) * 0.14;
    let sun_col = mix(vec3<f32>(2.4, 2.15, 1.55), vec3<f32>(2.4, 1.25, 0.55), exp(-pow(sun_up * 4.5, 2.0)));
    col = mix(col + vec3<f32>(1.15, 0.78, 0.38) * sun_halo * sun_clear, sun_col, sun_disc * sun_clear);

    // Moon with lunar phase, crater maria, and soft halo.
    let mdir = normalize(u.moon.xyz);
    let md = dot(dir, mdir);
    let moon_clear = (1.0 - wet * 0.75 * (1.0 - u.params.x)) * smoothstep(0.05, 0.55, 1.0 - day * 0.75);
    if md > 0.96 && moon_clear > 0.01 {
        // Soft pale lunar glow around the disc.
        col += vec3<f32>(0.22, 0.28, 0.42) * pow(max(md, 0.0), 180.0) * 0.55 * moon_clear;
        let moon_rad = 0.036;
        let ref_u = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(mdir.y) > 0.92);
        let mx_axis = normalize(cross(ref_u, mdir));
        let my_axis = cross(mdir, mx_axis);
        let lx = dot(dir, mx_axis) / moon_rad;
        let ly = dot(dir, my_axis) / moon_rad;
        let r2 = lx * lx + ly * ly;
        if r2 < 1.04 {
            let edge = 1.0 - smoothstep(0.92, 1.02, sqrt(r2));
            let lz = sqrt(max(1.0 - r2, 0.0));
            let mn = vec3<f32>(lx, ly, lz);
            let pa = u.moon.w * 6.2831853;
            let phase_l = normalize(vec3<f32>(sin(pa), 0.14, -cos(pa)));
            let lit = smoothstep(-0.06, 0.18, dot(mn, phase_l));
            let maria = noise3(mn * 3.2 + vec3<f32>(2.1, 4.7, 1.3)) * 0.65 + noise3(mn * 6.8) * 0.35;
            let surf = mix(vec3<f32>(0.54, 0.58, 0.66), vec3<f32>(0.92, 0.95, 1.00), smoothstep(0.32, 0.68, maria));
            let moon_col = surf * (0.045 + 1.05 * lit);
            col = mix(col, moon_col, edge * moon_clear);
        }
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
                let halo = ORBIT_HALO_DAY * lit * 0.90 + ORBIT_HALO_DUSK * dusk * 0.65;
                col += halo * glow * u.coarse.z;
            }
        }
    }
    let out_col = tone_map(col) + (hash2(i.clip.xy) - 0.5) / 255.0;
    return vec4<f32>(max(out_col, vec3<f32>(0.0)), 1.0);
}

// ---------------------------------------------------------------- spherical volumetric-looking clouds

@vertex
fn vs_cloud(@builtin(vertex_index) vi: u32) -> SkyOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: SkyOut;
    let cam_r = length(u.cam.xyz);
    let r_lo = cloud_radii().x;
    // Reverse-Z conservative early-Z: below the lower cloud deck, no cloud can
    // lie closer than (r_lo - cam_r), so hardware depth testing skips foreground
    // terrain tiles before fs_cloud runs.
    var z = 1.0;
    if cam_r < r_lo - 2.0 {
        z = min(0.05 / ((r_lo - cam_r) * 0.85), 1.0);
    }
    o.clip = vec4<f32>(p[vi], z, 1.0);
    o.ndc = p[vi];
    return o;
}

// Hit distance along ray (cam, dir) to spherical shell of radius `r`, or -1 if missed.
fn hit_cloud_shell(cam: vec3<f32>, dir: vec3<f32>, r: f32) -> f32 {
    let b = dot(cam, dir);
    let c = dot(cam, cam) - r * r;
    let disc = b * b - c;
    if disc <= 0.0 {
        return -1.0;
    }
    let sq = sqrt(disc);
    let t0 = -b - sq;
    let t1 = -b + sq;
    if t0 > 0.5 {
        return t0;
    }
    if t1 > 0.5 {
        return t1;
    }
    return -1.0;
}

fn eval_cloud_layer(cam: vec3<f32>, cam_r: f32, cam_up: vec3<f32>, dir: vec3<f32>, r: f32, layer: f32, t_scene: f32) -> vec4<f32> {
    let elev = abs(dot(dir, cam_up));
    if cam_r < r && elev <= 0.02 {
        return vec4<f32>(0.0);
    }
    let t = hit_cloud_shell(cam, dir, r);
    if t < 0.0 || t >= t_scene {
        return vec4<f32>(0.0);
    }
    let hit = cam + dir * t;
    let sdir = normalize(hit);
    let wet = u.sky_fx.y;
    let dens = select(cloud_density_dir(sdir, layer, wet), cloud_density_coarse(sdir, layer, wet), layer > 0.5);
    if dens <= 0.004 {
        return vec4<f32>(0.0);
    }
    // Cheap volumetric lighting: one coarse offset sample toward the sun for cumulus; analytic for thin wisps.
    var trans = exp(-dens * 1.45);
    if layer <= 0.5 {
        let step_w = mix(10.0, 22.0, clamp((u.coarse.w - 40.0) / 400.0, 0.0, 1.0));
        let sun_dir_hit = normalize(hit + u.sun.xyz * step_w);
        let d_sun = cloud_density_coarse(sun_dir_hit, layer, wet);
        trans = exp(-(d_sun * 2.1 + dens * 0.55));
    }

    let sun_up = dot(sdir, u.sun.xyz);
    let day = smoothstep(-0.14, 0.22, sun_up);
    let ctw = (sun_up - 0.02) * 5.0;
    let twilight = exp(-ctw * ctw);
    let sf = max(dot(dir, u.sun.xyz), 0.0);
    let sf2 = sf * sf;
    let sun_fwd = sf2 * sf2 * sf2;

    let day_top = mix(CLOUD_DAY_TOP_A, CLOUD_DAY_TOP_B, twilight * 0.85);
    let day_bot = mix(CLOUD_DAY_BOT_A, CLOUD_DAY_BOT_B, twilight * 0.78);
    let top_c = mix(day_top, CLOUD_STORM_TOP, wet * 0.70);
    let bot_c = mix(day_bot, CLOUD_STORM_BOT, wet * 0.70);
    let day_col = mix(bot_c, top_c, clamp(0.32 + 0.74 * trans, 0.0, 1.0))
        + CLOUD_FWD * sun_fwd * trans * 0.30 * (1.0 - wet * 0.7);

    let moon_lit = smoothstep(-0.10, 0.25, dot(sdir, u.moon.xyz));
    let night_col = mix(CLOUD_NIGHT_A, CLOUD_NIGHT_B, clamp(0.25 + 0.65 * trans, 0.0, 1.0) * (0.4 + 0.6 * moon_lit));
    let orbit_night = mix(1.0, 0.08, u.coarse.z);
    var col = mix(night_col * orbit_night, day_col, day);
    // Keep dusk clouds softly glowing with twilight sky bounce rather than going dark.
    col += CLOUD_TWI * twilight * (1.0 - wet * 0.6) * (1.0 - u.coarse.z * 0.6);

    // Distance and horizon fade on the ground; wrap cleanly from orbit.
    var alpha = dens * select(0.76, 0.44, layer > 0.5);
    if cam_r < r {
        let hor_fade = smoothstep(0.02, 0.22, elev);
        alpha *= hor_fade;
    } else {
        // Seen from above or orbit: fade grazing edges softly.
        let limb = abs(dot(dir, sdir));
        alpha *= smoothstep(0.05, 0.35, limb);
    }
    // Smooth depth feather where a mountain peak intersects the cloud deck.
    let depth_fade = smoothstep(0.0, 10.0, t_scene - t);
    alpha *= depth_fade;
    if u.params.y < 0.5 && cam_r < r && layer <= 0.5 {
        col = apply_atmosphere(col, hit - cam, min(t, 360.0), 1.0);
    }
    return vec4<f32>(col, clamp(alpha, 0.0, 0.88));
}

@fragment
fn fs_cloud(i: SkyOut) -> @location(0) vec4<f32> {
    if u.sky_fx.x < 0.5 || u.params.y > 0.5 {
        discard;
    }
    let wp = u.inv_view_proj * vec4<f32>(i.ndc, 0.5, 1.0);
    let dir = normalize(wp.xyz / wp.w - u.cam.xyz);

    let radii = cloud_radii();
    let cam_r = length(u.cam.xyz);
    let cam_up = u.cam.xyz / max(cam_r, 1e-4);
    // Below the cloud deck, rays at or below the horizon fade band always produce
    // zero alpha for both shells, so skip the depth fetch and cloud evaluation.
    if cam_r < radii.x && dot(dir, cam_up) <= 0.02 {
        discard;
    }
    let sd = textureLoad(scene_depth, vec2<i32>(i.clip.xy), 0);

    var t_scene = 1e9;
    if sd > 1e-6 {
        let sp = u.inv_view_proj * vec4<f32>(i.ndc, sd, 1.0);
        t_scene = length(sp.xyz / sp.w - u.cam.xyz);
    }

    // Evaluate front layer first so opaque cumulus skips the far layer.
    let above_lo = cam_r > radii.x;
    let front_r = select(radii.x, radii.y, above_lo);
    let front_l = select(0.0, 1.0, above_lo);
    let front = eval_cloud_layer(u.cam.xyz, cam_r, cam_up, dir, front_r, front_l, t_scene);
    var back = vec4<f32>(0.0);
    if front.a < 0.86 {
        let back_r = select(radii.y, radii.x, above_lo);
        let back_l = select(1.0, 0.0, above_lo);
        back = eval_cloud_layer(u.cam.xyz, cam_r, cam_up, dir, back_r, back_l, t_scene);
    }
    let out_a = front.a + back.a * (1.0 - front.a);
    if out_a < 0.004 {
        discard;
    }
    let out_col = (front.rgb * front.a + back.rgb * back.a * (1.0 - front.a)) / out_a;
    return vec4<f32>(tone_map(out_col), out_a);
}
