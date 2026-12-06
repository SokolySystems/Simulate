// 3D volumetric raymarched convective thunderstorm supercells (flat base, billowing
// cauliflower updraft tower, downwind cirrus anvil, dark descending rain/hail shaft,
// internal lightning glow) and 3D curved tropical cyclone stadium eyewall.

fn cylinder_span(ray_dir: vec3<f32>, center_xy: vec2<f32>, radius: f32, t_max: f32) -> vec2<f32> {
    let ro = -center_xy;
    let rd = ray_dir.xy;
    let a = dot(rd, rd);
    if (a < 1.0e-7) {
        return select(vec2<f32>(1.0, 0.0), vec2<f32>(30.0, min(t_max, 90000.0)), length(ro) <= radius);
    }
    let b = dot(ro, rd);
    let c = dot(ro, ro) - radius * radius;
    let disc = b * b - a * c;
    if (disc <= 0.0) {
        return vec2<f32>(1.0, 0.0);
    }
    let sd = sqrt(disc);
    let t0 = (-b - sd) / a;
    let t1 = (-b + sd) / a;
    let te = clamp(t0, 30.0, t_max);
    let tx = clamp(t1, 30.0, t_max);
    if (tx <= te + 20.0) {
        return vec2<f32>(1.0, 0.0);
    }
    return vec2<f32>(te, tx);
}

fn eval_single_storm(
    ray_dir: vec3<f32>,
    t_max: f32,
    pixel_xy: vec2<f32>,
    idx: u32,
    sun_dir: vec3<f32>,
    daylight: f32,
    night: f32,
) -> vec4<f32> {
    let s0 = wu.storms[idx * 3u];
    let s1 = wu.storms[idx * 3u + 1u];
    let s2 = wu.storms[idx * 3u + 2u];
    let center_xy = s0.xy;
    let base_m = s0.z;
    let top_m = max(s0.w, base_m + 4500.0);
    let core_r = max(s1.x, 1500.0);
    let anvil_r = max(s1.y, core_r * 2.2);
    let shaft_strength = clamp(s1.z, 0.0, 1.0);
    let flash_glow = clamp(s1.w, 0.0, 1.5);
    let anvil_dir = normalize(s2.xy + vec2<f32>(0.001, 0.0));

    let bound_r = anvil_r * 1.45;
    let span = cylinder_span(ray_dir, center_xy, bound_r, min(t_max, 105000.0));
    if (span.y <= span.x) {
        return vec4<f32>(0.0);
    }

    let steps = 36u;
    let dt = (span.y - span.x) / f32(steps);
    let dither = ign(pixel_xy + vec2<f32>(f32(idx) * 19.0, 7.0));
    let cos_sun = dot(ray_dir, sun_dir);
    let phase = dual_hg_phase(cos_sun);
    let span_h = max(top_m - base_m, 3000.0);

    var accum_rgb = vec3<f32>(0.0);
    var transmittance = 1.0;

    for (var s = 0u; s < steps; s++) {
        if (transmittance <= 0.02) {
            break;
        }
        let t = span.x + (f32(s) + dither) * dt;
        let p_enu = ray_dir * t;
        let alt_msl = local_msl_at(p_enu);
        if (alt_msl < -50.0 || alt_msl > top_m + 1400.0) {
            continue;
        }

        let dxy = p_enu.xy - center_xy;
        let h_norm = clamp((alt_msl - base_m) / span_h, 0.0, 1.12);

        if (alt_msl < base_m) {
            // Dark rain & hail shaft descending smoothly from condensation base to ground.
            if (shaft_strength <= 0.02) {
                continue;
            }
            let r_shaft = length(dxy);
            let max_shaft_r = core_r * 0.72;
            if (r_shaft > max_shaft_r) {
                continue;
            }
            let radial = 1.0 - smoothstep(max_shaft_r * 0.25, max_shaft_r, r_shaft);
            let streak = fbm2(vec2<f32>(dxy.x * 0.00055 + dxy.y * 0.00035, alt_msl * 0.00028 + wu.camera_alt_time.y * 0.15));
            let shaft_rho = radial * smoothstep(0.24, 0.82, streak) * shaft_strength * 0.85;
            if (shaft_rho <= 0.01) {
                continue;
            }
            let base_height_t = clamp(alt_msl / max(base_m, 200.0), 0.0, 1.0);
            // Bold jagged luminous cloud-to-ground lightning channel inside rain core when storm flashes.
            let zig = (noise2(vec2<f32>(alt_msl * 0.005, wu.camera_alt_time.y * 0.5)) - 0.5) * 520.0;
            let zig2 = (noise2(vec2<f32>(alt_msl * 0.014, 7.3)) - 0.5) * 230.0;
            let bolt_d = abs(dxy.x + zig + zig2) + abs(dxy.y) * 0.30;
            let bolt = exp(-bolt_d / 180.0) + 0.45 * exp(-bolt_d / 520.0);
            let flash_gate = smoothstep(0.22, 1.0, flash_glow);
            let lightning_shaft = vec3<f32>(0.76, 0.90, 1.0) * flash_glow * (base_height_t * 0.45 + 3.40 * bolt * flash_gate);
            let shaft_col = mix(vec3<f32>(0.03, 0.04, 0.065), vec3<f32>(0.09, 0.11, 0.16), base_height_t)
                * max(daylight, 0.06 + 0.12 * night) + lightning_shaft;
            let step_trans = exp(-shaft_rho * 0.00085 * dt);
            accum_rgb += transmittance * shaft_col * (1.0 - step_trans);
            transmittance *= step_trans;
            continue;
        }

        // Anvil shifts downwind along anvil_dir above 60% of tower height.
        let anvil_t = smoothstep(0.60, 0.92, h_norm);
        let anvil_shift = anvil_dir * (anvil_r * 0.42 * anvil_t);
        let p_rel = dxy - anvil_shift;
        let r = length(p_rel);

        let tower_profile = core_r * (1.06 - 0.18 * smoothstep(0.15, 0.62, h_norm));
        let top_cap = 1.0 - smoothstep(0.90, 1.06, h_norm);
        let target_r = mix(tower_profile, anvil_r, anvil_t) * (0.20 + 0.80 * top_cap);
        if (r > target_r * 1.38) {
            continue;
        }

        let turb = fbm3(vec3<f32>(p_rel * 0.00038, alt_msl * 0.00034 - wu.camera_alt_time.y * 0.02));
        let lobes = fbm3(vec3<f32>(p_rel * 0.00085 + vec2<f32>(4.2, -3.1), alt_msl * 0.00078));
        let edge_r = target_r * (0.78 + 0.46 * turb + 0.28 * lobes);
        let base_cond = smoothstep(base_m - 60.0, base_m + 300.0, alt_msl);
        let rho = (1.0 - smoothstep(edge_r * 0.44, edge_r, r)) * base_cond * smoothstep(0.24, 0.78, 0.48 * turb + 0.52 * lobes);
        if (rho <= 0.01) {
            continue;
        }

        // Volumetric sun-side illumination + directional self-shadowing across cauliflower turrets.
        let p_sun_near = p_rel + sun_dir.xy * 1100.0;
        let lobe_sun = fbm3(vec3<f32>(p_sun_near * 0.00062 + vec2<f32>(1.7, -2.3), (alt_msl + sun_dir.z * 1100.0) * 0.00058));
        let sun_dot = clamp(dot(normalize(vec3<f32>(p_rel.x, p_rel.y, max(alt_msl - base_m, 200.0) * 0.35)), sun_dir) * 0.5 + 0.5, 0.0, 1.0);
        let crevice_shadow = mix(0.10, 1.0, smoothstep(0.18, 0.84, h_norm) * (0.28 + 0.72 * sun_dot) * (0.38 + 0.62 * (1.0 - lobe_sun)));

        let warm_sun = vec3<f32>(1.06, 0.99, 0.89) * daylight * (0.64 + 0.50 * phase) * crevice_shadow;
        let cool_shade = mix(vec3<f32>(0.03, 0.045, 0.075), vec3<f32>(0.19, 0.24, 0.34), pow(h_norm, 1.15) * 0.85) * max(daylight, 0.07);
        let night_cloud = vec3<f32>(0.025, 0.032, 0.048) * night;

        // Pulsing volumetric electric core flash inside mid/upper convective turret.
        let core_flash_mask = exp(-pow(r / max(core_r * 0.55, 1.0), 2.0)) * smoothstep(0.18, 0.55, h_norm) * (1.0 - smoothstep(0.75, 1.02, h_norm));
        let internal_lightning = vec3<f32>(0.76, 0.90, 1.0) * flash_glow * (0.28 + 1.75 * core_flash_mask);

        let col = warm_sun + cool_shade + night_cloud + internal_lightning;
        let step_trans = exp(-rho * 0.00145 * dt);
        accum_rgb += transmittance * col * (1.0 - step_trans);
        transmittance *= step_trans;
    }

    return vec4<f32>(accum_rgb, 1.0 - transmittance);
}

fn eval_storm_cells(ray_dir: vec3<f32>, t_max: f32, pixel_xy: vec2<f32>) -> vec4<f32> {
    let count = min(u32(wu.runway_c.y + 0.5), 2u);
    if (count == 0u) {
        return vec4<f32>(0.0);
    }
    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let daylight = clamp(wu.sun_dim_flash.w, 0.0, 1.2);
    let night = wu.windshield_flags.w;

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;
    for (var i = 0u; i < 2u; i++) {
        if (i >= count) {
            break;
        }
        let st = eval_single_storm(ray_dir, t_max, pixel_xy, i, sun_dir, daylight, night);
        rgb += st.rgb * (1.0 - alpha);
        alpha = alpha + st.a * (1.0 - alpha);
    }
    return vec4<f32>(rgb, alpha);
}

fn eval_hurricane_eyewall(ray_dir: vec3<f32>, t_max: f32, pixel_xy: vec2<f32>) -> vec4<f32> {
    if (wu.hurricane_a.x < 0.5) {
        return vec4<f32>(0.0);
    }
    let eye_xy = wu.hurricane_a.yz;
    let r_eye = max(wu.hurricane_a.w, 4000.0);
    let r_outer = max(wu.hurricane_b.x, r_eye * 2.5);
    let top_m = max(wu.hurricane_b.y, 6500.0);
    let intensity = clamp(wu.hurricane_b.z, 0.1, 1.0);
    let spin = wu.hurricane_b.w;

    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let daylight = clamp(wu.sun_dim_flash.w, 0.0, 1.2);
    let night = wu.windshield_flags.w;
    let phase = dual_hg_phase(dot(ray_dir, sun_dir));
    let dither = ign(pixel_xy + vec2<f32>(43.0, 17.0));

    let t_span = cylinder_span(ray_dir, eye_xy, min(r_outer * 0.72, 62000.0), min(t_max, 78000.0));
    if (t_span.y <= t_span.x) {
        return vec4<f32>(0.0);
    }
    let dist_to_eye = length(eye_xy);
    let t_start = select(t_span.x, max(t_span.x, max(r_eye * 0.42 - dist_to_eye, 30.0)), dist_to_eye < r_eye * 0.65);
    let t_end = min(t_span.y, t_start + r_eye * 1.55);
    if (t_end <= t_start + 50.0) {
        return vec4<f32>(0.0);
    }
    let steps = 52u;
    let dt = (t_end - t_start) / f32(steps);

    var accum_rgb = vec3<f32>(0.0);
    var transmittance = 1.0;

    for (var s = 0u; s < steps; s++) {
        if (transmittance <= 0.02) {
            break;
        }
        let t = t_start + (f32(s) + dither) * dt;
        let p_enu = ray_dir * t;
        let alt_msl = local_msl_at(p_enu);
        if (alt_msl < 35.0 || alt_msl > top_m + 1800.0) {
            continue;
        }

        let p_eye = p_enu.xy - eye_xy;
        let r = length(p_eye);
        if (r > r_outer) {
            continue;
        }

        // Amphitheatre stadium eyewall curve flaring cleanly outward with altitude so open sky dominates overhead.
        let h_wall = clamp((alt_msl - 320.0) / max(top_m - 320.0, 3200.0), 0.0, 1.0);
        let theta = atan2(p_eye.y, p_eye.x);
        let swirl = theta * spin - 2.8 * log(max(r / r_eye, 0.35));
        let band_noise = fbm3(vec3<f32>(p_eye * 0.00024, alt_msl * 0.00032 + wu.camera_alt_time.y * 0.03));
        let flute = 0.08 * sin(swirl * 4.0 + band_noise * 5.0) + 0.14 * (band_noise - 0.5);
        let r_inner = r_eye * (0.76 + 0.62 * pow(h_wall, 1.25) + flute);

        if (r < r_inner) {
            // Subtle low-lying ocean scud/mist floor inside the lower rim of the eye.
            if (alt_msl < 460.0 && r > r_eye * 0.38) {
                let scud_n = fbm2(p_eye * 0.00038 + vec2<f32>(wu.camera_alt_time.y * 0.04, -wu.camera_alt_time.y * 0.03));
                let rim_prox = smoothstep(r_eye * 0.38, r_inner, r);
                let scud_rho = smoothstep(0.45, 0.85, scud_n) * rim_prox * (1.0 - smoothstep(140.0, 460.0, alt_msl)) * 0.32;
                if (scud_rho > 0.01) {
                    let scud_step = exp(-scud_rho * 0.00042 * dt);
                    accum_rgb += transmittance * vec3<f32>(0.65, 0.72, 0.80) * max(daylight, 0.12) * (1.0 - scud_step);
                    transmittance *= scud_step;
                }
            }
            continue;
        }

        let billow = fbm3(vec3<f32>(p_eye * 0.00058 + vec2<f32>(3.1, -1.7), alt_msl * 0.00062));
        let top_local = top_m + (band_noise - 0.5) * 1900.0 + (billow - 0.5) * 1100.0;
        let spiral_density = 0.62 + 0.38 * sin(swirl * 3.0 + band_noise * 5.2);
        let wall_thick = smoothstep(r_inner, r_inner + r_eye * 0.14, r);
        let top_cap = 1.0 - smoothstep(top_local - 1050.0, top_local + 300.0, alt_msl);
        let scud_base = smoothstep(35.0, 360.0, alt_msl);
        let outer_fade = 1.0 - smoothstep(r_outer * 0.65, r_outer, r);

        let rho = wall_thick * spiral_density * top_cap * scud_base * outer_fade * intensity;
        if (rho <= 0.01) {
            continue;
        }

        // Inner stadium face facing eye center receives dramatic terraced solar illumination vs shadowed base.
        let inward_n = normalize(vec3<f32>(-p_eye.x, -p_eye.y, r * 0.40));
        let face_sun = clamp(dot(inward_n, sun_dir) * 0.58 + 0.42, 0.10, 1.0);
        let depth_into_wall = smoothstep(r_inner, r_inner + r_eye * 0.35, r);
        let terrace = smoothstep(0.24, 0.78, 0.55 * band_noise + 0.45 * billow) * 0.58 + 0.42;
        let rim_lit = mix(1.0, 0.24, depth_into_wall) * (0.18 + 1.02 * pow(h_wall, 1.15)) * face_sun * terrace;

        let bright_rim = vec3<f32>(1.08, 1.02, 0.94) * daylight * rim_lit * (0.72 + 0.45 * phase);
        let deep_wall = mix(vec3<f32>(0.03, 0.05, 0.095), vec3<f32>(0.20, 0.27, 0.39), pow(h_wall, 1.1)) * max(daylight, 0.07);
        let night_wall = vec3<f32>(0.022, 0.030, 0.044) * night;
        let dist_haze = 1.0 - smoothstep(58000.0, 78000.0, t);

        let col = bright_rim + deep_wall + night_wall;
        let step_trans = exp(-rho * 0.00105 * dt * dist_haze);
        accum_rgb += transmittance * col * (1.0 - step_trans);
        transmittance *= step_trans;
    }

    return vec4<f32>(accum_rgb, 1.0 - transmittance);
}
