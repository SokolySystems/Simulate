// Temporal reprojection with 3x3 neighborhood clamping and disocclusion rejection for volumetric clouds.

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
@group(0) @binding(1) var clouds_raw: texture_2d<f32>;
@group(0) @binding(2) var clouds_prev: texture_2d<f32>;
@group(0) @binding(3) var terrain_depth_tex: texture_2d<f32>;
@group(0) @binding(4) var scene_depth_tex: texture_2d<f32>;
@group(0) @binding(5) var clamp_sampler: sampler;
@group(0) @binding(6) var depth_sampler: sampler;
@group(0) @binding(7) var<uniform> hist_valid: vec4<f32>;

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

fn world_from_uv_depth(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let h = u_atmo.inv_clip_from_anchor_enu * vec4<f32>(ndc, depth, 1.0);
    return h.xyz / max(abs(h.w), 1e-6) * sign(h.w);
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let curr = textureSampleLevel(clouds_raw, clamp_sampler, in.uv, 0.0);
    if (hist_valid.x < 0.5) {
        return curr;
    }

    let d_t = textureSampleLevel(terrain_depth_tex, depth_sampler, in.uv, 0.0).r;
    let d_s = textureSampleLevel(scene_depth_tex, depth_sampler, in.uv, 0.0).r;
    let depth = max(d_t, d_s);
    // Project an effective distance for clouds (~30 km in sky, or scene depth when occluded).
    let world_far = world_from_uv_depth(in.uv, 0.0);
    let rd = normalize(world_far);
    var p_reproj = rd * 30000.0;
    if (depth > 1e-7) {
        p_reproj = world_from_uv_depth(in.uv, depth);
    }
    let prev_clip = u_atmo.prev_clip_from_curr_enu * vec4<f32>(p_reproj, 1.0);
    if (prev_clip.w <= 0.1) {
        return curr;
    }
    let prev_ndc = prev_clip.xy / prev_clip.w;
    let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
    if (any(prev_uv < vec2<f32>(0.0)) || any(prev_uv > vec2<f32>(1.0))) {
        return curr;
    }

    let half_res = max(u_atmo.viewport_and_flags.xy * 0.5, vec2<f32>(1.0));
    let texel = vec2<f32>(1.0) / half_res;
    var n_min = curr;
    var n_max = curr;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let s = textureSampleLevel(clouds_raw, clamp_sampler, in.uv + vec2<f32>(f32(dx), f32(dy)) * texel, 0.0);
            n_min = min(n_min, s);
            n_max = max(n_max, s);
        }
    }
    let pad = (n_max - n_min) * 0.25 + vec4<f32>(0.015);
    let prev_sample = clamp(
        textureSampleLevel(clouds_prev, clamp_sampler, prev_uv, 0.0),
        max(n_min - pad, vec4<f32>(0.0)),
        n_max + pad,
    );
    let motion_px = length((prev_uv - in.uv) * half_res);
    let blend = mix(0.84, 0.55, clamp(motion_px * 0.06, 0.0, 1.0));
    return mix(curr, prev_sample, blend);
}
