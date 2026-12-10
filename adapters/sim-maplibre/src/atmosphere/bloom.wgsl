// Dual-Kawase 5-level HDR bloom with Karis average prefilter (prevents water-glint fireflies).

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var clamp_sampler: sampler;
@group(0) @binding(2) var<uniform> texel_and_params: vec4<f32>;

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

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn soft_threshold(c: vec3<f32>, threshold: f32, knee: f32) -> vec3<f32> {
    let br = max(c.r, max(c.g, c.b));
    let soft = clamp(br - threshold + knee, 0.0, 2.0 * knee);
    let soft_term = (soft * soft) / max(4.0 * knee, 1e-4);
    let contrib = max(soft_term, br - threshold) / max(br, 1e-5);
    return c * max(contrib, 0.0);
}

@fragment
fn fs_prefilter(in: FullscreenOut) -> @location(0) vec4<f32> {
    let d = texel_and_params.xy;
    let c0 = textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x, -d.y), 0.0).rgb;
    let c1 = textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x, -d.y), 0.0).rgb;
    let c2 = textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x,  d.y), 0.0).rgb;
    let c3 = textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x,  d.y), 0.0).rgb;
    let w0 = 1.0 / (1.0 + luma(c0));
    let w1 = 1.0 / (1.0 + luma(c1));
    let w2 = 1.0 / (1.0 + luma(c2));
    let w3 = 1.0 / (1.0 + luma(c3));
    let avg = (c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3) / max(w0 + w1 + w2 + w3, 1e-4);
    let th = texel_and_params.z;
    let knee = texel_and_params.w;
    return vec4<f32>(soft_threshold(avg, th, knee), 1.0);
}

@fragment
fn fs_downsample(in: FullscreenOut) -> @location(0) vec4<f32> {
    let d = texel_and_params.xy;
    var sum = textureSampleLevel(src_tex, clamp_sampler, in.uv, 0.0).rgb * 4.0;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x, -d.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x, -d.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x,  d.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x,  d.y), 0.0).rgb;
    return vec4<f32>(sum * 0.125, 1.0);
}

@fragment
fn fs_upsample(in: FullscreenOut) -> @location(0) vec4<f32> {
    let d = texel_and_params.xy * 1.35;
    var sum = textureSampleLevel(src_tex, clamp_sampler, in.uv, 0.0).rgb * 4.0;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x, 0.0), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x, 0.0), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(0.0, -d.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(0.0,  d.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x, -d.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x, -d.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>(-d.x,  d.y), 0.0).rgb;
    sum += textureSampleLevel(src_tex, clamp_sampler, in.uv + vec2<f32>( d.x,  d.y), 0.0).rgb;
    return vec4<f32>(sum * (1.0 / 16.0) * 0.72, 1.0);
}
