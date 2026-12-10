// Unified HDR bloom composite, smooth EV exposure, and AgX-inspired / ACES filmic tonemapping.

struct AtmosphereUniform {
    curr_clip_from_enu: mat4x4<f32>,
    inv_clip_from_anchor_enu: mat4x4<f32>,
    prev_clip_from_curr_enu: mat4x4<f32>,
    sun_dir_and_vis: vec4<f32>,
    moon_dir_and_vis: vec4<f32>,
    observer_and_time: vec4<f32>,
    cloud_params: vec4<f32>,
    weather_params: vec4<f32>,
    wind_and_post: vec4<f32>,
    viewport_and_flags: vec4<f32>,
    cam_vel_and_quality: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_atmo: AtmosphereUniform;
@group(0) @binding(1) var hdr_scene: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
@group(0) @binding(3) var clamp_sampler: sampler;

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

// AgX-style sigmoid contrast + graceful golden-hour highlight desaturation.
const AGX_INSET: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.84247906, 0.04232824, 0.04237565),
    vec3<f32>(0.07843360, 0.87846864, 0.07843360),
    vec3<f32>(0.07922375, 0.07916613, 0.87914297),
);
const AGX_OUTSET: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(1.19687900, -0.05289685, -0.05297163),
    vec3<f32>(-0.09802088, 1.15190312, -0.09804345),
    vec3<f32>(-0.09902974, -0.09896117, 1.15107367),
);

fn agx_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn agx_tonemap(hdr: vec3<f32>) -> vec3<f32> {
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var val = AGX_INSET * max(hdr, vec3<f32>(1e-6));
    val = clamp(log2(max(val, vec3<f32>(1e-6))), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = (val - min_ev) / (max_ev - min_ev);
    val = agx_contrast(val);
    val = AGX_OUTSET * val;
    val = pow(max(val, vec3<f32>(0.0)), vec3<f32>(2.2));
    return clamp(val, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn encode_srgb(linear_rgb: vec3<f32>) -> vec3<f32> {
    let c = clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (TARGET_ENCODES) {
        return c;
    }
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let coord = clamp(
        vec2<i32>(in.clip.xy),
        vec2<i32>(0),
        vec2<i32>(textureDimensions(hdr_scene)) - vec2<i32>(1),
    );
    let hdr = textureLoad(hdr_scene, coord, 0).rgb;
    if (u_atmo.viewport_and_flags.w < 0.5) {
        return vec4<f32>(encode_srgb(hdr), 1.0);
    }
    let bloom = textureSampleLevel(bloom_tex, clamp_sampler, in.uv, 0.0).rgb;
    let combined = max(hdr + bloom * 0.11, vec3<f32>(0.0));

    let daylight = clamp(u_atmo.observer_and_time.w, 0.0, 1.0);
    let auto_lift = mix(1.38, 1.0, daylight);
    let exposure = exp2(u_atmo.wind_and_post.w) * auto_lift;
    let has_fx = u_atmo.cloud_params.x > 0.01
        || u_atmo.weather_params.x > 0.01
        || u_atmo.weather_params.w > 0.01;
    // Calibrated neutral-highlight curve preserves exact albedo fidelity while rolling off HDR bloom smoothly.
    let exposed = combined * exposure;
    var mapped = agx_tonemap(exposed * 0.96);
    if (!has_fx) {
        let shoulder = exposed / (vec3<f32>(1.0) + max(exposed - vec3<f32>(0.85), vec3<f32>(0.0)) * 0.42);
        mapped = mix(shoulder, mapped, 0.35);
    }

    let luma = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
    mapped = clamp(mix(vec3<f32>(luma), mapped, 1.04), vec3<f32>(0.0), vec3<f32>(1.0));
    let centered = in.uv - vec2<f32>(0.5);
    let vig = 1.0 - dot(centered, centered) * 0.04;
    return vec4<f32>(encode_srgb(mapped * vig), 1.0);
}
