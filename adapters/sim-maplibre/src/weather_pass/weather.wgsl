// Volumetric multi-layer clouds, 3D precipitation streaks, distance haze / IMC whiteout,
// and airspeed-coupled cockpit windshield raindrops & crystalline frost.

struct WeatherUniform {
    clip_from_enu: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    enu_from_cam: mat4x4<f32>,
    camera_alt_time: vec4<f32>,
    sun_dim_flash: vec4<f32>,
    fog_color_ext: vec4<f32>,
    precip_params: vec4<f32>,
    wind_cam: vec4<f32>,
    windshield_aod: vec4<f32>,
    clouds: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var<uniform> wu: WeatherUniform;

const PI: f32 = 3.14159265;
const CLOUD_RADIUS_M: f32 = 48000.0;
const EARTH_RADIUS_M: f32 = 6371000.0;

fn encode_target(linear: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(linear, vec3<f32>(0.0), vec3<f32>(1.0));
    if (TARGET_ENCODES) {
        return clamped;
    }
    let low = clamped * 12.92;
    let high = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, clamped <= vec3<f32>(0.0031308));
}

fn hash21(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    let d = p3 + vec3<f32>(dot(p3, p3.yzx + vec3<f32>(33.33)));
    return fract((d.x + d.y) * d.z);
}

fn hash11(n: f32) -> f32 {
    return fract(sin(n * 127.1) * 43758.5453123);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm2(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i++) {
        val += amp * noise2(p);
        p = p * 2.03 + vec2<f32>(17.1, 31.7);
        amp *= 0.5;
    }
    return val;
}

// -----------------------------------------------------------------------------
// 1. Volumetric multi-slice 3D cloud decks (hardware reversed-Z depth-tested)
// -----------------------------------------------------------------------------

struct CloudVertexIn {
    @location(0) grid_uv: vec2<f32>,
};

struct CloudVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_enu: vec3<f32>,
    @location(1) slice_t: f32,
    @location(2) @interpolate(flat) layer_idx: u32,
};

@vertex
fn vs_cloud(v_in: CloudVertexIn, @builtin(instance_index) inst: u32) -> CloudVertexOut {
    let slices = 5u;
    let layer_idx = min(inst / slices, 3u);
    let slice_idx = inst % slices;
    let c0 = wu.clouds[layer_idx * 2u];
    let slice_t = (f32(slice_idx) + 0.5) / f32(slices);
    let alt_msl = mix(c0.x, max(c0.y, c0.x + 150.0), slice_t);
    let xy = v_in.grid_uv * CLOUD_RADIUS_M;
    let r2 = dot(xy, xy);
    let curve_drop = r2 / (2.0 * EARTH_RADIUS_M);
    let enu = vec3<f32>(xy.x, xy.y, (alt_msl - wu.camera_alt_time.x) - curve_drop);

    var v_out: CloudVertexOut;
    v_out.clip = wu.clip_from_enu * vec4<f32>(enu, 1.0);
    v_out.world_enu = enu;
    v_out.slice_t = slice_t;
    v_out.layer_idx = layer_idx;
    return v_out;
}

@fragment
fn fs_cloud(v_in: CloudVertexOut) -> @location(0) vec4<f32> {
    let layer_count = u32(wu.camera_alt_time.z + 0.5);
    if (v_in.layer_idx >= layer_count) {
        discard;
    }
    let c0 = wu.clouds[v_in.layer_idx * 2u];
    let c1 = wu.clouds[v_in.layer_idx * 2u + 1u];
    let coverage = clamp(c0.z, 0.0, 1.0);
    if (coverage <= 0.01) {
        discard;
    }
    let dist = length(v_in.world_enu.xy);
    let dist_fade = 1.0 - smoothstep(CLOUD_RADIUS_M * 0.62, CLOUD_RADIUS_M * 0.98, dist);
    if (dist_fade <= 0.005) {
        discard;
    }

    let kind = c1.x;
    let scale = select(0.00018, 0.00042, kind > 0.5 && kind < 1.5);
    let uv = (v_in.world_enu.xy + c1.yz) * scale;
    let height_shape = sin(clamp(v_in.slice_t, 0.0, 1.0) * PI);
    let stretch = select(vec2<f32>(1.0, 1.0), vec2<f32>(2.4, 0.7), kind > 1.5 && kind < 2.5);
    let n = fbm2(uv * stretch + vec2<f32>(v_in.slice_t * 2.1, -v_in.slice_t * 1.3));
    let threshold = 1.0 - coverage;
    let density = smoothstep(threshold - 0.14, threshold + 0.28, n) * (0.35 + 0.65 * height_shape);
    if (density <= 0.01) {
        discard;
    }

    let view_dir = normalize(v_in.world_enu);
    let sun_dir = normalize(wu.sun_dim_flash.xyz);
    let hg = pow(max(dot(view_dir, sun_dir), 0.0), 6.0) * 0.45;
    let sun_lit = wu.sun_dim_flash.w * (0.45 + 0.55 * v_in.slice_t);
    let base_albedo = mix(vec3<f32>(0.24, 0.27, 0.33), vec3<f32>(0.96, 0.97, 0.99), sun_lit);
    let dark_cb = select(1.0, 0.48 + 0.52 * v_in.slice_t, kind > 2.5);
    let flash = wu.wind_cam.w * (0.35 + 0.65 * v_in.slice_t);
    let lit = base_albedo * dark_cb + vec3<f32>(hg * sun_lit) + vec3<f32>(0.65, 0.75, 1.0) * flash;

    let slice_alpha = clamp(density * dist_fade * (0.38 + 0.35 * coverage), 0.0, 0.78);
    return vec4<f32>(encode_target(lit), slice_alpha);
}

// -----------------------------------------------------------------------------
// 2. Depth-tested 3D precipitation streaks wrapping around camera
// -----------------------------------------------------------------------------

struct PrecipVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
};

@vertex
fn vs_precip(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> PrecipVertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let quad = corners[vid % 6u];
    let f_id = f32(iid);
    let p_kind = u32(wu.precip_params.x + 0.5);
    let is_snow = p_kind == 3u;
    let is_hail = p_kind == 4u;
    let is_dust = p_kind == 6u;

    let box_size = 24.0;
    let seed = vec3<f32>(hash11(f_id * 1.13), hash11(f_id * 2.71), hash11(f_id * 4.19));
    let fall_speed = select(select(11.0, 2.2, is_snow), 18.0, is_hail);
    let vel_cam = wu.wind_cam.xyz + vec3<f32>(0.0, -fall_speed, 0.0);
    let t = wu.camera_alt_time.y;
    let wrapped = fract(seed + (vel_cam * t) / box_size);
    let cam_pos = (wrapped - vec3<f32>(0.5, 0.5, 0.5)) * box_size;

    let streak_len = select(clamp(length(vel_cam) * 0.018, 0.12, 0.95), 0.06, is_snow || is_dust);
    let streak_wid = select(0.014, 0.045, is_snow || is_dust);
    let axis = normalize(vel_cam + vec3<f32>(0.0001, -0.1, 0.0001));
    let side = normalize(cross(axis, vec3<f32>(0.0, 0.0, 1.0)) + vec3<f32>(0.001, 0.0, 0.0));
    let offset_cam = side * (quad.x * streak_wid) + axis * (quad.y * streak_len);
    let p_cam = cam_pos + offset_cam;
    let p_enu = (wu.enu_from_cam * vec4<f32>(p_cam, 1.0)).xyz;

    let rate_norm = clamp(wu.precip_params.y / 25.0, 0.05, 1.0);
    let d_cam = length(cam_pos);
    let fade = smoothstep(1.2, 3.0, d_cam) * (1.0 - smoothstep(9.0, 14.0, d_cam));

    var v_out: PrecipVertexOut;
    v_out.clip = wu.clip_from_enu * vec4<f32>(p_enu, 1.0);
    v_out.uv = quad;
    v_out.alpha = fade * rate_norm * select(0.32, 0.55, is_snow || is_hail);
    return v_out;
}

@fragment
fn fs_precip(v_in: PrecipVertexOut) -> @location(0) vec4<f32> {
    if (wu.precip_params.x < 0.5 || v_in.alpha <= 0.005) {
        discard;
    }
    let r2 = dot(v_in.uv, v_in.uv);
    let p_kind = u32(wu.precip_params.x + 0.5);
    let soft = 1.0 - smoothstep(0.15, 1.0, select(abs(v_in.uv.x), r2, p_kind == 3u));
    let dust_col = vec3<f32>(0.76, 0.61, 0.42);
    let water_col = vec3<f32>(0.78, 0.84, 0.92);
    let col = select(water_col, dust_col, p_kind == 6u) * max(wu.sun_dim_flash.w, 0.12);
    return vec4<f32>(encode_target(col), v_in.alpha * soft);
}

// -----------------------------------------------------------------------------
// 3. Fullscreen haze/IMC whiteout + speed-dependent cockpit windshield drops/frost
// -----------------------------------------------------------------------------

struct ScreenVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_screen(@builtin(vertex_index) vid: u32) -> ScreenVertexOut {
    let pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = pos[vid % 3u];
    var v_out: ScreenVertexOut;
    v_out.clip = vec4<f32>(p, 0.5, 1.0);
    v_out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return v_out;
}

fn windshield_droplets(uv: vec2<f32>, time_s: f32, airspeed: f32, wetness: f32) -> f32 {
    if (wetness <= 0.01) {
        return 0.0;
    }
    let center = vec2<f32>(0.5, 0.62);
    let delta = uv - center;
    let radial = normalize(delta + vec2<f32>(0.0, 0.001));
    let speed_t = smoothstep(12.0, 48.0, airspeed);
    // Gravity pulls down (+y in screen UV), aerodynamic shear blows radially upward-outward.
    let flow = normalize(mix(vec2<f32>(0.0, 1.0), radial + vec2<f32>(0.0, -0.55), speed_t));
    let u = flow;
    let n_perp = vec2<f32>(-u.y, u.x);
    let p_flow = vec2<f32>(dot(uv, n_perp), dot(uv, u));

    let grid = vec2<f32>(22.0, mix(14.0, 5.5, speed_t));
    let travel = time_s * mix(0.25, 2.2, speed_t);
    let q = p_flow * grid + vec2<f32>(0.0, -travel);
    let id = floor(q);
    let f = fract(q) - vec2<f32>(0.5, 0.5);
    let h = hash21(id);
    if (h > wetness * 0.85) {
        return 0.0;
    }
    let wiggled_x = f.x + 0.18 * sin(f.y * 6.0 + h * 12.0);
    let stretch_y = mix(1.0, 3.2, speed_t);
    let d = length(vec2<f32>(wiggled_x, f.y / stretch_y));
    let drop_core = 1.0 - smoothstep(0.08, 0.18, d);
    let glint = smoothstep(0.16, 0.04, length(vec2<f32>(wiggled_x - 0.04, f.y - 0.04)));
    return clamp(drop_core * 0.35 + glint * 0.45, 0.0, 0.75) * wetness;
}

@fragment
fn fs_screen(v_in: ScreenVertexOut) -> @location(0) vec4<f32> {
    let ndc = vec4<f32>(v_in.uv.x * 2.0 - 1.0, 1.0 - v_in.uv.y * 2.0, 0.5, 1.0);
    let world_h = wu.inv_view_proj * ndc;
    let ray_enu = normalize(world_h.xyz / max(abs(world_h.w), 1e-5));
    let horizon_band = exp(-abs(ray_enu.z) * mix(9.0, 2.5, clamp(10000.0 / max(wu.fog_color_ext.w, 100.0), 0.0, 1.0)));

    let vis = max(wu.fog_color_ext.w, 60.0);
    let vis_fog = clamp(1.0 - exp(-2800.0 / vis), 0.0, 0.88) * horizon_band;
    let imc = clamp(wu.precip_params.z * 0.86, 0.0, 0.90);
    let fog_alpha = max(vis_fog, imc);
    let fog_col = wu.fog_color_ext.rgb * max(wu.sun_dim_flash.w, 0.08)
        + vec3<f32>(0.55, 0.65, 0.90) * (wu.wind_cam.w * 0.45);

    var out_col = fog_col * fog_alpha;
    var out_alpha = fog_alpha;

    if (wu.windshield_aod.w > 0.5) {
        let drop_val = windshield_droplets(
            v_in.uv,
            wu.camera_alt_time.y,
            wu.camera_alt_time.w,
            wu.windshield_aod.x,
        );
        if (drop_val > 0.005) {
            let drop_col = mix(fog_col, vec3<f32>(0.92, 0.95, 1.0), 0.65);
            out_col = mix(out_col, drop_col, drop_val);
            out_alpha = max(out_alpha, drop_val);
        }
        let frost = wu.windshield_aod.y;
        if (frost > 0.01) {
            let edge = length((v_in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.0, 1.35));
            let crystal = fbm2(v_in.uv * 48.0);
            let mask = smoothstep(0.62 - 0.55 * frost, 0.78, edge + 0.16 * crystal) * frost;
            let ice_col = vec3<f32>(0.84, 0.91, 0.98) * max(wu.sun_dim_flash.w, 0.18);
            out_col = mix(out_col, ice_col, mask * 0.82);
            out_alpha = max(out_alpha, mask * 0.82);
        }
    }

    if (out_alpha <= 0.003) {
        discard;
    }
    let linear_rgb = out_col / max(out_alpha, 1e-4);
    return vec4<f32>(encode_target(linear_rgb), clamp(out_alpha, 0.0, 0.96));
}
