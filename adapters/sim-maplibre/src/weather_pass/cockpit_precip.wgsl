// 3D depth-tested aerial precipitation streaks & snowflakes in true camera-relative
// airflow with strict cabin interior exclusion.

struct PrecipVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) dist_cam: f32,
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

    let box_size = select(22.0, 26.0, is_snow);
    let seed = vec3<f32>(hash11(f_id * 1.13), hash11(f_id * 2.71), hash11(f_id * 4.19));
    // Project local ENU vertical down (0,0,-1) into camera eye axes via transpose(enu_from_cam).
    let cam_down = vec3<f32>(-wu.enu_from_cam[0].z, -wu.enu_from_cam[1].z, -wu.enu_from_cam[2].z);
    let fall_speed = select(select(10.5, 1.85, is_snow), 17.5, is_hail);
    var flutter = vec3<f32>(0.0);
    let t = wu.camera_alt_time.y;
    if (is_snow) {
        flutter = vec3<f32>(sin(t * 2.1 + f_id * 1.7), cos(t * 1.8 + f_id * 2.3), sin(t * 1.5 + f_id)) * 0.45;
    }
    let vel_cam = wu.wind_cam.xyz + cam_down * fall_speed + flutter;
    let wrapped = fract(seed + (vel_cam * t) / box_size);
    let cam_pos = (wrapped - vec3<f32>(0.5, 0.5, 0.5)) * box_size;

    let streak_len = select(clamp(length(vel_cam) * 0.015, 0.09, 0.72), 0.056, is_snow || is_dust);
    let streak_wid = select(0.010, 0.054, is_snow || is_dust);
    let axis = normalize(vel_cam + cam_down * 0.05 + vec3<f32>(0.0001, 0.0, 0.0));
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(axis.y) > 0.90);
    let side = normalize(cross(axis, up_ref));
    let offset_cam = side * (quad.x * streak_wid) + axis * (quad.y * streak_len);
    let p_cam = cam_pos + offset_cam;
    let p_enu = (wu.enu_from_cam * vec4<f32>(p_cam, 1.0)).xyz;

    let rate_norm = clamp(wu.precip_params.y / 20.0, 0.06, 1.0);
    let d_cam = length(cam_pos);
    // Strict cabin exclusion: nothing drawn within 2.2 m of pilot eye so cabin stays dry.
    let fade = smoothstep(2.2, 3.8, d_cam) * (1.0 - smoothstep(10.0, 15.0, d_cam));
    let base_alpha = select(select(0.22, 0.68, is_snow), 0.48, is_hail);

    var v_out: PrecipVertexOut;
    v_out.clip = wu.clip_from_enu * vec4<f32>(p_enu, 1.0);
    v_out.uv = quad;
    v_out.alpha = fade * rate_norm * base_alpha;
    v_out.dist_cam = d_cam;
    return v_out;
}

@fragment
fn fs_precip(v_in: PrecipVertexOut) -> @location(0) vec4<f32> {
    if (wu.precip_params.x < 0.5 || v_in.alpha <= 0.005 || v_in.dist_cam < 2.2) {
        discard;
    }
    if (USE_DEPTH_TEXTURE) {
        let dims = vec2<i32>(textureDimensions(depth_tex));
        let pix = clamp(vec2<i32>(floor(v_in.clip.xy)), vec2<i32>(0), max(dims - vec2<i32>(1), vec2<i32>(0)));
        if (v_in.clip.z < load_scene_depth(pix)) {
            discard;
        }
    }
    let r2 = dot(v_in.uv, v_in.uv);
    let p_kind = u32(wu.precip_params.x + 0.5);
    let is_snow = p_kind == 3u;
    if (is_snow && r2 > 1.0) {
        discard;
    }
    let crystal = mix(0.84, 1.0, abs(v_in.uv.x * v_in.uv.y) * 2.2);
    let soft = (1.0 - smoothstep(0.15, 1.0, select(abs(v_in.uv.x), r2, is_snow))) * select(1.0, crystal, is_snow);
    let daylight = max(wu.sun_dim_flash.w, 0.14);
    let night = wu.windshield_flags.w;
    // Taxi/landing lights illuminate forward snowflakes subtly in night flight.
    let headlight_cone = exp(-v_in.dist_cam * 0.11) * night * 0.42;
    let dust_col = vec3<f32>(0.76, 0.61, 0.42);
    let snow_col = mix(vec3<f32>(0.88, 0.92, 0.98) * daylight, vec3<f32>(0.72, 0.78, 0.86), headlight_cone);
    let rain_col = vec3<f32>(0.74, 0.81, 0.90) * max(daylight, 0.12 + 0.25 * headlight_cone);
    let col = select(select(rain_col, snow_col, is_snow), dust_col * daylight, p_kind == 6u);
    return vec4<f32>(encode_target(col), v_in.alpha * soft);
}
