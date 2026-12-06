// Volumetric 3D clouds powered by seamless Perlin-Worley + Worley FBM (`cloud_shape_tex`)
// and high-frequency curl-warped erosion (`cloud_detail_tex`), with adaptive empty-space skip,
// 6-step directional sun-shadow raymarching, Wrenninge 3-octave multi-scattering, Beer-Powder
// edge silver-lining, sky/ground bounce ambient, and aerial perspective.

fn sample_cloud_shape_3d(p_enu: vec3<f32>, wind_ofs: vec3<f32>) -> vec4<f32> {
    let q = (p_enu + wind_ofs) * 0.00018;
    return textureSampleLevel(cloud_shape_tex, cloud_noise_sampler, q, 0.0);
}

fn sample_cloud_detail_3d(p_enu: vec3<f32>, wind_ofs: vec3<f32>) -> vec4<f32> {
    let q = (p_enu + wind_ofs) * 0.00115;
    return textureSampleLevel(cloud_detail_tex, cloud_noise_sampler, q, 0.0);
}

fn solve_layer_span(ray_dir: vec3<f32>, base_m: f32, top_m: f32, t_max: f32) -> vec2<f32> {
    let cam_msl = wu.camera_alt_time.x;
    let dz = ray_dir.z;
    if (abs(dz) < 1.0e-4) {
        if (cam_msl >= base_m && cam_msl <= top_m) {
            return vec2<f32>(12.0, min(t_max, 52000.0));
        }
        return vec2<f32>(0.0, 0.0);
    }
    let t0 = (base_m - cam_msl) / dz;
    let t1 = (top_m - cam_msl) / dz;
    var t_enter = max(min(t0, t1), 10.0);
    var t_exit = min(max(t0, t1), t_max);
    if (cam_msl > top_m && dz < 0.0) {
        t_exit = min(t_exit, earth_horizon_dist(ray_dir));
    }
    t_exit = min(t_exit, 52000.0);
    if (t_exit <= t_enter) {
        return vec2<f32>(0.0, 0.0);
    }
    return vec2<f32>(t_enter, t_exit);
}

// Returns vec2(extinction_density, height_frac) at world position `p_enu`.
fn cloud_layer_density(p_enu: vec3<f32>, c0: vec4<f32>, c1: vec4<f32>) -> vec2<f32> {
    let base_m = c0.x;
    let top_m = c0.y;
    let cov = clamp(c0.z, 0.0, 1.0);
    let rho = c0.w;
    let kind = u32(c1.x + 0.5);
    let msl = local_msl_at(p_enu);
    let thick = max(top_m - base_m, 120.0);
    let h = clamp((msl - base_m) / thick, 0.0, 1.0);
    if (h <= 0.001 || h >= 0.999) {
        return vec2<f32>(0.0, h);
    }

    let time_s = wu.camera_alt_time.y;
    let wind_ofs = vec3<f32>(c1.y + time_s * 11.0, c1.z + time_s * 4.5, 0.0);
    let is_cirrus = kind == 3u;
    let is_overcast = kind == 0u || (!is_cirrus && cov > 0.86);

    // Height density gradient: flat crisp cloud base, rounded cauliflower top (cumulus),
    // uniform undulating shelf (stratus/nimbostratus), or thin wispy ice deck (cirrus).
    var h_grad = smoothstep(0.0, 0.14, h) * (1.0 - smoothstep(0.62, 1.0, h));
    if (is_overcast) {
        h_grad = smoothstep(0.0, 0.10, h) * (1.0 - smoothstep(0.78, 1.0, h));
    } else if (is_cirrus) {
        h_grad = smoothstep(0.0, 0.25, h) * (1.0 - smoothstep(0.55, 1.0, h));
    }

    // Wind shear leans cauliflower cumulus slightly downwind with altitude.
    let p_sheared = p_enu + vec3<f32>(h * thick * 0.22, h * thick * 0.08, 0.0);

    // 2D macro coverage map creates distinct scattered cumulus streets & clear blue sky gaps
    let cov_uv = (p_sheared.xy + wind_ofs.xy) * select(0.00022, 0.00014, is_overcast);
    let macro_n = 0.60 * fbm2(cov_uv) + 0.40 * noise2(cov_uv * 2.15 + vec2<f32>(4.7, -2.3));
    let weather_cov = mix(
        smoothstep(clamp(1.0 - cov * 1.18, 0.05, 0.85), clamp(1.18 - cov * 0.72, 0.35, 0.99), macro_n),
        clamp(cov * (0.72 + 0.42 * macro_n), 0.0, 1.0),
        select(0.0, 0.85, is_overcast),
    );
    if (weather_cov <= 0.01) {
        return vec2<f32>(0.0, h);
    }

    // Seamless 3D Perlin-Worley base shape eroded against Worley FBM (Nubis method)
    let shp_coord = p_sheared * select(1.0, 0.55, is_cirrus);
    let shape = sample_cloud_shape_3d(shp_coord, wind_ofs);
    let worley_fbm = shape.g * 0.625 + shape.b * 0.25 + shape.a * 0.125;
    let base_cloud = remap01(shape.r, (1.0 - worley_fbm) * 0.32, 1.0) * h_grad;
    let d_macro = smoothstep(0.08, 0.55, base_cloud * weather_cov);
    if (d_macro <= 0.002) {
        return vec2<f32>(0.0, h);
    }

    // Curl-warped 3D Worley detail erosion carves crisp billow edges & wisps
    let detail = sample_cloud_detail_3d(p_sheared, wind_ofs * 1.15);
    let curl = (detail.a - 0.5) * 0.16;
    let detail_fbm = detail.r * 0.55 + detail.g * 0.30 + detail.b * 0.15;
    let erode_w = select(0.32 * (1.0 - 0.50 * h), 0.14, is_overcast);
    let d_eroded = select(
        remap01(d_macro + curl * (1.0 - h), (1.0 - detail_fbm) * erode_w, 1.0),
        d_macro * mix(0.45, 1.0, detail_fbm) * mix(0.75, 1.15, detail.a),
        is_cirrus,
    );

    let ext_scale = select(select(0.055, 0.032, is_overcast), 0.010, is_cirrus);
    let dens = d_eroded * clamp(rho / 0.00045, 0.35, 3.0) * ext_scale;
    return vec2<f32>(max(dens, 0.0), h);
}

// 6-step exponential directional sun-shadow raymarch + upward sky-occlusion tap.
fn cloud_sun_optical_depth(
    p_enu: vec3<f32>,
    sun_dir: vec3<f32>,
    c0: vec4<f32>,
    c1: vec4<f32>,
) -> vec2<f32> {
    let steps = array<f32, 6>(40.0, 110.0, 240.0, 480.0, 900.0, 1550.0);
    let thick = array<f32, 6>(65.0, 115.0, 220.0, 380.0, 620.0, 960.0);
    var tau = 0.0;
    for (var i = 0; i < 6; i++) {
        let s_pos = p_enu + sun_dir * steps[i];
        tau += cloud_layer_density(s_pos, c0, c1).x * thick[i];
    }
    let sky_tap = cloud_layer_density(p_enu + vec3<f32>(0.0, 0.0, 220.0), c0, c1).x;
    let sky_occ = exp(-sky_tap * 260.0);
    return vec2<f32>(tau, sky_occ);
}

fn eval_cloud_layers(ray_dir: vec3<f32>, t_max: f32, pixel_xy: vec2<f32>) -> vec4<f32> {
    let count = min(u32(wu.camera_alt_time.z + 0.5), 4u);
    if (count == 0u) {
        return vec4<f32>(0.0);
    }
    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let cos_theta = dot(ray_dir, sun_dir);
    let daylight = max(wu.sun_dim_flash.w, 0.04);
    let night = wu.windshield_flags.w;
    let overcast_dim = wu.precip_params.w;
    let flash = wu.wind_cam.w;

    // Physically plausible sky/sun/ground-bounce palette for multi-scattered volumetric clouds
    let sun_elev = clamp(sun_dir.z * 2.4, 0.0, 1.0);
    let warm_low = vec3<f32>(1.05, 0.78, 0.56);
    let crisp_noon = vec3<f32>(1.02, 0.99, 0.95);
    let sun_col = mix(warm_low, crisp_noon, sun_elev) * (1.32 * daylight * (1.0 - 0.36 * overcast_dim));
    let sky_zenith = mix(vec3<f32>(0.34, 0.46, 0.64), vec3<f32>(0.032, 0.042, 0.068), night) * max(daylight, 0.20);
    let ground_bounce = mix(vec3<f32>(0.15, 0.18, 0.23), vec3<f32>(0.014, 0.017, 0.024), night) * max(daylight, 0.16);

    var acc_rgb = vec3<f32>(0.0);
    var acc_trans = 1.0;

    for (var li = 0u; li < count; li++) {
        let c0 = wu.clouds[li * 2u];
        let c1 = wu.clouds[li * 2u + 1u];
        let span = solve_layer_span(ray_dir, c0.x, c0.y, t_max);
        if (span.y <= span.x + 1.0) {
            continue;
        }
        let len_m = span.y - span.x;
        let base_dt = len_m / 48.0;
        let jitter = ign(pixel_xy + vec2<f32>(f32(li) * 19.3, f32(li) * 7.1));

        var layer_rgb = vec3<f32>(0.0);
        var layer_trans = 1.0;
        var t = span.x + base_dt * 0.65 * jitter;
        var coarse_hits = 0u;

        // Adaptive 56-iteration raymarch with near-detail weighting & empty-air acceleration
        for (var s = 0; s < 56; s++) {
            if (t >= span.y || layer_trans < 0.012) {
                break;
            }
            let frac = clamp((t - span.x) / max(len_m, 1.0), 0.0, 1.0);
            let local_dt = base_dt * (0.65 + 0.70 * frac);
            let p_enu = ray_dir * t;
            let ds = cloud_layer_density(p_enu, c0, c1);
            let sigma = ds.x;
            if (sigma <= 0.00004) {
                coarse_hits = 0u;
                t += local_dt * 1.85;
                continue;
            }
            if (coarse_hits == 0u) {
                coarse_hits = 1u;
                t = max(span.x, t - local_dt * 0.75);
                continue;
            }

            let step_m = local_dt * 0.85;
            let light_info = cloud_sun_optical_depth(p_enu, sun_dir, c0, c1);
            var scatter = eval_cloud_multiscatter(
                light_info.x,
                cos_theta,
                ds.y,
                light_info.y,
                sun_col,
                sky_zenith,
                ground_bounce,
            );
            scatter += vec3<f32>(0.55, 0.70, 1.0) * (flash * 0.42 * (1.0 - 0.5 * ds.y));
            scatter = aerial_perspective_blend(scatter, t, ray_dir.z, daylight, night);

            let step_trans = exp(-sigma * step_m);
            let integ = scatter * (1.0 - step_trans);
            layer_rgb += layer_trans * integ;
            layer_trans *= step_trans;
            t += step_m;
        }

        let layer_alpha = 1.0 - layer_trans;
        acc_rgb += acc_trans * layer_rgb;
        acc_trans *= (1.0 - layer_alpha);
    }

    return vec4<f32>(tone_compress(acc_rgb), 1.0 - acc_trans);
}
