// Hillaire (2020) physical sky, sun/moon/stars, screen-space terrain self-shadowing,
// analytic volumetric cloud shadows, and aerial perspective writing into HDR scene_pre_water.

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
@group(0) @binding(1) var scene_copy: texture_2d<f32>;
@group(0) @binding(2) var terrain_depth_tex: texture_2d<f32>;
@group(0) @binding(3) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(4) var skyview_lut: texture_2d<f32>;
@group(0) @binding(5) var cloud_weather_2d: texture_2d<f32>;
@group(0) @binding(6) var clamp_sampler: sampler;
@group(0) @binding(7) var skyview_sampler: sampler;
@group(0) @binding(8) var repeat_sampler: sampler;
@group(0) @binding(9) var depth_sampler: sampler;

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

const PI: f32 = 3.14159265359;
const ATMO_HEIGHT_KM: f32 = 100.0;
const RAYLEIGH_SCATTER_KM: vec3<f32> = vec3<f32>(5.802e-3, 13.558e-3, 33.1e-3);
const RAYLEIGH_SCALE_KM: f32 = 8.0;
const MIE_SCALE_KM: f32 = 1.2;
const OZONE_ABSORB_KM: vec3<f32> = vec3<f32>(0.650e-3, 1.881e-3, 0.085e-3);
const CLOUD_DOMAIN_DEFAULT_M: f32 = 32768.0;

fn cloud_domain_m() -> f32 {
    return max(u_atmo.cam_vel_and_quality.z, 16384.0);
}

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

fn exact_texel_coord(clip_xy: vec2<f32>, dims: vec2<u32>) -> vec2<i32> {
    return clamp(
        vec2<i32>(clip_xy),
        vec2<i32>(0),
        vec2<i32>(dims) - vec2<i32>(1),
    );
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

fn sample_skyview(rd: vec3<f32>, sun_dir: vec3<f32>, h_km: f32, rg_km: f32) -> vec3<f32> {
    let r = rg_km + clamp(h_km, 0.001, ATMO_HEIGHT_KM - 0.1);
    let horizon_sin = -sqrt(max(r * r - rg_km * rg_km, 0.0)) / r;
    let horizon_el = asin(clamp(horizon_sin, -1.0, 0.0));
    let el = asin(clamp(rd.z, -1.0, 1.0));
    var v = 0.5;
    if (el >= horizon_el) {
        let span = max(0.5 * PI - horizon_el, 1e-4);
        let coord = sqrt(clamp((el - horizon_el) / span, 0.0, 1.0));
        v = 0.5 - 0.5 * coord;
    } else {
        let span = max(0.5 * PI + horizon_el, 1e-4);
        let coord = sqrt(clamp((horizon_el - el) / span, 0.0, 1.0));
        v = 0.5 + 0.5 * coord;
    }
    let sun_horiz = vec2<f32>(sun_dir.x, sun_dir.y);
    let sun_len = length(sun_horiz);
    var az = 0.0;
    if (sun_len > 1e-5) {
        let sx = sun_horiz / sun_len;
        let sy = vec2<f32>(-sx.y, sx.x);
        let rd_xy = vec2<f32>(rd.x, rd.y);
        az = atan2(dot(rd_xy, sy), dot(rd_xy, sx));
    } else {
        az = atan2(rd.y, rd.x);
    }
    let u = az / (2.0 * PI) + 0.5;
    return textureSampleLevel(skyview_lut, skyview_sampler, vec2<f32>(u, v), 0.0).rgb;
}

fn cloud_shadow_factor(world_enu: vec3<f32>, sun_dir: vec3<f32>) -> f32 {
    let cover = u_atmo.cloud_params.x;
    if (cover <= 0.01 || sun_dir.z <= 0.02) {
        return 1.0;
    }
    let h_obs = u_atmo.observer_and_time.x;
    let cloud_mid = 0.5 * (u_atmo.cloud_params.y + u_atmo.cloud_params.z);
    let world_h = h_obs + world_enu.z;
    if (world_h >= cloud_mid) {
        return 1.0;
    }
    let t_hit = min((cloud_mid - world_h) / max(sun_dir.z, 0.06), 120000.0);
    let hit_xy = world_enu.xy + sun_dir.xy * t_hit;
    let w_rad = u_atmo.wind_and_post.y;
    let wind_vel = vec2<f32>(-sin(w_rad), -cos(w_rad)) * u_atmo.wind_and_post.x;
    let weather_uv = (u_atmo.cam_vel_and_quality.xy + hit_xy - wind_vel * u_atmo.observer_and_time.z) / cloud_domain_m();
    let w = textureSampleLevel(cloud_weather_2d, repeat_sampler, weather_uv, 0.0);
    let density = smoothstep(1.0 - cover - 0.14, 1.0 - cover + 0.24, w.r);
    let sun_fade = smoothstep(0.02, 0.16, sun_dir.z);
    return mix(1.0, 0.28, density * sun_fade * (0.45 + 0.55 * cover));
}

fn terrain_normal_from_depth(depth_px: vec2<i32>, depth_c: f32, p_c: vec3<f32>) -> vec3<f32> {
    let dims = vec2<i32>(textureDimensions(terrain_depth_tex));
    let inv_dims = vec2<f32>(1.0) / max(vec2<f32>(dims), vec2<f32>(1.0));
    let has_l = depth_px.x > 0;
    let has_r = depth_px.x + 1 < dims.x;
    let has_u = depth_px.y > 0;
    let has_d = depth_px.y + 1 < dims.y;

    let l_px = depth_px + vec2<i32>(-1, 0);
    let r_px = depth_px + vec2<i32>(1, 0);
    let u_px = depth_px + vec2<i32>(0, -1);
    let d_px = depth_px + vec2<i32>(0, 1);

    let dl = select(0.0, textureLoad(terrain_depth_tex, l_px, 0).r, has_l);
    let dr = select(0.0, textureLoad(terrain_depth_tex, r_px, 0).r, has_r);
    let du = select(0.0, textureLoad(terrain_depth_tex, u_px, 0).r, has_u);
    let dd = select(0.0, textureLoad(terrain_depth_tex, d_px, 0).r, has_d);

    let valid_l = has_l && dl > 1e-7;
    let valid_r = has_r && dr > 1e-7;
    let valid_u = has_u && du > 1e-7;
    let valid_d = has_d && dd > 1e-7;
    if ((!valid_l && !valid_r) || (!valid_u && !valid_d)) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }

    let max_step = max(length(p_c) * 0.08, 40.0);
    let pl = world_from_uv_depth((vec2<f32>(l_px) + vec2<f32>(0.5)) * inv_dims, max(dl, 1e-7));
    let pr = world_from_uv_depth((vec2<f32>(r_px) + vec2<f32>(0.5)) * inv_dims, max(dr, 1e-7));
    let pu = world_from_uv_depth((vec2<f32>(u_px) + vec2<f32>(0.5)) * inv_dims, max(du, 1e-7));
    let pd = world_from_uv_depth((vec2<f32>(d_px) + vec2<f32>(0.5)) * inv_dims, max(dd, 1e-7));

    let dl_v = p_c - pl;
    let dr_v = pr - p_c;
    var dx = vec3<f32>(0.0);
    if (valid_l && valid_r) {
        dx = select(dr_v, dl_v, length(dl_v) < length(dr_v));
    } else if (valid_l) {
        dx = dl_v;
    } else {
        dx = dr_v;
    }

    let du_v = pu - p_c;
    let dd_v = p_c - pd;
    var dy = vec3<f32>(0.0);
    if (valid_u && valid_d) {
        dy = select(du_v, dd_v, length(dd_v) < length(du_v));
    } else if (valid_u) {
        dy = du_v;
    } else {
        dy = dd_v;
    }

    let n = cross(dx, dy);
    let len_n = length(n);
    if (len_n < 1e-5 || length(dx) > max_step || length(dy) > max_step) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    let n_unit = n / len_n;
    let up_n = select(-n_unit, n_unit, n_unit.z >= 0.0);
    return normalize(mix(
        vec3<f32>(0.0, 0.0, 1.0),
        up_n,
        smoothstep(0.05, 0.25, length(up_n.xy)),
    ));
}

fn terrain_self_shadow(p_enu: vec3<f32>, n_enu: vec3<f32>, sun_dir: vec3<f32>, uv: vec2<f32>) -> f32 {
    if (sun_dir.z <= 0.015) {
        return smoothstep(-0.02, 0.015, sun_dir.z);
    }
    let dist_m = length(p_enu);
    if (dist_m > 160000.0) {
        return 1.0;
    }
    let range_m = clamp(dist_m * 0.42, 220.0, 6200.0);
    let steps = 16u;
    let start_p = p_enu + n_enu * max(dist_m * 0.0022, 1.5);
    var shadow = 1.0;
    let jitter = fract(52.9829189 * fract(dot(uv * u_atmo.viewport_and_flags.xy, vec2<f32>(0.06711056, 0.00583715))));

    for (var i = 0u; i < steps; i++) {
        let frac = (f32(i) + 0.35 + 0.55 * jitter) / f32(steps);
        let t = frac * frac * range_m;
        let sample_p = start_p + sun_dir * t;
        let clip = u_atmo.curr_clip_from_enu * vec4<f32>(sample_p, 1.0);
        if (clip.w <= 0.1) {
            continue;
        }
        let ndc = clip.xyz / clip.w;
        let s_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(s_uv < vec2<f32>(0.002)) || any(s_uv > vec2<f32>(0.998))) {
            continue;
        }
        let d_scene = textureSampleLevel(terrain_depth_tex, depth_sampler, s_uv, 0.0).r;
        if (d_scene > ndc.z + 1e-6 && d_scene > 1e-6) {
            let hit_p = world_from_uv_depth(s_uv, d_scene);
            let gap = length(sample_p) - length(hit_p);
            let relief = hit_p.z - p_enu.z;
            let max_thickness = max(range_m * 0.38, 180.0);
            if (relief > max(dist_m * 0.008, 12.0) && gap > 0.0 && gap < max_thickness) {
                let edge_fade = smoothstep(0.0, 0.08, s_uv.x) * smoothstep(1.0, 0.92, s_uv.x)
                              * smoothstep(0.0, 0.08, s_uv.y) * smoothstep(1.0, 0.92, s_uv.y);
                let occ = smoothstep(0.0, max(dist_m * 0.004, 4.0), gap) * edge_fade;
                shadow = min(shadow, 1.0 - 0.68 * occ);
            }
        }
    }
    return clamp(shadow, 0.32, 1.0);
}

fn aerial_transmittance(dist_m: f32, rd: vec3<f32>, h_obs_m: f32, world_enu: vec3<f32>) -> vec3<f32> {
    let dist_km = dist_m * 0.001;
    let h0 = max(h_obs_m * 0.001, 0.0);
    let h1 = max((h_obs_m + rd.z * dist_m) * 0.001, 0.0);
    let h_mid = 0.5 * (h0 + h1);
    let rho_r = exp(-h_mid / RAYLEIGH_SCALE_KM);
    let rho_m = exp(-h_mid / MIE_SCALE_KM);
    let rho_o = max(0.0, 1.0 - abs(h_mid - 25.0) / 15.0);
    let turb = mix(0.65, 3.2, clamp(u_atmo.weather_params.y, 0.0, 1.0));
    let mie_ext = (3.996e-3 + 4.40e-3) * turb;
    let atmo_ext = RAYLEIGH_SCATTER_KM * rho_r + vec3<f32>(mie_ext * rho_m) + OZONE_ABSORB_KM * rho_o;

    let base_fog_km = max(u_atmo.weather_params.z, 0.0) * 1000.0;
    let base_km = max(u_atmo.cloud_params.y * 0.001, 0.15);
    let valley_prof = 0.72 * exp(-h_mid / 0.24) + 0.28 * exp(-h_mid / 1.8);
    let col_prof = 1.0 - smoothstep(base_km, base_km + 0.38, h_mid);
    let rain_mode = max(
        smoothstep(0.08, 0.65, u_atmo.weather_params.w),
        smoothstep(0.75, 0.95, u_atmo.cloud_params.x) * 0.78,
    );
    var precip_ext_km = base_fog_km * mix(valley_prof, col_prof, rain_mode);

    let precip = clamp(u_atmo.weather_params.w, 0.0, 1.0);
    if (precip > 0.04) {
        let dom = cloud_domain_m();
        let origin = u_atmo.cam_vel_and_quality.xy;
        let clamped_xy = world_enu.xy * min(18000.0 / max(dist_m, 1.0), 1.0);
        let s0 = textureSampleLevel(cloud_weather_2d, repeat_sampler, (origin + clamped_xy * 0.22) / dom, 0.0).b;
        let s1 = textureSampleLevel(cloud_weather_2d, repeat_sampler, (origin + clamped_xy * 0.52) / dom, 0.0).b;
        let s2 = textureSampleLevel(cloud_weather_2d, repeat_sampler, (origin + clamped_xy * 0.82) / dom, 0.0).b;
        let shaft = (s0 + s1 + s2) / 3.0;
        precip_ext_km += shaft * precip * 0.58 * col_prof;
    }

    let in_cloud = in_cloud_factor(h_obs_m);
    let imc_ext_km = in_cloud * 18.0;
    return exp(-(atmo_ext + vec3<f32>(precip_ext_km + imc_ext_km)) * dist_km);
}

fn render_sky_pixel(rd: vec3<f32>, raw_linear: vec3<f32>, sun_dir: vec3<f32>, h_km: f32, rg_km: f32) -> vec3<f32> {
    var sky = sample_skyview(rd, sun_dir, h_km, rg_km);
    let sun_vis = u_atmo.sun_dir_and_vis.w;
    let cos_sun = dot(rd, sun_dir);
    let r_obs = rg_km + clamp(h_km, 0.001, ATMO_HEIGHT_KM - 0.1);
    let sun_tr = sample_transmittance(r_obs, sun_dir.z, rg_km);
    let overcast = smoothstep(0.55, 0.94, u_atmo.cloud_params.x);
    let storm_precip = smoothstep(0.25, 0.95, u_atmo.weather_params.w);
    let in_cloud = in_cloud_factor(u_atmo.observer_and_time.x);
    let daylight = clamp(u_atmo.observer_and_time.w, 0.08, 1.0);

    // Physical solar disc (~0.267 deg radius) with limb darkening + Mie aureole, occluded by overcast & IMC cloud.
    let sun_cos_r = 0.9999891;
    let disc = smoothstep(sun_cos_r - 0.000018, sun_cos_r + 0.000004, cos_sun);
    let center_t = clamp((cos_sun - sun_cos_r) / (1.0 - sun_cos_r), 0.0, 1.0);
    let limb = pow(center_t, 0.38);
    let corona = pow(max(cos_sun, 0.0), 420.0) * 1.4 + pow(max(cos_sun, 0.0), 32.0) * 0.10;
    let sun_above_earth = select(1.0, 0.0, sun_dir.z < -sqrt(max(r_obs * r_obs - rg_km * rg_km, 0.0)) / r_obs);
    let sky_clear_vis = (1.0 - overcast) * (1.0 - in_cloud);
    sky += sun_tr * sun_vis * sun_above_earth * sky_clear_vis
        * (vec3<f32>(28.0) * disc * limb + vec3<f32>(1.2) * corona);

    // Lunar disc + subtle nocturnal halo.
    if (u_atmo.moon_dir_and_vis.w > 0.01) {
        let moon_dir = normalize(u_atmo.moon_dir_and_vis.xyz);
        let cos_moon = dot(rd, moon_dir);
        let moon_disc = smoothstep(0.999988, 0.999992, cos_moon);
        let moon_halo = pow(max(cos_moon, 0.0), 180.0) * 0.04;
        sky += vec3<f32>(0.75, 0.84, 1.0) * u_atmo.moon_dir_and_vis.w * sky_clear_vis * (moon_disc * 1.6 + moon_halo);
    }

    // Preserve MapLibre's bright catalogue stars during twilight/night/high-altitude flight.
    let star_window = max(smoothstep(0.06, -0.09, sun_dir.z), smoothstep(12.0, 35.0, h_km));
    let bg_floor = vec3<f32>(0.0038, 0.0076, 0.0205);
    let star_signal = max(raw_linear - bg_floor, vec3<f32>(0.0));
    let star_lum = dot(star_signal, vec3<f32>(0.2126, 0.7152, 0.0722));
    let stars = star_signal * smoothstep(0.015, 0.08, star_lum) * star_window * 2.4 * sky_clear_vis;

    let horizon_grad = mix(0.76, 1.10, smoothstep(0.0, 0.28, max(rd.z, 0.0)));
    let overcast_sky = vec3<f32>(0.115, 0.130, 0.152) * daylight * horizon_grad;
    let storm_sky = vec3<f32>(0.042, 0.052, 0.068) * daylight * horizon_grad;
    let moody_sky = mix(overcast_sky, storm_sky, storm_precip);
    let graded_sky = mix(sky, moody_sky, overcast);

    let h_in_frac = clamp(
        (u_atmo.observer_and_time.x - u_atmo.cloud_params.y) / max(u_atmo.cloud_params.z - u_atmo.cloud_params.y, 100.0),
        0.0,
        1.0,
    );
    let vert_grad = mix(0.84, 1.15, h_in_frac) * mix(0.92, 1.08, smoothstep(-0.3, 0.6, rd.z));
    let imc_ovc = vec3<f32>(0.23, 0.25, 0.28) * daylight * vert_grad;
    let imc_storm = vec3<f32>(0.095, 0.110, 0.135) * daylight * vert_grad;
    let cloud_imc = mix(imc_ovc, imc_storm, storm_precip);
    return mix(graded_sky + stars, cloud_imc, in_cloud);
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let scene_px = exact_texel_coord(in.clip.xy, textureDimensions(scene_copy));
    let raw = textureLoad(scene_copy, scene_px, 0);
    let raw_linear = srgb_to_linear(raw.rgb);
    if (u_atmo.viewport_and_flags.w < 0.5) {
        return vec4<f32>(raw_linear, 1.0);
    }
    let depth_px = exact_texel_coord(in.clip.xy, textureDimensions(terrain_depth_tex));
    let depth = textureLoad(terrain_depth_tex, depth_px, 0).r;
    let sun_dir = normalize(u_atmo.sun_dir_and_vis.xyz);
    let rg_km = max(u_atmo.observer_and_time.y * 0.001, 100.0);
    let h_km = max(u_atmo.observer_and_time.x * 0.001, 0.001);

    if (depth <= 1e-6) {
        let far_p = world_from_uv_depth(in.uv, 0.0);
        let rd = normalize(far_p);
        return vec4<f32>(render_sky_pixel(rd, raw_linear, sun_dir, h_km, rg_km), 1.0);
    }

    let world_enu = world_from_uv_depth(in.uv, depth);
    let dist_m = length(world_enu);
    let rd = world_enu / max(dist_m, 1e-4);
    let n = terrain_normal_from_depth(depth_px, depth, world_enu);

    let sun_tr = sample_transmittance(rg_km + max((u_atmo.observer_and_time.x + world_enu.z) * 0.001, 0.0), max(sun_dir.z, 0.01), rg_km);
    let n_dot_l = max(dot(n, sun_dir), 0.0);
    let wrap_ndl = mix(0.22, 1.0, n_dot_l);
    let self_sh = terrain_self_shadow(world_enu, n, sun_dir, in.uv);
    let cloud_sh = cloud_shadow_factor(world_enu, sun_dir);
    let cloud_cover = u_atmo.cloud_params.x;
    let global_cloud_dim = 1.0 - 0.65 * cloud_cover * cloud_cover;
    let sun_vis = u_atmo.sun_dir_and_vis.w * smoothstep(-0.04, 0.06, sun_dir.z);
    let direct_light = sun_tr * (1.28 * sun_vis * wrap_ndl * self_sh * cloud_sh * global_cloud_dim);

    let sky_zenith = sample_skyview(vec3<f32>(0.0, 0.0, 1.0), sun_dir, h_km, rg_km);
    let sky_slope = sample_skyview(normalize(vec3<f32>(n.xy * 0.6, max(n.z, 0.25))), sun_dir, h_km, rg_km);
    let sky_fill = (sky_zenith * 0.55 + sky_slope * 0.45) * 0.24 + vec3<f32>(0.004, 0.006, 0.012);

    // Recover raw satellite albedo, apply wetness & wet-sheen under precip, and mist forward glow.
    let maplibre_day = mix(0.06, 1.0, smoothstep(-0.18, 0.12, sun_dir.z));
    let albedo_raw = mix(raw_linear, raw_linear / max(maplibre_day, 0.10), smoothstep(-0.14, 0.02, sun_dir.z));
    let wetness = smoothstep(0.08, 0.75, clamp(u_atmo.weather_params.w, 0.0, 1.0));
    let wet_fres = pow(1.0 - max(dot(n, -rd), 0.0), 4.0) * wetness;
    let albedo = albedo_raw * mix(1.0, 0.76, wetness);
    let lit_terrain = albedo * (direct_light + sky_fill) + sky_fill * (0.65 * wet_fres);
    let t_path = aerial_transmittance(dist_m, rd, u_atmo.observer_and_time.x, world_enu);
    let overcast = smoothstep(0.55, 0.94, cloud_cover);
    let in_cloud = in_cloud_factor(u_atmo.observer_and_time.x);
    let mist_fwd = pow(max(dot(rd, sun_dir), 0.0), 4.0)
        * smoothstep(0.0001, 0.0012, u_atmo.weather_params.z)
        * (1.0 - overcast) * (1.0 - in_cloud);
    let in_scatter_sky = render_sky_pixel(rd, raw_linear, sun_dir, h_km, rg_km)
        + sun_tr * (0.28 * mist_fwd * sun_vis);
    let far_horizon = max(smoothstep(55000.0, 145000.0, dist_m), 1.0 - smoothstep(1e-6, 4e-6, depth));
    let haze_shadow = mix(mix(0.68, 1.0, cloud_sh), 1.0, max(far_horizon, max(overcast * 0.75, in_cloud)));
    let near_hdr = lit_terrain * t_path + in_scatter_sky * (vec3<f32>(1.0) - t_path) * haze_shadow;
    let final_hdr = mix(near_hdr, in_scatter_sky, far_horizon);
    return vec4<f32>(max(final_hdr, vec3<f32>(0.0)), 1.0);
}
