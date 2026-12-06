use glam::Mat4;
use sim_render::{
    CloudLayerRender, WeatherRenderFrame, WindshieldEquipment, WindshieldPropulsionLayout,
    WindshieldWiperMode,
};

use super::{
    gpu::{
        WorldDepthMode, cockpit_mesh_shader_source, cockpit_shader_source, generate_detail_volume,
        generate_shape_volume, world_shader_source,
    },
    rain_sim::{RAIN_H, RAIN_W, WindshieldRainSim},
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
        sources.push((
            format!("cockpit_mesh_none_{fmt:?}"),
            cockpit_mesh_shader_source(fmt, WorldDepthMode::None),
        ));
        sources.push((
            format!("cockpit_mesh_single_{fmt:?}"),
            cockpit_mesh_shader_source(fmt, WorldDepthMode::SingleSample),
        ));
        sources.push((
            format!("cockpit_mesh_msaa_{fmt:?}"),
            cockpit_mesh_shader_source(fmt, WorldDepthMode::MultiSample),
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
    // layer 0 base_m starts after 64 + 48 = 112 floats:
    assert_eq!(read_f32(112), 1_200.0);
    assert_eq!(read_f32(113), 2_800.0);
}

#[test]
fn cloud_noise_volume_textures_are_populated_and_seamless() {
    let shape = generate_shape_volume(8);
    assert_eq!(shape.len(), 8 * 8 * 8 * 4);
    assert!(shape.iter().any(|&v| v > 150));
    assert!(shape.iter().any(|&v| v < 100));

    let detail = generate_detail_volume(8);
    assert_eq!(detail.len(), 8 * 8 * 8 * 4);
    assert!(detail.iter().any(|&v| v > 150));
}

fn sample_idle_rain_frame() -> WeatherRenderFrame {
    let mut frame = WeatherRenderFrame::CLEAR;
    frame.windshield.wetness = 0.85;
    frame.windshield.equipment = WindshieldEquipment::C172_GA;
    frame.windshield.glass_gravity_tan = [0.0, -7.2];
    frame.windshield.glass_airflow_tan = [0.0, 0.0];
    frame.windshield.propwash_m_s = 1.0;
    frame
}

#[test]
fn stateful_rain_sim_responds_to_propwash_and_wing_layout() {
    let idle_frame = sample_idle_rain_frame();
    let mut idle_sim = WindshieldRainSim::new();
    idle_sim.step_and_rasterize(&idle_frame.windshield, 0.0);
    for i in 1..40 {
        idle_sim.step_and_rasterize(&idle_frame.windshield, i as f32 / 30.0);
    }
    let mean_idle_vv = idle_sim.mean_vertical_velocity();
    assert!(
        mean_idle_vv > 0.0,
        "idle C172 drops should gravity-creep downward (+v, mean vv = {mean_idle_vv})"
    );
    assert_eq!(idle_sim.rgba_bytes().len(), RAIN_W * RAIN_H * 4);
    assert!(idle_sim.rgba_bytes().iter().any(|&b| b != 128 && b != 0));

    let mut prop_frame = idle_frame;
    prop_frame.windshield.propwash_m_s = 42.0;
    prop_frame.windshield.prop_swirl_rad_s = 5.5;
    prop_frame.windshield.reset_epoch = 2;
    let mut prop_sim = WindshieldRainSim::new();
    prop_sim.step_and_rasterize(&prop_frame.windshield, 0.0);
    for i in 1..35 {
        prop_sim.step_and_rasterize(&prop_frame.windshield, i as f32 / 30.0);
    }
    let mean_prop_vv = prop_sim.mean_vertical_velocity();
    assert!(
        mean_prop_vv < 0.0,
        "high-throttle C172 nose propwash should drive drops upward (-v, mean vv = {mean_prop_vv})"
    );

    let mut wing_frame = prop_frame;
    wing_frame.windshield.equipment.propulsion_layout =
        WindshieldPropulsionLayout::WingMountedProps;
    wing_frame.windshield.propwash_m_s = 0.0;
    wing_frame.windshield.prop_swirl_rad_s = 0.0;
    wing_frame.windshield.reset_epoch = 3;
    let mut wing_sim = WindshieldRainSim::new();
    wing_sim.step_and_rasterize(&wing_frame.windshield, 0.0);
    for i in 1..35 {
        wing_sim.step_and_rasterize(&wing_frame.windshield, i as f32 / 30.0);
    }
    let mean_wing_vv = wing_sim.mean_vertical_velocity();
    assert!(
        mean_wing_vv > 0.0,
        "wing-mounted prop aircraft at idle airspeed has zero cowl propwash (mean vv = {mean_wing_vv})"
    );
}

#[test]
fn stateful_rain_sim_gates_wiper_by_equipment() {
    let idle_frame = sample_idle_rain_frame();
    let mut unwiped_sim = WindshieldRainSim::new();
    unwiped_sim.step_and_rasterize(&idle_frame.windshield, 0.0);
    let unwiped_pool = unwiped_sim.mean_region_pooling(0.32, 0.56, 0.35, 0.65);
    let unwiped_clear = unwiped_sim.mean_region_cleared(0.32, 0.56, 0.35, 0.65);

    let mut wiper_frame = idle_frame;
    wiper_frame.windshield.equipment = WindshieldEquipment::HEAVY_WIPER_JET;
    wiper_frame.windshield.wiper_mode = WindshieldWiperMode::Slow;
    wiper_frame.windshield.wiper_angle_rad = 1.15;
    wiper_frame.windshield.wiper_wake_strength = 0.90;
    wiper_frame.windshield.reset_epoch = 4;
    let mut wiper_sim = WindshieldRainSim::new();
    wiper_sim.step_and_rasterize(&wiper_frame.windshield, 0.0);
    let wiped_pool = wiper_sim.mean_region_pooling(0.32, 0.56, 0.35, 0.65);
    let wiped_clear = wiper_sim.mean_region_cleared(0.32, 0.56, 0.35, 0.65);
    assert!(
        wiped_clear > unwiped_clear + 0.35 && wiped_pool <= unwiped_pool * 0.55,
        "equipped jet wiper should clear swept arc (clear: {wiped_clear} vs {unwiped_clear}, pool: {wiped_pool} vs {unwiped_pool})"
    );

    let mut c172_ignored_wiper = wiper_frame;
    c172_ignored_wiper.windshield.equipment = WindshieldEquipment::C172_GA;
    c172_ignored_wiper.windshield.reset_epoch = 5;
    let mut c172_sim = WindshieldRainSim::new();
    c172_sim.step_and_rasterize(&c172_ignored_wiper.windshield, 0.0);
    let c172_clear = c172_sim.mean_region_cleared(0.32, 0.56, 0.35, 0.65);
    assert!(
        (c172_clear - unwiped_clear).abs() < 0.05,
        "C172 without wiper equipment must ignore wiper clearing ({c172_clear} vs unwiped {unwiped_clear})"
    );
}
