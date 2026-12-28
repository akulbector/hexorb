// ---------------------------------------------------------------- water & panes

// Glass and windows (pattern 8): a pale see-through pane `a` in a frame of
// `b` that is c.x of the face wide, with a cross of bars when c.y is 1.
fn pane(i: VOut, m: u32, n: vec3<f32>) -> vec4<f32> {
    let l = looks[m];
    let e = min(min(i.uv.x, 1.0 - i.uv.x), min(i.uv.y, 1.0 - i.uv.y));
    let bar = l.c.y * step(min(abs(i.uv.x - 0.5), abs(i.uv.y - 0.5)), l.c.x * 0.5);
    let frame = max(step(e, l.c.x), bar);
    let wpos = i.wpos_ao.xyz;
    let dist = length(wpos - u.cam.xyz);
    let v = (u.cam.xyz - wpos) / max(dist, 1e-6);
    var nn = n;
    if dot(nn, v) < 0.0 { nn = -nn; }
    // Subtle grazing Fresnel reflection + diagonal glass highlight.
    let f1 = 1.0 - max(dot(nn, v), 0.0);
    let fres = f1 * f1 * f1;
    let sheen = 0.08 * step(0.85, fract((i.uv.x + i.uv.y) * 1.5));
    let base = mix(l.a.rgb + sheen, l.b.rgb, frame);
    let glow = l.info.y == 1u;
    var sh = 1.0;
    if !glow && i.light.x > 0.001 && dot(nn, shadow_u.light_dir.xyz) > 0.0 {
        sh = sample_shadow(wpos, nn, dist, i.clip.xy);
    }
    var col = shade_shadowed(wpos, n, base, 3.0, glow, i.light, sh);
    if frame < 0.5 {
        let sky_refl = sky_color_lin(reflect(-v, nn)) * level(i.light.x);
        col = mix(col, sky_refl, fres * 0.45);
    }
    var alpha = mix(clamp(0.22 + fres * 0.25, 0.20, 0.52), 1.0, frame);
    if glow {
        // a glowing pane (a lit well) shimmers in bands that climb its sides
        alpha = 0.40 + 0.14 * sin(u.cam.w * 2.6 - i.uv.y * 6.28);
    }
    return vec4<f32>(tone_map(col), alpha);
}

// Seamless 3D spherical wave gradient projected onto the surface tangent plane.
fn water_waves(wpos: vec3<f32>, up: vec3<f32>, t: f32) -> vec4<f32> {
    let k0 = vec3<f32>(1.72, 0.61, 1.18);
    let k1 = vec3<f32>(-1.35, 1.44, 0.96);
    let k2 = vec3<f32>(0.58, -1.92, 1.85);
    let k3 = vec3<f32>(2.40, 1.10, -2.05);

    let p0 = dot(wpos, k0) + t * 1.45;
    let p1 = dot(wpos, k1) - t * 1.15;
    let p2 = dot(wpos, k2) + t * 2.10;
    let p3 = dot(wpos, k3) - t * 2.55;

    let h = 0.36 * sin(p0) + 0.30 * sin(p1) + 0.20 * sin(p2) + 0.14 * sin(p3);
    var grad = k0 * (0.36 * cos(p0)) + k1 * (0.30 * cos(p1)) + k2 * (0.20 * cos(p2)) + k3 * (0.14 * cos(p3));
    grad = grad - up * dot(grad, up);
    return vec4<f32>(grad, h);
}

fn shallow_caustic(seabed: vec3<f32>, t: f32) -> f32 {
    let a = sin(seabed.x * 3.1 + seabed.z * 2.2 + t * 1.9) * cos(seabed.y * 2.7 - seabed.z * 2.9 + t * 1.4);
    let b = sin(seabed.z * 3.6 - seabed.x * 2.4 - t * 1.6) * cos(seabed.x * 2.9 + seabed.y * 2.5 - t * 1.2);
    let c = clamp(1.0 - abs(a + b) * 0.55, 0.0, 1.0);
    let c2 = c * c;
    return c2 * c2;
}

// Fine capillary wavelets projected onto the tangent plane to break specular
// reflections into tight sparkles instead of a broad flat sheet.
fn water_capillary(wpos: vec3<f32>, up: vec3<f32>, t: f32) -> vec3<f32> {
    let c0 = vec3<f32>(9.2, -5.4, 7.9);
    let c1 = vec3<f32>(-7.1, 9.8, -6.2);
    let q0 = dot(wpos, c0) + t * 3.4;
    let q1 = dot(wpos, c1) - t * 2.9;
    let g = c0 * (0.55 * cos(q0)) + c1 * (0.45 * cos(q1));
    return g - up * dot(g, up);
}

fn glint_lobe(sn: vec3<f32>, v: vec3<f32>, ldir: vec3<f32>, power: f32) -> f32 {
    let h_raw = v + ldir;
    let h_len = length(h_raw);
    if h_len < 1e-4 {
        return 0.0;
    }
    let ndoth = max(dot(sn, h_raw / h_len), 0.0);
    if ndoth < 0.90 {
        return 0.0;
    }
    let lobe = pow(ndoth, power);
    // Trim the faint wide tail so only crisp sparkle cores show.
    return lobe * smoothstep(0.06, 0.55, lobe);
}

// Crisp sun and moon specular sparkles for both Full and Simple water.
// Gated strictly above the horizon and face plane so twilight never casts
// below-horizon glare, Fresnel-weighted so downward shallow views stay clear,
// and kept within linear headroom so tone_map preserves hue without clipping.
fn water_glint(
    sn: vec3<f32>,
    nn: vec3<f32>,
    up: vec3<f32>,
    v: vec3<f32>,
    fresnel: f32,
    sky_open: f32,
    sh: f32,
) -> vec3<f32> {
    if under_vault() || sky_open <= 0.001 || sh <= 0.001 {
        return vec3<f32>(0.0);
    }
    let clear = 1.0 - u.sky_fx.y * 0.85;
    let fres_w = mix(0.35, 1.0, fresnel);
    let glint_scale = fres_w * sky_open * sh * clear;
    var glint = vec3<f32>(0.0);

    let sun_up = dot(up, u.sun.xyz);
    let sun_vis = smoothstep(0.0, 0.10, sun_up) * smoothstep(0.0, 0.08, dot(nn, u.sun.xyz));
    if sun_vis > 0.001 {
        let ls_x = (sun_up - 0.04) * 5.5;
        let low_sun = exp(-ls_x * ls_x);
        let sun_col = mix(vec3<f32>(1.08, 0.99, 0.82), vec3<f32>(1.25, 0.62, 0.22), low_sun * 0.85);
        let spec_sun = glint_lobe(sn, v, u.sun.xyz, 3600.0) * 1.15 * sun_vis * glint_scale;
        glint += sun_col * spec_sun;
    }

    let moon_up = dot(up, u.moon.xyz);
    let moon_vis = smoothstep(0.0, 0.10, moon_up)
        * smoothstep(0.0, 0.08, dot(nn, u.moon.xyz))
        * (1.0 - smoothstep(0.0, 0.22, sun_up));
    if moon_vis > 0.001 {
        let spec_moon = glint_lobe(sn, v, u.moon.xyz, 1800.0) * 0.55 * moon_vis * glint_scale;
        glint += vec3<f32>(0.42, 0.54, 0.76) * spec_moon;
    }
    return glint;
}

// Everything in the blended pass: water, and see-through blocks by pattern.
@fragment
fn fs_water(i: VOut) -> @location(0) vec4<f32> {
    let wpos = i.wpos_ao.xyz;
    let n = normalize(cross(dpdx(wpos), dpdy(wpos)));
    let m = unpack_mat(i.data);
    if looks[m].info.x == 8u {
        return pane(i, m, n);
    }
    let diff = wpos - u.cam.xyz;
    let dist = length(diff);
    let v = -diff / max(dist, 1e-6);
    var nn = n;
    if dot(nn, v) < 0.0 { nn = -nn; }
    let up = normalize(wpos);
    let t = u.cam.w;
    let sky_open = select(level(i.light.x), 1.0, i.light.x >= 0.999);
    let sun_up = dot(up, u.sun.xyz);
    let day = smoothstep(-0.12, 0.22, sun_up);
    var sh = 1.0;
    if i.light.x > 0.001 && dot(nn, shadow_u.light_dir.xyz) > 0.0 {
        sh = sample_shadow(wpos, nn, dist, i.clip.xy);
    }

    // Simple water path (fast preset): cheap surface ripple + crisp specular sparkles.
    if u.fx.w < 0.5 {
        let w = 0.5 + 0.5 * sin(i.uv.x * 6.28 + t * 1.5) * sin(i.uv.y * 6.28 + t * 1.1);
        let base = mix(vec3<f32>(0.14, 0.34, 0.68), vec3<f32>(0.20, 0.48, 0.80), w);
        var col = shade_surface(wpos, n, base, 3.0, false, i.light, sh);
        let cap_amp = mix(0.015, 0.005, clamp(dist / 90.0, 0.0, 1.0));
        let sn = normalize(nn + water_capillary(wpos, up, t) * cap_amp);
        let fres = 0.03 + 0.97 * pow(1.0 - max(dot(sn, v), 0.0), 4.2);
        col += water_glint(sn, nn, up, v, fres, sky_open, sh);
        col = apply_atmosphere(col, diff, dist, i.light.x);
        return vec4<f32>(tone_map(col), 0.68);
    }

    // Full water: world-space waves, depth absorption, shoreline foam, Fresnel sky reflection, caustics.
    var wv: vec4<f32>;
    if dist < 110.0 {
        wv = water_waves(wpos, up, t);
    } else {
        // Beyond 110 blocks the fine ripples are sub-pixel; keep the two primary swells.
        let k0 = vec3<f32>(1.72, 0.61, 1.18);
        let k1 = vec3<f32>(-1.35, 1.44, 0.96);
        let p0 = dot(wpos, k0) + t * 1.45;
        let p1 = dot(wpos, k1) - t * 1.15;
        let h = 0.36 * sin(p0) + 0.30 * sin(p1);
        var grad = k0 * (0.36 * cos(p0)) + k1 * (0.30 * cos(p1));
        grad = grad - up * dot(grad, up);
        wv = vec4<f32>(grad, h);
    }
    let wave_amp = mix(0.11, 0.04, clamp(dist / 90.0, 0.0, 1.0));
    let wn = normalize(nn + wv.xyz * wave_amp);

    // Reconstruct exact water column thickness from the opaque depth snapshot.
    let sd = textureLoad(scene_depth, vec2<i32>(i.clip.xy), 0);
    let z_scene = 0.05 / max(sd, 1e-6);
    let z_water = 0.05 / max(i.clip.z, 1e-6);
    let cos_view = clamp(z_water / max(dist, 1e-4), 0.18, 1.0);
    let water_thick = max(z_scene - z_water, 0.0) / cos_view;
    let vert_depth = water_thick * max(abs(dot(v, up)), 0.32);

    // Shallow turquoise-teal darkening into deep ocean sapphire.
    let shallow_srgb = vec3<f32>(0.14, 0.54, 0.60);
    let deep_srgb = vec3<f32>(0.04, 0.15, 0.36);
    let depth_t = 1.0 - exp(-vert_depth * 0.30);
    let wave_tint = mix(0.93, 1.08, 0.5 + 0.5 * wv.w);
    let base_srgb = mix(shallow_srgb, deep_srgb, depth_t) * wave_tint;
    var col = shade_surface(wpos, wn, base_srgb, 3.0, false, i.light, sh);

    // Cheap shallow caustics shimmering on sunlit beds.
    if dist < 110.0 && water_thick < 6.5 && day > 0.05 && u.params.y < 0.5 {
        let seabed = wpos - v * water_thick;
        let caust = shallow_caustic(seabed, t) * exp(-water_thick * 0.38) * smoothstep(0.05, 0.55, water_thick);
        col += vec3<f32>(0.24, 0.42, 0.46) * caust * day * sky_open * sh;
    }

    // Schlick Fresnel sky reflection + crisp sun/moon sparkle glint.
    let f1 = 1.0 - max(dot(wn, v), 0.0);
    let f2 = f1 * f1;
    let fresnel = 0.03 + 0.97 * (f2 * f2);
    let refl_dir = reflect(-v, wn);
    let refl_scale = select(sky_open * sqrt(max(sky_open, 0.0)), 1.0, sky_open >= 0.999);
    let refl_sky = sky_color_lin(refl_dir) * refl_scale;
    let refl_mix = select(fresnel * 0.80, fresnel * 0.35, u.params.y > 0.5);
    col = mix(col, refl_sky, refl_mix);

    var sn = wn;
    if dist < 95.0 {
        let cap_fade = smoothstep(95.0, 10.0, dist);
        sn = normalize(wn + water_capillary(wpos, up, t) * (0.014 * cap_fade));
    }
    if dist < 130.0 {
        col += water_glint(sn, nn, up, v, fresnel, sky_open, sh);
    }

    // Animated shoreline foam where water meets land or blocks.
    var alpha = mix(0.30, 0.90, clamp(1.0 - exp(-water_thick * 0.42), 0.0, 1.0));
    alpha = clamp(alpha + fresnel * 0.32, 0.26, 0.95);
    if dist < 110.0 && u.params.y < 0.5 && water_thick < 0.45 {
        let shore_band = 1.0 - smoothstep(0.04, 0.45, water_thick);
        let lap = smoothstep(0.18, 0.72, 0.52 + 0.48 * wv.w);
        let foam = shore_band * (0.45 + 0.55 * lap);
        let sp = open_sky_parts(up, up, 1.0);
        let sky_foam = select(sky_open * sky_open, 1.0, sky_open >= 0.999);
        let foam_lit = vec3<f32>(0.754791, 0.872733, 0.914189) * (sp.ambient + sp.direct * sh) * sky_foam;
        col = mix(col, foam_lit, foam * 0.72);
        alpha = max(alpha, foam * 0.82);
    }

    // Re-apply distance haze over reflections/glints so far water blends cleanly into horizon.
    col = apply_atmosphere(col, diff, dist, i.light.x);
    return vec4<f32>(tone_map(col), alpha);
}
