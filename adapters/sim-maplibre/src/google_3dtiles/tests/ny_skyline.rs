//! Live NY Skyline & Verrazzano/Liberty moving-flight verification + profiling harness.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glam::DVec3;
use image::{ImageBuffer, Rgba};
use sim_core::{CameraMount, SimInstant, VehicleState};
use sim_geo::{Geodetic, egm96_undulation_m, geodetic_to_ecef};

use super::super::{GoogleTilesConfig, GoogleTilesStatus, SecretString};
use crate::{
    CockpitDeviceTier, ConformalFrameStamp, SceneryEndpoints, SharedMapRuntime, TruthSceneConfig,
    TruthSceneFrame, TruthSceneMap, TruthSlotMask, UsdAircraftAsset, conformal_stamp_from_vehicle,
    symmetric_frustum, truth_real_world_style,
};

struct Shot {
    name: &'static str,
    lat_deg: f64,
    lon_deg: f64,
    alt_msl_m: f64,
    heading_deg: f64,
}

const NY_SHOTS: [Shot; 3] = [
    Shot {
        name: "ny_demo_vz_bridge",
        lat_deg: 40.5800,
        lon_deg: -74.0460,
        alt_msl_m: 260.0,
        heading_deg: 3.0,
    },
    Shot {
        name: "ny_demo_liberty_north",
        lat_deg: 40.6845,
        lon_deg: -74.0365,
        alt_msl_m: 335.0,
        heading_deg: 20.0,
    },
    Shot {
        name: "ny_demo_midtown_moving",
        lat_deg: 40.728,
        lon_deg: -74.020,
        alt_msl_m: 380.0,
        heading_deg: 35.0,
    },
];

fn save_shot_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(width, height, rgba.to_vec()).expect("valid rgba frame");
    img.save(path).expect("save png");
}

fn stamp_at(shot: &Shot, dt_s: f64) -> ConformalFrameStamp {
    let undulation = egm96_undulation_m(shot.lat_deg.to_radians(), shot.lon_deg.to_radians());
    let mut geo = Geodetic::from_degrees(shot.lat_deg, shot.lon_deg, shot.alt_msl_m + undulation);
    let mut vehicle = VehicleState::level_flight(&geo, shot.heading_deg.to_radians(), 55.0);
    let step_ecef = vehicle.velocity_ecef * dt_s;
    vehicle.position_ecef += step_ecef;
    geo = sim_geo::ecef_to_geodetic(vehicle.position_ecef);
    let _ = geo;
    conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &CameraMount::forward_nose(DVec3::ZERO),
        DVec3::ZERO,
        symmetric_frustum(58.0_f64.to_radians(), 1280, 720, 1.0, 300_000.0).unwrap(),
        undulation,
    )
    .unwrap()
}

fn render_once(truth: &mut TruthSceneMap, step: u64, stamp: ConformalFrameStamp) -> Duration {
    let t0 = Instant::now();
    truth
        .render_frame_slots(
            TruthSceneFrame {
                timestamp: Duration::from_millis(step.saturating_mul(16)),
                otw_stamp: Some(stamp),
                stereo_right_stamp: None,
                sensor_stamp: None,
                extra_camera_slots: &[],
                entities: &[],
                aircraft: &[],
                ownship_camera_roles: &[],
                polar_runway: None,
            },
            TruthSlotMask::OTW_ONLY,
        )
        .unwrap();
    t0.elapsed()
}

fn stream_and_profile(truth: &mut TruthSceneMap, shot: &Shot, out_dir: &Path, report: &mut String) {
    let start = Instant::now();
    let mut step = 0_u64;
    let mut settled = 0_u32;
    while start.elapsed() < Duration::from_secs(20) {
        step = step.wrapping_add(1);
        let stamp = stamp_at(shot, 0.0);
        let _ = render_once(truth, step, stamp);
        match truth.google_3dtiles_status() {
            GoogleTilesStatus::Error { message } => {
                panic!("{} failed with tiles error: {message}", shot.name);
            }
            GoogleTilesStatus::Active {
                loaded_tiles,
                drawn_tiles,
                in_flight,
                ..
            } if loaded_tiles >= 18 && drawn_tiles > 0 && in_flight == 0 => {
                settled = settled.wrapping_add(1);
                if settled >= 5 {
                    break;
                }
            }
            _ => settled = 0,
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    // Profile 30 consecutive moving frames at ~55 m/s along route heading.
    let mut frame_ms = Vec::with_capacity(30);
    let mut last_stamp = stamp_at(shot, 0.0);
    for i in 1..=30_u64 {
        step = step.wrapping_add(1);
        last_stamp = stamp_at(shot, (i as f64) * 0.016);
        frame_ms.push(render_once(truth, step, last_stamp).as_secs_f64() * 1_000.0);
    }
    let _ = render_once(truth, step.wrapping_add(1), last_stamp);
    let rgba = truth.read_slot_rgba(truth.otw_slot()).unwrap();
    save_shot_png(
        &out_dir.join(format!("{}.png", shot.name)),
        1280,
        720,
        &rgba,
    );
    let non_black = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 8 || px[1] > 8 || px[2] > 8)
        .count();
    let avg_ms = frame_ms.iter().sum::<f64>() / frame_ms.len().max(1) as f64;
    let max_ms = frame_ms.iter().copied().fold(0.0_f64, f64::max);
    let status = truth.google_3dtiles_status();
    let water_pruned = truth.google_3dtiles_water_pruned_count();
    writeln!(
        report,
        "{}: avg_ms={avg_ms:.2} max_ms={max_ms:.2} water_pruned={water_pruned} non_black={non_black}/{} status={status:?}",
        shot.name,
        1280 * 720
    )
    .expect("format");
    assert!(non_black > 200_000, "{} rendered mostly black", shot.name);
}

fn capture_lighting_variants(truth: &mut TruthSceneMap, out_dir: &Path) {
    let stamp = stamp_at(&NY_SHOTS[0], 0.0);
    // Warm Dusk sunset with moderate coastal wind
    truth.set_celestial(&crate::CelestialSkyInput {
        sun_direction_ecef: geodetic_to_ecef(&Geodetic::from_degrees(
            3.0,
            -162.0,
            149_600_000_000.0,
        ))
        .normalize(),
        sun_angular_radius_deg: Some(0.266),
        sun_visible_fraction: 1.0,
        moon: None,
        earth_shadow: None,
        twilight: crate::CelestialTwilight {
            night_end_deg: -6.0,
            day_start_deg: 6.0,
            night_brightness: 0.06,
        },
        stars: None,
    });
    truth.set_water_weather(crate::WaterWeatherParams::from_metar_surface(
        7.5, 210.0, 0.2,
    ));
    let _ = render_once(truth, 900, stamp);
    let dusk_rgba = truth.read_slot_rgba(truth.otw_slot()).unwrap();
    save_shot_png(&out_dir.join("ny_demo_vz_dusk.png"), 1280, 720, &dusk_rgba);

    // Night sky with full moon reflection on the Narrows
    truth.set_celestial(&crate::CelestialSkyInput {
        sun_direction_ecef: geodetic_to_ecef(&Geodetic::from_degrees(
            -30.0,
            90.0,
            149_600_000_000.0,
        ))
        .normalize(),
        sun_angular_radius_deg: Some(0.266),
        sun_visible_fraction: 1.0,
        moon: Some(crate::CelestialDisc {
            direction_ecef: geodetic_to_ecef(&Geodetic::from_degrees(52.0, -70.0, 384_400_000.0))
                .normalize(),
            angular_radius_deg: 0.26,
        }),
        earth_shadow: None,
        twilight: crate::CelestialTwilight {
            night_end_deg: -6.0,
            day_start_deg: 6.0,
            night_brightness: 0.08,
        },
        stars: None,
    });
    truth.set_water_weather(crate::WaterWeatherParams::from_metar_surface(
        5.0, 225.0, 0.1,
    ));
    let _ = render_once(truth, 901, stamp);
    let night_rgba = truth.read_slot_rgba(truth.otw_slot()).unwrap();
    save_shot_png(
        &out_dir.join("ny_demo_vz_night.png"),
        1280,
        720,
        &night_rgba,
    );
}

fn render_esri_moving_check(truth: &mut TruthSceneMap, out_dir: &Path, report: &mut String) {
    truth.set_google_3dtiles(None);
    let klga = Shot {
        name: "ny_esri_no_walls",
        lat_deg: 40.775,
        lon_deg: -73.875,
        alt_msl_m: 100.0,
        heading_deg: 277.0,
    };
    let mut step = 1000_u64;
    for i in 0..80_u64 {
        step = step.wrapping_add(1);
        let stamp = stamp_at(&klga, (i as f64) * 0.05);
        let _ = render_once(truth, step, stamp);
        std::thread::sleep(Duration::from_millis(25));
    }
    let mut frame_ms = Vec::with_capacity(20);
    for i in 80..100_u64 {
        step = step.wrapping_add(1);
        let stamp = stamp_at(&klga, (i as f64) * 0.05);
        frame_ms.push(render_once(truth, step, stamp).as_secs_f64() * 1_000.0);
    }
    let rgba = truth.read_slot_rgba(truth.otw_slot()).unwrap();
    save_shot_png(&out_dir.join("ny_esri_no_walls.png"), 1280, 720, &rgba);
    let avg_ms = frame_ms.iter().sum::<f64>() / frame_ms.len().max(1) as f64;
    let max_ms = frame_ms.iter().copied().fold(0.0_f64, f64::max);
    writeln!(
        report,
        "ny_esri_no_walls: avg_ms={avg_ms:.2} max_ms={max_ms:.2} tiles_status={:?}",
        truth.google_3dtiles_status()
    )
    .expect("format");
}

#[test]
#[ignore = "requires live network access and SIMULATE_GOOGLE_3DTILES_KEY"]
fn live_ny_skyline_renders_clean_skyscrapers() {
    let key = std::env::var("SIMULATE_GOOGLE_3DTILES_KEY")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .expect("SIMULATE_GOOGLE_3DTILES_KEY env var");
    let out_dir =
        std::env::var_os("SIMULATE_VISUAL_OUT_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let cache_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/simulate-tile-cache");
    let loader = crate::HybridTileLoader::new(None, Some(cache_dir)).into_shared_loader();
    let gpu = crate::tests::gpu::try_host_gpu().expect("host GPU");
    let runtime = SharedMapRuntime::new(
        gpu,
        CockpitDeviceTier::Desktop,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        Some(loader),
    )
    .unwrap();
    let style = truth_real_world_style(&SceneryEndpoints::real_world()).unwrap();
    let asset = std::sync::Arc::new(UsdAircraftAsset::embedded_c172().unwrap());
    let mut truth = TruthSceneMap::new(
        &runtime,
        style,
        TruthSceneConfig {
            otw_size: [1280, 720],
            stereo_otw: false,
            otw_depth_readout: false,
            sensor_size: [128, 128],
            request_overscan: 1.0,
        },
        asset,
    )
    .unwrap();
    // 14:00 NYC daytime afternoon sun in ECEF
    let sun_ecef =
        geodetic_to_ecef(&Geodetic::from_degrees(12.0, -90.0, 149_600_000_000.0)).normalize();
    truth.set_sun_direction_ecef(sun_ecef).unwrap();
    truth.set_water_tilejson_url(Some(crate::OPENFREEMAP_PLANET_TILEJSON_URL.to_owned()));
    truth.set_google_3dtiles(Some(GoogleTilesConfig::byok(SecretString::new(key))));

    let mut report = String::new();
    for shot in &NY_SHOTS {
        stream_and_profile(&mut truth, shot, &out_dir, &mut report);
    }
    capture_lighting_variants(&mut truth, &out_dir);
    render_esri_moving_check(&mut truth, &out_dir, &mut report);
    std::fs::write(out_dir.join("ny_profile.txt"), &report).expect("write profile report");
    tracing::info!("\n{report}");
}
