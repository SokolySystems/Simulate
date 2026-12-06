// True 3D raymarched volumetric multi-layer cloud decks with Beer-Powder self-shadowing,
// dual-lobe Henyey-Greenstein solar silver lining, and night moonlight / airport glow.

fn solve_layer_span(ray_dir: vec3<f32>, base_m: f32, top_m: f32, t_max: f32) -> vec2<f32> {
    let cam_alt = wu.camera_alt_time.x;
    let dz = ray_dir.z;
    if (abs(dz) < 0.008) {
        if (cam_alt >= base_m - 400.0 && cam_alt <= top_m + 400.0) {
            return vec2<f32>(25.0, min(t_max, 52000.0));
        }
        return vec2<f32>(1.0, 0.0);
    }
    let t0 = (base_m - cam_alt) / dz;
    let t1 = (top_m - cam_alt) / dz;
    let t_enter = clamp(min(t0, t1), 25.0, t_max);
    let t_exit = clamp(max(t0, t1), 25.0, min(t_max, 62000.0));
    if (t_exit <= t_enter + 5.0) {
        return vec2<f32>(1.0, 0.0);
    }
    return vec2<f32>(t_enter, t_exit);
}

fn cloud_layer_density(p_enu: vec3<f32>, c0: vec4<f32>, c1: vec4<f32>) -> vec2<f32> {
    let base_m = c0.x;
    let top_m = max(c0.y, base_m + 180.0);
    let coverage = clamp(c0.z, 0.0, 1.0);
    let kind = c1.x;
    let alt_msl = local_msl_at(p_enu);
    let h_norm = (alt_msl - base_m) / (top_m - base_m);
    if (h_norm <= 0.0 || h_norm >= 1.0) {
        return vec2<f32>(0.0, 0.0);
    }

    let is_cu = kind > 0.5 && kind < 1.5;
    let is_ci = kind > 1.5 && kind < 2.5;
    let is_cb = kind > 2.5;
    let bottom_fade = smoothstep(0.0, select(0.18, 0.12, is_cu || is_cb), h_norm);
    let top_fade = 1.0 - smoothstep(select(0.72, 0.55, is_cu), 1.0, h_norm);
    let height_env = bottom_fade * top_fade;

    let scale = select(0.00022, 0.00052, is_cu || is_cb);
    let stretch = select(vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(2.4, 0.65, 1.5), is_ci);
    let q = (vec3<f32>(p_enu.xy + c1.yz, alt_msl * 1.15) * scale) * stretch;
    let n_coarse = fbm3(q);
    let n_detail = noise3(q * 2.85 + vec3<f32>(0.0, 0.0, h_norm * 1.4));
    let shape = mix(n_coarse, n_detail, 0.34);

    let thresh = mix(0.68, 0.24, coverage);
    let raw = smoothstep(thresh - 0.14, thresh + 0.24, shape);
    let density = raw * height_env * clamp(c0.w * 1500.0 + 0.45, 0.35, 1.45);
    return vec2<f32>(density, h_norm);
}

fn eval_cloud_layers(ray_dir: vec3<f32>, t_max: f32, pixel_xy: vec2<f32>) -> vec4<f32> {
    let layer_count = min(u32(wu.camera_alt_time.z + 0.5), 4u);
    if (layer_count == 0u) {
        return vec4<f32>(0.0);
    }

    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let cos_sun = dot(ray_dir, sun_dir);
    let phase = dual_hg_phase(cos_sun);
    let daylight = clamp(wu.sun_dim_flash.w, 0.0, 1.2);
    let night = wu.windshield_flags.w;
    let flash = wu.wind_cam.w;
    let dither = ign(pixel_xy);

    var accum_rgb = vec3<f32>(0.0);
    var transmittance = 1.0;

    for (var idx = 0u; idx < 4u; idx++) {
        if (idx >= layer_count || transmittance <= 0.02) {
            break;
        }
        let c0 = wu.clouds[idx * 2u];
        let c1 = wu.clouds[idx * 2u + 1u];
        let coverage = clamp(c0.z, 0.0, 1.0);
        if (coverage <= 0.01) {
            continue;
        }
        let span = solve_layer_span(ray_dir, c0.x, max(c0.y, c0.x + 180.0), t_max);
        if (span.y <= span.x) {
            continue;
        }
        let steps = 16u;
        let dt = (span.y - span.x) / f32(steps);
        let sigma_t = mix(0.0018, 0.0048, coverage);

        for (var s = 0u; s < steps; s++) {
            if (transmittance <= 0.02) {
                break;
            }
            let t = span.x + (f32(s) + dither) * dt;
            if (t >= t_max) {
                break;
            }
            let p_enu = ray_dir * t;
            let dist_fade = 1.0 - smoothstep(38000.0, 60000.0, t);
            if (dist_fade <= 0.005) {
                continue;
            }
            let dh = cloud_layer_density(p_enu, c0, c1);
            let rho = dh.x * dist_fade;
            if (rho <= 0.005) {
                continue;
            }
            let h_norm = dh.y;
            let sun_sample = p_enu + sun_dir * 320.0;
            let sun_dh = cloud_layer_density(sun_sample, c0, c1);
            let shadow_tau = sun_dh.x * 1.45;
            let direct = exp(-shadow_tau * 2.2) * (0.45 + 0.55 * h_norm);

            let day_sun_col = mix(vec3<f32>(0.85, 0.88, 0.94), vec3<f32>(1.04, 1.01, 0.96), max(sun_dir.z, 0.0));
            let day_amb = vec3<f32>(0.24, 0.28, 0.36) * (0.45 + 0.55 * h_norm) * daylight;
            let night_amb = vec3<f32>(0.018, 0.024, 0.036) * (0.5 + 0.5 * h_norm) * night;
            let lightning_col = vec3<f32>(0.65, 0.78, 1.0) * flash * (0.3 + 0.7 * h_norm);

            let dark_base = select(1.0, 0.52 + 0.48 * h_norm, c1.x > 2.5);
            let scatter = (day_sun_col * daylight * direct * (0.42 + 0.65 * phase) + day_amb + night_amb) * dark_base
                + lightning_col;

            let step_tau = rho * sigma_t * dt;
            let step_trans = exp(-step_tau);
            let integ = scatter * (1.0 - step_trans);
            accum_rgb += transmittance * integ;
            transmittance *= step_trans;
        }
    }

    return vec4<f32>(accum_rgb, 1.0 - transmittance);
}
