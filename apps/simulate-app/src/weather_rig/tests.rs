use super::*;
use crate::supervisor_rig::default_delaware_spawn;

#[test]
fn clear_isa_produces_clear_render_frame_and_standard_qnh() {
    let rig = WeatherRig::new();
    let pos = default_delaware_spawn();
    let utc = UtcTime::from_unix_seconds(1_780_000_000.0);
    let render = rig.build_render_frame(&pos, utc, 55.0, 12.0, 0.92, [0.0; 3], true);
    assert!(render.is_clear());
    let status = rig.telemetry_status("KDOV", &pos, utc, 180.0, 55.0, 1_013.25);
    assert_eq!(status.preset, WeatherPreset::ClearIsa);
    assert!((status.qnh_hpa - 1_013.25).abs() < 0.05);
}

#[test]
fn thunderstorm_and_custom_steppers_update_shared_atmosphere_and_render() {
    let mut rig = WeatherRig::new();
    let pos = default_delaware_spawn();
    let utc = UtcTime::from_unix_seconds(1_780_000_000.0);
    rig.select_preset(WeatherPreset::ThunderstormSquall, &pos, utc);
    let render = rig.build_render_frame(&pos, utc, 55.0, 16.0, 0.92, [0.0, 0.0, 55.0], true);
    assert!(!render.is_clear());
    assert!(render.cloud_count > 0);
    assert!(render.storm_count > 0);

    rig.toggle_clear_view_screen();
    rig.cycle_wiper_mode();
    let with_cv = rig.build_render_frame(&pos, utc, 55.0, 16.0, 0.92, [0.0, 0.0, 55.0], true);
    assert!(with_cv.windshield.clear_view_screen);
    assert_eq!(
        with_cv.windshield.wiper_mode,
        WindshieldWiperMode::Intermittent
    );

    rig.step_custom_param(WeatherParamId::Qnh, Step::Prev, &pos, utc);
    assert_eq!(rig.preset(), WeatherPreset::Custom);
    let status = rig.telemetry_status("KDOV", &pos, utc, 90.0, 55.0, 1_013.25);
    assert!(status.metar.contains("KDOV"));

    rig.toggle_all_anti_ice();
    assert!(rig.shared().anti_ice().pitot_heat);
    assert!(rig.shared().anti_ice().carb_heat);
    assert!(rig.shared().anti_ice().airframe_deice);
}
