// Resolves a multisampled reversed-Z depth texture into a 1x R32Float texture (max depth).

@group(0) @binding(0) var ms_depth: texture_multisampled_2d<f32>;

struct FullscreenOut {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> FullscreenOut {
    let uv = vec2<f32>(f32((idx << 1u) & 2u), f32(idx & 2u));
    var out: FullscreenOut;
    out.clip = vec4<f32>(uv * 2.0 - vec2<f32>(1.0), 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) f32 {
    let coord = vec2<i32>(pos.xy);
    let samples = textureNumSamples(ms_depth);
    var max_d = 0.0;
    for (var s = 0u; s < samples; s++) {
        max_d = max(max_d, textureLoad(ms_depth, coord, i32(s)).r);
    }
    return max_d;
}
