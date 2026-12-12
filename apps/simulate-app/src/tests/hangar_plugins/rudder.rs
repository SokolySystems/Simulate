//! Opt-in proof of a prepared Tu-95 package's input-driven visual rudder.

#![cfg(all(test, not(target_arch = "wasm32")))]

use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use glam::{DMat4, DVec3};
use serde_json::{Value, json};
use sim_core::AirframeArticulation;
use sim_input::{
    AxisSource, Control, DeviceId, DeviceInfo, GamepadAxis, InputMapper, Layout, ProfileLibrary,
    RawInput,
};
use sim_maplibre::{HangarOrbit, HangarPreviewPass, PartRole, SlotCameraRole, UsdAircraftAsset};
use sim_render::HeadlessGpu;
use sim_scenario::SimTimeScale;

use crate::error::AppSimError;
use crate::flight::Flight;
use crate::gallery::{readback_target_rgba, save_png};
use crate::vehicles::FreeFlightVehicle;

const SIZE: [u32; 2] = [2560, 1600];
// This is the candidate's authoring contract, not a measured physical bearing axis.
const PIVOT: DVec3 = DVec3::new(0.0, -21.357_704_404_944_588, 5.61);
const AXIS: DVec3 = DVec3::new(0.0, -0.404_381_533_245_086_2, 0.914_590_386_769_046);

#[test]
#[ignore = "requires SIMULATE_TEST_HANGAR with tu-95ms/ and SIMULATE_TEST_RENDERS; a GPU is mandatory"]
fn tu95_candidate_player_rudder_renders() -> Result<(), AppSimError> {
    let hangar = required_path("SIMULATE_TEST_HANGAR");
    let output = required_path("SIMULATE_TEST_RENDERS");
    std::fs::create_dir_all(&output).map_err(|err| screenshot_error(&output, err))?;
    let mut flight = Flight::new()?;
    let id = flight
        .liveries_mut()
        .import_variant_dir(&hangar.join("tu-95ms"))?;
    assert_eq!(id, "tu-95ms");
    let manifest = json!(
        flight
            .liveries()
            .variant(&id)
            .expect("loaded variant")
            .package
            .manifest()
    );
    let slot = flight
        .liveries()
        .external_slot_by_id(&id)
        .expect("external slot");
    flight.select_vehicle(FreeFlightVehicle::External(slot))?;
    assert_eq!(
        flight.free_vehicle(),
        Some(FreeFlightVehicle::External(slot))
    );
    let samples = player_samples(&mut flight)?;
    let gpu = pollster::block_on(HeadlessGpu::new())?;
    assert_ne!(
        gpu.backend,
        wgpu::Backend::Gl,
        "a native GPU backend is required"
    );
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut results = Vec::new();
    for livery in ["rf-94121", "red-01"] {
        let asset = flight
            .liveries_mut()
            .usd_asset_for(&id, Some(livery))?
            .expect("candidate livery must compose");
        validate_candidate(&asset);
        let motion: Vec<Value> = samples.iter().map(|s| verify_motion(&asset, *s)).collect();
        let shots = render_livery(&gpu, &asset, &samples, &output, livery)?;
        results.push(
            json!({"livery": livery, "triangles": asset.triangle_count(),
                            "motion": motion, "screenshots": shots}),
        );
    }
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "GPU validation failed: {error:?}");
    let report = json!({"package": hangar.join("tu-95ms"), "verified_manifest": manifest,
        "size_px": SIZE, "backend": format!("{:?}", gpu.backend), "liveries": results,
        "scope": "Real gamepad mapper input through the external JSBSim player plant and USD draw transforms. Studio screenshots isolate the sampled rudder angle; other articulation is held at rest. No physical mechanism or airport-placement acceptance."});
    let path = output.join("rudder-input-checks.json");
    let bytes = serde_json::to_vec_pretty(&report).map_err(|e| screenshot_error(&path, e))?;
    std::fs::write(&path, bytes).map_err(|e| screenshot_error(&path, e))?;
    tracing::info!(path = %path.display(), "candidate rudder input and rendering checks passed");
    Ok(())
}

fn required_path(name: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).expect(name)
}

fn screenshot_error(path: &Path, error: impl std::fmt::Display) -> AppSimError {
    AppSimError::Screenshot {
        detail: format!("{}: {error}", path.display()),
    }
}

#[derive(Clone, Copy)]
struct Sample {
    requested_yaw: f64,
    mapped_yaw: f64,
    rudder_rad: f64,
    cockpit_yaw: f64,
}

fn player_samples(flight: &mut Flight) -> Result<Vec<Sample>, AppSimError> {
    let mut mapper = InputMapper::new(ProfileLibrary::default());
    mapper.handle(&RawInput::Connected(DeviceInfo {
        id: DeviceId(1),
        name: "rudder regression gamepad".to_owned(),
        vendor_id: None,
        product_id: None,
        layout: Layout::Standard,
    }));
    mapper.set(Control::Throttle, 0.6);
    let mut samples = Vec::new();
    for yaw in [0.0_f64, -1.0, -0.5, 0.0, 0.5, 1.0, 0.0] {
        for (axis, value) in [
            (GamepadAxis::LeftTrigger, (-yaw).max(0.0)),
            (GamepadAxis::RightTrigger, yaw.max(0.0)),
        ] {
            mapper.handle(&RawInput::Axis {
                device: DeviceId(1),
                source: AxisSource::Gamepad(axis),
                value: value as f32,
            });
        }
        let controls = mapper.controls();
        if yaw == 0.0 || yaw.abs() == 1.0 {
            assert!(
                (controls.yaw - yaw).abs() < 1e-12,
                "gamepad endpoint mapping changed"
            );
        } else {
            assert!(
                controls.yaw * yaw > 0.0 && controls.yaw.abs() < 0.75,
                "intermediate input lost its direction or range"
            );
        }
        for _ in 0..24 {
            flight.advance_by(1.0 / 120.0, controls, SimTimeScale::RealTime)?;
        }
        let art = flight.articulation();
        assert!(flight.vehicle_state().position_ecef.is_finite());
        assert!((art.cockpit.yaw_norm - controls.yaw).abs() < 1e-6);
        if yaw == 0.0 {
            assert!(
                art.rudder_rad.abs() < 1e-6,
                "rudder did not return to neutral"
            );
        } else {
            assert!(
                art.rudder_rad * controls.yaw < 0.0,
                "JSBSim rudder command sign reversed"
            );
            let full_scale = art.rudder_rad.abs() / controls.yaw.abs();
            assert!(
                (20.0..30.0).contains(&full_scale.to_degrees()),
                "unexpected rudder range"
            );
        }
        samples.push(Sample {
            requested_yaw: yaw,
            mapped_yaw: controls.yaw,
            rudder_rad: art.rudder_rad,
            cockpit_yaw: art.cockpit.yaw_norm,
        });
    }
    Ok(samples)
}

fn validate_candidate(asset: &UsdAircraftAsset) {
    assert!(
        asset
            .parts()
            .iter()
            .any(|p| p.prim_path.ends_with("/VerticalStabilizerRudderNose")),
        "prepared candidate nose is absent; refusing the installed legacy model"
    );
    validate_window_parts(asset);
    let mut moving = 0_usize;
    for part in asset.parts() {
        let name = part.prim_path.rsplit('/').next().expect("prim name");
        if name.starts_with("VerticalStabilizerRudder") {
            assert_eq!(part.role, PartRole::Rudder, "{}", part.prim_path);
            let axis = part
                .custom_hinge_axis
                .expect("explicit candidate hinge axis");
            assert!((axis - AXIS).length() < 1e-10, "candidate axis mismatch");
            assert!(
                part.rest_to_aircraft
                    .abs_diff_eq(DMat4::from_translation(PIVOT), 1e-10),
                "candidate pivot or local frame mismatch: {}",
                part.prim_path
            );
            moving = moving.wrapping_add(1);
        } else if name.starts_with("VerticalStabilizer") {
            assert_ne!(part.role, PartRole::Rudder, "fixed fin incorrectly moves");
        }
    }
    assert!(
        moving >= 5,
        "candidate's separately bound rudder surfaces are missing"
    );
}

// A cabin mask must leave the nacelles around the struts, even when
// gear animation hides the moving struts and doors.
fn validate_window_parts(asset: &UsdAircraftAsset) {
    for gear_pos_norm in [0.0, 1.0] {
        let pose = AirframeArticulation {
            gear_pos_norm,
            ..AirframeArticulation::default()
        };
        let visible = asset.evaluate_draws(&pose, SlotCameraRole::LeftCabinWindow);
        let shown = |name: &str| {
            visible.iter().any(|draw| {
                asset.parts()[draw.part_index].prim_path.rsplit('/').next() == Some(name)
            })
        };
        assert!(shown("NacellesNK12MP"));
        for side in ["Left", "Right"] {
            for part in ["Roof", "Walls", "TrunnionBearings"] {
                assert!(
                    shown(&format!("MainGearBay{side}{part}")),
                    "missing {side} bay {part}"
                );
            }
            for part in ["Oleo", "SideDoor", "ForwardDoor"] {
                assert_eq!(
                    shown(&format!("MainGear{side}{part}")),
                    gear_pos_norm > 0.0,
                    "{side} {part}"
                );
            }
        }
    }
}

fn verify_motion(asset: &UsdAircraftAsset, sample: Sample) -> Value {
    let rest = AirframeArticulation::default();
    let posed = AirframeArticulation {
        rudder_rad: sample.rudder_rad,
        ..rest
    };
    let neutral = asset.evaluate_draws(&rest, SlotCameraRole::External);
    let moved = asset.evaluate_draws(&posed, SlotCameraRole::External);
    assert_eq!(neutral.len(), moved.len());
    let mut max_error = 0.0_f64;
    let mut max_displacement = 0.0_f64;
    let mut fixed_parts = 0_usize;
    let mut moving_parts = 0_usize;
    let angle = -sample.rudder_rad;
    for (before, after) in neutral.iter().zip(&moved) {
        assert_eq!(before.part_index, after.part_index);
        let part = &asset.parts()[before.part_index];
        if part.role != PartRole::Rudder {
            assert_eq!(
                before.part_to_aircraft, after.part_to_aircraft,
                "unrelated part moved: {}",
                part.prim_path
            );
            fixed_parts = fixed_parts.wrapping_add(1);
            continue;
        }
        moving_parts = moving_parts.wrapping_add(1);
        for vertex in &part.vertices {
            let local = DVec3::from_array(vertex.position.map(f64::from));
            let old = before.part_to_aircraft.transform_point3(local);
            let actual = after.part_to_aircraft.transform_point3(local);
            let delta = old - PIVOT;
            let expected = PIVOT
                + delta * angle.cos()
                + AXIS.cross(delta) * angle.sin()
                + AXIS * AXIS.dot(delta) * (1.0 - angle.cos());
            max_error = max_error.max((actual - expected).length());
            max_displacement = max_displacement.max((actual - old).length());
        }
    }
    assert!(
        max_error < 1e-9,
        "rendered transform diverges from the shared hinge: {max_error}"
    );
    assert!(fixed_parts > 0 && moving_parts >= 5);
    if sample.requested_yaw != 0.0 {
        assert!(max_displacement > 0.05, "rudder did not visibly move");
    }
    json!({"requested_yaw": sample.requested_yaw, "mapped_yaw": sample.mapped_yaw,
           "cockpit_yaw": sample.cockpit_yaw, "rudder_rad": sample.rudder_rad,
           "fixed_parts": fixed_parts, "moving_parts": moving_parts,
           "maximum_position_error_m": max_error, "maximum_displacement_m": max_displacement})
}

fn render_livery(
    gpu: &HeadlessGpu,
    asset: &UsdAircraftAsset,
    samples: &[Sample],
    output: &Path,
    livery: &str,
) -> Result<Vec<Value>, AppSimError> {
    let mut pass = HangarPreviewPass::new(&gpu.device, SIZE)?;
    pass.set_asset(&gpu.device, &gpu.queue, asset)?;
    let mut report = Vec::new();
    for (view, azimuth) in [("rear-port", PI + 0.6), ("rear-starboard", PI - 0.6)] {
        let orbit = HangarOrbit {
            azimuth_rad: azimuth,
            elevation_rad: 0.18,
            zoom: 1.12,
            auto_rotate: false,
        };
        let neutral = render(gpu, &mut pass, &orbit, 0.0)?;
        let name = format!("{livery}-{view}-neutral.png");
        save_png(&output.join(&name), SIZE, neutral.clone())?;
        let mut least_motion = usize::MAX;
        for (pose, yaw) in [("left", -1.0), ("right", 1.0)] {
            let sample = samples
                .iter()
                .find(|s| s.requested_yaw == yaw)
                .expect("full input sample");
            let rgba = render(gpu, &mut pass, &orbit, sample.rudder_rad)?;
            let changed = changed_pixels(&neutral, &rgba);
            least_motion = least_motion.min(changed);
            let name = format!("{livery}-{view}-{pose}.png");
            save_png(&output.join(&name), SIZE, rgba)?;
            report.push(
                json!({"file": name, "yaw": yaw, "rudder_rad": sample.rudder_rad,
                               "changed_pixels": changed, "azimuth_rad": azimuth}),
            );
        }
        // MSAA resolve can vary at isolated edge pixels. Measure the noise floor
        // on a round trip; both endpoint differences must stand well above it.
        let repeat = render(gpu, &mut pass, &orbit, 0.0)?;
        let noise = changed_pixels(&neutral, &repeat);
        assert!(
            noise <= 128 && least_motion > 20 * noise.max(1),
            "{livery}/{view} neutral drift {noise} pixels, smaller endpoint change {least_motion}"
        );
        report.push(json!({"file": name, "yaw": 0.0, "azimuth_rad": azimuth, "neutral_repeat_changed_pixels":noise}));
    }
    Ok(report)
}

fn changed_pixels(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).take(3).any(|(x, y)| x.abs_diff(*y) > 4))
        .count()
}

fn render(
    gpu: &HeadlessGpu,
    pass: &mut HangarPreviewPass,
    orbit: &HangarOrbit,
    rudder_rad: f64,
) -> Result<Vec<u8>, AppSimError> {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("candidate player rudder"),
        });
    let art = AirframeArticulation {
        rudder_rad,
        ..AirframeArticulation::default()
    };
    pass.render(&gpu.device, &gpu.queue, &mut encoder, &art, orbit)?;
    gpu.queue.submit([encoder.finish()]);
    readback_target_rgba(&gpu.device, &gpu.queue, pass.texture())
}
