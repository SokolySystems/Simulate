// MSFS-caliber volumetric 3D supercell cumulonimbus towers & Cat-4 hurricane stadium eyewall
// using 3D domain-warped Perlin-Worley + Worley FBM, tight shell 80-step raymarching
// (sigma * dt <= 0.4 to eliminate stippling/moiré), 6-step directional sun-shadow raymarching,
// Wrenninge 3-octave multi-scattering, Beer-Powder silver lining, rain/virga shafts & lightning.

fn cylinder_span(ray_dir: vec3<f32>, center_xy: vec2<f32>, radius: f32, t_max: f32) -> vec2<f32> {
    let dir_xy = ray_dir.xy;
    let a = dot(dir_xy, dir_xy);
    if (a < 1.0e-6) {
        if (length(center_xy) <= radius) {
            return vec2<f32>(20.0, min(t_max, 95000.0));
        }
        return vec2<f32>(0.0, 0.0);
    }
    let b = -2.0 * dot(center_xy, dir_xy);
    let c = dot(center_xy, center_xy) - radius * radius;
    let disc = b * b - 4.0 * a * c;
    if (disc <= 0.0) {
        return vec2<f32>(0.0, 0.0);
    }
    let sq = sqrt(disc);
    let t0 = max((-b - sq) / (2.0 * a), 25.0);
    let t1 = min((-b + sq) / (2.0 * a), min(t_max, 95000.0));
    if (t1 <= t0) {
        return vec2<f32>(0.0, 0.0);
    }
    return vec2<f32>(t0, t1);
}

fn storm_cloud_density(
    p_enu: vec3<f32>,
    c_xy: vec2<f32>,
    dir_xy: vec2<f32>,
    rad: f32,
    base_m: f32,
    top_m: f32,
    intensity: f32,
) -> vec2<f32> {
    let msl = local_msl_at(p_enu);
    let anvil_top = top_m + 1100.0;
    let h = clamp((msl - base_m) / max(anvil_top - base_m, 1000.0), 0.0, 1.0);
    if (msl < base_m || msl > anvil_top) {
        return vec2<f32>(0.0, h);
    }

    let time_s = wu.camera_alt_time.y;
    let wind_ofs = vec3<f32>(time_s * 14.0, time_s * 5.0, -time_s * 9.0);
    // Smooth 3D domain warp breaks every cylindrical wall into natural bulging turrets
    let warp_n = textureSampleLevel(cloud_shape_tex, cloud_noise_sampler, p_enu * 0.00008, 0.0);
    let p_warped_xy = p_enu.xy + (warp_n.rg - vec2<f32>(0.5)) * (rad * 0.90);

    let perp_xy = vec2<f32>(-dir_xy.y, dir_xy.x);
    let anvil_t = smoothstep(0.64, 0.96, h);
    let shelf_t = 1.0 - smoothstep(0.02, 0.18, h);

    // Wide spreading downwind anvil (3.3x), narrower middle waist, and asymmetric flanking turrets
    let rel_xy = p_warped_xy - c_xy - dir_xy * (rad * 1.45 * anvil_t);
    let along = dot(rel_xy, dir_xy);
    let cross_d = dot(rel_xy, perp_xy);
    let rad_stretch_along = mix(mix(0.95, 1.25, shelf_t), 3.30, anvil_t);
    let rad_stretch_cross = mix(mix(0.95, 1.25, shelf_t), 1.85, anvil_t);
    let main_d = length(vec2<f32>(along / rad_stretch_along, cross_d / rad_stretch_cross));

    let f1 = length(p_warped_xy - (c_xy - dir_xy * (rad * 0.56) + perp_xy * (rad * 0.52)));
    let f2 = length(p_warped_xy - (c_xy - dir_xy * (rad * 0.68) - perp_xy * (rad * 0.44)));
    let f3 = length(p_warped_xy - (c_xy + dir_xy * (rad * 0.32) + perp_xy * (rad * 0.56)));
    let f4 = length(p_warped_xy - (c_xy + dir_xy * (rad * 0.18) - perp_xy * (rad * 0.52)));

    let t1_h = smoothstep(0.10, 0.30, h) * (1.0 - smoothstep(0.56, 0.78, h));
    let t2_h = smoothstep(0.06, 0.24, h) * (1.0 - smoothstep(0.42, 0.65, h));
    let t3_h = smoothstep(0.20, 0.44, h) * (1.0 - smoothstep(0.72, 0.92, h));
    let main_env = 1.0 - smoothstep(rad * 0.48, rad * 1.05, main_d);
    let turret1_env = (1.0 - smoothstep(rad * 0.26, rad * 0.68, f1)) * t1_h;
    let turret2_env = (1.0 - smoothstep(rad * 0.22, rad * 0.58, f2)) * t2_h;
    let turret3_env = (1.0 - smoothstep(rad * 0.20, rad * 0.56, f3)) * t3_h;
    let turret4_env = (1.0 - smoothstep(rad * 0.20, rad * 0.52, f4)) * t1_h;

    let base_flat = smoothstep(0.0, 0.055, h);
    let over_dome = (1.0 - smoothstep(rad * 0.18, rad * 0.50, length(p_warped_xy - c_xy))) * smoothstep(0.80, 0.94, h) * (1.0 - smoothstep(0.94, 1.0, h));
    let top_cap = 1.0 - smoothstep(0.76, 0.99, h);
    let core_waist = mix(1.0, 0.66, smoothstep(0.28, 0.60, h) * (1.0 - anvil_t));
    let envelope = max(
        max(main_env * base_flat * top_cap * core_waist, over_dome),
        max(max(turret1_env, turret2_env), max(turret3_env, turret4_env)),
    );
    if (envelope <= 0.004) {
        return vec2<f32>(0.0, h);
    }

    let shape = textureSampleLevel(cloud_shape_tex, cloud_noise_sampler, (p_enu + wind_ofs) * 0.00013, 0.0);
    let detail = textureSampleLevel(cloud_detail_tex, cloud_noise_sampler, (p_enu + wind_ofs * 1.2) * 0.00055, 0.0);
    let worley_fbm = shape.g * 0.62 + shape.b * 0.26 + shape.a * 0.12;
    let cauliflower = remap01(shape.r, (1.0 - worley_fbm) * 0.28, 1.0);
    let curl = (detail.a - 0.5) * mix(0.10, 0.28, anvil_t);
    let fine = detail.r * 0.55 + detail.g * 0.30 + detail.b * 0.15;

    let shaped = remap01(envelope * (0.45 + 0.85 * cauliflower) + curl, (1.0 - fine) * mix(0.20, 0.12, anvil_t), 1.0);
    let ext = shaped * mix(0.0042, 0.0018, anvil_t) * clamp(0.75 + 0.65 * intensity, 0.5, 2.2);
    return vec2<f32>(max(ext, 0.0), h);
}

fn storm_sun_optical_depth(
    p_enu: vec3<f32>,
    sun_dir: vec3<f32>,
    c_xy: vec2<f32>,
    dir_xy: vec2<f32>,
    rad: f32,
    base_m: f32,
    top_m: f32,
    intensity: f32,
) -> vec2<f32> {
    let steps = array<f32, 6>(160.0, 420.0, 920.0, 1750.0, 3100.0, 5000.0);
    let thick = array<f32, 6>(280.0, 460.0, 780.0, 1320.0, 2000.0, 2900.0);
    var tau = 0.0;
    for (var i = 0; i < 6; i++) {
        let s_pos = p_enu + sun_dir * steps[i];
        tau += storm_cloud_density(s_pos, c_xy, dir_xy, rad, base_m, top_m, intensity).x * thick[i];
    }
    let sky_tap = storm_cloud_density(p_enu + vec3<f32>(0.0, 0.0, 620.0), c_xy, dir_xy, rad, base_m, top_m, intensity).x;
    return vec2<f32>(tau, exp(-sky_tap * 1100.0));
}

fn eval_single_storm(
    ray_dir: vec3<f32>,
    t_max: f32,
    pixel_xy: vec2<f32>,
    s0: vec4<f32>,
    s1: vec4<f32>,
    s2: vec4<f32>,
) -> vec4<f32> {
    let c_xy = s0.xy;
    let base_m = s0.z;
    let top_m = s0.w;
    let rad = max(s1.x, 2200.0);
    let intensity = s1.y;
    let flash = max(s1.z, wu.wind_cam.w);
    let dir_xy = normalize(s2.xy + vec2<f32>(0.001, 0.0));

    let span = cylinder_span(ray_dir, c_xy, rad * 2.35, t_max);
    if (span.y <= span.x + 10.0) {
        return vec4<f32>(0.0);
    }

    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let cos_theta = dot(ray_dir, sun_dir);
    let daylight = max(wu.sun_dim_flash.w, 0.05);
    let night = wu.windshield_flags.w;
    let sun_col = mix(vec3<f32>(1.08, 0.80, 0.58), vec3<f32>(1.04, 0.99, 0.94), clamp(sun_dir.z * 2.4, 0.0, 1.0)) * (1.35 * daylight);
    let sky_zenith = mix(vec3<f32>(0.26, 0.36, 0.54), vec3<f32>(0.028, 0.036, 0.062), night) * max(daylight, 0.18);
    let ground_bounce = mix(vec3<f32>(0.08, 0.10, 0.14), vec3<f32>(0.012, 0.015, 0.022), night) * max(daylight, 0.16);

    let step_m = (span.y - span.x) / 84.0;
    let jitter = ign(pixel_xy + vec2<f32>(41.0, 19.0));
    var acc_rgb = vec3<f32>(0.0);
    var acc_trans = 1.0;
    let time_s = wu.camera_alt_time.y;

    for (var i = 0; i < 84; i++) {
        if (acc_trans < 0.015) {
            break;
        }
        let t = span.x + (f32(i) + jitter) * step_m;
        let p_enu = ray_dir * t;
        let msl = local_msl_at(p_enu);
        let d_info = storm_cloud_density(p_enu, c_xy, dir_xy, rad, base_m, top_m, intensity);
        var sigma = d_info.x;
        let h = d_info.y;

        var is_shaft = false;
        if (msl < base_m && msl > -50.0) {
            let core_r = length(p_enu.xy - c_xy);
            let shaft_env = 1.0 - smoothstep(rad * 0.18, rad * 0.72, core_r);
            let virga_streaks = 0.40 + 0.60 * noise2(vec2<f32>(p_enu.x * 0.0028 + (base_m - msl) * 0.0006, p_enu.y * 0.0028));
            let shaft_sigma = shaft_env * virga_streaks * (0.00022 + 0.00022 * clamp(intensity, 0.0, 1.5));
            if (shaft_sigma > 0.00001 && d_info.x <= 0.00001) {
                sigma = shaft_sigma;
                is_shaft = true;
            }
        }
        if (sigma <= 0.00001) {
            continue;
        }

        var scatter = vec3<f32>(0.0);
        if (is_shaft) {
            let virga_base = mix(vec3<f32>(0.18, 0.22, 0.29), vec3<f32>(0.025, 0.032, 0.048), night) * max(daylight, 0.16);
            scatter = virga_base + sun_col * (0.06 * clamp(dual_hg_phase(cos_theta), 0.0, 1.5));
        } else {
            let light_info = storm_sun_optical_depth(p_enu, sun_dir, c_xy, dir_xy, rad, base_m, top_m, intensity);
            scatter = eval_cloud_multiscatter(
                light_info.x,
                cos_theta,
                h,
                light_info.y,
                sun_col,
                sky_zenith,
                ground_bounce,
            );
            scatter *= mix(0.45, 1.04, smoothstep(0.04, 0.28, h));
            let d_flash = length(vec3<f32>((p_enu.xy - c_xy) / max(rad * 0.65, 600.0), (h - 0.36) * 3.0));
            let flash_vol = exp(-d_flash * 1.55) * flash;
            scatter += vec3<f32>(0.68, 0.80, 1.05) * (flash_vol * 2.0);
        }

        if (flash > 0.06 && msl > 10.0 && msl < base_m + 350.0) {
            let core_r = length(p_enu.xy - c_xy);
            if (core_r < rad * 0.52) {
                let zig = (noise2(vec2<f32>(msl * 0.0065, floor(time_s * 5.0))) - 0.5) * 480.0;
                let bolt_d = abs(p_enu.x - c_xy.x - zig) + abs(p_enu.y - c_xy.y) * 0.55;
                let bolt = exp(-bolt_d / 36.0) * flash;
                scatter += vec3<f32>(0.86, 0.93, 1.0) * (bolt * 3.6);
            }
        }

        scatter = aerial_perspective_blend(scatter, t, ray_dir.z, daylight, night);
        let step_trans = exp(-sigma * step_m);
        acc_rgb += acc_trans * scatter * (1.0 - step_trans);
        acc_trans *= step_trans;
    }

    return vec4<f32>(tone_compress(acc_rgb), 1.0 - acc_trans);
}

fn eval_storm_cells(ray_dir: vec3<f32>, t_max: f32, pixel_xy: vec2<f32>) -> vec4<f32> {
    let sc = min(u32(wu.runway_c.y + 0.5), 2u);
    if (sc == 0u) {
        return vec4<f32>(0.0);
    }
    var acc_rgb = vec3<f32>(0.0);
    var acc_a = 0.0;
    for (var i = 0u; i < sc; i++) {
        let s = eval_single_storm(
            ray_dir,
            t_max,
            pixel_xy,
            wu.storms[i * 3u],
            wu.storms[i * 3u + 1u],
            wu.storms[i * 3u + 2u],
        );
        acc_rgb += s.rgb * (1.0 - acc_a);
        acc_a += s.a * (1.0 - acc_a);
    }
    return vec4<f32>(acc_rgb, acc_a);
}

fn cane_wall_density(
    p_enu: vec3<f32>,
    eye_xy: vec2<f32>,
    eye_r: f32,
    outer_r: f32,
    top_m: f32,
    spin: f32,
    intensity: f32,
) -> vec2<f32> {
    let msl = local_msl_at(p_enu);
    let h = clamp((msl - 120.0) / max(top_m - 120.0, 2000.0), 0.0, 1.0);
    if (msl < 120.0 || msl > top_m) {
        return vec2<f32>(0.0, h);
    }
    let d_xy = p_enu.xy - eye_xy;
    let r = length(d_xy);
    let ang = atan2(d_xy.y, d_xy.x);
    let time_s = wu.camera_alt_time.y;

    // Cylindrical-spiral coordinates avoid Cartesian 3D voxel tunnels along any viewing azimuth!
    let swirl_u = ang / (2.0 * PI) + h * 0.25 * spin - time_s * 0.002;
    let spiral_q = vec3<f32>(cos(swirl_u * 6.28318) * 1.4, sin(swirl_u * 6.28318) * 1.4, (r - eye_r) * 0.00005 + h * 1.1);
    let shape = textureSampleLevel(cloud_shape_tex, cloud_noise_sampler, spiral_q * 0.65, 0.0);
    let detail = textureSampleLevel(cloud_detail_tex, cloud_noise_sampler, p_enu * 0.00028, 0.0);

    // Smooth outward-flaring Cat-4 stadium eyewall slope
    let r_inner_base = eye_r * (1.0 + 0.44 * pow(h, 1.48));
    let wall_turb = (shape.r * 0.55 + detail.a * 0.45) * (eye_r * 0.14);
    let inside_wall = smoothstep(r_inner_base - eye_r * 0.10, r_inner_base + eye_r * 0.22 + wall_turb, r);
    let outside_fade = 1.0 - smoothstep(outer_r * 0.85, outer_r * 1.15, r);

    // Calm eye low scud wisps floating over ocean floor (`msl < 1150 m`, inside `0.85 * eye_r`)
    var scud_env = 0.0;
    if (r < eye_r * 0.90 && msl > 180.0 && msl < 1150.0) {
        let scud_h = smoothstep(180.0, 420.0, msl) * (1.0 - smoothstep(750.0, 1150.0, msl));
        let scud_n = fbm2(p_enu.xy * 0.00032 + vec2<f32>(time_s * 0.04, -time_s * 0.02));
        scud_env = smoothstep(0.56, 0.82, scud_n) * scud_h * (1.0 - smoothstep(eye_r * 0.55, eye_r * 0.90, r)) * 0.45;
    }

    let band = 0.72 + 0.28 * sin(ang * 4.0 * spin - r * 0.00022);
    let terrace = 0.82 + 0.18 * shape.g;
    let v_env = smoothstep(0.0, 0.08, h) * (1.0 - smoothstep(0.84, 1.0, h));
    let wall_env = inside_wall * outside_fade * band * terrace * v_env;
    let total_env = max(wall_env, scud_env);
    if (total_env <= 0.004) {
        return vec2<f32>(0.0, h);
    }

    let w_fbm = shape.g * 0.62 + shape.b * 0.26 + shape.a * 0.12;
    let sculpted = remap01(shape.r, (1.0 - w_fbm) * 0.20, 1.0);
    let d_eroded = remap01(total_env * (0.48 + 0.82 * sculpted), (1.0 - detail.r) * 0.12, 1.0);
    return vec2<f32>(d_eroded * 0.0032 * clamp(intensity, 0.4, 2.0), h);
}

fn eval_hurricane_eyewall(ray_dir: vec3<f32>, t_max: f32, pixel_xy: vec2<f32>) -> vec4<f32> {
    if (wu.hurricane_a.x < 0.5) {
        return vec4<f32>(0.0);
    }
    let eye_xy = wu.hurricane_a.yz;
    let eye_r = max(wu.hurricane_a.w, 1500.0);
    let outer_r = max(wu.hurricane_b.x, eye_r * 3.0);
    let top_m = max(wu.hurricane_b.y, 4000.0);
    let intensity = wu.hurricane_b.z;
    let spin = wu.hurricane_b.w;

    let span = cylinder_span(ray_dir, eye_xy, outer_r * 1.15, t_max);
    if (span.y <= span.x + 20.0) {
        return vec4<f32>(0.0);
    }

    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let cos_theta = dot(ray_dir, sun_dir);
    let daylight = max(wu.sun_dim_flash.w, 0.05);
    let night = wu.windshield_flags.w;
    let sun_col = mix(vec3<f32>(1.08, 0.82, 0.62), vec3<f32>(1.04, 0.99, 0.95), clamp(sun_dir.z * 2.4, 0.0, 1.0)) * (1.35 * daylight);
    let sky_zenith = mix(vec3<f32>(0.30, 0.42, 0.66), vec3<f32>(0.030, 0.040, 0.068), night) * max(daylight, 0.18);
    let ground_bounce = mix(vec3<f32>(0.08, 0.13, 0.19), vec3<f32>(0.012, 0.018, 0.025), night) * max(daylight, 0.16);

    let jitter = ign(pixel_xy + vec2<f32>(29.0, 53.0));
    var acc_rgb = vec3<f32>(0.0);
    var acc_trans = 1.0;

    let inner_hit = cylinder_span(ray_dir, eye_xy, eye_r * 0.86, t_max);
    let in_eye = length(eye_xy) < eye_r * 0.86 && inner_hit.y > 400.0;

    if (in_eye && ray_dir.z < 0.05) {
        let scud_start = 350.0;
        let scud_end = min(inner_hit.y, 16000.0);
        if (scud_end > scud_start) {
            let scud_dt = (scud_end - scud_start) / 8.0;
            for (var s = 0; s < 8; s++) {
                let t = scud_start + (f32(s) + jitter) * scud_dt;
                let p_enu = ray_dir * t;
                let cd = cane_wall_density(p_enu, eye_xy, eye_r, outer_r, top_m, spin, intensity);
                if (cd.x <= 0.00001) {
                    continue;
                }
                let scatter = mix(ground_bounce, sun_col * 0.85 + sky_zenith * 0.5, 0.55);
                let step_trans = exp(-cd.x * scud_dt);
                acc_rgb += acc_trans * scatter * (1.0 - step_trans);
                acc_trans *= step_trans;
            }
        }
    }

    let t_wall_start = select(span.x, max(inner_hit.y - 1000.0, span.x), in_eye);
    let t_wall_len = clamp(span.y - t_wall_start, 200.0, 14000.0);
    if (t_wall_len <= 10.0) {
        return vec4<f32>(tone_compress(acc_rgb), 1.0 - acc_trans);
    }

    for (var i = 0; i < 80; i++) {
        if (acc_trans < 0.015) {
            break;
        }
        let u = (f32(i) + jitter) / 80.0;
        let t = t_wall_start + t_wall_len * (0.40 * u + 0.60 * u * u);
        let step_m = min(t_wall_len * (0.40 + 1.20 * u) / 80.0, 180.0);
        let p_enu = ray_dir * t;
        let cd = cane_wall_density(p_enu, eye_xy, eye_r, outer_r, top_m, spin, intensity);
        let sigma = cd.x;
        let h = cd.y;
        if (sigma <= 0.00001) {
            continue;
        }

        let s_steps = array<f32, 5>(260.0, 740.0, 1650.0, 3400.0, 6000.0);
        let s_thick = array<f32, 5>(420.0, 760.0, 1300.0, 2200.0, 3400.0);
        var tau_sun = 0.0;
        for (var j = 0; j < 5; j++) {
            tau_sun += cane_wall_density(p_enu + sun_dir * s_steps[j], eye_xy, eye_r, outer_r, top_m, spin, intensity).x * s_thick[j];
        }
        let sky_tap = cane_wall_density(p_enu + vec3<f32>(0.0, 0.0, 650.0), eye_xy, eye_r, outer_r, top_m, spin, intensity).x;
        let sky_occ = exp(-sky_tap * 950.0);

        var scatter = eval_cloud_multiscatter(
            tau_sun,
            cos_theta,
            h,
            sky_occ,
            sun_col,
            sky_zenith,
            ground_bounce,
        );
        let d_wall = abs(length(p_enu.xy - eye_xy) - eye_r);
        let wall_flash = exp(-d_wall / max(eye_r * 0.45, 500.0)) * wu.wind_cam.w * 0.55;
        scatter += vec3<f32>(0.62, 0.78, 1.0) * wall_flash;
        scatter = aerial_perspective_blend(scatter, t, ray_dir.z, daylight, night);

        let step_trans = exp(-sigma * step_m);
        acc_rgb += acc_trans * scatter * (1.0 - step_trans);
        acc_trans *= step_trans;
    }

    return vec4<f32>(tone_compress(acc_rgb), 1.0 - acc_trans);
}
