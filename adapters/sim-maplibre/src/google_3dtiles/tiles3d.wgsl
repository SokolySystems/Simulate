// OGC 3D Tiles photogrammetry pass.
// Preserves baked aerial lighting while subtly modulating by simulator daylight and distance haze.

fn encode_output(linear_rgb: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(linear_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (TARGET_ENCODES) {
        return clamped;
    }
    let low = clamped * 12.92;
    let high = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, clamped <= vec3<f32>(0.0031308));
}

struct TileDraw {
    clip_from_tile: mat4x4<f32>,
    enu_from_tile: mat4x4<f32>,
    // xyz unit direction to the sun in ENU, w daylight factor [0..1]
    sun: vec4<f32>,
    // rgb horizon haze tint in linear space, w extinction per metre
    fog_color: vec4<f32>,
    // rgb solar tint in linear space, w haze density [0..1]
    sun_color: vec4<f32>,
    // x cloud_cover, y fog_extinction_per_m, z observer_alt_m, w unused
    cloud_weather: vec4<f32>,
};

@group(0) @binding(0) var<uniform> tile_draw: TileDraw;
@group(1) @binding(0) var tile_albedo: texture_2d<f32>;
@group(1) @binding(1) var tile_sampler: sampler;

struct TileVertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct TileVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_enu: vec3<f32>,
    @location(1) normal_enu: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_tile(in: TileVertexIn) -> TileVertexOut {
    var out: TileVertexOut;
    out.clip = tile_draw.clip_from_tile * vec4<f32>(in.position, 1.0);
    out.world_enu = (tile_draw.enu_from_tile * vec4<f32>(in.position, 1.0)).xyz;
    out.normal_enu = (tile_draw.enu_from_tile * vec4<f32>(in.normal, 0.0)).xyz;
    out.uv = in.uv;
    return out;
}

fn analytic_cloud_shadow(world_enu: vec3<f32>, sun_dir: vec3<f32>, cover: f32) -> f32 {
    if (cover <= 0.02 || sun_dir.z <= 0.02) {
        return 1.0;
    }
    let hit_xy = world_enu.xy + sun_dir.xy * (2100.0 / max(sun_dir.z, 0.08));
    let w = 0.5 + 0.5 * sin(hit_xy.x * 0.0011 + cos(hit_xy.y * 0.0009) * 1.4);
    let cloud_patch = smoothstep(1.0 - cover - 0.16, 1.0 - cover + 0.24, w);
    let dim = 1.0 - 0.52 * cover * cover;
    return mix(dim, dim * 0.38, cloud_patch * cover);
}

@fragment
fn fs_tile(in: TileVertexOut) -> @location(0) vec4<f32> {
    let tex = textureSample(tile_albedo, tile_sampler, in.uv);
    let n = normalize(in.normal_enu);
    let l = normalize(tile_draw.sun.xyz);
    let daylight = clamp(tile_draw.sun.w, 0.14, 1.0);
    // Google Photorealistic 3D Tiles ship with `KHR_materials_unlit` baked aerial lighting;
    // modulate gently by slope, cloud shadows, and unified Hillaire Rayleigh+Mie aerial haze.
    let cloud_sh = analytic_cloud_shadow(in.world_enu, l, tile_draw.cloud_weather.x);
    let sun_cue = mix(0.84, 1.08, max(dot(n, l), 0.0)) * cloud_sh;
    let lit = tex.rgb * (sun_cue * max(vec3<f32>(daylight), tile_draw.sun_color.rgb * 1.05));

    let dist_m = length(in.world_enu);
    let h_mid_km = max((tile_draw.cloud_weather.z + 0.5 * in.world_enu.z) * 0.001, 0.0);
    let turb = mix(0.65, 3.2, clamp(tile_draw.sun_color.w, 0.0, 1.0));
    let rayleigh = vec3<f32>(5.802e-6, 13.558e-6, 33.1e-6) * exp(-h_mid_km / 8.0);
    let mie = vec3<f32>(8.4e-6 * turb) * exp(-h_mid_km / 1.2);
    let ext = max(vec3<f32>(tile_draw.cloud_weather.y), vec3<f32>(tile_draw.fog_color.w)) + rayleigh + mie;
    let t_path = exp(-ext * dist_m);
    let fogged = lit * t_path + tile_draw.fog_color.rgb * (vec3<f32>(1.0) - t_path);
    return vec4<f32>(encode_output(fogged), 1.0);
}
