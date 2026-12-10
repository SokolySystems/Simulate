// Soft-maps HDR pre-water linear scene into the intermediate MapLibre surface format
// so downstream 3D Tiles, Water, and Aircraft passes blend seamlessly.

@group(0) @binding(0) var src_hdr: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;

struct FullscreenOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> FullscreenOut {
    let uv = vec2<f32>(f32((idx << 1u) & 2u), f32(idx & 2u));
    var out: FullscreenOut;
    out.clip = vec4<f32>(uv * 2.0 - vec2<f32>(1.0), 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

fn gentle_shoulder(x: vec3<f32>) -> vec3<f32> {
    return x / (vec3<f32>(1.0) + max(x - vec3<f32>(0.85), vec3<f32>(0.0)) * 0.45);
}

fn encode_srgb(linear_rgb: vec3<f32>) -> vec3<f32> {
    let c = clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (TARGET_ENCODES) {
        return c;
    }
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let px = clamp(
        vec2<i32>(in.clip.xy),
        vec2<i32>(0),
        vec2<i32>(textureDimensions(src_hdr)) - vec2<i32>(1),
    );
    let hdr = max(textureLoad(src_hdr, px, 0).rgb, vec3<f32>(0.0));
    let mapped = gentle_shoulder(hdr);
    return vec4<f32>(encode_srgb(mapped), 1.0);
}
