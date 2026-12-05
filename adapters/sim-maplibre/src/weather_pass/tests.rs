use glam::Mat4;
use sim_render::{CloudLayerRender, WeatherRenderFrame};

use super::{WEATHER_UNIFORM_BYTES, gpu::shader_source, pack_weather_uniform};

#[test]
fn weather_shader_validates_for_srgb_and_linear_targets() {
    use wgpu::naga::{front::wgsl, valid};
    let srgb = shader_source(wgpu::TextureFormat::Rgba8UnormSrgb);
    let linear = shader_source(wgpu::TextureFormat::Rgba8Unorm);
    assert!(srgb.starts_with("const TARGET_ENCODES: bool = true;"));
    assert!(linear.starts_with("const TARGET_ENCODES: bool = false;"));
    for (name, src) in [("sRGB", srgb.as_str()), ("linear", linear.as_str())] {
        let module =
            wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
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

    let bytes = pack_weather_uniform(
        &active,
        500.0,
        Mat4::IDENTITY,
        Mat4::IDENTITY,
        Mat4::IDENTITY,
        [0.0, 0.0, 1.0],
        0.9,
    );
    assert_eq!(bytes.len(), WEATHER_UNIFORM_BYTES);
    let read_f32 =
        |slot: usize| f32::from_le_bytes(bytes[slot * 4..slot * 4 + 4].try_into().unwrap());
    // camera_alt_time starts after 3 mat4s (48 floats):
    assert_eq!(read_f32(48), 500.0);
    assert_eq!(read_f32(50), 1.0); // cloud_count
    // layer 0 base_m starts after 48 + 24 = 72 floats:
    assert_eq!(read_f32(72), 1_200.0);
    assert_eq!(read_f32(73), 2_800.0);
}
