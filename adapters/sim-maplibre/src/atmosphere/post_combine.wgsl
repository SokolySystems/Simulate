// HDR scene combine: linearizes scene, bilateral-upsamples volumetric clouds,
// adds screen-space crepuscular god rays and wind-slanted rain/snow precipitation streaks.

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
@group(0) @binding(1) var scene_color_tex: texture_2d<f32>;
@group(0) @binding(2) var clouds_tex: texture_2d<f32>;
@group(0) @binding(3) var terrain_depth_tex: texture_2d<f32>;
@group(0) @binding(4) var scene_depth_tex: texture_2d<f32>;
@group(0) @binding(5) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(6) var clamp_sampler: sampler;
@group(0) @binding(7) var depth_sampler: sampler;
@group(0) @binding(8) var scene_pre_water: texture_2d<f32>;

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

const ATMO_HEIGHT_KM: f32 = 100.0;

fn in_cloud_factor(h_obs_m: f32) -> f32 {
    let base_m = u_atmo.cloud_params.y;
    let top_m = u_atmo.cloud_params.z;
    let cover = u_atmo.cloud_params.x;
    return smoothstep(base_m - 45.0, base_m + 85.0, h_obs_m)
        * smoothstep(top_m + 35.0, top_m - 85.0, h_obs_m)
        * smoothstep(0.60, 0.92, cover);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    if (TARGET_ENCODES) {
        return max(c, vec3<f32>(0.0));
    }
    let lo = c / 12.92;
    let hi = pow(max((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(0.0)), vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn world_from_uv_depth(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let h = u_atmo.inv_clip_from_anchor_enu * vec4<f32>(ndc, depth, 1.0);
    return h.xyz / max(abs(h.w), 1e-6) * sign(h.w);
}

fn sample_transmittance(r_km: f32, mu: f32, rg_km: f32) -> vec3<f32> {
    let r_top = rg_km + ATMO_HEIGHT_KM;
    let h = sqrt(max(r_top * r_top - rg_km * rg_km, 1e-4));
    let rho = sqrt(max(r_km * r_km - rg_km * rg_km, 0.0));
    let disc = max(r_km * r_km * (mu * mu - 1.0) + r_top * r_top, 0.0);
    let d = max(-r_km * mu + sqrt(disc), 0.0);
    let d_min = r_top - r_km;
    let d_max = rho + h;
    let uv = vec2<f32>(
        clamp((d - d_min) / max(d_max - d_min, 1e-4), 0.0, 1.0),
        clamp(rho / h, 0.0, 1.0),
    );
    return textureSampleLevel(transmittance_lut, clamp_sampler, uv, 0.0).rgb;
}

fn bilateral_clouds(uv: vec2<f32>, d_full: f32) -> vec4<f32> {
    let half_res = max(u_atmo.viewport_and_flags.xy * 0.5, vec2<f32>(1.0));
    let texel = vec2<f32>(1.0) / half_res;
    if (d_full <= 1e-7) {
        return textureSampleLevel(clouds_tex, clamp_sampler, uv, 0.0);
    }
    var sum = vec4<f32>(0.0);
    var w_sum = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let suv = clamp(uv + vec2<f32>(f32(dx), f32(dy)) * texel, vec2<f32>(0.0), vec2<f32>(1.0));
            let dt = textureSampleLevel(terrain_depth_tex, depth_sampler, suv, 0.0).r;
            let ds = textureSampleLevel(scene_depth_tex, depth_sampler, suv, 0.0).r;
            let d_n = max(dt, ds);
            let w_depth = exp(-abs(d_full - d_n) * 320.0);
            let w_spatial = select(0.55, 1.0, dx == 0 && dy == 0);
            let w = w_depth * w_spatial;
            sum += textureSampleLevel(clouds_tex, clamp_sampler, suv, 0.0) * w;
            w_sum += w;
        }
    }
    return select(
        textureSampleLevel(clouds_tex, clamp_sampler, uv, 0.0),
        sum / max(w_sum, 1e-5),
        w_sum > 1e-4,
    );
}

fn crepuscular_god_rays(uv: vec2<f32>, rd: vec3<f32>, sun_dir: vec3<f32>, sun_tr: vec3<f32>) -> vec3<f32> {
    let sun_vis = u_atmo.sun_dir_and_vis.w * smoothstep(-0.04, 0.08, sun_dir.z);
    let cos_sun = dot(rd, sun_dir);
    if (sun_vis <= 0.01 || cos_sun <= 0.15) {
        return vec3<f32>(0.0);
    }
    let clip = u_atmo.curr_clip_from_enu * vec4<f32>(sun_dir * 120000.0, 1.0);
    if (clip.w <= 0.1) {
        return vec3<f32>(0.0);
    }
    let ndc = clip.xy / clip.w;
    let sun_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(sun_uv < vec2<f32>(-0.45)) || any(sun_uv > vec2<f32>(1.45))) {
        return vec3<f32>(0.0);
    }
    let px = uv * u_atmo.viewport_and_flags.xy;
    let jitter = fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
    let delta = (sun_uv - uv) * 0.85;
    let steps = 16u;
    var shafts = 0.0;
    var decay = 1.0;
    let has_clouds = u_atmo.cloud_params.x > 0.01 || u_atmo.weather_params.x > 0.01;

    for (var i = 0u; i < steps; i++) {
        let t = (f32(i) + jitter) / f32(steps);
        let suv = uv + delta * t;
        if (all(suv >= vec2<f32>(0.0)) && all(suv <= vec2<f32>(1.0))) {
            let dt = textureSampleLevel(terrain_depth_tex, depth_sampler, suv, 0.0).r;
            let ds = textureSampleLevel(scene_depth_tex, depth_sampler, suv, 0.0).r;
            let sky_open = select(0.0, 1.0, max(dt, ds) <= 1e-6);
            var cloud_tr = 1.0;
            if (has_clouds) {
                cloud_tr = textureSampleLevel(clouds_tex, clamp_sampler, suv, 0.0).a;
            }
            shafts += sky_open * cloud_tr * decay;
        }
        decay *= 0.90;
    }
    let radial = pow(clamp(cos_sun, 0.0, 1.0), 6.0);
    let mist_boost = 0.14 + 0.24 * u_atmo.weather_params.y + 0.28 * u_atmo.cloud_params.x;
    let overcast_block = (1.0 - smoothstep(0.72, 0.92, u_atmo.cloud_params.x))
        * (1.0 - in_cloud_factor(u_atmo.observer_and_time.x));
    return sun_tr * (shafts / f32(steps)) * radial * sun_vis * mist_boost * overcast_block;
}

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + vec2<f32>(dot(q, q + vec2<f32>(45.32)));
    return fract(r.x * r.y);
}

fn precipitation_overlay(uv: vec2<f32>, d_scene: f32, sun_tr: vec3<f32>) -> vec3<f32> {
    let precip = u_atmo.weather_params.w;
    if (precip <= 0.01) {
        return vec3<f32>(0.0);
    }
    // Keep rain/snow outside near cockpit interior surfaces (< ~1.4 m).
    if (d_scene > 0.18) {
        return vec3<f32>(0.0);
    }
    let is_snow = u_atmo.viewport_and_flags.z > 0.5;
    let time_s = u_atmo.observer_and_time.z;
    let wind_slant = clamp(-sin(u_atmo.wind_and_post.y) * u_atmo.wind_and_post.x * 0.035, -0.55, 0.55);
    let aspect = u_atmo.viewport_and_flags.x / max(u_atmo.viewport_and_flags.y, 1.0);
    var acc = 0.0;

    for (var layer = 0u; layer < 4u; layer++) {
        let lf = f32(layer);
        let scale = select(vec2<f32>((44.0 + 16.0 * lf) * aspect, 5.8 + 1.4 * lf), vec2<f32>(22.0 * aspect, 18.0), is_snow) * (1.0 + 0.25 * lf);
        let speed = select(5.0 + 1.5 * lf, 0.55 + 0.18 * lf, is_snow);
        var p = vec2<f32>(uv.x + uv.y * wind_slant, uv.y) * scale;
        p.x += lf * 3.17;
        p.y -= time_s * speed;
        if (is_snow) {
            p.x += sin(time_s * 1.8 + uv.y * 9.0 + lf) * 0.35;
        }
        let cell = floor(p);
        let f = fract(p);
        let rnd = hash21(cell + vec2<f32>(lf * 29.3, 7.1));
        let threshold = 1.0 - precip * (0.30 - 0.045 * lf);
        if (rnd > threshold) {
            let cx = 0.18 + 0.64 * fract(rnd * 37.0);
            let cy = 0.12 + 0.76 * fract(rnd * 91.0);
            let d = vec2<f32>((f.x - cx) * select(7.5, 2.8, is_snow), (f.y - cy) * select(1.05, 2.2, is_snow));
            let streak = smoothstep(0.38, 0.0, length(d));
            let depth_fade = 0.35 + 0.65 * fract(rnd * 13.7);
            acc += streak * (0.42 - 0.07 * lf) * depth_fade;
        }
    }
    let daylight = clamp(u_atmo.observer_and_time.w, 0.08, 1.0);
    let below_base = 1.0 - smoothstep(u_atmo.cloud_params.y - 25.0, u_atmo.cloud_params.y + 95.0, u_atmo.observer_and_time.x);
    let tint = mix(vec3<f32>(0.36, 0.42, 0.52), sun_tr * 0.45 + vec3<f32>(0.24), daylight);
    return tint * acc * precip * below_base * select(0.28, 0.36, is_snow);
}

fn exact_coord(clip_xy: vec2<f32>, dims: vec2<u32>) -> vec2<i32> {
    return clamp(
        vec2<i32>(clip_xy),
        vec2<i32>(0),
        vec2<i32>(dims) - vec2<i32>(1),
    );
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let c_px = exact_coord(in.clip.xy, textureDimensions(scene_color_tex));
    let raw = textureLoad(scene_color_tex, c_px, 0).rgb;
    let linear = srgb_to_linear(raw);
    if (u_atmo.viewport_and_flags.w < 0.5) {
        return vec4<f32>(linear, 1.0);
    }
    let pw_px = exact_coord(in.clip.xy, textureDimensions(scene_pre_water));
    let pre_water = max(textureLoad(scene_pre_water, pw_px, 0).rgb, vec3<f32>(0.0));
    let pre_blit = pre_water / (vec3<f32>(1.0) + max(pre_water - vec3<f32>(0.85), vec3<f32>(0.0)) * 0.45);
    let dt_px = exact_coord(in.clip.xy, textureDimensions(terrain_depth_tex));
    let ds_px = exact_coord(in.clip.xy, textureDimensions(scene_depth_tex));
    let dt = textureLoad(terrain_depth_tex, dt_px, 0).r;
    let ds = textureLoad(scene_depth_tex, ds_px, 0).r;
    let has_clouds = u_atmo.cloud_params.x > 0.01 || u_atmo.weather_params.x > 0.01;
    let untouched = (!has_clouds || abs(ds - dt) <= 1e-6) && length(linear - pre_blit) < 0.03;
    let lum = dot(linear, vec3<f32>(0.2126, 0.7152, 0.0722));
    let downstream_hdr = linear * (1.0 + 0.55 * smoothstep(0.75, 1.0, lum));
    var color = select(downstream_hdr, pre_water, untouched);
    let d_full = select(dt, max(dt, ds), has_clouds);

    if (has_clouds && d_full <= 0.05) {
        let clouds = bilateral_clouds(in.uv, d_full);
        color = color * clouds.a + clouds.rgb;
    }

    if (u_atmo.viewport_and_flags.w > 0.5) {
        let rd = normalize(world_from_uv_depth(in.uv, 0.0));
        let sun_dir = normalize(u_atmo.sun_dir_and_vis.xyz);
        let rg_km = max(u_atmo.observer_and_time.y * 0.001, 100.0);
        let h_km = max(u_atmo.observer_and_time.x * 0.001, 0.001);
        let sun_tr = sample_transmittance(rg_km + h_km, max(sun_dir.z, 0.01), rg_km);
        color += crepuscular_god_rays(in.uv, rd, sun_dir, sun_tr);
        color += precipitation_overlay(in.uv, ds, sun_tr);
    }

    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
