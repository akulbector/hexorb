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
