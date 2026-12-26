// ---------------------------------------------------------------- water & panes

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
    return vec4<f32>(tone_map(col), mix(0.2, 1.0, frame));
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
    let dist = length(wpos - u.cam.xyz);
    let v = (u.cam.xyz - wpos) / max(dist, 1e-6);
    var nn = n;
    if dot(nn, v) < 0.0 { nn = -nn; }
    let sh = sample_shadow(wpos, nn, dist, i.clip.xy);
    var col = shade_shadowed(wpos, n, base, 3.0, false, i.light, sh);
    // sun glint
    let up = normalize(wpos);
    let day = smoothstep(-0.12, 0.2, dot(up, u.sun.xyz));
    let sky_open = level(i.light.x);
    let h = normalize(v + u.sun.xyz);
    col += vec3<f32>(1.2, 1.08, 0.85) * pow(max(dot(nn, h), 0.0), 80.0) * 0.7 * day * sky_open * sh;
    return vec4<f32>(tone_map(col), 0.68);
}
