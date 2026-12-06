// Shared weather uniform block, color encoding, 2D/3D procedural noise, and
// atmospheric scattering helpers used by both world and cockpit weather passes.

struct WeatherUniform {
    clip_from_enu: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    enu_from_cam: mat4x4<f32>,
    body_from_enu: mat4x4<f32>,
    camera_alt_time: vec4<f32>,   // x=cam_msl_m, y=sim_time_s, z=cloud_count, w=airspeed_m_s
    sun_dim_flash: vec4<f32>,     // xyz=sun_enu, w=daylight
    fog_color_ext: vec4<f32>,     // rgb=fog_tint, w=visibility_m
    precip_params: vec4<f32>,     // x=kind, y=rate_mm_h, z=in_cloud_frac, w=overcast_dim
    wind_cam: vec4<f32>,          // xyz=rel_air_vel_cam_m_s, w=lightning_flash
    windshield_aod: vec4<f32>,    // x=wetness, y=rime_frost, z=aod, w=is_cockpit_view
    windshield_ice: vec4<f32>,    // x=glaze_ice, y=defrost_progress, z=propwash_m_s, w=glass_cutoff_m
    windshield_wiper: vec4<f32>,  // x=angle_rad, y=sweep_norm, z=sweep_dir, w=wake_strength
    windshield_flags: vec4<f32>,  // x=clear_view, y=rain_repellent, z=near_m, w=night_factor
    clouds: array<vec4<f32>, 8>,  // 4 layers * 2 vec4
    storms: array<vec4<f32>, 6>,  // 2 storm towers * 3 vec4
    hurricane_a: vec4<f32>,       // x=active, y=eye_e_m, z=eye_n_m, w=eyewall_r_m
    hurricane_b: vec4<f32>,       // x=outer_r_m, y=top_m, z=intensity, w=spin_sign
    runway_a: vec4<f32>,          // x=active, yzw=threshold_enu_m
    runway_b: vec4<f32>,          // xyz=far_end_enu_m, w=width_m
    runway_c: vec4<f32>,          // x=intensity, y=storm_count, zw=viewport_px
};

@group(0) @binding(0) var<uniform> wu: WeatherUniform;

const PI: f32 = 3.14159265;
const EARTH_RADIUS_M: f32 = 6371000.0;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let low = clamped / 12.92;
    let high = pow((clamped + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, clamped <= vec3<f32>(0.04045));
}

fn encode_target(linear: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(linear, vec3<f32>(0.0), vec3<f32>(1.0));
    if (TARGET_ENCODES) {
        return clamped;
    }
    let low = clamped * 12.92;
    let high = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, clamped <= vec3<f32>(0.0031308));
}

fn hash11(n: f32) -> f32 {
    return fract(sin(n * 127.1) * 43758.5453123);
}

fn hash21(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    let d = p3 + vec3<f32>(dot(p3, p3.yzx + vec3<f32>(33.33)));
    return fract((d.x + d.y) * d.z);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let k = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(k) * 43758.5453);
}

fn hash31(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + vec3<f32>(dot(q, q.yzx + vec3<f32>(31.32)));
    return fract((r.x + r.y) * r.z);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec3<f32>(3.0) - 2.0 * f);
    let n000 = hash31(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);
    return mix(nxy0, nxy1, u.z);
}

fn fbm2(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i++) {
        val += amp * noise2(p);
        p = p * 2.03 + vec2<f32>(17.1, 31.7);
        amp *= 0.5;
    }
    return val;
}

fn fbm3(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.52;
    for (var i = 0; i < 3; i++) {
        val += amp * noise3(p);
        p = p * 2.07 + vec3<f32>(13.7, 29.3, 19.1);
        amp *= 0.48;
    }
    return val;
}

fn ign(pixel_xy: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel_xy, vec2<f32>(0.06711056, 0.00583715))));
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.08);
    return (1.0 - g2) / (4.0 * PI * pow(denom, 1.5));
}

fn dual_hg_phase(cos_theta: f32) -> f32 {
    return mix(hg_phase(cos_theta, -0.25), hg_phase(cos_theta, 0.70), 0.62);
}

fn local_msl_at(p_enu: vec3<f32>) -> f32 {
    let curve_drop = dot(p_enu.xy, p_enu.xy) / (2.0 * EARTH_RADIUS_M);
    return wu.camera_alt_time.x + p_enu.z + curve_drop;
}

fn ray_dir_from_uv(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0);
    let world_h = wu.inv_view_proj * ndc;
    return normalize(world_h.xyz / max(abs(world_h.w), 1.0e-5));
}

fn earth_horizon_dist(ray_dir: vec3<f32>) -> f32 {
    if (ray_dir.z >= -0.0005) {
        return 110000.0;
    }
    let alt = max(wu.camera_alt_time.x, 1.0);
    return min(-alt / ray_dir.z, 110000.0);
}
