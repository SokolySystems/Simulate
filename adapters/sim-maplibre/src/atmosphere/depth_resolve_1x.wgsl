// Copies a single-sample reversed-Z depth texture into an R32Float texture.

@group(0) @binding(0) var src_depth: texture_2d<f32>;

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
    return textureLoad(src_depth, coord, 0).r;
}
