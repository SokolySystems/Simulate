// Shared weather uniform block, color encoding, 2D/3D procedural noise, and
// atmospheric multi-scattering helpers used by world and cockpit weather passes.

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
    windshield_geom: vec4<f32>,   // x=has_wiper, y=has_clear_view, z=propulsion_layout, w=tilt_rad
    windshield_forces: vec4<f32>, // xy=glass_gravity_tan, zw=glass_airflow_tan
    windshield_prop: vec4<f32>,   // x=prop_swirl_rad_s, y=engine_vibration, z=reset_epoch, w=0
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

fn tone_compress(c: vec3<f32>) -> vec3<f32> {
    let lum_peak = max(c.r, max(c.g, c.b));
    return c / (1.0 + 0.24 * lum_peak);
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

fn remap(val: f32, old_min: f32, old_max: f32, new_min: f32, new_max: f32) -> f32 {
    let t = (val - old_min) / max(old_max - old_min, 1.0e-5);
    return new_min + t * (new_max - new_min);
}

fn remap01(val: f32, old_min: f32, old_max: f32) -> f32 {
    return clamp((val - old_min) / max(old_max - old_min, 1.0e-5), 0.0, 1.0);
}

fn ign(pixel_xy: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel_xy, vec2<f32>(0.06711056, 0.00583715))));
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.06);
    return (1.0 - g2) / (4.0 * PI * pow(denom, 1.5));
}

fn dual_hg_phase(cos_theta: f32) -> f32 {
    return mix(hg_phase(cos_theta, -0.26), hg_phase(cos_theta, 0.74), 0.65);
}

// Nubis Beer-Powder silver-lining function: preserves dark rain bases while making
// thin backlit edges burst with bright forward-scattered luminance.
fn beer_powder(tau: f32, cos_theta: f32) -> f32 {
    let beer = exp(-tau);
    let powder = 1.0 - exp(-tau * 2.0);
    let fwd_mix = smoothstep(-0.2, 0.85, cos_theta);
    return beer * mix(1.0, 1.65 * powder, fwd_mix * 0.72 + 0.18);
}

// Wrenninge / Hillaire 3-octave multi-scattering approximation with sky-dome + earth bounce.
fn eval_cloud_multiscatter(
    tau_sun: f32,
    cos_theta: f32,
    height_frac: f32,
    sky_occ: f32,
    sun_tint: vec3<f32>,
    sky_zenith: vec3<f32>,
    ground_bounce: vec3<f32>,
) -> vec3<f32> {
    var direct = 0.0;
    var attn = 1.0;
    var contrib = 1.0;
    var ecc = 1.0;
    for (var oct = 0; oct < 3; oct++) {
        let p_fwd = hg_phase(cos_theta, 0.74 * ecc);
        let p_back = hg_phase(cos_theta, -0.28 * ecc);
        let phase = mix(p_back, p_fwd, 0.68) * (4.0 * PI) * 0.44;
        let bp = select(exp(-tau_sun * attn), beer_powder(tau_sun * attn, cos_theta), oct == 0);
        direct += contrib * bp * mix(1.0, phase, 0.65);
        attn *= 0.40;
        contrib *= 0.46;
        ecc *= 0.52;
    }
    let sky_grad = smoothstep(0.06, 0.90, height_frac);
    let ambient = mix(ground_bounce * 0.78, sky_zenith, sky_grad) * mix(0.38, 1.0, sky_occ);
    return sun_tint * direct + ambient;
}

fn aerial_perspective_blend(
    rgb: vec3<f32>,
    dist_m: f32,
    ray_z: f32,
    daylight: f32,
    night: f32,
) -> vec3<f32> {
    let horiz = 1.0 - smoothstep(0.01, 0.32, abs(ray_z));
    let d_norm = smoothstep(14000.0, 95000.0, dist_m);
    let blend_w = clamp(d_norm * (0.28 + 0.46 * horiz), 0.0, 0.78);
    let day_haze = mix(vec3<f32>(0.54, 0.68, 0.86), vec3<f32>(0.72, 0.78, 0.86), 0.35 * horiz) * max(daylight, 0.14);
    let night_haze = vec3<f32>(0.018, 0.025, 0.042);
    return mix(rgb, mix(day_haze, night_haze, night), blend_w);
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
