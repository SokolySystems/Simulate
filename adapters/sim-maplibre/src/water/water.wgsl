// OSM vector water depth/stencil cutout + next-gen 3-cascade JONSWAP wave spectrum,
// shoreline Beer-Lambert optical absorption, animated surf foam, backlit crest SSS,
// 24-step SSR + live Hillaire SkyViewLUT/cloud reflection, and unified aerial haze.

fn encode_output(linear_rgb: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (TARGET_ENCODES) {
        return clamped;
    }
    let low = clamped * 12.92;
    let high = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, clamped <= vec3<f32>(0.0031308));
}

fn gentle_shoulder(x: vec3<f32>) -> vec3<f32> {
    return x / (vec3<f32>(1.0) + max(x - vec3<f32>(0.85), vec3<f32>(0.0)) * 0.45);
}

struct WaterDraw {
    clip_from_tile: mat4x4<f32>,
    enu_from_tile: mat4x4<f32>,
    sun: vec4<f32>,
    moon: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    sun_color: vec4<f32>, // w = is_inland_lake (> 0.5)
    weather: vec4<f32>,
    water_opt: vec4<f32>,
};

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

@group(0) @binding(0) var<uniform> draw: WaterDraw;

@group(1) @binding(0) var<uniform> u_atmo: AtmosphereUniform;
@group(1) @binding(1) var wave_c0: texture_2d<f32>;
@group(1) @binding(2) var wave_c1: texture_2d<f32>;
@group(1) @binding(3) var wave_c2: texture_2d<f32>;
@group(1) @binding(4) var scene_pre_water: texture_2d<f32>;
@group(1) @binding(5) var terrain_depth_tex: texture_2d<f32>;
@group(1) @binding(6) var skyview_lut: texture_2d<f32>;
@group(1) @binding(7) var weather_2d: texture_2d<f32>;
@group(1) @binding(8) var repeat_sampler: sampler;
@group(1) @binding(9) var clamp_sampler: sampler;
@group(1) @binding(10) var depth_sampler: sampler;

struct WaterVertexIn {
    @location(0) position: vec3<f32>,
    @location(1) shore_dist_m: f32,
};

struct WaterVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_enu: vec3<f32>,
    @location(1) shore_dist_m: f32,
};

@vertex
fn vs_cutout(in: WaterVertexIn) -> @builtin(position) vec4<f32> {
    return draw.clip_from_tile * vec4<f32>(in.position, 1.0);
}

@vertex
fn vs_water(in: WaterVertexIn) -> WaterVertexOut {
    var out: WaterVertexOut;
    out.clip = draw.clip_from_tile * vec4<f32>(in.position, 1.0);
    out.world_enu = (draw.enu_from_tile * vec4<f32>(in.position, 1.0)).xyz;
    out.shore_dist_m = in.shore_dist_m;
    return out;
}

const PI: f32 = 3.14159265359;
const ATMO_HEIGHT_KM: f32 = 100.0;
const RAYLEIGH_SCATTER_KM: vec3<f32> = vec3<f32>(5.802e-3, 13.558e-3, 33.1e-3);
const OZONE_ABSORB_KM: vec3<f32> = vec3<f32>(0.650e-3, 1.881e-3, 0.085e-3);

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

fn moody_or_imc_sky(rd: vec3<f32>, clear_sky: vec3<f32>) -> vec3<f32> {
    let cover = u_atmo.cloud_params.x;
    let overcast = smoothstep(0.55, 0.94, cover);
    let storm_precip = smoothstep(0.25, 0.95, u_atmo.weather_params.w);
    let daylight = clamp(u_atmo.observer_and_time.w, 0.08, 1.0);
    let horizon_grad = mix(0.76, 1.10, smoothstep(0.0, 0.28, max(rd.z, 0.0)));
    let overcast_sky = vec3<f32>(0.115, 0.130, 0.152) * daylight * horizon_grad;
    let storm_sky = vec3<f32>(0.042, 0.052, 0.068) * daylight * horizon_grad;
    let graded = mix(clear_sky, mix(overcast_sky, storm_sky, storm_precip), overcast);
    let in_cloud = in_cloud_factor(u_atmo.observer_and_time.x);
    let h_in_frac = clamp(
        (u_atmo.observer_and_time.x - u_atmo.cloud_params.y) / max(u_atmo.cloud_params.z - u_atmo.cloud_params.y, 100.0),
        0.0,
        1.0,
    );
    let vert_grad = mix(0.84, 1.15, h_in_frac) * mix(0.92, 1.08, smoothstep(-0.3, 0.6, rd.z));
    let cloud_imc = mix(vec3<f32>(0.23, 0.25, 0.28), vec3<f32>(0.095, 0.110, 0.135), storm_precip) * daylight * vert_grad;
    return mix(graded, cloud_imc, in_cloud);
}

fn hash2(cell: vec2<i32>) -> f32 {
    let n = (cell.x * 374761393 + cell.y * 668265263) ^ 0x5bf03635;
    let m = (n ^ (n >> 13)) * 1274126177;
    return f32((m ^ (m >> 16)) & 0xffff) / 65535.0;
}

fn periodic_noise(wp: vec2<f32>, cell_m: f32, period_cells: i32) -> f32 {
    let scaled = wp / cell_m;
    let base = vec2<i32>(floor(scaled));
    let f = fract(scaled);
    let u = f * f * (3.0 - 2.0 * f);
    let c00 = vec2<i32>(((base.x % period_cells) + period_cells) % period_cells, ((base.y % period_cells) + period_cells) % period_cells);
    let c10 = vec2<i32>((c00.x + 1) % period_cells, c00.y);
    let c01 = vec2<i32>(c00.x, (c00.y + 1) % period_cells);
    let c11 = vec2<i32>((c00.x + 1) % period_cells, (c00.y + 1) % period_cells);
    return mix(mix(hash2(c00), hash2(c10), u.x), mix(hash2(c01), hash2(c11), u.x), u.y);
}

fn ggx_spec(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, alpha: f32) -> f32 {
    let ndotl = max(dot(n, l), 0.0);
    if (ndotl <= 0.0) {
        return 0.0;
    }
    let h = normalize(l + v);
    let ndoth = max(dot(n, h), 0.0);
    let a2 = alpha * alpha;
    let d_denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    let d = a2 / max(PI * d_denom * d_denom, 1e-4);
    let ndotv = max(dot(n, v), 0.04);
    let k = alpha + 1.0;
    let g_k = (k * k) * 0.125;
    let g = (ndotv / (ndotv * (1.0 - g_k) + g_k)) * (ndotl / (ndotl * (1.0 - g_k) + g_k));
    return (d * g) / max(4.0 * ndotv * ndotl, 0.04) * ndotl;
}

fn sample_skyview_dir(rd: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let rg_km = max(u_atmo.observer_and_time.y * 0.001, 100.0);
    let h_km = max(u_atmo.observer_and_time.x * 0.001, 0.001);
    let r = rg_km + clamp(h_km, 0.001, ATMO_HEIGHT_KM - 0.1);
    let horizon_sin = -sqrt(max(r * r - rg_km * rg_km, 0.0)) / r;
    let horizon_el = asin(clamp(horizon_sin, -1.0, 0.0));
    let el = asin(clamp(rd.z, -1.0, 1.0));
    var v = 0.5;
    if (el >= horizon_el) {
        let span = max(0.5 * PI - horizon_el, 1e-4);
        v = 0.5 - 0.5 * sqrt(clamp((el - horizon_el) / span, 0.0, 1.0));
    } else {
        let span = max(0.5 * PI + horizon_el, 1e-4);
        v = 0.5 + 0.5 * sqrt(clamp((horizon_el - el) / span, 0.0, 1.0));
    }
    let sun_horiz = vec2<f32>(sun_dir.x, sun_dir.y);
    let sun_len = length(sun_horiz);
    var az = atan2(rd.y, rd.x);
    if (sun_len > 1e-5) {
        let sx = sun_horiz / sun_len;
        let sy = vec2<f32>(-sx.y, sx.x);
        az = atan2(dot(rd.xy, sy), dot(rd.xy, sx));
    }
    let u = az / (2.0 * PI) + 0.5;
    return textureSampleLevel(skyview_lut, clamp_sampler, vec2<f32>(u, v), 0.0).rgb;
}

fn cloud_shadow_at(world_enu: vec3<f32>, sun_dir: vec3<f32>) -> f32 {
    let cover = max(draw.weather.z, u_atmo.cloud_params.x);
    if (cover <= 0.02 || sun_dir.z <= 0.02) {
        return 1.0;
    }
    let h_obs = u_atmo.observer_and_time.x;
    let cloud_mid = 0.5 * (u_atmo.cloud_params.y + max(u_atmo.cloud_params.z, u_atmo.cloud_params.y + 800.0));
    let world_h = h_obs + world_enu.z;
    if (world_h >= cloud_mid) {
        return 1.0;
    }
    let t_hit = min((cloud_mid - world_h) / max(sun_dir.z, 0.06), 120000.0);
    let hit_xy = world_enu.xy + sun_dir.xy * t_hit;
    let w_rad = draw.weather.y * (PI / 180.0);
    let wind_vel = vec2<f32>(-sin(w_rad), -cos(w_rad)) * draw.weather.x;
    let weather_uv = (u_atmo.cam_vel_and_quality.xy + hit_xy - wind_vel * draw.sky_zenith.w) / cloud_domain_m();
    let w = textureSampleLevel(weather_2d, repeat_sampler, weather_uv, 0.0);
    let density = smoothstep(1.0 - cover - 0.14, 1.0 - cover + 0.24, w.r);
    let sun_fade = smoothstep(0.02, 0.16, sun_dir.z);
    return mix(1.0, 0.28, density * sun_fade * (0.45 + 0.55 * cover));
}

fn ssr_trace(origin_enu: vec3<f32>, refl_dir: vec3<f32>) -> vec4<f32> {
    if (u_atmo.viewport_and_flags.x < 2.0 || u_atmo.viewport_and_flags.w < 0.5) {
        return vec4<f32>(0.0);
    }
    let origin_dist = length(origin_enu);
    if (origin_dist > 55000.0) {
        return vec4<f32>(0.0);
    }
    let max_dist = clamp(origin_dist * 1.4, 350.0, 14000.0);
    let steps = 24u;
    var t_prev = 0.0;
    var t_curr = 0.0;
    var hit_uv = vec2<f32>(0.0);
    var hit = false;

    let min_t = clamp(origin_dist * 0.02, 18.0, 120.0);
    for (var i = 1u; i <= steps; i++) {
        let frac = f32(i) / f32(steps);
        let t = min_t + (frac * frac) * max(max_dist - min_t, 50.0);
        let sample_p = origin_enu + refl_dir * t;
        let clip = u_atmo.curr_clip_from_enu * vec4<f32>(sample_p, 1.0);
        if (clip.w <= 0.2) {
            break;
        }
        let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(uv < vec2<f32>(0.01)) || any(uv > vec2<f32>(0.99))) {
            break;
        }
        let d_scene = textureSampleLevel(terrain_depth_tex, depth_sampler, uv, 0.0).r;
        if (d_scene > ndc.z + 2e-6 && d_scene > 1e-6) {
            let h = u_atmo.inv_clip_from_anchor_enu * vec4<f32>(ndc.xy, d_scene, 1.0);
            let scene_p = h.xyz / max(abs(h.w), 1e-6) * sign(h.w);
            let gap = length(sample_p) - length(scene_p);
            let height_above_water = sample_p.z - origin_enu.z;
            if (height_above_water > 5.0 && gap > 4.0 && gap < max(t * 0.45, 220.0)) {
                t_curr = t;
                hit_uv = uv;
                hit = true;
                break;
            }
        }
        t_prev = t;
    }
    if (!hit) {
        return vec4<f32>(0.0);
    }
    // 4-step binary refinement for razor-sharp shoreline & mountain reflection contacts.
    var lo = t_prev;
    var hi = t_curr;
    for (var b = 0u; b < 4u; b++) {
        let mid = 0.5 * (lo + hi);
        let clip = u_atmo.curr_clip_from_enu * vec4<f32>(origin_enu + refl_dir * mid, 1.0);
        let ndc = clip.xyz / max(clip.w, 0.1);
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        let d_scene = textureSampleLevel(terrain_depth_tex, depth_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
        if (d_scene > ndc.z && d_scene > 1e-6) {
            hi = mid;
            hit_uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
        } else {
            lo = mid;
        }
    }
    let edge = smoothstep(0.0, 0.08, hit_uv.x) * smoothstep(1.0, 0.92, hit_uv.x)
             * smoothstep(0.0, 0.08, hit_uv.y) * smoothstep(1.0, 0.92, hit_uv.y);
    let col = max(textureSampleLevel(scene_pre_water, clamp_sampler, hit_uv, 0.0).rgb, vec3<f32>(0.0));
    let up_fade = smoothstep(-0.02, 0.05, refl_dir.z) * smoothstep(0.45, 0.04, refl_dir.z);
    return vec4<f32>(col, clamp(edge * up_fade * 0.92, 0.0, 1.0));
}

fn aerial_transmittance_water(dist_m: f32, rd: vec3<f32>, h_obs_m: f32, world_enu: vec3<f32>) -> vec3<f32> {
    let dist_km = dist_m * 0.001;
    let h0 = max(h_obs_m * 0.001, 0.0);
    let h1 = max((h_obs_m + rd.z * dist_m) * 0.001, 0.0);
    let h_mid = 0.5 * (h0 + h1);
    let rho_r = exp(-h_mid / 8.0);
    let rho_m = exp(-h_mid / 1.2);
    let rho_o = max(0.0, 1.0 - abs(h_mid - 25.0) / 15.0);
    let turb = mix(0.65, 3.2, clamp(max(u_atmo.weather_params.y, draw.water_opt.x), 0.0, 1.0));
    let mie_ext = (3.996e-3 + 4.40e-3) * turb;
    let ext = RAYLEIGH_SCATTER_KM * rho_r + vec3<f32>(mie_ext * rho_m) + OZONE_ABSORB_KM * rho_o;

    let base_fog_km = max(draw.sky_horizon.w, max(u_atmo.weather_params.z, 0.0)) * 1000.0;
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
        let s0 = textureSampleLevel(weather_2d, repeat_sampler, (origin + clamped_xy * 0.22) / dom, 0.0).b;
        let s1 = textureSampleLevel(weather_2d, repeat_sampler, (origin + clamped_xy * 0.52) / dom, 0.0).b;
        let s2 = textureSampleLevel(weather_2d, repeat_sampler, (origin + clamped_xy * 0.82) / dom, 0.0).b;
        let shaft = (s0 + s1 + s2) / 3.0;
        precip_ext_km += shaft * precip * 0.58 * col_prof;
    }

    let imc_ext_km = in_cloud_factor(h_obs_m) * 18.0;
    return exp(-(ext + vec3<f32>(precip_ext_km + imc_ext_km)) * dist_km);
}

@fragment
fn fs_water(in: WaterVertexOut) -> @location(0) vec4<f32> {
    let dist_m = length(in.world_enu);
    let view_dir = normalize(-in.world_enu);
    let sun_dir = normalize(draw.sun.xyz);
    let daylight = clamp(draw.sun.w, 0.0, 1.0);
    let cloud = clamp(draw.weather.z, 0.0, 1.0);
    let wind_speed = clamp(draw.weather.x, 0.0, 35.0);
    let turbidity = clamp(draw.water_opt.x, 0.0, 1.0);
    let is_inland = draw.sun_color.w > 0.5;
    let shore_m = clamp(in.shore_dist_m, 0.0, 500.0);

    let w_rad = draw.weather.y * (PI / 180.0);
    let downwind = normalize(vec2<f32>(-sin(w_rad), -cos(w_rad)));
    let crosswind = vec2<f32>(-downwind.y, downwind.x);
    let time_s = draw.sky_zenith.w;

    let footprint = max(length(fwidth(in.world_enu.xy)), 0.15);
    let swell_fade = (1.0 / (1.0 + dist_m * 0.00055)) / (1.0 + pow(footprint / 65.0, 1.5));
    let mid_fade = (1.0 / (1.0 + dist_m * 0.0022)) / (1.0 + pow(footprint / 12.0, 1.5));
    let cap_fade = (1.0 / (1.0 + dist_m * 0.0085)) / (1.0 + pow(footprint / 2.2, 1.5));

    let wp = draw.water_opt.yz + in.world_enu.xy * draw.water_opt.w;
    let gust_macro = periodic_noise(wp, 512.0, 32);
    let gust_mid = periodic_noise(wp + vec2<f32>(256.0, 512.0), 128.0, 128);
    let langmuir = 0.85 + 0.30 * sin(dot(wp, crosswind) * 0.11 + sin(dot(wp, downwind) * 0.025) * 1.8);
    let gust = clamp((0.62 + 0.52 * gust_macro + 0.24 * gust_mid) * langmuir, 0.45, 1.42);

    // Sample all 3 GPU-baked seamless JONSWAP wave cascades (240m swell, 48m chop, 9m capillary).
    let s0 = textureSampleLevel(wave_c0, repeat_sampler, wp / 240.0, 0.0);
    let s1 = textureSampleLevel(wave_c1, repeat_sampler, (wp + vec2<f32>(17.3, -29.1)) / 48.0, 0.0);
    let s2 = textureSampleLevel(wave_c2, repeat_sampler, (wp - vec2<f32>(5.4, 11.7)) / 9.0, 0.0);

    let shore_damp = select(mix(0.35, 1.0, smoothstep(0.0, 28.0, shore_m)), 0.16, is_inland);
    let swell_scale = select(1.0, 0.18, is_inland) * shore_damp * swell_fade * gust;
    let chop_scale = select(1.0, 0.38, is_inland) * mid_fade * gust;
    var slope = s0.xy * swell_scale + s1.xy * chop_scale + s2.xy * (cap_fade * gust * select(1.0, 0.55, is_inland));
    let slope_len = length(slope);
    if (slope_len > 0.55) {
        slope = slope * (0.55 / slope_len);
    }
    let wave_h = s0.z * swell_scale + s1.z * chop_scale;
    let fold = s0.w * swell_fade + s1.w * mid_fade;

    let wave_n = normalize(vec3<f32>(-slope.x, -slope.y, 1.0));
    let n_dot_v = max(dot(wave_n, view_dir), 0.04);
    let fresnel = clamp(0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0), 0.0, 0.96);

    // Sky/cloud reflection + 24-step terrain/3D-tiles Screen-Space Reflection.
    let raw_refl = reflect(-view_dir, wave_n);
    let refl = normalize(vec3<f32>(raw_refl.xy, max(raw_refl.z, 0.025)));
    var env_refl = mix(draw.sky_horizon.rgb, draw.sky_zenith.rgb, pow(clamp(refl.z, 0.0, 1.0), 0.58));
    let has_atmo = u_atmo.viewport_and_flags.x > 1.0 && u_atmo.viewport_and_flags.w > 0.5;
    if (has_atmo) {
        env_refl = moody_or_imc_sky(refl, sample_skyview_dir(refl, sun_dir));
        if (cloud > 0.02 && refl.z > 0.02) {
            let t_c = min(max(u_atmo.cloud_params.y - u_atmo.observer_and_time.x, 400.0) / max(refl.z, 0.04), 85000.0);
            let c_uv = (u_atmo.cam_vel_and_quality.xy + in.world_enu.xy + refl.xy * t_c) / cloud_domain_m();
            let cw = textureSampleLevel(weather_2d, repeat_sampler, c_uv, 0.0);
            let c_cov = smoothstep(1.0 - cloud - 0.12, 1.0 - cloud + 0.25, cw.r);
            let clear_c = mix(draw.sky_horizon.rgb * 0.55, draw.sun_color.rgb * 0.95 + vec3<f32>(0.22), 0.35 + 0.65 * max(sun_dir.z, 0.0));
            let c_col = moody_or_imc_sky(refl, clear_c);
            env_refl = mix(env_refl, c_col, c_cov * smoothstep(0.02, 0.18, refl.z) * 0.78);
        }
    }
    let ssr = ssr_trace(in.world_enu, refl);
    let base_rough_preview = mix(0.055, 0.24, cloud * 0.55 + clamp(wind_speed / 24.0, 0.0, 0.45));
    let ssr_rough_fade = smoothstep(0.30, 0.05, base_rough_preview);
    let refl_final = mix(env_refl, ssr.rgb, ssr.a * 0.78 * ssr_rough_fade);

    // Beer-Lambert shallow optical depth + shoreline emerald-turquoise transition.
    let shallow_t = 1.0 - smoothstep(0.0, 65.0, shore_m);
    let depth_m_approx = mix(18.0, 0.85, shallow_t);
    let sigma = mix(vec3<f32>(0.42, 0.14, 0.08), vec3<f32>(0.34, 0.09, 0.11), turbidity);
    let beer = exp(-sigma * depth_m_approx);
    let seabed_rgb = vec3<f32>(0.18, 0.24, 0.20) * (0.4 + 0.6 * max(sun_dir.z, 0.0));
    let deep_ocean = mix(vec3<f32>(0.008, 0.028, 0.065), vec3<f32>(0.018, 0.072, 0.084), turbidity);
    let alpine_lake = vec3<f32>(0.014, 0.062, 0.078);
    let body_col = select(deep_ocean, alpine_lake, is_inland);
    let scatter_base = mix(body_col, seabed_rgb, beer * 0.72 * shallow_t) + vec3<f32>(0.012, 0.088, 0.092) * shallow_t * 0.55;

    let cloud_sh = select(1.0 - 0.72 * cloud, cloud_shadow_at(in.world_enu, sun_dir), has_atmo);
    let diffuse_sky = select(draw.sky_zenith.rgb * 0.60 + draw.sky_horizon.rgb * 0.40, env_refl, has_atmo);
    let direct_ndotl = max(dot(wave_n, sun_dir), 0.0);

    // Backlit emerald wave-crest subsurface scattering (SSS) toward the Sun.
    let sss_view = pow(max(dot(-view_dir, sun_dir), 0.0), 3.0);
    let sss_crest = clamp(wave_h * 1.4 + 0.25, 0.0, 1.0) * (0.35 + 0.65 * sss_view) * (1.0 - cloud * 0.75);
    let sss_col = vec3<f32>(0.02, 0.26, 0.24) * draw.sun_color.rgb * sss_crest * select(0.55, 0.18, is_inland);

    let subsurface = scatter_base * (diffuse_sky * 1.05 + draw.sun_color.rgb * (0.22 + 0.78 * direct_ndotl) * cloud_sh) + sss_col * cloud_sh;
    var color = mix(subsurface, refl_final, fresnel);

    // Distance-broadened GGX solar & lunar sparkle glints.
    let base_rough = mix(0.055, 0.24, cloud * 0.55 + clamp(wind_speed / 24.0, 0.0, 0.45));
    let subpixel_aa = smoothstep(2.0, 28.0, footprint) * 0.16;
    let rough = clamp(base_rough * mix(0.84, 1.20, gust_mid) + (1.0 - cap_fade) * 0.14 + subpixel_aa, 0.05, 0.55);
    let alpha = rough * rough;
    let overcast_glint_fade = 1.0 - smoothstep(0.55, 0.90, cloud);
    let sun_vis_el = smoothstep(-0.04, 0.10, sun_dir.z);
    let sun_glint = ggx_spec(wave_n, view_dir, sun_dir, alpha) * sun_vis_el * overcast_glint_fade * cloud_sh;
    color += draw.sun_color.rgb * sun_glint * 1.65;

    if (draw.moon.w > 0.005) {
        let moon_dir = normalize(draw.moon.xyz);
        let moon_glint = ggx_spec(wave_n, view_dir, moon_dir, clamp(alpha * 1.15, 0.06, 0.48));
        color += vec3<f32>(0.18, 0.24, 0.34) * (draw.moon.w * moon_glint * 1.25);
    }

    // Analytical Jacobian crest-folding whitecaps + animated coastal breaking surf foam.
    let wind_foam = smoothstep(5.5, 15.0, wind_speed) * select(1.0, 0.25, is_inland);
    let crest_foam = smoothstep(0.28, 0.85, fold) * wind_foam * mid_fade * smoothstep(0.35, 0.85, gust_mid);
    let surf_wave = 0.5 + 0.5 * sin(shore_m * 0.48 + time_s * 1.65 + gust_mid * 4.2);
    let surf_foam = (1.0 - smoothstep(0.0, 26.0, shore_m)) * smoothstep(0.35, 0.92, surf_wave + (1.0 - smoothstep(0.0, 6.0, shore_m)) * 0.65)
                  * select(0.85, 0.18, is_inland) * (1.0 - smoothstep(4500.0, 14000.0, dist_m));
    let foam_mask = clamp(crest_foam + surf_foam * 0.78, 0.0, 0.86);
    let foam_light = diffuse_sky * 0.85 + draw.sun_color.rgb * (0.32 + 0.68 * direct_ndotl) * cloud_sh + vec3<f32>(draw.moon.w * 0.06);
    color = mix(color, foam_light * 0.92, foam_mask);

    // Unified Hillaire aerial perspective + haze matching sky_terrain.wgsl, with smooth shoreline feathering.
    let edge_alpha = smoothstep(0.0, 5.5, shore_m);
    var fogged = color;
    if (has_atmo) {
        let rd_w = normalize(in.world_enu);
        let t_path = aerial_transmittance_water(dist_m, rd_w, u_atmo.observer_and_time.x, in.world_enu);
        let sky_haze = moody_or_imc_sky(rd_w, sample_skyview_dir(rd_w, sun_dir));
        let overcast = smoothstep(0.55, 0.94, u_atmo.cloud_params.x);
        let haze_dim = mix(0.68, 1.0, max(cloud_sh, overcast * 0.75));
        fogged = color * t_path + sky_haze * (vec3<f32>(1.0) - t_path) * haze_dim;
        return vec4<f32>(encode_output(gentle_shoulder(max(fogged, vec3<f32>(0.0)))), edge_alpha);
    }
    let ext = max(draw.sky_horizon.w, 1.0 / 36000.0);
    let haze = 1.0 - exp(-dist_m * ext);
    fogged = mix(color, draw.sky_horizon.rgb, clamp(haze * 0.78, 0.0, 0.86));
    return vec4<f32>(encode_output(gentle_shoulder(max(fogged, vec3<f32>(0.0)))), edge_alpha);
}
