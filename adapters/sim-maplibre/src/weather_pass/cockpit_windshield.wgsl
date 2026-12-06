// Photorealistic aircraft-locked 3D cockpit windshield rain, rivulet, frost & hardware optics:
// - Hybrid smooth C^2 metaball + 8-point spline `rain_map_tex` (640x400: R=phi, G=cleared_wake,
//   B/A=flow) combined with 2 native-screen-pixel analytical droplet octaves (`fwidth` AA).
// - True converging liquid lens Snell optics (IOR = 1.333): chromatic backdrop refraction,
//   wide-angle inverted sky-vs-ground internal lensing, crisp ~1px dark Fresnel/TIR contact rim,
//   pinpoint GGX specular catchlights, and crystal-clear swept rivulet/wiper tracks vs mist.
// - Aircraft-gated mechanical wiper & Clear View Screen in unified canopy coordinates.

@group(0) @binding(1) var backdrop_sampler: sampler;
@group(1) @binding(0) var backdrop_tex: texture_2d<f32>;
@group(1) @binding(1) var rain_map_tex: texture_2d<f32>;

const WINDSHIELD_U_SPAN: f32 = 1.50;
const WINDSHIELD_V_SPAN: f32 = 0.94;
const WIPER_PIVOT_G: vec2<f32> = vec2<f32>(-0.40, -0.32);
const WIPER_INNER_G: f32 = 0.11;
const WIPER_ARM_LEN_G: f32 = 0.80;
const CV_CENTER_G: vec2<f32> = vec2<f32>(-0.12, 0.05);
const CV_RADIUS_G: f32 = 0.175;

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
    let z_glass = clamp(near_m / cutoff_m, 0.01, 0.99);
    var v_out: GlassVertexOut;
    v_out.clip = vec4<f32>(p, z_glass, 1.0);
    v_out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return v_out;
}

fn canopy_angular_uv(ray_usd: vec3<f32>) -> vec2<f32> {
    let horiz = max(length(ray_usd.xy), 0.05);
    return vec2<f32>(atan2(ray_usd.x, ray_usd.y), atan2(ray_usd.z, horiz));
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

// Physical converging lens refraction with chromatic dispersion and subtle damp-mist bokeh only
// on undisturbed stagnant film (zero blur inside clear droplets or swept tracks).
fn backdrop_refracted(uv: vec2<f32>, refract_uv: vec2<f32>, mist_blur: f32) -> vec3<f32> {
    let base_uv = clamp(uv + refract_uv, vec2<f32>(0.0025), vec2<f32>(0.9975));
    let disp = refract_uv * 0.055;
    if (mist_blur <= 0.00025) {
        let r = sample_backdrop_linear(base_uv + disp).r;
        let g = sample_backdrop_linear(base_uv).g;
        let b = sample_backdrop_linear(base_uv - disp).b;
        return vec3<f32>(r, g, b);
    }
    var acc = vec3<f32>(0.0);
    let golden_angle = 2.39996323;
    for (var i = 0; i < 12; i++) {
        let fi = f32(i) + 0.5;
        let rad = sqrt(fi / 12.0) * mist_blur;
        let theta = fi * golden_angle;
        let sample_uv = base_uv + vec2<f32>(cos(theta), sin(theta)) * rad;
        let r = sample_backdrop_linear(sample_uv + disp).r;
        let g = sample_backdrop_linear(sample_uv).g;
        let b = sample_backdrop_linear(sample_uv - disp).b;
        acc += vec3<f32>(r, g, b);
    }
    return acc / 12.0;
}

// Analytical wide-angle sky/horizon/ground radiance along refracted ENU ray so hemispherical
// water lenses capture realistic inverted world sky-caustic & dark-ground refraction even
// against flat overcast cloud decks.
fn env_radiance_enu(dir_enu: vec3<f32>) -> vec3<f32> {
    let daylight = clamp(wu.sun_dim_flash.w, 0.04, 1.0);
    let overcast = clamp(wu.precip_params.w, 0.0, 0.92);
    let fog_lin = max(wu.fog_color_ext.rgb, vec3<f32>(0.04));
    let z = clamp(dir_enu.z, -1.0, 1.0);
    let zenith_sky = mix(vec3<f32>(0.26, 0.44, 0.72) * daylight, fog_lin * 1.18, 0.55 + 0.40 * overcast);
    let horizon_sky = fog_lin * mix(0.95, 1.08, daylight);
    let sky = mix(horizon_sky, zenith_sky, smoothstep(0.0, 0.55, max(z, 0.0)));
    let ground_wet = vec3<f32>(0.055, 0.095, 0.052) * max(daylight, 0.08) * (1.0 - 0.35 * overcast);
    let ground = mix(horizon_sky * 0.78, ground_wet, smoothstep(0.02, 0.35, max(-z, 0.0)));
    return select(ground, sky, z >= 0.0);
}

// Organic native-resolution analytical sessile droplet octave: returns
// (outward_slope_x, outward_slope_y, fill_mask, contact_rim_mask).
fn analytical_drop_layer(
    p: vec2<f32>,
    grid: f32,
    rad_range: vec2<f32>,
    density: f32,
    clear_supp: f32,
    vib: f32,
    time_s: f32,
    skew_dir: vec2<f32>,
) -> vec4<f32> {
    let sp = p * grid;
    let id = floor(sp);
    let lv = fract(sp) - vec2<f32>(0.5);
    let rnd = hash22(id + vec2<f32>(grid * 0.13, grid * 0.37));
    if (rnd.y > density * (1.0 - clear_supp * 0.98)) {
        return vec4<f32>(0.0);
    }
    let jitter = vec2<f32>(
        sin(time_s * 36.0 + rnd.x * 23.0),
        cos(time_s * 41.0 + rnd.y * 29.0),
    ) * (vib * 0.05);
    // Keep drop centers and perturbed radii strictly inside [-0.43, +0.43] so no droplet ever
    // touches a grid cell boundary, and use continuous p-space derivatives (never fract jumps).
    let center = (rnd - vec2<f32>(0.5)) * 0.42 + jitter;
    let d_raw = lv - center;
    let skew_mag = clamp(length(skew_dir), 0.0, 0.85);
    let skew_n = skew_dir / max(skew_mag, 1.0e-4);
    let para = dot(d_raw, skew_n);
    let perp = d_raw - skew_n * para;
    let d_vec = perp + skew_n * (para / (1.0 + 0.45 * skew_mag));

    let ang = atan2(d_vec.y, d_vec.x);
    let organic = 1.0 + 0.09 * sin(ang * 3.0 + rnd.x * 19.0) + 0.05 * cos(ang * 2.0 - rnd.y * 13.0);
    let sag = 1.0 - 0.07 * clamp(d_vec.y / max(rad_range.y, 0.05), -1.0, 1.0);
    let dist = length(d_vec) / (organic * sag);
    let rad = min(mix(rad_range.x, rad_range.y, fract(rnd.x * 11.3)), 0.175);
    let px_cell = clamp(length(fwidth(p)) * grid * 1.10, 0.012, 0.14);
    let fill = 1.0 - smoothstep(rad - px_cell, rad + px_cell, dist);
    if (fill <= 0.002) {
        return vec4<f32>(0.0);
    }
    let rim = smoothstep(rad * 0.68, rad * 0.92, dist) * (1.0 - smoothstep(rad - px_cell * 0.6, rad + px_cell * 1.1, dist));
    let u = clamp(dist / max(rad, 0.04), 0.0, 1.0);
    let slope_mag = u * (0.65 + 0.55 * u * u) * fill;
    let n2 = d_vec / max(length(d_vec), 1.0e-4);
    return vec4<f32>(n2.x * slope_mag, -n2.y * slope_mag, fill, rim);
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
    return min(d * fresnel * 0.40, 3.0);
}

struct GlassState {
    wetness: f32,
    rime: f32,
    glaze: f32,
    wiper_arm_alpha: f32,
    wiper_edge_beads: f32,
    wiper_swept: f32,
    cv_bezel_alpha: f32,
    cv_hub_alpha: f32,
    cv_sheen: f32,
};

fn evaluate_glass_hardware(g_uv: vec2<f32>, time_s: f32) -> GlassState {
    var st: GlassState;
    st.wetness = clamp(wu.windshield_aod.x, 0.0, 1.0);
    st.rime = clamp(wu.windshield_aod.y, 0.0, 1.0);
    st.glaze = clamp(wu.windshield_ice.x, 0.0, 1.0);
    st.wiper_arm_alpha = 0.0;
    st.wiper_edge_beads = 0.0;
    st.wiper_swept = 0.0;
    st.cv_bezel_alpha = 0.0;
    st.cv_hub_alpha = 0.0;
    st.cv_sheen = 0.0;

    let defrost = clamp(wu.windshield_ice.y, 0.0, 1.0);
    if (defrost > 0.01) {
        let vent_d = length(vec2<f32>((g_uv.x + 0.08) * 1.15, (g_uv.y + 0.20) * 0.90));
        let melt_fan = 1.0 - smoothstep(0.14, 0.20 + 0.85 * defrost, vent_d + 0.07 * fbm2(g_uv * 11.0));
        st.rime *= (1.0 - melt_fan * 0.95);
        st.glaze *= (1.0 - melt_fan * 0.90);
    }

    let has_wiper = wu.windshield_geom.x > 0.5;
    let wake_str = clamp(wu.windshield_wiper.w, 0.0, 1.0);
    if (has_wiper && (wake_str > 0.02 || wu.windshield_wiper.y > 0.01)) {
        let rel_p = g_uv - WIPER_PIVOT_G;
        let r_p = length(rel_p);
        let ang_p = atan2(rel_p.y, rel_p.x);
        let theta_cur = wu.windshield_wiper.x;
        if (r_p >= WIPER_INNER_G && r_p <= WIPER_ARM_LEN_G && ang_p >= 0.08 && ang_p <= 1.56) {
            let ang_diff = clamp(abs(ang_p - theta_cur) / 1.48, 0.0, 1.0);
            let wipe_clear = clamp(wake_str * (0.86 + 0.14 * (1.0 - ang_diff)), 0.0, 0.97);
            st.wetness *= (1.0 - wipe_clear);
            st.wiper_swept = wipe_clear;
        }
        if (ang_p >= 0.08 && ang_p <= 1.56) {
            let edge_band = abs(r_p - WIPER_ARM_LEN_G);
            let beaded = smoothstep(0.54, 0.86, noise2(vec2<f32>(ang_p * 42.0, r_p * 80.0)));
            let outer_push = (1.0 - smoothstep(0.0, 0.011, edge_band)) * wake_str * beaded;
            st.wiper_edge_beads = outer_push * 0.72;
        }
        let blade_dir = vec2<f32>(cos(theta_cur), sin(theta_cur));
        let blade_perp = vec2<f32>(-blade_dir.y, blade_dir.x);
        let proj_along = dot(rel_p, blade_dir);
        let proj_dist = abs(dot(rel_p, blade_perp));
        if (proj_along >= 0.06 && proj_along <= WIPER_ARM_LEN_G) {
            let half_w = select(0.0042, 0.0068, proj_along < 0.24);
            let aa_arm = max(fwidth(proj_dist), 0.0014);
            st.wiper_arm_alpha = 1.0 - smoothstep(half_w - aa_arm, half_w + aa_arm, proj_dist);
        }
    }

    let has_cv = wu.windshield_geom.y > 0.5;
    if (has_cv && wu.windshield_flags.x > 0.5) {
        let d_cv = length(g_uv - CV_CENTER_G);
        if (d_cv < CV_RADIUS_G) {
            st.wetness *= 0.015;
            st.glaze *= 0.015;
            st.rime *= 0.015;
            st.wiper_swept = max(st.wiper_swept, 0.98);
            let ang_cv = atan2(g_uv.y - CV_CENTER_G.y, g_uv.x - CV_CENTER_G.x);
            st.cv_sheen = 0.045 * pow(0.5 + 0.5 * sin(ang_cv * 2.0 + time_s * 38.0), 4.0) * smoothstep(0.03, CV_RADIUS_G, d_cv);
            st.cv_hub_alpha = 1.0 - smoothstep(0.007, 0.012, d_cv);
        }
        st.cv_bezel_alpha = 1.0 - smoothstep(0.0030, 0.0060, abs(d_cv - CV_RADIUS_G));
    }
    return st;
}

fn shade_windshield_glass(
    screen_uv: vec2<f32>,
    ray_usd: vec3<f32>,
    ray_enu: vec3<f32>,
    glass_n_body: vec3<f32>,
    g_uv: vec2<f32>,
) -> vec4<f32> {
    let time_s = wu.camera_alt_time.y;
    let hw = evaluate_glass_hardware(g_uv, time_s);
    let wetness = hw.wetness;
    let rime = hw.rime;
    let glaze = hw.glaze;
    let repellent = clamp(wu.windshield_flags.y, 0.0, 1.0);
    let air_eff = max(wu.camera_alt_time.w, max(wu.windshield_ice.z, 0.0) * 0.92);
    let vib = clamp(wu.windshield_prop.y, 0.0, 1.0);

    // Map canopy angular coords to rain_map_tex (mirror-wrapping side panes cleanly).
    let u_raw = 0.5 + g_uv.x / WINDSHIELD_U_SPAN;
    let u_wrap = abs(fract(u_raw * 0.5) * 2.0 - 1.0);
    let v_clamped = clamp(0.5 - g_uv.y / WINDSHIELD_V_SPAN, 0.01, 0.99);
    let rain_uv = vec2<f32>(u_wrap, v_clamped);
    let texel = vec2<f32>(1.0 / 640.0, 1.0 / 400.0);

    let center_tex = textureSampleLevel(rain_map_tex, backdrop_sampler, rain_uv, 0.0);
    let phi_l = textureSampleLevel(rain_map_tex, backdrop_sampler, clamp(rain_uv - vec2<f32>(texel.x, 0.0), vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
    let phi_r = textureSampleLevel(rain_map_tex, backdrop_sampler, clamp(rain_uv + vec2<f32>(texel.x, 0.0), vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
    let phi_u = textureSampleLevel(rain_map_tex, backdrop_sampler, clamp(rain_uv - vec2<f32>(0.0, texel.y), vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
    let phi_d = textureSampleLevel(rain_map_tex, backdrop_sampler, clamp(rain_uv + vec2<f32>(0.0, texel.y), vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;

    // Domain-warp only inside active droplets so empty clear glass never picks up contours.
    let pin_mask = smoothstep(0.12, 0.34, center_tex.r);
    let pin_warp = (fbm2(g_uv * 92.0) - 0.5) * 0.036 * pin_mask;
    let phi = clamp(center_tex.r + pin_warp, 0.0, 1.0);
    let grad_phi = vec2<f32>(phi_r - phi_l, phi_d - phi_u);
    let clear_track = max(center_tex.g, hw.wiper_swept);
    let local_flow = (center_tex.ba - vec2<f32>(0.5)) * 2.0;

    // Extract razor-sharp native-pixel metaball drops & delicate meandering rivulets.
    let iso = mix(0.27, 0.21, clamp(wetness, 0.0, 1.0));
    let aa_phi = clamp(max(length(fwidth(g_uv)) * 12.0, 0.012), 0.012, 0.045);
    let edge_water = hw.wiper_edge_beads * 0.35;
    let macro_fill = clamp(smoothstep(iso - aa_phi, iso + aa_phi, phi + edge_water) * smoothstep(0.02, 0.18, wetness), 0.0, 1.0);
    let macro_rim = smoothstep(iso - aa_phi * 1.15, iso + aa_phi * 0.65, phi + edge_water)
        * (1.0 - smoothstep(iso + 0.025, iso + 0.088, phi + edge_water));
    let mirror_sign = select(1.0, -1.0, fract(u_raw * 0.5) >= 0.5);
    let thickness_scale = 2.4 * (0.55 + 0.45 * smoothstep(0.22, 0.65, center_tex.r));
    let macro_slope = vec2<f32>(-grad_phi.x * mirror_sign, -grad_phi.y) * thickness_scale;

    // On curved side panes (e.g. P-38G SideWindowLeft/Right), steer micro-droplet stretch aft along side fuselage.
    let on_side = smoothstep(0.45, 0.85, abs(glass_n_body.x));
    let side_aft = vec2<f32>(sign(g_uv.x) * on_side * clamp(air_eff / 35.0, 0.0, 0.9), -0.35);
    let micro_flow = mix(vec2<f32>(local_flow.x, -local_flow.y), side_aft, on_side);

    // Subtle edge water pooling near A-pillars & brow/cowl seams.
    let edge_pool = smoothstep(0.42, 0.76, abs(g_uv.x)) * 0.14;
    let damp_density = clamp(wetness * 0.85 + edge_pool, 0.0, 0.95);
    let med_layer = analytical_drop_layer(
        g_uv,
        46.0,
        vec2<f32>(0.08, 0.21) * (0.65 + 0.45 * wetness),
        0.48 * damp_density,
        clear_track * 0.90,
        vib,
        time_s,
        micro_flow * 0.65,
    );
    let fine_layer = analytical_drop_layer(
        g_uv + vec2<f32>(0.37, 0.19),
        124.0,
        vec2<f32>(0.09, 0.22) * (0.72 + 0.35 * wetness),
        0.62 * clamp(wetness * 1.15, 0.0, 0.95),
        clear_track * 0.96,
        vib,
        time_s,
        micro_flow * 0.40,
    );

    // Combine layers with sharpest dominating locally so beads never muddy into uniform grey film.
    let drop_fill = max(macro_fill, max(med_layer.z, fine_layer.z * 0.85));
    let drop_rim = max(macro_rim * 0.95, max(med_layer.w, fine_layer.w * 0.72));
    var dome_slope = macro_slope * macro_fill;
    if (med_layer.z > macro_fill * 0.5) {
        dome_slope = mix(dome_slope, med_layer.xy, med_layer.z * (1.0 - 0.65 * macro_fill));
    }
    if (fine_layer.z > max(macro_fill, med_layer.z) * 0.4) {
        dome_slope += fine_layer.xy * (0.65 * (1.0 - macro_fill));
    }
    let slope_len = length(dome_slope);
    let clamped_slope = select(dome_slope, dome_slope / max(slope_len, 1.0) * 1.15, slope_len > 1.15);

    // Thin stagnant condensation/mist only on unswept undisturbed glass (cleared sharply behind rivulets & wipers!).
    let stagnant_mist = clamp((wetness * 0.42 + edge_pool) * (1.0 - clear_track * 0.92) * (1.0 - drop_fill * 0.95) * (1.0 - 0.5 * repellent), 0.0, 0.45);
    var refract_uv = -clamped_slope * (0.048 * clamp(drop_fill, 0.0, 1.0) * (1.0 + 0.35 * macro_fill));
    var mist_blur = stagnant_mist * 0.0052;
    var glaze_spec = 0.0;
    if (glaze > 0.01) {
        let p_glaze = g_uv * 24.0 + vec2<f32>(time_s * 0.03, 0.0);
        let g_n = fbm2(p_glaze);
        let gx = fbm2(p_glaze + vec2<f32>(0.08, 0.0)) - g_n;
        let gy = fbm2(p_glaze + vec2<f32>(0.0, 0.08)) - g_n;
        let sld_mask = clamp(glaze * (0.55 + 0.45 * g_n), 0.0, 1.0);
        refract_uv += vec2<f32>(gx, gy) * (0.18 * sld_mask);
        mist_blur += 0.0095 * sld_mask;
        glaze_spec = pow(clamp(length(vec2<f32>(gx, gy)) * 9.5, 0.0, 1.0), 1.4) * sld_mask;
    }

    if (mist_blur <= 0.00025
        && drop_fill <= 0.015
        && drop_rim <= 0.015
        && rime <= 0.01
        && glaze <= 0.01
        && hw.wiper_arm_alpha <= 0.01
        && hw.cv_bezel_alpha <= 0.01
        && hw.cv_hub_alpha <= 0.01
        && hw.cv_sheen <= 0.002)
    {
        discard;
    }

    let bg_local = backdrop_refracted(screen_uv, refract_uv, mist_blur);

    // Wide-angle Snell hemisphere lensing weighted by Fresnel & real background brightness so
    // droplets refract dark scenery/night scenes authentically instead of glowing bright white.
    let enu_up = vec3<f32>(0.0, 0.0, 1.0);
    let cam_right = normalize(cross(ray_enu, enu_up));
    let cam_up = normalize(cross(cam_right, ray_enu));
    let refr_dir_enu = normalize(ray_enu - clamped_slope.x * 0.52 * cam_right + clamped_slope.y * 0.52 * cam_up);
    let lens_env = env_radiance_enu(refr_dir_enu);
    let daylight = max(wu.sun_dim_flash.w, 0.06);
    let night_dim = 1.0 - clamp(wu.windshield_flags.w, 0.0, 0.92);
    let bg_lum = dot(bg_local, vec3<f32>(0.2126, 0.7152, 0.0722));
    let env_weight = clamp(drop_fill * min(slope_len * 0.24, 0.28) * night_dim * (0.35 + 0.65 * clamp(bg_lum * 2.2, 0.0, 1.0)), 0.0, 0.30);
    let bottom_caustic = smoothstep(0.28, 0.92, clamped_slope.y) * smoothstep(0.32, 0.78, center_tex.r) * macro_fill * 0.14 * daylight * night_dim;
    let bg_refracted = mix(bg_local, lens_env, env_weight) + lens_env * bottom_caustic;

    // Crisp ~1px dark TIR/Fresnel grazing contact border + pinpoint GGX specular dot.
    let cam_up_body = normalize((wu.body_from_enu * vec4<f32>(cam_up, 0.0)).xyz);
    let cam_right_body = normalize((wu.body_from_enu * vec4<f32>(cam_right, 0.0)).xyz);
    let sun_dir_g = normalize((wu.body_from_enu * vec4<f32>(normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001)), 0.0)).xyz);
    let dome_n_g = normalize(-ray_usd + clamped_slope.x * cam_right_body - clamped_slope.y * cam_up_body);

    let rim_dark = clamp(drop_rim * (0.40 - 0.12 * clamp(-clamped_slope.y, -0.5, 0.5)) * (0.35 + 0.65 * clamp(bg_lum * 2.4, 0.0, 1.0)), 0.0, 0.42);
    let sky_lobe_g = normalize(sun_dir_g * 0.55 + vec3<f32>(0.0, 0.12, 0.82));
    let zenith_lobe_g = normalize(vec3<f32>(-0.18, 0.25, 0.95));
    let spec_pinpoint = (ggx_spec(dome_n_g, sky_lobe_g, -ray_usd, 0.024)
        + ggx_spec(dome_n_g, zenith_lobe_g, -ray_usd, 0.032) * 0.55)
        * smoothstep(0.18, 0.68, drop_fill);

    var out_linear = bg_refracted * (1.0 - rim_dark)
        + vec3<f32>(0.95, 0.98, 1.0) * (spec_pinpoint * 0.52 * max(daylight, 0.08));

    if (glaze > 0.01) {
        let ice_scatter = vec3<f32>(0.76, 0.85, 0.95) * max(daylight, 0.16);
        out_linear = mix(out_linear, ice_scatter, clamp(glaze * 0.22, 0.0, 0.28))
            + vec3<f32>(0.92, 0.96, 1.0) * (glaze_spec * 0.44 * max(daylight, 0.16));
    }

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
        out_linear = mix(out_linear, frost_col, frost_alpha);
    }

    if (hw.cv_sheen > 0.001) {
        out_linear += vec3<f32>(0.80, 0.88, 1.0) * hw.cv_sheen * max(daylight, 0.25);
    }
    if (hw.cv_bezel_alpha > 0.01 || hw.cv_hub_alpha > 0.01) {
        let metal = vec3<f32>(0.18, 0.20, 0.24) * max(daylight, 0.20);
        out_linear = mix(out_linear, metal, clamp(max(hw.cv_bezel_alpha, hw.cv_hub_alpha), 0.0, 0.95));
    }
    if (hw.wiper_arm_alpha > 0.01) {
        let blade = vec3<f32>(0.022, 0.025, 0.030) * max(daylight, 0.18);
        out_linear = mix(out_linear, blade, hw.wiper_arm_alpha);
    }

    let active_alpha = clamp(
        max(
            max(drop_fill + drop_rim, stagnant_mist * 0.72),
            max(max(glaze * 0.85, rime), max(hw.wiper_arm_alpha, max(hw.cv_bezel_alpha, hw.cv_hub_alpha))),
        ),
        0.0,
        1.0,
    );
    // Avoid darkening already tone-mapped backdrop pixels; softly compress only HDR specular peaks.
    let soft_peak = out_linear / (vec3<f32>(1.0) + max(out_linear - vec3<f32>(0.88), vec3<f32>(0.0)));
    return vec4<f32>(encode_target(soft_peak), active_alpha);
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
    let ray_enu = ray_dir_from_uv(v_in.uv);
    let ray_usd = normalize((wu.body_from_enu * vec4<f32>(ray_enu, 0.0)).xyz);
    if (ray_usd.y <= 0.05) {
        discard;
    }
    let tilt = max(wu.windshield_geom.w, 0.35);
    let n_body = normalize(vec3<f32>(0.0, sin(tilt), cos(tilt)));
    let g_uv = canopy_angular_uv(ray_usd);
    return shade_windshield_glass(v_in.uv, ray_usd, ray_enu, n_body, g_uv);
}
