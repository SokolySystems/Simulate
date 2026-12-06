// Depth-aware Beer-Lambert atmospheric extinction, cloud-base IFR breakout,
// volumetric world composition, and 3D physical runway/approach/PAPI lights.

fn scene_ground_dist_m(ray_dir: vec3<f32>, clip_xy: vec2<f32>) -> vec2<f32> {
    if (!USE_DEPTH_TEXTURE) {
        let horizon = earth_horizon_dist(ray_dir);
        let hit = select(0.0, 1.0, ray_dir.z < -0.0005);
        return vec2<f32>(horizon, hit);
    }
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let pix = clamp(vec2<i32>(floor(clip_xy)), vec2<i32>(0), max(dims - vec2<i32>(1), vec2<i32>(0)));
    let d_val = load_scene_depth(pix);
    if (d_val <= 1.0e-7) {
        return vec2<f32>(120000.0, 0.0);
    }
    let uv = clip_xy / max(wu.runway_c.zw, vec2<f32>(1.0, 1.0));
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d_val, 1.0);
    let p_h = wu.inv_view_proj * ndc;
    let t_hit = length(p_h.xyz / max(abs(p_h.w), 1.0e-6));
    return vec2<f32>(clamp(t_hit, 0.05, 120000.0), 1.0);
}

struct WorldVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_world(@builtin(vertex_index) vid: u32) -> WorldVertexOut {
    let pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = pos[vid % 3u];
    var v_out: WorldVertexOut;
    v_out.clip = vec4<f32>(p, 0.5, 1.0);
    v_out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return v_out;
}

fn fog_extinction_and_color(ray_dir: vec3<f32>, dist_m: f32, hit_terrain: f32) -> vec4<f32> {
    let vis = max(wu.fog_color_ext.w, 65.0);
    let sigma_vis = 3.0 / vis;
    let cam_msl = wu.camera_alt_time.x;
    let p_end = ray_dir * min(dist_m, 45000.0);
    let end_msl = local_msl_at(p_end);
    let mid_msl = 0.5 * (cam_msl + end_msl);

    // Surface fog/snow concentrates below ~1,400 m (or cloud base) and clears rapidly aloft.
    let fog_scale_h = max(1400.0, cam_msl + 300.0);
    let alt_atten = mix(exp(-max(mid_msl, 0.0) / fog_scale_h), 1.0, 0.25);
    let clear_sky_fade = select(1.0, smoothstep(-0.08, 0.14, -ray_dir.z), hit_terrain < 0.5 && vis > 25000.0);
    let path_len = select(min(dist_m, 28000.0), dist_m, hit_terrain > 0.5);
    var tau_vis = path_len * sigma_vis * alt_atten * clear_sky_fade;

    // Cloud-base IMC immersion surges cleanly inside the deck and clears sharply below base_m.
    let imc = clamp(wu.precip_params.z, 0.0, 1.0);
    if (imc > 0.01) {
        let sigma_cloud = 0.0065 * imc;
        tau_vis += min(path_len, 1800.0) * sigma_cloud;
    }
    let aod_haze = clamp(wu.windshield_aod.z * 0.000018, 0.0, 0.0003) * min(path_len, 35000.0);
    tau_vis += aod_haze;

    let alpha = clamp(1.0 - exp(-tau_vis), 0.0, 0.96);
    let daylight = clamp(wu.sun_dim_flash.w, 0.0, 1.2);
    let night = wu.windshield_flags.w;
    let sun_dir = normalize(wu.sun_dim_flash.xyz + vec3<f32>(0.0, 0.0, 0.001));
    let sun_glow = pow(max(dot(ray_dir, sun_dir), 0.0), 4.0) * 0.18 * daylight;

    let day_fog = wu.fog_color_ext.rgb * max(daylight, 0.14) + vec3<f32>(sun_glow);
    let night_base = vec3<f32>(0.014, 0.019, 0.030);
    var col = mix(day_fog, night_base, night);

    // Warm airport/runway light bounce on overcast base and nearby night snow fog.
    if (wu.runway_a.x > 0.5 && night > 0.15) {
        let rwy_mid = 0.5 * (wu.runway_a.yzw + wu.runway_b.xyz);
        let horiz_d = length(rwy_mid.xy);
        let prox = exp(-horiz_d / 3200.0);
        let sky_glow = wu.runway_c.x * night * prox * 0.065;
        col += vec3<f32>(1.0, 0.72, 0.42) * sky_glow;
    }

    col += vec3<f32>(0.52, 0.66, 0.95) * (wu.wind_cam.w * 0.40);
    return vec4<f32>(col, alpha);
}

@fragment
fn fs_world(v_in: WorldVertexOut) -> @location(0) vec4<f32> {
    let ray_dir = ray_dir_from_uv(v_in.uv);
    let gd = scene_ground_dist_m(ray_dir, v_in.clip.xy);
    let t_ground = gd.x;
    let hit_terrain = gd.y;
    // Strict cabin interior exclusion: never draw world fog/clouds over cockpit geometry (< 2.2 m).
    if (hit_terrain > 0.5 && t_ground < 2.2) {
        discard;
    }

    let clouds = eval_cloud_layers(ray_dir, t_ground, v_in.clip.xy);
    let storms = eval_storm_cells(ray_dir, t_ground, v_in.clip.xy);
    let cane = eval_hurricane_eyewall(ray_dir, t_ground, v_in.clip.xy);

    // Premultiplied front-to-back over composition of clouds -> storms -> hurricane -> Beer-Lambert fog.
    let sc_rgb = storms.rgb + clouds.rgb * (1.0 - storms.a);
    let sc_a = storms.a + clouds.a * (1.0 - storms.a);
    let vol_premul = cane.rgb + sc_rgb * (1.0 - cane.a);
    let vol_a = cane.a + sc_a * (1.0 - cane.a);

    let fog = fog_extinction_and_color(ray_dir, t_ground, hit_terrain);
    let final_premul = fog.rgb * fog.a + vol_premul * (1.0 - fog.a);
    let final_a = clamp(fog.a + vol_a * (1.0 - fog.a), 0.0, 0.99);
    if (final_a <= 0.003) {
        discard;
    }
    let out_rgb = tone_compress(final_premul / max(final_a, 1.0e-4));
    return vec4<f32>(encode_target(out_rgb), final_a);
}

// -----------------------------------------------------------------------------
// Physical 3D Runway, MALSR Approach, Sequenced Rabbit & 4-Box PAPI Lighting
// -----------------------------------------------------------------------------

struct LightVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) dist_m: f32,
    @location(3) halo_boost: f32,
};

@vertex
fn vs_lights(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> LightVertexOut {
    var v_out: LightVertexOut;
    v_out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
    v_out.uv = vec2<f32>(0.0);
    v_out.color = vec3<f32>(0.0);
    v_out.dist_m = 99999.0;
    v_out.halo_boost = 0.0;

    if (wu.runway_a.x < 0.5 || wu.runway_c.x <= 0.01) {
        return v_out;
    }

    let thr = wu.runway_a.yzw;
    let far = wu.runway_b.xyz;
    let delta = far - thr;
    let rwy_len = max(length(delta.xy), 400.0);
    let fwd = delta / max(length(delta), 1.0);
    let right = normalize(vec3<f32>(fwd.y, -fwd.x, 0.0));
    let half_w = max(wu.runway_b.w * 0.5, 10.0);
    let cam_dist_approx = length(thr);
    if (cam_dist_approx > 22000.0) {
        return v_out;
    }

    var pos_enu = thr;
    var light_col = vec3<f32>(1.0, 0.94, 0.80);
    var radius_scale = 1.0;

    if (iid < 45u) {
        // 9 MALSR / ALSF-2 approach light bars (-60m .. -540m before threshold)
        let row = iid / 5u;
        let col_i = f32(iid % 5u) - 2.0;
        let s = -60.0 - f32(row) * 60.0;
        pos_enu = thr + fwd * s + right * (col_i * 2.2) + vec3<f32>(0.0, 0.0, 0.9);
        light_col = vec3<f32>(1.0, 0.93, 0.78) * 1.15;
    } else if (iid < 53u) {
        // 300 m decision crossbar wingbars
        let k = iid - 45u;
        let side = select(-1.0, 1.0, k >= 4u);
        let step_lat = f32(k % 4u) + 1.0;
        pos_enu = thr + fwd * (-300.0) + right * (side * (6.5 + step_lat * 2.8)) + vec3<f32>(0.0, 0.0, 0.9);
        light_col = vec3<f32>(1.0, 0.95, 0.82) * 1.15;
    } else if (iid < 63u) {
        // Sequenced flashing "rabbit" strobes racing toward threshold at ~2 Hz
        let idx = iid - 53u;
        let s = -60.0 - f32(idx) * 65.0;
        pos_enu = thr + fwd * s + vec3<f32>(0.0, 0.0, 1.2);
        let pulse_phase = (1.0 - fract(wu.camera_alt_time.y * 1.8)) * 9.0;
        let flash_wt = exp(-pow(f32(idx) - pulse_phase, 2.0) * 1.6);
        light_col = vec3<f32>(0.86, 0.96, 1.0) * (0.15 + 2.2 * flash_wt);
        radius_scale = 1.0 + 0.85 * flash_wt;
    } else if (iid < 75u) {
        // Green landing threshold bar
        let k = f32(iid - 63u) / 11.0;
        let lat = mix(-half_w - 1.5, half_w + 1.5, k);
        pos_enu = thr + fwd * 2.0 + right * lat + vec3<f32>(0.0, 0.0, 0.65);
        light_col = vec3<f32>(0.12, 1.0, 0.44) * 1.35;
    } else if (iid < 87u) {
        // Red far-end runway end lights
        let k = f32(iid - 75u) / 11.0;
        let lat = mix(-half_w - 1.5, half_w + 1.5, k);
        pos_enu = thr + fwd * (rwy_len - 2.0) + right * lat + vec3<f32>(0.0, 0.0, 0.65);
        light_col = vec3<f32>(1.0, 0.14, 0.08) * 1.20;
    } else if (iid < 123u) {
        // HIRL edge lights along left & right runway margins (last 600 m amber caution zone)
        let idx = iid - 87u;
        let pair_i = idx / 2u;
        let side = select(-1.0, 1.0, (idx % 2u) == 1u);
        let frac_s = (f32(pair_i) + 0.4) / 18.0;
        let s = frac_s * rwy_len;
        pos_enu = thr + fwd * s + right * (side * (half_w + 2.0)) + vec3<f32>(0.0, 0.0, 0.65);
        let amber = s > rwy_len - 600.0;
        light_col = select(vec3<f32>(1.0, 0.94, 0.84), vec3<f32>(1.0, 0.68, 0.16), amber);
    } else if (iid < 132u) {
        // Centerline lead-in lights
        let idx = iid - 123u;
        let s = (f32(idx) + 0.5) / 9.0 * (rwy_len * 0.85);
        pos_enu = thr + fwd * s + vec3<f32>(0.0, 0.0, 0.55);
        let is_red = s > rwy_len - 350.0;
        light_col = select(vec3<f32>(0.96, 0.95, 0.90), vec3<f32>(1.0, 0.16, 0.10), is_red) * 0.9;
    } else {
        // 4-box PAPI on left side 300 m past threshold (3.0 deg nominal glideslope)
        let box_i = iid - 132u;
        let papi_lat = -(half_w + 15.0 + f32(box_i) * 5.5);
        pos_enu = thr + fwd * 300.0 + right * papi_lat + vec3<f32>(0.0, 0.0, 1.1);
        let horiz = max(length(pos_enu.xy), 20.0);
        let gs_deg = degrees(atan2(-pos_enu.z, horiz));
        let cutoffs = array<f32, 4>(2.50, 2.83, 3.17, 3.50);
        let is_white = smoothstep(cutoffs[box_i % 4u] - 0.12, cutoffs[box_i % 4u] + 0.12, gs_deg);
        light_col = mix(vec3<f32>(1.0, 0.14, 0.08), vec3<f32>(1.0, 0.98, 0.90), is_white) * 1.45;
        radius_scale = 1.45;
    }

    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let quad = corners[vid % 6u];
    let dist_m = length(pos_enu);
    let cam_right = normalize((wu.enu_from_cam * vec4<f32>(1.0, 0.0, 0.0, 0.0)).xyz);
    let cam_up = normalize((wu.enu_from_cam * vec4<f32>(0.0, 1.0, 0.0, 0.0)).xyz);

    let fog_strength = clamp(2500.0 / max(wu.fog_color_ext.w, 150.0) + wu.precip_params.z * 0.8, 0.0, 1.5);
    let world_rad = clamp(dist_m * 0.0105, 0.70, 26.0) * radius_scale * (1.0 + 0.85 * fog_strength);
    let bill_pos = pos_enu + (cam_right * quad.x + cam_up * quad.y) * world_rad;

    v_out.clip = wu.clip_from_enu * vec4<f32>(bill_pos, 1.0);
    v_out.uv = quad;
    v_out.color = light_col * wu.runway_c.x;
    v_out.dist_m = dist_m;
    v_out.halo_boost = fog_strength;
    return v_out;
}

@fragment
fn fs_lights(v_in: LightVertexOut) -> @location(0) vec4<f32> {
    if (wu.runway_a.x < 0.5) {
        discard;
    }
    let ray_dir = ray_dir_from_uv(v_in.clip.xy / max(wu.runway_c.zw, vec2<f32>(1.0, 1.0)));
    let gd = scene_ground_dist_m(ray_dir, v_in.clip.xy);
    // Do not draw ground runway lights over interior cabin pixels (< 2.2 m) or occluded terrain.
    if (gd.y > 0.5 && (gd.x < 2.2 || v_in.dist_m > gd.x + 18.0)) {
        discard;
    }
    let r2 = dot(v_in.uv, v_in.uv);
    if (r2 > 1.0) {
        discard;
    }
    let sigma = 1.9 / max(wu.fog_color_ext.w, 90.0) + 0.0022 * clamp(wu.precip_params.z, 0.0, 1.0);
    let trans = exp(-v_in.dist_m * sigma * 0.55);
    let core = exp(-r2 * 13.5) * (0.55 + 0.45 * trans);
    let halo = exp(-r2 * 2.4) * (0.20 + 0.45 * min(v_in.halo_boost, 1.25)) * (0.40 + 0.60 * trans);
    let alpha = clamp((core + halo) * max(wu.runway_c.x, 0.55), 0.0, 0.98);
    if (alpha <= 0.005) {
        discard;
    }
    let col = clamp(v_in.color * (0.95 + 0.85 * core), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(encode_target(col), alpha);
}
