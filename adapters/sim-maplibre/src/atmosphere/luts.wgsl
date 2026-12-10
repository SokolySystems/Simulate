// Hillaire (2020) "A Scalable and Production Ready Sky and Atmosphere Rendering Technique"
// Fullscreen fragment passes generating:
//   1. TransmittanceLUT (256x64 Rgba16Float)
//   2. MultiScatteringLUT (32x32 Rgba16Float)
//   3. SkyViewLUT (192x108 Rgba16Float)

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
@group(0) @binding(1) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(2) var multiscatter_lut: texture_2d<f32>;
@group(0) @binding(3) var clamp_sampler: sampler;

struct FullscreenOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> FullscreenOut {
    let uv = vec2<f32>(f32((idx << 1u) & 2u), f32(idx & 2u));
    var out: FullscreenOut;
    out.clip = vec4<f32>(uv * 2.0 - vec2<f32>(1.0), 0.0, 1.0);
    // WebGPU framebuffer UV origin is top-left (y=0 at top), while NDC y=+1 is top.
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

const PI: f32 = 3.14159265359;
const ATMO_HEIGHT_KM: f32 = 100.0;
const RAYLEIGH_SCATTER_KM: vec3<f32> = vec3<f32>(5.802e-3, 13.558e-3, 33.1e-3);
const RAYLEIGH_SCALE_KM: f32 = 8.0;
const MIE_SCALE_KM: f32 = 1.2;
const OZONE_ABSORB_KM: vec3<f32> = vec3<f32>(0.650e-3, 1.881e-3, 0.085e-3);

fn planet_radii_km() -> vec2<f32> {
    let rg = max(u_atmo.observer_and_time.y * 0.001, 100.0);
    return vec2<f32>(rg, rg + ATMO_HEIGHT_KM);
}

fn mie_coeffs_km() -> vec2<f32> {
    let turb = mix(0.65, 3.2, clamp(u_atmo.weather_params.y, 0.0, 1.0));
    let scatter = 3.996e-3 * turb;
    let absorb = 2.20e-3 * turb;
    return vec2<f32>(scatter, scatter + absorb);
}

fn ray_sphere_intersect(ro: vec3<f32>, rd: vec3<f32>, radius: f32) -> vec2<f32> {
    let b = dot(ro, rd);
    let c = dot(ro, ro) - radius * radius;
    let disc = b * b - c;
    if (disc < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    let s = sqrt(disc);
    return vec2<f32>(-b - s, -b + s);
}

fn ray_exit_dist(r: f32, mu: f32, r_top: f32) -> f32 {
    let disc = max(r * r * (mu * mu - 1.0) + r_top * r_top, 0.0);
    return max(-r * mu + sqrt(disc), 0.0);
}

fn atmosphere_extinction(h_km: f32) -> vec3<f32> {
    let h = max(h_km, 0.0);
    let rho_r = exp(-h / RAYLEIGH_SCALE_KM);
    let rho_m = exp(-h / MIE_SCALE_KM);
    let rho_o = max(0.0, 1.0 - abs(h - 25.0) / 15.0);
    let mie = mie_coeffs_km();
    return RAYLEIGH_SCATTER_KM * rho_r + vec3<f32>(mie.y * rho_m) + OZONE_ABSORB_KM * rho_o;
}

fn transmittance_uv(r: f32, mu: f32, rg: f32, r_top: f32) -> vec2<f32> {
    let h = sqrt(max(r_top * r_top - rg * rg, 1e-4));
    let rho = sqrt(max(r * r - rg * rg, 0.0));
    let d = ray_exit_dist(r, mu, r_top);
    let d_min = r_top - r;
    let d_max = rho + h;
    let x_mu = clamp((d - d_min) / max(d_max - d_min, 1e-4), 0.0, 1.0);
    let x_r = clamp(rho / h, 0.0, 1.0);
    return vec2<f32>(x_mu, x_r);
}

fn sample_transmittance(r: f32, mu: f32, rg: f32, r_top: f32) -> vec3<f32> {
    let uv = transmittance_uv(r, mu, rg, r_top);
    return textureSampleLevel(transmittance_lut, clamp_sampler, uv, 0.0).rgb;
}

fn rayleigh_phase(cos_theta: f32) -> f32 {
    return (3.0 / (16.0 * PI)) * (1.0 + cos_theta * cos_theta);
}

fn mie_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let num = 3.0 * (1.0 - g2) * (1.0 + cos_theta * cos_theta);
    let den = 8.0 * PI * (2.0 + g2) * pow(max(1.0 + g2 - 2.0 * g * cos_theta, 1e-4), 1.5);
    return num / den;
}

@fragment
fn fs_transmittance(in: FullscreenOut) -> @location(0) vec4<f32> {
    let radii = planet_radii_km();
    let rg = radii.x;
    let r_top = radii.y;
    let h = sqrt(max(r_top * r_top - rg * rg, 1e-4));
    let rho = h * clamp(in.uv.y, 0.0, 1.0);
    let r = sqrt(rho * rho + rg * rg);
    let d_min = r_top - r;
    let d_max = rho + h;
    let d = d_min + clamp(in.uv.x, 0.0, 1.0) * (d_max - d_min);
    var mu = 1.0;
    if (d > 1e-5) {
        mu = clamp((r_top * r_top - r * r - d * d) / (2.0 * r * d), -1.0, 1.0);
    }
    let dir = vec2<f32>(sqrt(max(1.0 - mu * mu, 0.0)), mu);
    let steps = 40u;
    let dt = d / f32(steps);
    var optical_depth = vec3<f32>(0.0);
    for (var i = 0u; i < steps; i++) {
        let t = (f32(i) + 0.5) * dt;
        let p = vec2<f32>(0.0, r) + dir * t;
        let h_km = length(p) - rg;
        optical_depth += atmosphere_extinction(h_km) * dt;
    }
    return vec4<f32>(exp(-optical_depth), 1.0);
}

@fragment
fn fs_multiscatter(in: FullscreenOut) -> @location(0) vec4<f32> {
    let radii = planet_radii_km();
    let rg = radii.x;
    let r_top = radii.y;
    let cos_sun = clamp(in.uv.x * 2.0 - 1.0, -1.0, 1.0);
    let h_km = clamp(in.uv.y, 0.0, 1.0) * ATMO_HEIGHT_KM;
    let r = rg + h_km;
    let pos = vec3<f32>(0.0, 0.0, r);
    let sun_dir = vec3<f32>(sqrt(max(1.0 - cos_sun * cos_sun, 0.0)), 0.0, cos_sun);
    let mie = mie_coeffs_km();

    let dir_count = 64u;
    let step_count = 20u;
    let isotropic_phase = 1.0 / (4.0 * PI);
    let golden_angle = 2.39996323;
    var lum_total = vec3<f32>(0.0);
    var f_ms = vec3<f32>(0.0);

    for (var s = 0u; s < dir_count; s++) {
        let z = 1.0 - 2.0 * (f32(s) + 0.5) / f32(dir_count);
        let rad = sqrt(max(1.0 - z * z, 0.0));
        let phi = f32(s) * golden_angle;
        let rd = vec3<f32>(rad * cos(phi), rad * sin(phi), z);

        let hit_g = ray_sphere_intersect(pos, rd, rg);
        let hit_a = ray_sphere_intersect(pos, rd, r_top);
        var t_max = max(hit_a.y, 0.0);
        var hit_ground = false;
        if (hit_g.x > 0.0) {
            t_max = min(t_max, hit_g.x);
            hit_ground = true;
        }
        let dt = t_max / f32(step_count);
        var throughput = vec3<f32>(1.0);
        var l_dir = vec3<f32>(0.0);
        var f_dir = vec3<f32>(0.0);

        for (var i = 0u; i < step_count; i++) {
            let t = (f32(i) + 0.5) * dt;
            let p = pos + rd * t;
            let pr = length(p);
            let ph = max(pr - rg, 0.0);
            let ext = atmosphere_extinction(ph);
            let step_tr = exp(-ext * dt);

            let scatter_r = RAYLEIGH_SCATTER_KM * exp(-ph / RAYLEIGH_SCALE_KM);
            let scatter_m = mie.x * exp(-ph / MIE_SCALE_KM);
            let scatter = scatter_r + vec3<f32>(scatter_m);

            let mu_s = dot(p / pr, sun_dir);
            let sun_tr = sample_transmittance(pr, mu_s, rg, r_top);
            let g_hit = ray_sphere_intersect(p, sun_dir, rg);
            let earth_vis = select(1.0, 0.0, g_hit.x > 0.0);

            let ms_int = (throughput - throughput * step_tr) / max(ext, vec3<f32>(1e-6));
            l_dir += ms_int * scatter * sun_tr * earth_vis * isotropic_phase;
            f_dir += ms_int * scatter;
            throughput *= step_tr;
        }
        if (hit_ground) {
            let p_g = pos + rd * t_max;
            let n_g = normalize(p_g);
            let mu_g = max(dot(n_g, sun_dir), 0.0);
            let sun_tr = sample_transmittance(rg, mu_g, rg, r_top);
            l_dir += throughput * vec3<f32>(0.22, 0.21, 0.19) * (mu_g / PI) * sun_tr;
        }
        let w = 1.0 / f32(dir_count);
        lum_total += l_dir * w;
        f_ms += f_dir * w;
    }
    let psi = lum_total / max(vec3<f32>(1.0) - f_ms, vec3<f32>(0.05));
    return vec4<f32>(psi, 1.0);
}

fn sample_multiscatter(r: f32, mu_sun: f32, rg: f32) -> vec3<f32> {
    let u = clamp(mu_sun * 0.5 + 0.5, 0.0, 1.0);
    let v = clamp((r - rg) / ATMO_HEIGHT_KM, 0.0, 1.0);
    return textureSampleLevel(multiscatter_lut, clamp_sampler, vec2<f32>(u, v), 0.0).rgb;
}

@fragment
fn fs_skyview(in: FullscreenOut) -> @location(0) vec4<f32> {
    let radii = planet_radii_km();
    let rg = radii.x;
    let r_top = radii.y;
    let h_km = clamp(u_atmo.observer_and_time.x * 0.001, 0.001, ATMO_HEIGHT_KM - 0.1);
    let r = rg + h_km;
    let pos = vec3<f32>(0.0, 0.0, r);

    // Horizon angle below local horizontal due to Earth curvature.
    let horizon_sin = -sqrt(max(r * r - rg * rg, 0.0)) / r;
    let horizon_el = asin(clamp(horizon_sin, -1.0, 0.0));

    // Non-linear elevation mapping concentrating precision near the horizon (v = 0.5),
    // with zenith at top (v = 0.0) and nadir at bottom (v = 1.0).
    var el = 0.0;
    if (in.uv.y < 0.5) {
        let coord = 1.0 - in.uv.y * 2.0;
        let span = 0.5 * PI - horizon_el;
        el = horizon_el + coord * coord * span;
    } else {
        let coord = in.uv.y * 2.0 - 1.0;
        let span = 0.5 * PI + horizon_el;
        el = horizon_el - coord * coord * span;
    }
    let az = (in.uv.x - 0.5) * 2.0 * PI;
    let cos_el = cos(el);
    let rd = vec3<f32>(cos_el * cos(az), cos_el * sin(az), sin(el));

    // Sun in local frame aligned to azimuth = 0.
    let sun_enu = normalize(u_atmo.sun_dir_and_vis.xyz);
    let sun_z = clamp(sun_enu.z, -1.0, 1.0);
    let sun_xy = sqrt(max(1.0 - sun_z * sun_z, 0.0));
    let sun_local = vec3<f32>(sun_xy, 0.0, sun_z);

    let hit_g = ray_sphere_intersect(pos, rd, rg);
    let hit_a = ray_sphere_intersect(pos, rd, r_top);
    var t_max = max(hit_a.y, 0.0);
    if (hit_g.x > 0.0) {
        t_max = min(t_max, hit_g.x);
    }

    let steps = 32u;
    let dt = t_max / f32(steps);
    let mie = mie_coeffs_km();
    let cos_theta = dot(rd, sun_local);
    let phase_r = rayleigh_phase(cos_theta);
    let g_mie = mix(0.78, 0.72, smoothstep(0.18, 0.45, sun_local.z));
    let phase_m = mie_phase(cos_theta, g_mie);

    var luminance = vec3<f32>(0.0);
    var throughput = vec3<f32>(1.0);

    for (var i = 0u; i < steps; i++) {
        let t = (f32(i) + 0.5) * dt;
        let p = pos + rd * t;
        let pr = length(p);
        let ph = max(pr - rg, 0.0);
        let ext = atmosphere_extinction(ph);
        let step_tr = exp(-ext * dt);

        let scatter_r = RAYLEIGH_SCATTER_KM * exp(-ph / RAYLEIGH_SCALE_KM);
        let scatter_m = mie.x * exp(-ph / MIE_SCALE_KM);

        let up = p / pr;
        let mu_s = dot(up, sun_local);
        let sun_tr = sample_transmittance(pr, mu_s, rg, r_top);
        let g_hit = ray_sphere_intersect(p, sun_local, rg);
        let earth_vis = select(1.0, 0.0, g_hit.x > 0.0);

        let ms = sample_multiscatter(pr, mu_s, rg);
        let single = (scatter_r * phase_r + vec3<f32>(scatter_m * phase_m)) * earth_vis;
        let s_in = sun_tr * single + (scatter_r + vec3<f32>(scatter_m)) * ms;

        let integ = (s_in - s_in * step_tr) / max(ext, vec3<f32>(1e-6));
        luminance += throughput * integ;
        throughput *= step_tr;
    }

    // Subtle twilight & night airglow floor so night skies remain rich, never dead black.
    let night_glow = vec3<f32>(0.0022, 0.0038, 0.0085) * (0.35 + 0.65 * clamp(1.0 - rd.z, 0.0, 1.0));
    let sun_vis = u_atmo.sun_dir_and_vis.w;
    return vec4<f32>(luminance * sun_vis * 2.55 + night_glow, 1.0);
}
