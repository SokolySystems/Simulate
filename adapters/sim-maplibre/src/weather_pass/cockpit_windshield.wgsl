// Aircraft-locked 3D cockpit windshield rain/ice optics & clear-view devices:
// - Hardware depth-tested at glass_cutoff_m so dashboard, gauges, yoke & A-pillars
//   stay 100% crisp in front of the glass.
// - Physically locked to aircraft USD frame via wu.body_from_enu (+X right, +Y fwd, +Z up).
// - True optical refraction & multi-tap pooling blur via backdrop_tex.
// - Smooth flow transitions: gravity zig-zag rivulets -> propwash -> cruise streaks + mist.
// - Articulated sweeping windshield wiper + angular wake-age clearing memory.
// - Heated spinning Clear View Screen (Kent rotary optical disc).
// - Glossy wavy SLD glaze ice vs perimeter dendritic crystalline rime frost + defroster melt.

@group(0) @binding(1) var backdrop_sampler: sampler;
@group(1) @binding(0) var backdrop_tex: texture_2d<f32>;

struct GlassVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_windshield(@builtin(vertex_index) vid: u32) -> GlassVertexOut {
    let pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = pos[vid % 3u];
    let near_m = max(wu.windshield_flags.z, 0.02);
    let cutoff_m = max(wu.windshield_ice.w, near_m + 0.08);
    // Reversed-Z plane placing interior dash/yoke/pillars strictly in front of glass.
    let z_glass = clamp(near_m / cutoff_m, 0.01, 0.99);
    var v_out: GlassVertexOut;
    v_out.clip = vec4<f32>(p, z_glass, 1.0);
    v_out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return v_out;
}

fn sample_backdrop_linear(uv: vec2<f32>) -> vec3<f32> {
    let c = textureSampleLevel(backdrop_tex, backdrop_sampler, clamp(uv, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
    if (TARGET_ENCODES) {
        return c;
    }
    return srgb_to_linear(c);
}

fn backdrop_blurred_refracted(uv: vec2<f32>, refract_uv: vec2<f32>, blur_radius: f32) -> vec3<f32> {
    let base_uv = clamp(uv + refract_uv, vec2<f32>(0.003), vec2<f32>(0.997));
    if (blur_radius <= 0.0005) {
        return sample_backdrop_linear(base_uv);
    }
    let taps = array<vec2<f32>, 8>(
        vec2<f32>(1.0, 0.0),
        vec2<f32>(-1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, -1.0),
        vec2<f32>(0.707, 0.707),
        vec2<f32>(-0.707, 0.707),
        vec2<f32>(0.707, -0.707),
        vec2<f32>(-0.707, -0.707),
    );
    var acc = sample_backdrop_linear(base_uv) * 0.20;
    for (var i = 0; i < 8; i++) {
        acc += sample_backdrop_linear(base_uv + taps[i] * blur_radius) * 0.10;
    }
    return acc;
}

fn ray_usd_from_uv(uv: vec2<f32>) -> vec3<f32> {
    let ray_enu = ray_dir_from_uv(uv);
    return normalize((wu.body_from_enu * vec4<f32>(ray_enu, 0.0)).xyz);
}

// Evaluates bead, zig-zag rivulet, and aerodynamic streak water-film heightfield.
// Returns vec3(height, dx, dy) in centered canopy tangent coordinates.
fn droplet_heightfield(g_uv: vec2<f32>, time_s: f32, air_eff: f32, wetness: f32, repellent: f32) -> vec3<f32> {
    if (wetness <= 0.01) {
        return vec3<f32>(0.0);
    }
    let speed_t = smoothstep(4.0, 44.0, air_eff);
    let fast_t = smoothstep(26.0, 68.0, air_eff);
    // Gentle outward upward streamline taper matching sloped windscreen slipstream.
    let slip_slope = 0.16 * speed_t * clamp(g_uv.x, -0.9, 0.9);
    let flow_x = g_uv.x - slip_slope * (g_uv.y + 0.30);
    let flow_y = g_uv.y * mix(1.0, 0.50, speed_t);

    // Layer A: Organic meandering rivulets & sliding drops with cross-cell jitter (no vertical grids).
    let down_or_up = mix(1.0, -1.0, smoothstep(5.0, 14.0, air_eff));
    let drift_a = time_s * mix(0.22, 1.75, speed_t) * down_or_up;
    let warp_a = (fbm2(vec2<f32>(flow_x * 4.5, flow_y * 3.5)) - 0.5) * 0.12;
    let p_a = vec2<f32>((flow_x + warp_a) * 19.0, flow_y * 11.0 - drift_a);
    let id_a = floor(p_a);
    let f_a = fract(p_a) - vec2<f32>(0.5);
    let h_a = hash21(id_a);
    var height_a = 0.0;
    var gx_a = 0.0;
    var gy_a = 0.0;
    if (h_a < mix(0.26, 0.68, wetness)) {
        let jit = (hash22(id_a) - vec2<f32>(0.5)) * 0.38;
        let zig = (1.0 - speed_t * 0.80) * 0.11 * sin(p_a.y * 4.4 + h_a * 25.0);
        let dx = f_a.x + jit.x + zig;
        let stretch = mix(1.15, 2.8, speed_t);
        let dy = (f_a.y + jit.y * 0.45) / stretch;
        let r2 = dx * dx + dy * dy;
        let rad = mix(0.16, 0.10, repellent) * (0.75 + 0.5 * fract(h_a * 17.3));
        let body = max(1.0 - r2 / (rad * rad), 0.0);
        height_a = body * body * (0.55 + 0.45 * wetness);
        gx_a = -4.2 * body * dx / (rad * rad);
        gy_a = -4.2 * body * dy / (rad * rad * stretch);
        // Subtle narrow wet trail behind bead
        let trail_y = clamp((f_a.y + jit.y * 0.45 - 0.08) * down_or_up, 0.0, 0.34);
        let trail = max(1.0 - abs(dx) * 16.0, 0.0) * max(1.0 - trail_y * 2.9, 0.0) * 0.25;
        height_a = max(height_a, trail);
    }

    // Layer B: Fine static micro-beads & splash droplets with wide random cell jitter
    let p_b = vec2<f32>(flow_x * 36.0 + 3.1, g_uv.y * 34.0 - time_s * mix(0.06, 0.65, fast_t) * down_or_up);
    let id_b = floor(p_b);
    let f_b = fract(p_b) - vec2<f32>(0.5);
    let h_b = hash21(id_b + vec2<f32>(19.3, 7.1));
    var height_b = 0.0;
    var gx_b = 0.0;
    var gy_b = 0.0;
    if (h_b < mix(0.32, 0.78, wetness)) {
        let jitter = hash22(id_b) - vec2<f32>(0.5);
        let dx = f_b.x - jitter.x * 0.44;
        let dy = (f_b.y - jitter.y * 0.44) / mix(1.0, 1.7, speed_t);
        let r2 = dx * dx + dy * dy;
        let rad = mix(0.17, 0.11, repellent) * (0.65 + 0.6 * fract(h_b * 13.7));
        let b = max(1.0 - r2 / (rad * rad), 0.0);
        height_b = b * b * 0.72;
        gx_b = -3.4 * b * dx / (rad * rad);
        gy_b = -3.4 * b * dy / (rad * rad);
    }

    return vec3<f32>(max(height_a, height_b), gx_a + gx_b * 0.75, gy_a + gy_b * 0.75);
}

fn voronoi_crystal(p: vec2<f32>) -> vec2<f32> {
    let n = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let g = vec2<f32>(f32(i), f32(j));
            let o = hash22(n + g);
            let r = g + o - f;
            let d = dot(r, r);
            if (d < d1) {
                d2 = d1;
                d1 = d;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return vec2<f32>(sqrt(d1), sqrt(d2) - sqrt(d1));
}

@fragment
fn fs_windshield(v_in: GlassVertexOut) -> @location(0) vec4<f32> {
    if (wu.windshield_aod.w < 0.5) {
        discard;
    }
    if (USE_DEPTH_TEXTURE) {
        let near_m = max(wu.windshield_flags.z, 0.02);
        let cutoff_m = max(wu.windshield_ice.w, near_m + 0.08);
        let z_glass = clamp(near_m / cutoff_m, 0.01, 0.99);
        let dims = vec2<i32>(textureDimensions(depth_tex));
        let pix = clamp(vec2<i32>(floor(v_in.clip.xy)), vec2<i32>(0), max(dims - vec2<i32>(1), vec2<i32>(0)));
        if (load_scene_depth(pix) > z_glass) {
            discard;
        }
    }
    let ray_usd = ray_usd_from_uv(v_in.uv);
    // Forward canopy angular tangent coordinates locked rigidly to aircraft USD frame (+X right, +Y fwd, +Z up).
    if (ray_usd.y <= 0.05) {
        discard;
    }
    let inv_fwd = 1.0 / max(ray_usd.y, 0.25);
    let g_uv = vec2<f32>(ray_usd.x * inv_fwd, ray_usd.z * inv_fwd);

    var wetness = clamp(wu.windshield_aod.x, 0.0, 1.0);
    var rime = clamp(wu.windshield_aod.y, 0.0, 1.0);
    var glaze = clamp(wu.windshield_ice.x, 0.0, 1.0);
    let defrost = clamp(wu.windshield_ice.y, 0.0, 1.0);
    let propwash = max(wu.windshield_ice.z, 0.0);
    let repellent = clamp(wu.windshield_flags.y, 0.0, 1.0);
    let clear_view_on = wu.windshield_flags.x > 0.5;
    let time_s = wu.camera_alt_time.y;

    // Effective slipstream = max(TAS, propwash) over forward windshield
    let air_eff = max(wu.camera_alt_time.w, propwash * 0.92);

    // 1. Defroster vent fan melt (warm clearing plume rising from lower left-center cowl)
    if (defrost > 0.01) {
        let vent_d = length(vec2<f32>((g_uv.x + 0.08) * 1.15, (g_uv.y + 0.20) * 0.90));
        let melt_fan = 1.0 - smoothstep(0.14, 0.20 + 0.85 * defrost, vent_d + 0.07 * fbm2(g_uv * 11.0));
        rime *= (1.0 - melt_fan * 0.95);
        glaze *= (1.0 - melt_fan * 0.90);
    }

    // 2. Mechanical windshield wiper blade & angular wake-age clearing memory
    let pivot = vec2<f32>(-0.52, -0.36);
    let rel_p = g_uv - pivot;
    let r_p = length(rel_p);
    let ang_p = atan2(rel_p.y, rel_p.x);
    let theta_cur = wu.windshield_wiper.x;
    let wake_str = clamp(wu.windshield_wiper.w, 0.0, 1.0);

    var wiper_arm_alpha = 0.0;
    var wiper_ridge_wet = 0.0;
    if (wake_str > 0.02 || wu.windshield_wiper.y > 0.01) {
        let arm_len = 0.88;
        if (r_p >= 0.16 && r_p <= arm_len && ang_p >= 0.08 && ang_p <= 1.54) {
            // Wake reduction strongest right behind moving blade, gradually re-wets over time.
            let ang_diff = clamp(abs(ang_p - theta_cur) / 1.44, 0.0, 1.0);
            let sweep_dir = wu.windshield_wiper.z;
            let behind = select(
                1.0 - ang_diff,
                select(1.0 - ang_diff, 1.0 - 0.45 * ang_diff, (ang_p - theta_cur) * sweep_dir < 0.0),
                abs(sweep_dir) > 0.1,
            );
            let wipe_clear = clamp(wake_str * (0.72 + 0.28 * behind), 0.0, 0.95);
            wetness *= (1.0 - wipe_clear);
        }
        // Wet beaded water ridge displaced to the outer sweep boundary of the wiper arc.
        if (ang_p >= 0.08 && ang_p <= 1.54 && abs(r_p - arm_len) < 0.016) {
            wiper_ridge_wet = (1.0 - abs(r_p - arm_len) / 0.016) * wake_str * 0.55;
        }
        // Render articulated rubber wiper blade & upper pantograph arm when active
        let blade_dir = vec2<f32>(cos(theta_cur), sin(theta_cur));
        let blade_perp = vec2<f32>(-blade_dir.y, blade_dir.x);
        let proj_along = dot(rel_p, blade_dir);
        let proj_dist = abs(dot(rel_p, blade_perp));
        if (proj_along >= 0.14 && proj_along <= arm_len) {
            let rubber_w = select(0.0045, 0.0085, proj_along >= 0.26);
            wiper_arm_alpha = clamp(1.0 - smoothstep(rubber_w * 0.45, rubber_w, proj_dist), 0.0, 0.96);
        }
    }

    // 3. Heated Clear View Screen (spinning optical disc in primary forward sightline)
    var cv_bezel_alpha = 0.0;
    var cv_sheen = 0.0;
    var cv_hub_alpha = 0.0;
    if (clear_view_on) {
        let cv_center = vec2<f32>(-0.12, 0.06);
        let d_cv = length(g_uv - cv_center);
        let r_disc = 0.185;
        if (d_cv < r_disc) {
            wetness *= 0.03;
            glaze *= 0.03;
            rime *= 0.02;
            let ang_cv = atan2(g_uv.y - cv_center.y, g_uv.x - cv_center.x);
            cv_sheen = 0.055 * pow(0.5 + 0.5 * sin(ang_cv * 2.0 + time_s * 38.0), 4.0) * smoothstep(0.03, r_disc, d_cv);
            cv_hub_alpha = 1.0 - smoothstep(0.008, 0.013, d_cv);
        }
        let bezel_d = abs(d_cv - r_disc);
        cv_bezel_alpha = 1.0 - smoothstep(0.0035, 0.0070, bezel_d);
    }

    // 4. Water pooling blur + optically clear refractive droplets + SLD wavy glaze ice
    let hf = droplet_heightfield(g_uv, time_s, air_eff, wetness, repellent);
    var refract_uv = hf.yz * (0.018 * wetness);
    var blur_rad = wetness * wetness * (0.015 * (1.0 - 0.62 * repellent));
    if (air_eff > 30.0 && wetness > 0.25) {
        blur_rad *= 0.85;
    }

    var glaze_spec = 0.0;
    if (glaze > 0.01) {
        // SLD "pebbled/rippled glaze": optically refracts scene with glossy bumpy ice normals.
        let p_glaze = g_uv * 22.0 + vec2<f32>(time_s * 0.04, 0.0);
        let g_n = fbm2(p_glaze);
        let gx = fbm2(p_glaze + vec2<f32>(0.08, 0.0)) - g_n;
        let gy = fbm2(p_glaze + vec2<f32>(0.0, 0.08)) - g_n;
        let sld_mask = clamp(glaze * (0.55 + 0.45 * g_n), 0.0, 1.0);
        refract_uv += vec2<f32>(gx, gy) * (0.20 * sld_mask);
        blur_rad += 0.0095 * sld_mask;
        glaze_spec = pow(clamp(length(vec2<f32>(gx, gy)) * 9.0, 0.0, 1.0), 1.5) * sld_mask;
    }

    // Early out when pixel has no optical distortion, frost, haze, or clear-view hardware.
    if (blur_rad <= 0.0005 && length(refract_uv) <= 0.0002 && rime <= 0.01 && wiper_arm_alpha <= 0.01 && wiper_ridge_wet <= 0.01 && cv_bezel_alpha <= 0.01 && cv_hub_alpha <= 0.01 && cv_sheen <= 0.002) {
        discard;
    }

    var bg_linear = backdrop_blurred_refracted(v_in.uv, refract_uv, blur_rad);

    // Clear water droplets only glint sharply at steep lensing rims (zero milky opaque interior!).
    let daylight = max(wu.sun_dim_flash.w, 0.16);
    let mist = wetness * smoothstep(22.0, 62.0, air_eff) * 0.04;
    let rim_slope = length(hf.yz);
    let rim_glint = smoothstep(1.25, 3.2, rim_slope) * 0.34 + smoothstep(0.55, 1.4, max(hf.z, 0.0)) * 0.22;
    let fresnel_drop = clamp(rim_glint + wiper_ridge_wet * 0.65, 0.0, 0.60) * max(wetness, wiper_ridge_wet) * daylight;
    let tir_edge = clamp(smoothstep(0.40, 1.5, max(-hf.z, 0.0)) * 0.20 * wetness, 0.0, 0.22);
    let sun_spec = vec3<f32>(0.92, 0.96, 1.0) * (fresnel_drop + glaze_spec * 0.42 * daylight);
    bg_linear = mix(bg_linear * (1.0 - tir_edge), vec3<f32>(0.72, 0.78, 0.86) * daylight, mist) + sun_spec;

    // Subtle icy optical tint through heavy SLD glaze sheet
    if (glaze > 0.01) {
        let ice_scatter = vec3<f32>(0.72, 0.82, 0.94) * max(daylight, 0.16);
        bg_linear = mix(bg_linear, ice_scatter, clamp(glaze * 0.24, 0.0, 0.28));
    }

    // 5. Organic perimeter crystalline dendritic rime frost (A-pillars, upper brow, lower cowl)
    if (rime > 0.01) {
        let edge_x = smoothstep(0.34, 0.78, abs(g_uv.x));
        let edge_top = smoothstep(0.22, 0.48, g_uv.y);
        let edge_bot = smoothstep(-0.14, -0.36, g_uv.y);
        let perimeter = clamp(max(max(edge_x, edge_top), edge_bot), 0.0, 1.0);
        let vc = voronoi_crystal(g_uv * 28.0);
        let needle = smoothstep(0.0, 0.28, vc.y) * fbm2(g_uv * 42.0);
        let grow = smoothstep(1.05 - 0.92 * rime, 1.12 - 0.45 * rime, perimeter + 0.30 * fbm2(g_uv * 11.0) + 0.18 * (1.0 - needle));
        let frost_alpha = clamp(grow * rime * 0.88, 0.0, 0.90);
        let frost_col = mix(vec3<f32>(0.76, 0.85, 0.95), vec3<f32>(0.95, 0.98, 1.0), 1.0 - needle) * max(daylight, 0.18);
        bg_linear = mix(bg_linear, frost_col, frost_alpha);
    }

    // 6. Overlay Clear View Screen metallic bezel / hub / spin sheen and dark rubber wiper blade
    if (cv_sheen > 0.001) {
        bg_linear += vec3<f32>(0.78, 0.86, 0.98) * cv_sheen * max(daylight, 0.25);
    }
    if (cv_bezel_alpha > 0.01 || cv_hub_alpha > 0.01) {
        let metal = vec3<f32>(0.18, 0.20, 0.24) * max(daylight, 0.20);
        bg_linear = mix(bg_linear, metal, clamp(max(cv_bezel_alpha, cv_hub_alpha), 0.0, 0.95));
    }
    if (wiper_arm_alpha > 0.01) {
        let rubber = vec3<f32>(0.025, 0.028, 0.032) * max(daylight, 0.18);
        bg_linear = mix(bg_linear, rubber, wiper_arm_alpha);
    }

    return vec4<f32>(encode_target(bg_linear), 1.0);
}
