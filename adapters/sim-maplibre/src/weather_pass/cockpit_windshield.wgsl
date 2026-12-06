// Photorealistic aircraft-locked 3D cockpit windshield rain & ice optics:
// - Samples stateful CPU-simulated 256x160 droplet/rivulet height/slope texture (`rain_map_tex`).
// - Combines macro simulated droplets + micro capillary droplets & rivulet normal perturbations.
// - True Snell IOR = 1.333 refraction with R/G/B dispersion & 16-tap Vogel-disk bokeh blur
//   proportional strictly to liquid film/glaze (zero milky opaque grey blobs!).
// - Thin dark TIR meniscus border, bottom lens caustic, and sharp GGX specular sky/sun glint.
// - Mechanical wiper & Clear View Screen strictly gated by aircraft equipment flags
//   (`wu.windshield_geom.x` and `wu.windshield_geom.y`).

@group(0) @binding(1) var backdrop_sampler: sampler;
@group(1) @binding(0) var backdrop_tex: texture_2d<f32>;
@group(1) @binding(1) var rain_map_tex: texture_2d<f32>;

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
    let c = textureSampleLevel(
        backdrop_tex,
        backdrop_sampler,
        clamp(uv, vec2<f32>(0.002), vec2<f32>(0.998)),
        0.0,
    ).rgb;
    if (TARGET_ENCODES) {
        return c;
    }
    return srgb_to_linear(c);
}

// 16-tap Vogel disk bokeh refraction with subtle R/G/B Snell chromatic dispersion inside drops.
fn backdrop_bokeh_refracted(uv: vec2<f32>, refract_uv: vec2<f32>, blur_radius: f32) -> vec3<f32> {
    let base_uv = clamp(uv + refract_uv, vec2<f32>(0.003), vec2<f32>(0.997));
    let disp = refract_uv * 0.065;
    if (blur_radius <= 0.00035) {
        let r = sample_backdrop_linear(base_uv + disp).r;
        let g = sample_backdrop_linear(base_uv).g;
        let b = sample_backdrop_linear(base_uv - disp).b;
        return vec3<f32>(r, g, b);
    }
    var acc = vec3<f32>(0.0);
    let golden_angle = 2.39996323;
    for (var i = 0; i < 16; i++) {
        let fi = f32(i) + 0.5;
        let r = sqrt(fi / 16.0);
        let theta = fi * golden_angle;
        let ofs = vec2<f32>(cos(theta), sin(theta)) * (r * blur_radius);
        let sample_uv = base_uv + ofs;
        let ch_r = sample_backdrop_linear(sample_uv + disp).r;
        let ch_g = sample_backdrop_linear(sample_uv).g;
        let ch_b = sample_backdrop_linear(sample_uv - disp).b;
        acc += vec3<f32>(ch_r, ch_g, ch_b);
    }
    return acc / 16.0;
}

fn ray_usd_from_uv(uv: vec2<f32>) -> vec3<f32> {
    let ray_enu = ray_dir_from_uv(uv);
    return normalize((wu.body_from_enu * vec4<f32>(ray_enu, 0.0)).xyz);
}

// High-frequency static/capillary micro-beads to pair with the stateful 512x320 rain_map_tex.
fn micro_bead_layer(g_uv: vec2<f32>, time_s: f32, wet: f32, air_eff: f32, vib: f32) -> vec3<f32> {
    let cell = g_uv * 72.0;
    let id = floor(cell);
    let lv = fract(cell) - vec2<f32>(0.5);
    let rnd = hash22(id);
    let center = (rnd - vec2<f32>(0.5)) * 0.58;
    let jitter = vec2<f32>(
        sin(time_s * 34.0 + rnd.x * 19.0),
        cos(time_s * 38.0 + rnd.y * 23.0),
    ) * (vib * 0.16);
    let delta = lv - center - jitter;
    let d = length(delta);
    let rad = mix(0.08, 0.19, fract(rnd.x * 7.1)) * clamp(wet * 1.15, 0.0, 1.0);
    let present = step(0.32 - 0.25 * clamp(wet, 0.0, 1.0), rnd.y);
    let inside = 1.0 - smoothstep(rad * 0.72, rad, d);
    // Tiny high-speed micro-streaks under airflow; negate slope.y to match rain_map_tex (+v down)
    let streak = smoothstep(20.0, 65.0, air_eff) * 0.12;
    let slope_raw = select(vec2<f32>(0.0), -normalize(delta + vec2<f32>(1.0e-4)) * (d / max(rad, 0.05)), d < rad);
    let slope = vec2<f32>(slope_raw.x, -slope_raw.y);
    return vec3<f32>(slope * present * (1.0 - streak), inside * present);
}

fn voronoi_crystal(p: vec2<f32>) -> vec2<f32> {
    let n = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let g = vec2<f32>(f32(x), f32(y));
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

fn ggx_spec(normal_g: vec3<f32>, light_g: vec3<f32>, view_g: vec3<f32>, rough: f32) -> f32 {
    let h = normalize(light_g + view_g);
    let ndh = max(dot(normal_g, h), 0.0);
    let ndv = max(dot(normal_g, view_g), 0.04);
    let a = rough * rough;
    let a2 = a * a;
    let d_den = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / max(PI * d_den * d_den, 1.0e-4);
    let fresnel = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);
    return min(d * fresnel * 0.35, 2.2);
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
    // Forward canopy angular tangent coordinates locked strictly to aircraft USD frame (+X right, +Y fwd, +Z up).
    if (ray_usd.y <= 0.05) {
        discard;
    }
    let inv_fwd = 1.0 / max(ray_usd.y, 0.25);
    let g_uv = vec2<f32>(ray_usd.x * inv_fwd, ray_usd.z * inv_fwd);

    let has_wiper = wu.windshield_geom.x > 0.5;
    let has_clear_view = wu.windshield_geom.y > 0.5;

    var wetness = clamp(wu.windshield_aod.x, 0.0, 1.0);
    var rime = clamp(wu.windshield_aod.y, 0.0, 1.0);
    var glaze = clamp(wu.windshield_ice.x, 0.0, 1.0);
    let defrost = clamp(wu.windshield_ice.y, 0.0, 1.0);
    let propwash = max(wu.windshield_ice.z, 0.0);
    let repellent = clamp(wu.windshield_flags.y, 0.0, 1.0);
    let clear_view_on = has_clear_view && wu.windshield_flags.x > 0.5;
    let time_s = wu.camera_alt_time.y;
    let air_eff = max(wu.camera_alt_time.w, propwash * 0.92);

    // 1. Defroster vent fan melt plume rising from lower left-center cowl
    if (defrost > 0.01) {
        let vent_d = length(vec2<f32>((g_uv.x + 0.08) * 1.15, (g_uv.y + 0.20) * 0.90));
        let melt_fan = 1.0 - smoothstep(0.14, 0.20 + 0.85 * defrost, vent_d + 0.07 * fbm2(g_uv * 11.0));
        rime *= (1.0 - melt_fan * 0.95);
        glaze *= (1.0 - melt_fan * 0.90);
    }

    // 2. Mechanical wiper blade & wake clearing ONLY when aircraft has_wiper == true
    var wiper_arm_alpha = 0.0;
    var wiper_ridge_wet = 0.0;
    let wake_str = clamp(wu.windshield_wiper.w, 0.0, 1.0);
    if (has_wiper && (wake_str > 0.02 || wu.windshield_wiper.y > 0.01)) {
        let pivot = vec2<f32>(-0.52, -0.36);
        let rel_p = g_uv - pivot;
        let r_p = length(rel_p);
        let ang_p = atan2(rel_p.y, rel_p.x);
        let theta_cur = wu.windshield_wiper.x;
        let arm_len = 0.88;
        if (r_p >= 0.16 && r_p <= arm_len && ang_p >= 0.06 && ang_p <= 1.62) {
            let ang_diff = clamp(abs(ang_p - theta_cur) / 1.54, 0.0, 1.0);
            let sweep_dir = wu.windshield_wiper.z;
            let behind = select(
                1.0 - ang_diff,
                select(1.0 - ang_diff, 1.0 - 0.45 * ang_diff, (ang_p - theta_cur) * sweep_dir < 0.0),
                abs(sweep_dir) > 0.1,
            );
            let wipe_clear = clamp(wake_str * (0.76 + 0.24 * behind), 0.0, 0.96);
            wetness *= (1.0 - wipe_clear);
        }
        if (ang_p >= 0.06 && ang_p <= 1.62 && abs(r_p - arm_len) < 0.016) {
            wiper_ridge_wet = (1.0 - abs(r_p - arm_len) / 0.016) * wake_str * 0.55;
        }
        let blade_dir = vec2<f32>(cos(theta_cur), sin(theta_cur));
        let blade_perp = vec2<f32>(-blade_dir.y, blade_dir.x);
        let proj_along = dot(rel_p, blade_dir);
        let proj_dist = abs(dot(rel_p, blade_perp));
        if (proj_along >= 0.14 && proj_along <= arm_len) {
            let rubber_w = select(0.0045, 0.0085, proj_along >= 0.26);
            wiper_arm_alpha = clamp(1.0 - smoothstep(rubber_w * 0.45, rubber_w, proj_dist), 0.0, 0.96);
        }
    }

    // 3. Heated Clear View Screen spinning disc ONLY when aircraft has_clear_view == true
    var cv_bezel_alpha = 0.0;
    var cv_sheen = 0.0;
    var cv_hub_alpha = 0.0;
    if (clear_view_on) {
        let cv_center = vec2<f32>(-0.12, 0.06);
        let d_cv = length(g_uv - cv_center);
        let r_disc = 0.185;
        if (d_cv < r_disc) {
            wetness *= 0.02;
            glaze *= 0.02;
            rime *= 0.02;
            let ang_cv = atan2(g_uv.y - cv_center.y, g_uv.x - cv_center.x);
            cv_sheen = 0.055 * pow(0.5 + 0.5 * sin(ang_cv * 2.0 + time_s * 38.0), 4.0) * smoothstep(0.03, r_disc, d_cv);
            cv_hub_alpha = 1.0 - smoothstep(0.008, 0.013, d_cv);
        }
        cv_bezel_alpha = 1.0 - smoothstep(0.0035, 0.0070, abs(d_cv - r_disc));
    }

    // 4. Sample stateful dynamic rain simulation texture (256x160 mapped over canopy UVs)
    // `R = nx*0.5+0.5`, `G = ny*0.5+0.5`, `B = drop_height`, `A = pooling_film`
    let rain_uv = vec2<f32>((g_uv.x + 0.88) / 1.76, (0.50 - g_uv.y) / 0.96);
    let in_bounds = rain_uv.x >= 0.0 && rain_uv.x <= 1.0 && rain_uv.y >= 0.0 && rain_uv.y <= 1.0;
    let rain_tex = select(
        vec4<f32>(0.5, 0.5, 0.0, 0.0),
        textureSampleLevel(rain_map_tex, backdrop_sampler, clamp(rain_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0),
        in_bounds,
    );
    let macro_slope = (rain_tex.rg - vec2<f32>(0.5)) * 2.0;
    let drop_h = rain_tex.b;
    let pool_film = clamp(rain_tex.a * wetness, 0.0, 1.0);
    let vib = clamp(wu.windshield_prop.y, 0.0, 1.0);
    let micro = micro_bead_layer(g_uv, time_s, wetness * (1.0 - drop_h * 0.65), air_eff, vib);

    // Combine macro dynamic droplets + fine capillary droplets for crystal-sharp lensing normals
    let comb_slope = macro_slope * (0.85 + 0.65 * drop_h) + micro.xy * (0.28 * wetness);
    let drop_presence = clamp(max(drop_h, micro.z * 0.72) * wetness + wiper_ridge_wet, 0.0, 1.0);

    // True Snell optical refraction (air -> water IOR 1.333); negate comb_slope.y (+v down -> -Z USD)
    let drop_norm = normalize(vec3<f32>(comb_slope.x * 1.15, -0.78, -comb_slope.y * 1.15));
    let refract_ray = refract(vec3<f32>(0.0, 1.0, 0.0), drop_norm, 1.0 / 1.333);
    var refract_uv = vec2<f32>(refract_ray.x, -refract_ray.z) * (0.105 * drop_presence * (1.0 + 0.45 * drop_h));

    // Only pooled film and bumpy SLD glaze ice blur the backdrop; discrete droplets stay razor-sharp refractive lenses!
    var blur_rad = pool_film * (0.011 * (1.0 - 0.60 * repellent)) * (1.0 - 0.75 * smoothstep(0.15, 0.65, drop_h));

    var glaze_spec = 0.0;
    if (glaze > 0.01) {
        let p_glaze = g_uv * 24.0 + vec2<f32>(time_s * 0.03, 0.0);
        let g_n = fbm2(p_glaze);
        let gx = fbm2(p_glaze + vec2<f32>(0.08, 0.0)) - g_n;
        let gy = fbm2(p_glaze + vec2<f32>(0.0, 0.08)) - g_n;
        let sld_mask = clamp(glaze * (0.55 + 0.45 * g_n), 0.0, 1.0);
        refract_uv += vec2<f32>(gx, gy) * (0.22 * sld_mask);
        blur_rad += 0.010 * sld_mask;
        glaze_spec = pow(clamp(length(vec2<f32>(gx, gy)) * 9.5, 0.0, 1.0), 1.4) * sld_mask;
    }

    if (blur_rad <= 0.00035
        && length(refract_uv) <= 0.00018
        && drop_presence <= 0.01
        && rime <= 0.01
        && wiper_arm_alpha <= 0.01
        && cv_bezel_alpha <= 0.01
        && cv_hub_alpha <= 0.01
        && cv_sheen <= 0.002)
    {
        discard;
    }

    var bg_linear = backdrop_bokeh_refracted(v_in.uv, refract_uv, blur_rad);

    // Optical thin-meniscus TIR outline + bottom lens caustic + crisp GGX sun/sky specular highlight
    let daylight = max(wu.sun_dim_flash.w, 0.14);
    let sun_dir_g = normalize((wu.body_from_enu * vec4<f32>(normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001)), 0.0)).xyz);
    let slope_mag = length(comb_slope);
    let meniscus_rim = smoothstep(0.28, 0.85, slope_mag) * smoothstep(0.08, 0.32, drop_presence);
    let tir_dark = clamp(meniscus_rim * 0.22 * (1.0 - smoothstep(0.0, 0.65, -comb_slope.y)), 0.0, 0.24);
    let bottom_caustic = smoothstep(0.25, 0.90, comb_slope.y) * smoothstep(0.15, 0.65, drop_presence) * 0.22 * daylight;
    let spec_ggx = ggx_spec(drop_norm, sun_dir_g, -ray_usd, 0.045) * 0.45 * smoothstep(0.08, 0.45, drop_presence);
    let rim_glint = smoothstep(0.45, 0.95, max(-comb_slope.y, 0.0)) * smoothstep(0.12, 0.60, drop_presence) * 0.26;

    bg_linear = bg_linear * (1.0 - tir_dark) + vec3<f32>(0.90, 0.95, 1.0) * ((spec_ggx + rim_glint + wiper_ridge_wet * 0.45) * daylight + bottom_caustic);

    if (glaze > 0.01) {
        let ice_scatter = vec3<f32>(0.76, 0.85, 0.95) * max(daylight, 0.16);
        bg_linear = mix(bg_linear, ice_scatter, clamp(glaze * 0.20, 0.0, 0.25)) + vec3<f32>(0.90, 0.95, 1.0) * (glaze_spec * 0.42 * daylight);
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

    // 6. Overlay equipped hardware (Clear View Screen bezel/hub or wiper arm)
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

    return vec4<f32>(encode_target(tone_compress(bg_linear)), 1.0);
}
