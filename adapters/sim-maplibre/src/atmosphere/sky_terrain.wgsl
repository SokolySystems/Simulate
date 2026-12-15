// Hillaire (2020) physical sky, sun/moon/stars, screen-space terrain self-shadowing,
// analytic volumetric cloud shadows, and aerial perspective writing into HDR scene_pre_water.

@group(0) @binding(0) var<uniform> u_atmo: AtmosphereUniform;
@group(0) @binding(1) var scene_copy: texture_2d<f32>;
@group(0) @binding(2) var terrain_depth_tex: texture_2d<f32>;
@group(0) @binding(3) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(4) var skyview_lut: texture_2d<f32>;
@group(0) @binding(5) var weather_2d: texture_2d<f32>;
@group(0) @binding(6) var clamp_sampler: sampler;
@group(0) @binding(7) var skyview_sampler: sampler;
@group(0) @binding(8) var repeat_sampler: sampler;
@group(0) @binding(9) var depth_sampler: sampler;

@group(0) @binding(10) var base_3d: texture_3d<f32>;
@group(0) @binding(11) var sun_depth: texture_depth_2d;
@group(0) @binding(12) var sun_test: sampler_comparison;
@group(0) @binding(13) var shore_map: texture_2d<f32>;
@group(0) @binding(14) var land_map: texture_2d<f32>;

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

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    if (TARGET_ENCODES) {
        return max(c, vec3<f32>(0.0));
    }
    let lo = c / 12.92;
    let hi = pow(max((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(0.0)), vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn exact_texel_coord(clip_xy: vec2<f32>, dims: vec2<u32>) -> vec2<i32> {
    return clamp(
        vec2<i32>(clip_xy),
        vec2<i32>(0),
        vec2<i32>(dims) - vec2<i32>(1),
    );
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

struct TerrainSurface {
    normal: vec3<f32>,
    texel_m: f32,
};

// The longest world-space span of a pixel is the largest singular value
// of the two depth tangents. This includes foreshortening and camera roll.
fn terrain_texel(dx: vec3<f32>, dy: vec3<f32>) -> f32 {
    let a = dot(dx, dx);
    let b = dot(dx, dy);
    let c = dot(dy, dy);
    let gap = length(vec2<f32>(a - c, 2.0 * b));
    return clamp(sqrt(0.5 * (a + c + gap)), 0.01, MATERIAL_LIMIT_M);
}

fn terrain_from_depth(depth_px: vec2<i32>, p_c: vec3<f32>) -> TerrainSurface {
    // At silhouettes and invalid depth steps keep the photograph alone.
    let fallback = TerrainSurface(vec3<f32>(0.0, 0.0, 1.0), MATERIAL_LIMIT_M);
    let dims = vec2<i32>(textureDimensions(terrain_depth_tex));
    let inv_dims = vec2<f32>(1.0) / max(vec2<f32>(dims), vec2<f32>(1.0));
    let has_l = depth_px.x > 0;
    let has_r = depth_px.x + 1 < dims.x;
    let has_u = depth_px.y > 0;
    let has_d = depth_px.y + 1 < dims.y;

    let l_px = depth_px + vec2<i32>(-1, 0);
    let r_px = depth_px + vec2<i32>(1, 0);
    let u_px = depth_px + vec2<i32>(0, -1);
    let d_px = depth_px + vec2<i32>(0, 1);

    let dl = select(0.0, textureLoad(terrain_depth_tex, l_px, 0).r, has_l);
    let dr = select(0.0, textureLoad(terrain_depth_tex, r_px, 0).r, has_r);
    let du = select(0.0, textureLoad(terrain_depth_tex, u_px, 0).r, has_u);
    let dd = select(0.0, textureLoad(terrain_depth_tex, d_px, 0).r, has_d);

    let valid_l = has_l && dl > 1e-7;
    let valid_r = has_r && dr > 1e-7;
    let valid_u = has_u && du > 1e-7;
    let valid_d = has_d && dd > 1e-7;
    if ((!valid_l && !valid_r) || (!valid_u && !valid_d)) {
        return fallback;
    }

    let max_step = max(length(p_c) * 0.08, 40.0);
    let pl = world_from_uv_depth((vec2<f32>(l_px) + vec2<f32>(0.5)) * inv_dims, max(dl, 1e-7));
    let pr = world_from_uv_depth((vec2<f32>(r_px) + vec2<f32>(0.5)) * inv_dims, max(dr, 1e-7));
    let pu = world_from_uv_depth((vec2<f32>(u_px) + vec2<f32>(0.5)) * inv_dims, max(du, 1e-7));
    let pd = world_from_uv_depth((vec2<f32>(d_px) + vec2<f32>(0.5)) * inv_dims, max(dd, 1e-7));

    let dl_v = p_c - pl;
    let dr_v = pr - p_c;
    var dx = vec3<f32>(0.0);
    if (valid_l && valid_r) {
        dx = select(dr_v, dl_v, length(dl_v) < length(dr_v));
    } else if (valid_l) {
        dx = dl_v;
    } else {
        dx = dr_v;
    }

    let du_v = pu - p_c;
    let dd_v = p_c - pd;
    var dy = vec3<f32>(0.0);
    if (valid_u && valid_d) {
        dy = select(du_v, dd_v, length(dd_v) < length(du_v));
    } else if (valid_u) {
        dy = du_v;
    } else {
        dy = dd_v;
    }

    let n = cross(dx, dy);
    let len_n = length(n);
    if (len_n < 1e-5 || length(dx) > max_step || length(dy) > max_step) {
        return fallback;
    }
    let n_unit = n / len_n;
    let up_n = select(-n_unit, n_unit, n_unit.z >= 0.0);
    let normal = normalize(mix(
        vec3<f32>(0.0, 0.0, 1.0),
        up_n,
        smoothstep(0.05, 0.25, length(up_n.xy)),
    ));
    return TerrainSurface(normal, terrain_texel(dx, dy));
}

// Balance the one-pixel slope with a second estimate at DEM spacing.
// Reject silhouette crossings, individual crowns and other discontinuities.
fn terrain_tangent(uv: vec2<f32>, p: vec3<f32>, surface: TerrainSurface) -> vec3<f32> {
    let n = surface.normal;
    let texel = surface.texel_m;
    if (texel >= 4.5 || u_atmo.cam_vel_and_quality.w < 0.5) { return n; }
    let step_px = clamp(round(4.5 / texel), 1.0, 36.0);
    let step_uv = step_px / u_atmo.viewport_and_flags.xy;
    let d = vec2<f32>(step_uv.x, 0.0);
    let e = vec2<f32>(0.0, step_uv.y);
    if (any(min(uv,1.0-uv) < step_uv)) { return n; }
    let left = world_from_uv_depth(uv-d,textureSampleLevel(terrain_depth_tex,depth_sampler,uv-d,0.0).r);
    let right = world_from_uv_depth(uv+d,textureSampleLevel(terrain_depth_tex,depth_sampler,uv+d,0.0).r);
    let down = world_from_uv_depth(uv+e,textureSampleLevel(terrain_depth_tex,depth_sampler,uv+e,0.0).r);
    let up = world_from_uv_depth(uv-e,textureSampleLevel(terrain_depth_tex,depth_sampler,uv-e,0.0).r);
    let tx = right - left;
    let ty = up - down;
    let span = texel * step_px;
    let residual = max(length(left + right - 2.0 * p), length(down + up - 2.0 * p));
    if (max(length(tx),length(ty)) > 8.0 * span || residual > 2.0 * span) { return n; }
    let plane = cross(tx,ty);
    let slope = plane / max(length(plane),1e-5);
    let weight = smoothstep(0.73,0.96,dot(n,slope)) * (1.0 - smoothstep(0.23,1.42,residual/span));
    return normalize(mix(n, slope, weight * (1.0 - smoothstep(1.3,4.5,texel))));
}

fn render_sky_pixel(rd: vec3<f32>, raw_linear: vec3<f32>, sun_dir: vec3<f32>, h_km: f32, rg_km: f32) -> vec3<f32> {
    var sky = sample_skyview(rd, sun_dir, h_km, rg_km);
    let sun_vis = u_atmo.sun_dir_and_vis.w;
    let cos_sun = dot(rd, sun_dir);
    let r_obs = rg_km + clamp(h_km, 0.001, ATMO_HEIGHT_KM - 0.1);
    let sun_tr = sample_transmittance(r_obs, sun_dir.z, rg_km);
    let overcast = cloud_ceiling();
    let in_cloud = in_cloud_factor(u_atmo.observer_and_time.x);

    // Physical solar disc (~0.267 deg radius) with limb darkening + Mie aureole, occluded by overcast & IMC cloud.
    let sun_cos_r = 0.9999891;
    let disc = smoothstep(sun_cos_r - 0.000018, sun_cos_r + 0.000004, cos_sun);
    let center_t = clamp((cos_sun - sun_cos_r) / (1.0 - sun_cos_r), 0.0, 1.0);
    let limb = pow(center_t, 0.38);
    let corona = pow(max(cos_sun, 0.0), 420.0) * 1.4 + pow(max(cos_sun, 0.0), 32.0) * 0.10;
    let sun_above_earth = select(1.0, 0.0, sun_dir.z < -sqrt(max(r_obs * r_obs - rg_km * rg_km, 0.0)) / r_obs);
    let sky_clear_vis = (1.0 - overcast) * (1.0 - in_cloud);
    sky += sun_tr * sun_vis * sun_above_earth * sky_clear_vis
        * (vec3<f32>(28.0) * disc * limb + vec3<f32>(1.2) * corona);

    // Lunar disc + subtle nocturnal halo.
    if (u_atmo.moon_dir_and_vis.w > 0.01) {
        let moon_dir = normalize(u_atmo.moon_dir_and_vis.xyz);
        let cos_moon = dot(rd, moon_dir);
        let moon_disc = smoothstep(0.999988, 0.999992, cos_moon);
        let moon_halo = pow(max(cos_moon, 0.0), 180.0) * 0.04;
        sky += vec3<f32>(0.75, 0.84, 1.0) * u_atmo.moon_dir_and_vis.w * sky_clear_vis * (moon_disc * 1.6 + moon_halo);
    }

    // Preserve MapLibre's bright catalogue stars during twilight/night/high-altitude flight.
    let star_window = max(1.0 - smoothstep(-0.09, 0.06, sun_dir.z), smoothstep(12.0, 35.0, h_km));
    let bg_floor = vec3<f32>(0.0038, 0.0076, 0.0205);
    let star_signal = max(raw_linear - bg_floor, vec3<f32>(0.0));
    let star_lum = dot(star_signal, vec3<f32>(0.2126, 0.7152, 0.0722));
    let stars = star_signal * smoothstep(0.015, 0.08, star_lum) * star_window * 2.4 * sky_clear_vis;

    return weather_sky(rd, sky + stars);
}

// Beyond the detailed water mesh, the drape still covers the sphere.
// Shade only dark blue, sea-level imagery. No new geometry or depth is
// introduced, and elevated water bodies keep their local DEM elevation.
fn remote_ocean(ground: vec3<f32>, albedo: vec3<f32>, p: vec3<f32>, sun: vec3<f32>, shadow: f32) -> vec3<f32> {
    let dist = length(p);
    let blue = (albedo.b - albedo.r) / max(albedo.b, 0.001);
    let spectral = smoothstep(0.18, 0.68, blue) * (1.0 - smoothstep(0.10, 0.30, albedo.g));
    let tolerance = 2.0 + dist / u_atmo.viewport_and_flags.y;
    let coast = 1.0 - smoothstep(0.5, 1.5, max(cloud_height(p), 0.0) / tolerance);
    let weight = spectral * coast * smoothstep(3800.0, 15000.0, dist);
    if (weight < 0.001) { return ground; }
    let v = -p / dist;
    let n = normalize(vec3<f32>(p.xy / u_atmo.observer_and_time.y, 1.0));
    let reflected = reflect(-v, n);
    let sky = sample_skyview(reflected, sun, u_atmo.observer_and_time.x * 0.001, u_atmo.observer_and_time.y * 0.001);
    let wind = surface_wind(p.xy, u_atmo.wind_and_post.x);
    let sigma = 0.103 + 0.009 * sqrt(max(wind, 0.0));
    let fresnel = 0.0204 + 0.9796 * pow(1.0 - max(dot(n, v), 0.65 * sigma), 5.0);
    let day = u_atmo.observer_and_time.w;
    let direct = day * u_atmo.sun_dir_and_vis.w * shadow;
    let light = mix(vec3<f32>(1.0, 0.44, 0.16), vec3<f32>(1.0, 0.96, 0.9), smoothstep(0.0, 0.32, sun.z)) * direct;
    let rough = cloud_noise(cloud_world(p) / 4096.0).gb - vec2<f32>(0.46);
    let resolved = 1.0 - smoothstep(42.0, 160.0, dist / u_atmo.viewport_and_flags.y);
    let glint_n = normalize(n + vec3<f32>(rough * (0.085 * resolved), 0.0));
    let body = vec3<f32>(0.005, 0.024, 0.057) * (0.36 * day + 0.64 * direct);
    let water = mix(body, sky, fresnel) + solar_glitter(glint_n, v, sun, sigma, light);
    return mix(ground, water, weight);
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let scene_px = exact_texel_coord(in.clip.xy, textureDimensions(scene_copy));
    let raw = textureLoad(scene_copy, scene_px, 0);
    let raw_linear = srgb_to_linear(raw.rgb);
    if (u_atmo.viewport_and_flags.w < 0.5) {
        return vec4<f32>(raw_linear, 1.0);
    }
    let depth_px = exact_texel_coord(in.clip.xy, textureDimensions(terrain_depth_tex));
    let depth = textureLoad(terrain_depth_tex, depth_px, 0).r;
    let sun_dir = normalize(u_atmo.sun_dir_and_vis.xyz);
    let rg_km = max(u_atmo.observer_and_time.y * 0.001, 100.0);
    let h_km = max(u_atmo.observer_and_time.x * 0.001, 0.001);

    // Only the cleared value is sky. Distant reversed-Z ground can have
    // positive depths below a millionth in high-altitude views.
    if (depth <= 0.0) {
        let far_p = world_from_uv_depth(in.uv, 0.0);
        let rd = normalize(far_p);
        return vec4<f32>(render_sky_pixel(rd, raw_linear, sun_dir, h_km, rg_km), 0.0);
    }

    let world_enu = world_from_uv_depth(in.uv, depth);
    let dist_m = length(world_enu);
    let rd = world_enu / max(dist_m, 1e-4);
    let maplibre_day = mix(0.06, 1.0, smoothstep(-0.18, 0.12, sun_dir.z));
    let albedo_raw = mix(raw_linear, raw_linear / max(maplibre_day, 0.10), smoothstep(-0.14, 0.02, sun_dir.z));
    let surface = terrain_from_depth(depth_px, world_enu);
    let slope = terrain_tangent(in.uv, world_enu, surface);
    let nearby = local_visibility(world_enu, sun_dir);
    let self_sh = terrain_visibility(nearby, world_enu, slope, sun_dir, in.uv);
    let cloud_sh = field_shadow(world_enu, sun_dir);
    let cloud_cover = u_atmo.cloud_params.x;
    let global_cloud_dim = 1.0 - 0.37 * cloud_cover * cloud_cover;
    let sun_vis = u_atmo.sun_dir_and_vis.w * smoothstep(-0.04, 0.06, sun_dir.z);
    // Only the unperturbed terrain can establish that a photographic
    // shadow is inconsistent with the current sun. Reuse both shadow tests.
    let visibility = min(min(self_sh, cloud_sh), min(sun_vis, global_cloud_dim));
    let ground = ground_material(world_enu, slope, albedo_raw, surface.texel_m, sun_dir, visibility);
    let n = ground.normal;
    let sun_tr = sample_transmittance(rg_km + max((u_atmo.observer_and_time.x + world_enu.z) * 0.001, 0.0), max(sun_dir.z, 0.01), rg_km);
    let n_dot_l = max(dot(n, sun_dir), 0.0);
    let wrap_ndl = mix(0.22, 1.0, n_dot_l);
    let direct_light = sun_tr * (1.28 * sun_vis * wrap_ndl * self_sh * cloud_sh * global_cloud_dim);

    let sky_zenith = sample_skyview(vec3<f32>(0.0, 0.0, 1.0), sun_dir, h_km, rg_km);
    let sky_slope = sample_skyview(normalize(vec3<f32>(n.xy * 0.6, max(n.z, 0.25))), sun_dir, h_km, rg_km);
    let diffuse = mix(vec3<f32>(0.13, 0.173, 0.255), vec3<f32>(0.24, 0.30, 0.42), cloud_cover);
    let day = u_atmo.observer_and_time.w * u_atmo.sun_dir_and_vis.w;
    let fill = diffuse * day * (0.62 + 0.38 * max(n.z, 0.0));
    let sky_fill = (sky_zenith * 0.55 + sky_slope * 0.45) * 0.34 + fill + vec3<f32>(0.004, 0.006, 0.012);

    // Recover raw satellite albedo, apply wetness & wet-sheen under precip, and mist forward glow.
    let wetness = smoothstep(0.08, 0.75, clamp(u_atmo.weather_params.w, 0.0, 1.0));
    // A continuous film forms on exposed ground. Leaves and vertical
    // silhouettes scatter wet highlights instead of becoming mirrors.
    let foliage = smoothstep(0.03, 0.26, (albedo_raw.g - albedo_raw.r) / (0.03 + albedo_raw.g));
    let film = wetness * smoothstep(0.33, 0.86, n.z) * (1.0 - 0.94 * foliage);
    let wet_fres = pow(max(1.0 - abs(dot(n, -rd)), 0.0), 4.0) * film;
    let albedo = ground.albedo * mix(1.0, 0.76, wetness);
    var land = albedo * (direct_light + sky_fill * (0.72 + 0.28 * nearby)) + sky_fill * (0.65 * wet_fres);
    if (ground.damp > 0.0) {
        let reflection = sample_skyview(reflect(rd, n), sun_dir, h_km, rg_km);
        let weight = 0.038 + pow(1.0 - max(0.0, dot(n,-rd)), 4.0);
        land = mix(land,reflection,ground.damp * weight);
        land += solar_glitter(n,-rd,sun_dir,0.14,direct_light) * (0.19 * ground.damp);
    }
    let lit_terrain = remote_ocean(land, albedo_raw, world_enu, sun_dir, cloud_sh);
    let t_path = aerial_transmittance(dist_m, rd, u_atmo.observer_and_time.x, world_enu);
    let horizon_m = max(45000.0, sqrt(2.0 * rg_km * h_km) * 1000.0);
    let far_horizon = smoothstep(0.42 * horizon_m, 0.94 * horizon_m, dist_m);
    let scattered = ground_scattering(rd, sun_dir, mix(cloud_sh, 1.0, far_horizon), t_path);
    // Only an opaque OTW scene with an explicit lamp mask can treat
    // alpha as unlit coverage. Emission travels through the same air as
    // reflected light, independently of the ground's solar irradiance.
    var emission = vec3<f32>(0.0);
    if (u_atmo.viewport_and_flags.w > 1.5) {
        let intensity = clamp(1.0 - raw.a, 0.0, 1.0);
        let tint = raw_linear / max(0.05, max(raw_linear.r, max(raw_linear.g, raw_linear.b)));
        emission = tint * intensity * intensity * 2.0;
    }
    var final_hdr = (lit_terrain + emission) * t_path + scattered;
    if (far_horizon > 0.0) {
        let sky = render_sky_pixel(rd, vec3<f32>(0.0), sun_dir, h_km, rg_km);
        final_hdr = mix(final_hdr, sky, far_horizon);
    }
    let bed = photographic_bed(albedo_raw, slope.z, cloud_height(world_enu));
    return vec4<f32>(max(final_hdr, vec3<f32>(0.0)), bed);
}

// The water pass decodes this alpha. Keep the measured RGB and original
// slope independent of rock recovery, procedural normals and lighting.
fn photographic_bed(albedo_raw: vec3<f32>, up: f32, height_m: f32) -> f32 {
    // Subtract broad-band glint from the green channel using red, which
    // attenuates first in water. This suppresses exposure steps across
    // orthophoto strips while retaining the reef and sandbar footprints.
    // An absolute noise floor prevents tiny colour differences between
    // neighbouring JPEG blocks from becoming squares of bright turquoise.
    let green = albedo_raw.g;
    let signal = max(green - albedo_raw.r - 0.018, 0.0);
    let chroma = smoothstep(0.08, 0.29, signal / (0.05 + green));
    let deep_blue = smoothstep(0.05, 0.69, (albedo_raw.b - green) / (0.04 + green));
    // Pale warm sand drops the green/red contrast. Restore its high
    // return through that transition to avoid a dark line at the tide.
    let warmth = min(albedo_raw.r, green) - albedo_raw.b;
    let pale = smoothstep(0.025, 0.18, warmth);
    let sand = smoothstep(0.30, 0.72, green);
    let neutral = 1.0 - smoothstep(0.035, 0.29, signal);
    let glint = mix(0.21, 0.57, neutral) * albedo_raw.r;
    let wet_sand = 0.29 * smoothstep(0.03, 0.15, warmth) * smoothstep(0.06, 0.32, albedo_raw.r);
    let shelf = max(mix(0.38, 0.71, pale) * sand, wet_sand);
    let bottom = max(max(green - glint, 0.0) * chroma, shelf) * (1.0 - deep_blue);
    // Bright, nearly neutral lines in a mapped sea polygon mark surf on a
    // submerged reef. Reserve the extra range in the floating point alpha
    // for those crests. The neutral, darker open sea contributes nothing.
    let achromatic = min(green, min(albedo_raw.r, albedo_raw.b));
    let range = max(green, max(albedo_raw.r, albedo_raw.b)) - achromatic;
    let surf = smoothstep(0.43, 0.80, achromatic) * (1.0 - smoothstep(0.024, 0.155, range));
    // A low tide in the photograph can expose a sand spit inside the
    // high-water polygon. Its strong red return distinguishes dry ridges
    // from submerged sand. Pack dry sand above the white breaker range so
    // filtering across the wet margin leaves a narrow swash band.
    let exposed = smoothstep(0.012, 0.078, warmth) * smoothstep(-0.18, -0.012, albedo_raw.r - green)
        * smoothstep(0.39, 0.74, green);
    let bed = min(bottom, 0.72) + max(1.05 * surf, 1.62 * exposed);
    // Reject vertical skirts and the submerged drape while the ocean
    // mask is loading. They aren't a top-down measurement of the reef.
    let depth_weight = smoothstep(-18.0, -3.0, height_m);
    let grade = smoothstep(0.18, 0.78, up) * depth_weight;
    return bed * grade;
}
