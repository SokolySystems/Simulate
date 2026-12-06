use glam::Mat4;
use sim_render::{CloudLayerRender, WeatherRenderFrame};

use super::{
    gpu::{WorldDepthMode, cockpit_shader_source, world_shader_source},
    uniform::{SlotUniformInputs, WEATHER_UNIFORM_BYTES, pack_weather_uniform},
};

#[test]
fn weather_shaders_validate_across_all_depth_and_target_variants() {
    use wgpu::naga::{front::wgsl, valid};
    let mut sources = Vec::new();
    for fmt in [
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Rgba8Unorm,
    ] {
        sources.push((
            format!("world_none_{fmt:?}"),
            world_shader_source(fmt, WorldDepthMode::None),
        ));
        sources.push((
            format!("world_single_{fmt:?}"),
            world_shader_source(fmt, WorldDepthMode::SingleSample),
        ));
        sources.push((
            format!("world_msaa_{fmt:?}"),
            world_shader_source(fmt, WorldDepthMode::MultiSample),
        ));
        sources.push((
            format!("cockpit_none_{fmt:?}"),
            cockpit_shader_source(fmt, WorldDepthMode::None),
        ));
        sources.push((
            format!("cockpit_single_{fmt:?}"),
            cockpit_shader_source(fmt, WorldDepthMode::SingleSample),
        ));
        sources.push((
            format!("cockpit_msaa_{fmt:?}"),
            cockpit_shader_source(fmt, WorldDepthMode::MultiSample),
        ));
    }
    for (name, src) in sources {
        let module =
            wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&src)));
        valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

#[test]
fn weather_uniform_packs_exact_aligned_bytes_and_clear_bypasses() {
    assert!(WeatherRenderFrame::CLEAR.is_clear());
    let mut active = WeatherRenderFrame::CLEAR;
    active.cloud_count = 1;
    active.clouds[0] = CloudLayerRender {
        base_m: 1_200.0,
        top_m: 2_800.0,
        coverage: 0.75,
        density_kg_m3: 0.000_5,
        kind: 1,
        phase_offset_m: [120.0, -40.0],
    };
    active.precip_kind = 1;
    active.precip_rate_mm_h = 12.0;
    assert!(!active.is_clear());

    let slot = SlotUniformInputs {
        camera_msl_m: 500.0,
        clip_from_enu: Mat4::IDENTITY,
        inv_view_proj: Mat4::IDENTITY,
        enu_from_cam: Mat4::IDENTITY,
        body_from_enu: Mat4::IDENTITY,
        sun_enu: [0.0, 0.0, 1.0],
        daylight: 0.9,
        near_m: 0.05,
        night_factor: 0.0,
        viewport_px: [1280.0, 720.0],
    };
    let bytes = pack_weather_uniform(&active, &slot);
    assert_eq!(bytes.len(), WEATHER_UNIFORM_BYTES);
    let read_f32 = |idx: usize| f32::from_le_bytes(bytes[idx * 4..idx * 4 + 4].try_into().unwrap());
    // camera_alt_time starts after 4 mat4s (64 floats):
    assert_eq!(read_f32(64), 500.0);
    assert_eq!(read_f32(66), 1.0); // cloud_count
    // layer 0 base_m starts after 64 + 36 = 100 floats:
    assert_eq!(read_f32(100), 1_200.0);
    assert_eq!(read_f32(101), 2_800.0);
}
