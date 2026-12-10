// Multi-layer volumetric clouds (3D Perlin-Worley + Worley erosion, 4-octave multi-scattering,
// dual-lobe Henyey-Greenstein silver linings, storm lightning, high-altitude cirrus) at half res.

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
@group(0) @binding(1) var terrain_depth_tex: texture_2d<f32>;
@group(0) @binding(2) var scene_depth_tex: texture_2d<f32>;
@group(0) @binding(3) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(4) var skyview_lut: texture_2d<f32>;
@group(0) @binding(5) var weather_2d: texture_2d<f32>;
@group(0) @binding(6) var base_3d: texture_3d<f32>;
@group(0) @binding(7) var detail_3d: texture_3d<f32>;
@group(0) @binding(8) var clamp_sampler: sampler;
@group(0) @binding(9) var repeat_sampler: sampler;
@group(0) @binding(10) var skyview_sampler: sampler;
@group(0) @binding(11) var depth_sampler: sampler;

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

fn world_from_uv_depth(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let h = u_atmo.inv_clip_from_anchor_enu * vec4<f32>(ndc, depth, 1.0);
    return h.xyz / max(abs(h.w), 1e-6) * sign(h.w);
}

fn ray_sphere(ro: vec3<f32>, rd: vec3<f32>, r: f32) -> vec2<f32> {
    let b = dot(ro, rd);
    let c = dot(ro, ro) - r * r;
    let d = b * b - c;
    if (d < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    let s = sqrt(d);
    return vec2<f32>(-b - s, -b + s);
}

fn ray_shell(r_cur: f32, rd_z: f32, r_planet: f32, alt_m: f32) -> vec2<f32> {
    let b = r_cur * rd_z;
    let h_cur = r_cur - r_planet;
    let c = (h_cur - alt_m) * (2.0 * r_planet + h_cur + alt_m);
    let d = b * b - c;
    if (d < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    let s = sqrt(d);
    return vec2<f32>(-b - s, -b + s);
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
        v = 0.5 - 0.5 * sqrt(clamp((el - horizon_el) / span, 0.0, 1.0));
    } else {
        let span = max(0.5 * PI + horizon_el, 1e-4);
        v = 0.5 + 0.5 * sqrt(clamp((horizon_el - el) / span, 0.0, 1.0));
    }
    let sh = vec2<f32>(sun_dir.x, sun_dir.y);
    let sl = length(sh);
    var az = atan2(rd.y, rd.x);
    if (sl > 1e-5) {
        let sx = sh / sl;
        let sy = vec2<f32>(-sx.y, sx.x);
        az = atan2(dot(rd.xy, sy), dot(rd.xy, sx));
    }
    return textureSampleLevel(skyview_lut, skyview_sampler, vec2<f32>(az / (2.0 * PI) + 0.5, v), 0.0).rgb;
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * cos_theta, 1e-3), 1.5));
}

fn dual_hg(cos_theta: f32, g_fwd: f32, g_back: f32) -> f32 {
    return mix(hg_phase(cos_theta, g_back), hg_phase(cos_theta, g_fwd), 0.72);
}

fn height_profile(h_frac: f32, top_var: f32, cloud_type: f32) -> f32 {
    if (cloud_type < 0.5) {
        return smoothstep(0.0, 0.16, h_frac) * smoothstep(1.0, 0.68, h_frac);
    } else if (cloud_type < 1.5) {
        let top_cap = 0.52 + 0.48 * top_var;
        return smoothstep(0.0, 0.12, h_frac) * smoothstep(top_cap, top_cap * 0.55, h_frac);
    }
    let body = smoothstep(0.0, 0.09, h_frac) * smoothstep(0.98, 0.60, h_frac);
    let anvil = smoothstep(0.68, 0.85, h_frac) * smoothstep(1.0, 0.88, h_frac) * 0.55;
    return clamp(body + anvil, 0.0, 1.0);
}

fn sample_density(
    p_enu: vec3<f32>,
    r_planet: f32,
    h_obs: f32,
    base_m: f32,
    top_m: f32,
    wind_shift: vec2<f32>,
    erode_detail: bool,
) -> vec2<f32> {
    let pc = vec3<f32>(p_enu.x, p_enu.y, p_enu.z + r_planet + h_obs);
    let alt_m = length(pc) - r_planet;
    let h_frac = (alt_m - base_m) / max(top_m - base_m, 100.0);
    if (h_frac <= 0.0 || h_frac >= 1.0) {
        return vec2<f32>(0.0, 0.0);
    }
    let world_xy = u_atmo.cam_vel_and_quality.xy + p_enu.xy + wind_shift;
    let w = textureSampleLevel(weather_2d, repeat_sampler, world_xy / cloud_domain_m(), 0.0);
    let cover = u_atmo.cloud_params.x;
    let hp = height_profile(h_frac, w.g, u_atmo.cloud_params.w);
    if (hp <= 0.001) {
        return vec2<f32>(0.0, h_frac);
    }

    let uvw = vec3<f32>(world_xy / 5200.0, h_frac * 0.92);
    let base_s = textureSampleLevel(base_3d, repeat_sampler, uvw, 0.0);
    let fbm = dot(base_s.gba, vec3<f32>(0.625, 0.25, 0.125));
    let base_shape = clamp((base_s.r - (1.0 - fbm) * 0.30) / 0.70, 0.0, 1.0);

    let lo = clamp(1.0 - cover * 1.15 - 0.12, 0.0, 0.85);
    let hi = clamp(lo + 0.34, lo + 0.12, 1.0);
    let weather_cov_raw = smoothstep(lo, hi, w.r);
    let overcast_deck = smoothstep(0.76, 0.95, cover);
    // Keep scud wisps near cloud base (h_frac < 0.18) while sealing interior deck solid for IMC.
    let interior_seal = overcast_deck * smoothstep(0.10, 0.28, h_frac) * smoothstep(0.96, 0.78, h_frac);
    let weather_cov = max(
        mix(weather_cov_raw, 0.48 + 0.52 * weather_cov_raw, overcast_deck),
        interior_seal * 0.88,
    );
    let shape_with_cov = clamp((base_shape * hp - (1.0 - weather_cov) * 0.78) / max(0.22 + weather_cov * 0.78, 0.22), 0.0, 1.0);
    if (shape_with_cov <= 0.002) {
        return vec2<f32>(0.0, h_frac);
    }

    var d = shape_with_cov;
    if (erode_detail) {
        let curl = vec2<f32>(w.a - 0.5, w.g - 0.5) * (220.0 * h_frac);
        let duvw = vec3<f32>((world_xy + curl) / 1150.0, h_frac * 2.4);
        let det = textureSampleLevel(detail_3d, repeat_sampler, duvw, 0.0);
        let det_fbm = dot(det.rgb, vec3<f32>(0.625, 0.25, 0.125));
        let erode_amt = mix(0.28, 0.08, h_frac) * (1.0 - d * 0.45);
        d = clamp((d - (1.0 - det_fbm) * erode_amt) / (1.0 - erode_amt * 0.55), 0.0, 1.0);
    }
    let nexrad_core = 1.0 + 0.55 * w.b * smoothstep(0.20, 0.90, u_atmo.weather_params.w);
    let density_scale = mix(0.038, 0.078, smoothstep(0.55, 0.95, cover)) * nexrad_core;
    return vec2<f32>(d * density_scale, h_frac);
}

fn light_cone_march(
    p_enu: vec3<f32>,
    sun_dir: vec3<f32>,
    r_planet: f32,
    h_obs: f32,
    base_m: f32,
    top_m: f32,
    wind_shift: vec2<f32>,
) -> f32 {
    let offsets = array<f32, 6>(45.0, 115.0, 230.0, 410.0, 720.0, 1200.0);
    let weights = array<f32, 6>(55.0, 85.0, 140.0, 220.0, 340.0, 520.0);
    var od = 0.0;
    for (var i = 0u; i < 6u; i++) {
        let sp = p_enu + sun_dir * offsets[i];
        let s = sample_density(sp, r_planet, h_obs, base_m, top_m, wind_shift, i < 2u);
        od += s.x * weights[i];
    }
    return od;
}

fn storm_lightning(p_enu: vec3<f32>, density: f32, h_frac: f32) -> vec3<f32> {
    let intensity = u_atmo.wind_and_post.z;
    if (intensity <= 0.01 || density <= 0.005) {
        return vec3<f32>(0.0);
    }
    let t = u_atmo.observer_and_time.z;
    let bucket = floor(t * 2.4);
    let phase = fract(t * 2.4);
    let pulse_rand = fract(sin(bucket * 127.1 + 31.7) * 43758.5453);
    if (pulse_rand < 0.62) {
        return vec3<f32>(0.0);
    }
    let flash = exp(-phase * 7.5) * (0.4 + 0.6 * sin(phase * 28.0) * sin(phase * 28.0));
    let world_xy = u_atmo.cam_vel_and_quality.xy + p_enu.xy;
    let w_cell = textureSampleLevel(weather_2d, repeat_sampler, world_xy / cloud_domain_m(), 0.0).b;
    let core_boost = smoothstep(0.25, 0.75, w_cell);
    let cell = floor(world_xy / 9000.0);
    let cell_pick = fract(sin(dot(cell, vec2<f32>(12.9898, 78.233)) + bucket * 19.3) * 43758.5453);
    let local_glow = smoothstep(0.55, 0.98, cell_pick + core_boost * 0.28) * smoothstep(0.0, 0.04, density) * (1.0 - h_frac * 0.5);
    return vec3<f32>(0.62, 0.76, 1.0) * (flash * intensity * local_glow * 7.5);
}

fn cirrus_contribution(
    rd: vec3<f32>,
    sun_dir: vec3<f32>,
    r_planet: f32,
    h_obs: f32,
    scene_dist_m: f32,
    wind_shift: vec2<f32>,
    sun_tr: vec3<f32>,
    sky_amb: vec3<f32>,
) -> vec4<f32> {
    let cirrus = u_atmo.weather_params.x;
    if (cirrus <= 0.01) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let ro = vec3<f32>(0.0, 0.0, r_planet + h_obs);
    let r_cirrus = r_planet + 10200.0;
    let hit = ray_sphere(ro, rd, r_cirrus);
    var t = -1.0;
    if (length(ro) < r_cirrus) {
        t = hit.y;
    } else if (hit.x > 0.0) {
        t = hit.x;
    }
    if (t <= 0.0 || t >= scene_dist_m || t > 180000.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let p_enu = rd * t;
    let world_xy = u_atmo.cam_vel_and_quality.xy + p_enu.xy + wind_shift * 1.45;
    let w_field = textureSampleLevel(base_3d, repeat_sampler, vec3<f32>(world_xy / 28000.0, 0.35), 0.0);
    let cirrus_pat = dot(w_field.rgb, vec3<f32>(0.5, 0.35, 0.15));
    let wisp = smoothstep(1.0 - cirrus * 0.72, 1.0 - cirrus * 0.25 + 0.18, cirrus_pat);
    let dist_fade = 1.0 - smoothstep(95000.0, 175000.0, t);
    let cirrus_occlude = (1.0 - smoothstep(0.65, 0.90, u_atmo.cloud_params.x)) * (1.0 - in_cloud_factor(h_obs));
    let alpha = clamp(wisp * 0.42 * dist_fade * cirrus_occlude, 0.0, 0.55);
    if (alpha <= 0.002) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let cos_theta = dot(rd, sun_dir);
    let phase = dual_hg(cos_theta, 0.82, -0.18);
    let sun_vis = u_atmo.sun_dir_and_vis.w * smoothstep(-0.08, 0.04, sun_dir.z);
    let col = sun_tr * sun_vis * (1.8 * phase + 0.35) + sky_amb * 0.45;
    return vec4<f32>(col * alpha, 1.0 - alpha);
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    if (u_atmo.viewport_and_flags.w < 0.5) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let cover = u_atmo.cloud_params.x;
    let cirrus = u_atmo.weather_params.x;
    if (cover <= 0.01 && cirrus <= 0.01) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let d_terrain = textureSampleLevel(terrain_depth_tex, depth_sampler, in.uv, 0.0).r;
    let d_scene = textureSampleLevel(scene_depth_tex, depth_sampler, in.uv, 0.0).r;
    let depth = max(d_terrain, d_scene);
    var scene_dist_m = 250000.0;
    var rd = vec3<f32>(0.0, 0.0, 1.0);
    if (depth > 1e-7) {
        let p = world_from_uv_depth(in.uv, depth);
        scene_dist_m = length(p);
        rd = p / max(scene_dist_m, 1e-4);
    } else {
        rd = normalize(world_from_uv_depth(in.uv, 0.0));
    }

    let r_planet = max(u_atmo.observer_and_time.y, 100000.0);
    let h_obs = u_atmo.observer_and_time.x;
    let sun_dir = normalize(u_atmo.sun_dir_and_vis.xyz);
    let rg_km = r_planet * 0.001;
    let h_km = max(h_obs * 0.001, 0.001);
    let w_rad = u_atmo.wind_and_post.y;
    let wind_shift = -vec2<f32>(-sin(w_rad), -cos(w_rad)) * (u_atmo.wind_and_post.x * u_atmo.observer_and_time.z);

    let r_cloud_mid_km = rg_km + 0.5 * (u_atmo.cloud_params.y + u_atmo.cloud_params.z) * 0.001;
    let sun_tr = sample_transmittance(r_cloud_mid_km, max(sun_dir.z, -0.04), rg_km);
    let sky_top = sample_skyview(vec3<f32>(0.0, 0.0, 1.0), sun_dir, h_km, rg_km);
    let sky_hor = sample_skyview(rd, sun_dir, h_km, rg_km);
    let cirrus_res = cirrus_contribution(rd, sun_dir, r_planet, h_obs, scene_dist_m, wind_shift, sun_tr, sky_top);

    var scatter_rgb = cirrus_res.rgb;
    var tr = cirrus_res.a;

    if (cover > 0.01) {
        let base_m = u_atmo.cloud_params.y;
        let top_m = u_atmo.cloud_params.z;
        let r_cur = r_planet + h_obs;
        let r_in = r_planet + base_m;
        let r_out = r_planet + top_m;
        let hit_in = ray_shell(r_cur, rd.z, r_planet, base_m);
        let hit_out = ray_shell(r_cur, rd.z, r_planet, top_m);
        let hit_g = ray_shell(r_cur, rd.z, r_planet, 0.0);

        var t_start = 0.0;
        var t_end = 0.0;
        if (r_cur < r_in) {
            if (hit_g.x <= 0.0 || hit_in.y < hit_g.x) {
                t_start = max(hit_in.y, 0.0);
                t_end = hit_out.y;
            }
        } else if (r_cur <= r_out) {
            t_start = 0.0;
            t_end = select(hit_out.y, min(hit_out.y, hit_in.x), hit_in.x > 0.0);
        } else if (hit_out.x > 0.0) {
            t_start = hit_out.x;
            t_end = select(hit_out.y, hit_in.x, hit_in.x > 0.0);
        }

        let overcast = smoothstep(0.50, 0.92, cover);
        let in_cloud = in_cloud_factor(h_obs);
        if (r_cur >= r_in - 30.0 && r_cur <= r_out + 20.0 && cover > 0.60) {
            t_start = max(t_start, 1.5);
            t_end = min(t_end, t_start + mix(14000.0, 2800.0, in_cloud));
        } else {
            t_end = min(t_end, min(scene_dist_m, t_start + mix(28000.0, 62000.0, overcast)));
        }
        t_end = min(t_end, min(scene_dist_m, 110000.0));
        if (t_end > t_start + 10.0) {
            let max_steps = select(48u, 72u, u_atmo.cam_vel_and_quality.w > 0.5);
            let span = t_end - t_start;
            let px = floor(in.uv * u_atmo.viewport_and_flags.xy * 0.5);
            let seed_p = px + vec2<f32>(fract(u_atmo.observer_and_time.z * 7.13) * 37.0, 11.7);
            let jitter = fract(sin(dot(seed_p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
            let cos_theta = dot(rd, sun_dir);
            let sun_vis = u_atmo.sun_dir_and_vis.w * smoothstep(-0.05, 0.04, sun_dir.z);
            let ground_bounce = vec3<f32>(0.18, 0.17, 0.15) * max(sun_dir.z, 0.0) * sun_tr * (1.0 - overcast * 0.72);
            let daylight = clamp(u_atmo.observer_and_time.w, 0.08, 1.0);
            let storm_precip = smoothstep(0.25, 0.95, u_atmo.weather_params.w);
            let storm_base = mix(vec3<f32>(0.075, 0.086, 0.105), vec3<f32>(0.024, 0.030, 0.042), storm_precip) * daylight;
            let storm_top = mix(vec3<f32>(0.24, 0.26, 0.30), vec3<f32>(0.11, 0.13, 0.16), storm_precip) * daylight;
            let storm_horizon = mix(vec3<f32>(0.115, 0.130, 0.152), vec3<f32>(0.042, 0.052, 0.068), storm_precip) * daylight;
            let h_in_frac = clamp((h_obs - base_m) / max(top_m - base_m, 100.0), 0.0, 1.0);
            let imc_col = mix(vec3<f32>(0.23, 0.25, 0.28), vec3<f32>(0.095, 0.110, 0.135), storm_precip)
                * daylight * mix(0.84, 1.15, h_in_frac);

            var cloud_rgb = vec3<f32>(0.0);
            var cloud_tr = 1.0;
            var first_hit_m = t_start;
            var hit_recorded = false;

            for (var i = 0u; i < max_steps; i++) {
                if (cloud_tr < 0.015) {
                    break;
                }
                let u0 = (f32(i) + jitter) / f32(max_steps);
                let u1 = (f32(i) + 1.0 + jitter) / f32(max_steps);
                let w0 = mix(u0, u0 * u0, 0.35);
                let w1 = mix(u1, u1 * u1, 0.35);
                let t = t_start + span * 0.5 * (w0 + w1);
                let step_m = max(span * (w1 - w0), 10.0);
                let p = rd * t;
                let ds = sample_density(p, r_planet, h_obs, base_m, top_m, wind_shift, true);
                let density = ds.x;
                if (density > 0.0004) {
                    if (!hit_recorded) {
                        first_hit_m = t;
                        hit_recorded = true;
                    }
                    let h_frac = ds.y;
                    let light_od = light_cone_march(p, sun_dir, r_planet, h_obs, base_m, top_m, wind_shift);
                    var ms = 0.0;
                    var atten = 1.0;
                    var contrib = 1.0;
                    var ecc = 1.0;
                    for (var oct = 0u; oct < 4u; oct++) {
                        ms += contrib * exp(-light_od * atten) * dual_hg(cos_theta, 0.76 * ecc, -0.26 * ecc);
                        atten *= 0.48;
                        contrib *= 0.50;
                        ecc *= 0.55;
                    }
                    let powder = 1.0 - 0.52 * exp(-density * step_m * 0.065);
                    let direct_sun = sun_tr * (sun_vis * mix(3.4, 0.18, overcast) * ms * powder);
                    let amb_day = mix(sky_hor * 0.42 + ground_bounce, sky_top * 0.85, h_frac) * (0.34 + 0.66 * h_frac);
                    let w_col = textureSampleLevel(
                        weather_2d,
                        repeat_sampler,
                        (u_atmo.cam_vel_and_quality.xy + p.xy) / cloud_domain_m(),
                        0.0,
                    ).b;
                    let core_dark = mix(1.0, 0.58, w_col * storm_precip);
                    let amb_storm = mix(storm_base * core_dark, storm_top, smoothstep(0.08, 0.85, h_frac));
                    let amb = mix(amb_day, mix(amb_storm, imc_col, in_cloud * 0.65), overcast);
                    let lightning = storm_lightning(p, density, h_frac);
                    let step_tr = exp(-density * step_m);
                    let lum = direct_sun + amb + lightning;
                    let dist_haze = smoothstep(32000.0, 102000.0, t);
                    let haze_col = mix(sky_hor, storm_horizon, overcast);
                    let lum_hazed = mix(lum, haze_col, dist_haze * 0.55);
                    cloud_rgb += cloud_tr * lum_hazed * (1.0 - step_tr);
                    cloud_tr *= step_tr;
                }
            }
            let far_fade = smoothstep(85000.0, 108000.0, t_start) * (1.0 - in_cloud);
            cloud_rgb *= (1.0 - far_fade);
            cloud_tr = mix(cloud_tr, 1.0, far_fade);
            let horizon_ext_km = max(u_atmo.weather_params.z * 1000.0, 0.0)
                + clamp(u_atmo.weather_params.w, 0.0, 1.0) * 0.38;
            let storm_veil = (1.0 - exp(-horizon_ext_km * (first_hit_m * 0.001) * 0.90))
                * overcast * (1.0 - in_cloud);
            cloud_rgb = mix(cloud_rgb, storm_horizon * (1.0 - cloud_tr), storm_veil);
            if (in_cloud > 0.05) {
                let target_opa = in_cloud * 0.96;
                let blend_w = clamp(in_cloud * 0.36, 0.0, 0.36);
                cloud_rgb = mix(cloud_rgb, imc_col * (1.0 - cloud_tr), blend_w);
                cloud_tr = min(cloud_tr, 1.0 - target_opa);
            }
            // Composite cumulus deck over background cirrus: cloud + tr_cloud * cirrus.
            scatter_rgb = cloud_rgb + cloud_tr * cirrus_res.rgb;
            tr = cloud_tr * cirrus_res.a;
        }
    }
    return vec4<f32>(max(scatter_rgb, vec3<f32>(0.0)), clamp(tr, 0.0, 1.0));
}
