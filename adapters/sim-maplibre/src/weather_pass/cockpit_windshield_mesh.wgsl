// 3D OpenUSD exterior CabinGlass mesh entrypoint for cockpit windshield rain, frost,
// glaze ice, wiper clearing, and Snell water refraction. Renders only onto true exterior
// 3D glass triangles and discards wherever opaque cockpit interiors (panel dials, bezels,
// glareshield, canopy frames, gunsight) sit closer in the scene's reversed-Z depth buffer.

struct UsdGlassDraw {
    clip_from_part: mat4x4<f32>,
    enu_from_part: mat4x4<f32>,
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
    sun: vec4<f32>,
    detail: vec4<f32>,
    soot: vec4<f32>,
    display: vec4<f32>,
    lamp: vec4<f32>,
};

@group(3) @binding(0) var<uniform> draw_part: UsdGlassDraw;

struct UsdGlassVertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) occlusion: f32,
    @location(4) tangent: vec4<f32>,
};

struct UsdGlassVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_enu: vec3<f32>,
    @location(1) normal_enu: vec3<f32>,
};

@vertex
fn vs_windshield_mesh(in: UsdGlassVertexIn) -> UsdGlassVertexOut {
    var out: UsdGlassVertexOut;
    out.clip = draw_part.clip_from_part * vec4<f32>(in.position, 1.0);
    out.world_enu = (draw_part.enu_from_part * vec4<f32>(in.position, 1.0)).xyz;
    out.normal_enu = (draw_part.enu_from_part * vec4<f32>(in.normal, 0.0)).xyz;
    return out;
}

@fragment
fn fs_windshield_mesh(v_in: UsdGlassVertexOut) -> @location(0) vec4<f32> {
    if (wu.windshield_aod.w < 0.5) {
        discard;
    }
    // Render strictly onto the outer weather-facing sheet (skips inner double-walled glass
    // panes like C172 CabinGlass inner surface so rain is never shaded twice).
    if (dot(v_in.normal_enu, v_in.world_enu) <= 0.0) {
        discard;
    }
    if (USE_DEPTH_TEXTURE) {
        let dims = vec2<i32>(textureDimensions(depth_tex));
        let pix = clamp(
            vec2<i32>(floor(v_in.clip.xy)),
            vec2<i32>(0),
            max(dims - vec2<i32>(1), vec2<i32>(0)),
        );
        let scene_z = load_scene_depth(pix);
        // Reversed-Z depth test: opaque cockpit interiors (panel dials, glareshield, canopy
        // frames, gunsight ring) have larger clip.z and strictly occlude exterior glass.
        if (scene_z > v_in.clip.z + 2.0e-5) {
            discard;
        }
    }
    let ray_enu = normalize(v_in.world_enu);
    let ray_usd = normalize((wu.body_from_enu * vec4<f32>(ray_enu, 0.0)).xyz);
    let n_body = normalize((wu.body_from_enu * vec4<f32>(normalize(v_in.normal_enu), 0.0)).xyz);
    let g_uv = canopy_angular_uv(ray_usd);
    let bd_dims = max(vec2<f32>(textureDimensions(backdrop_tex)), vec2<f32>(1.0));
    let screen_uv = clamp(v_in.clip.xy / bd_dims, vec2<f32>(0.001), vec2<f32>(0.999));
    return shade_windshield_glass(screen_uv, ray_usd, ray_enu, n_body, g_uv);
}
