//! Operator photograph of N642SP and the comparable N328ME trainer panel.
//! Original pixels, attribution and pose limitations are in vehicles/c172s/design/visual.md.

use std::path::Path;

use glam::{DVec2, DVec3, Vec3};
use sim_maplibre::UsdAircraftAsset;
use sim_render::{Camera, CameraPose};

use super::super::super::photomatch::{Resection, resect};
use super::super::super::vehicle_views::{draw_camera, draw_camera_lit};
use super::super::{audit_sun, model_to_body};
use super::{AppSimError, VerifyHarness};

fn feature(model: &UsdAircraftAsset, suffix: &str) -> Result<DVec3, AppSimError> {
    let points = model
        .parts()
        .iter()
        .filter(|part| part.prim_path.ends_with(suffix))
        .flat_map(|p| {
            p.vertices.iter().map(move |v| {
                p.rest_to_aircraft
                    .transform_point3(Vec3::from(v.position).as_dvec3())
            })
        })
        .filter(|p| suffix != "/Doors/Brushed" || p.x > 0.);
    let (low, high) = points.fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    let mut center = (low + high) * 0.5;
    if suffix == "/PropellerHub/Spinner" {
        center.y = high.y;
    }
    if !center.is_finite() {
        return Err(AppSimError::Screenshot {
            detail: format!("missing reference feature {suffix}"),
        });
    }
    Ok(center)
}

/// Six independent 3D landmarks on the uncompressed model fix the exterior camera.
fn exterior(model: &UsdAircraftAsset) -> Result<Resection, AppSimError> {
    let data = [
        (feature(model, "/BeaconLight")?, [47., 149.]),
        (feature(model, "/NoseWheel/Tire")?, [522., 361.]),
        (feature(model, "/WheelRight/Tire")?, [349., 346.]),
        (feature(model, "/WheelLeft/Tire")?, [435., 356.]),
        (feature(model, "/PropellerHub/Spinner")?, [609., 265.]),
        (feature(model, "/NavLightRight")?, [223., 157.]),
    ];
    resect(&data, [750., 496.], false).ok_or_else(|| AppSimError::Screenshot {
        detail: "could not resect the N642SP operator photograph".to_owned(),
    })
}

/// Frontal scale check using the two outside instrument centres. Keep the
/// four remaining flight faces and the tachometer out of the calibration.
fn panel_errors(model: &UsdAircraftAsset) -> Result<Vec<f64>, AppSimError> {
    let plane = |name| feature(model, name).map(|p| DVec2::new(p.x, -p.z));
    let left = plane("/top_left/airspeed")?;
    let right = plane("/top_right/altimeter")?;
    let origin = DVec2::new(213., 121.);
    let dx = (DVec2::new(403., 120.) - origin) / (right.x - left.x);
    let dy = DVec2::new(-dx.y, dx.x);
    let mut errors = Vec::new();
    for (name, x, y) in [
        ("/top_center/attitude", 310., 120.),
        ("/bottom_left/turn", 214., 221.),
        ("/bottom_center/heading", 312., 216.),
        ("/bottom_right/vertical_speed", 402., 216.),
        ("/engine_1/tachometer", 405., 314.),
    ] {
        let offset = plane(name)? - left;
        let projected = origin + offset.x * dx + offset.y * dy;
        errors.push(projected.distance(DVec2::new(x, y)));
    }
    Ok(errors)
}

/// Check the same landmarks for disk candidates and installed models. Only
/// the default tail appears in the exterior reference photograph.
fn check_landmarks(
    model: &UsdAircraftAsset,
    tail: &str,
) -> Result<(Resection, String), AppSimError> {
    let solution = exterior(model)?;
    let lever = feature(model, "/Doors/Brushed")?;
    let projected = solution
        .pose
        .project(lever)
        .ok_or_else(|| AppSimError::Screenshot {
            detail: "N642SP door handle is behind the fitted camera".to_owned(),
        })?;
    let discrepancy = DVec2::from(projected).distance(DVec2::new(373., 262.));
    let mut report = format!(
        "N642SP operator pose at 750 x 496\n{:?}\nSix-point RMS {:.2} px\nHeld-out lever {discrepancy:.2} px\n",
        solution.pose, solution.rms_px
    );
    // Bound both residuals by half the visible handle width (x=367 to 380).
    assert!(solution.rms_px < 6.5 && discrepancy < 6.5, "{report}");
    if tail == "n172sp" {
        let errors = panel_errors(model)?;
        report.push_str(&format!(
            "N328ME panel at 1080 x 607\nHeld-out attitude, turn, heading, VSI and tachometer {errors:.1?} px\n"
        ));
        // Require each held-out centre inside its observed 79-pixel case.
        assert!(errors.into_iter().all(|e| e < 39.5), "{report}");
    } else {
        assert!(feature(model, "/Avionics/MainDisplay/Screen")?.is_finite());
        report.push_str(
            "Glass panel measured in IMG_0420, bezel check in IMG_0393. See fit_panel.py.\n",
        );
    }
    Ok((solution, report))
}

#[test]
fn c172s_photo_landmarks_use_the_exported_stations() -> Result<(), AppSimError> {
    let model = UsdAircraftAsset::builtin(super::BuiltinAirframe::N642sp)?;
    check_landmarks(&model, "n642sp")?;
    let trainer = UsdAircraftAsset::embedded_c172s_n172sp()?;
    check_landmarks(&trainer, "n172sp")?;
    Ok(())
}

/// Capture the declared close-up at the same position used by the view selector.
pub(super) fn main_display(h: &mut VerifyHarness, dir: &Path) -> Result<(), AppSimError> {
    let spec = h
        .flight
        .vehicle_cameras()
        .iter()
        .find(|spec| spec.id == "main_display")
        .cloned()
        .ok_or_else(|| AppSimError::Screenshot {
            detail: "missing main display view".to_owned(),
        })?;
    let (body, _) = h.rig.supervisor().active_virtual_camera_on_body(None);
    let camera = h.flight.virtual_camera(body, &spec);
    draw_camera(h, |_| camera, &dir.join("main_display.png"))
}

pub(super) fn draw(
    h: &mut VerifyHarness,
    model: &UsdAircraftAsset,
    tail: &str,
    dir: &Path,
) -> Result<(), AppSimError> {
    let (solution, report) = check_landmarks(model, tail)?;
    std::fs::write(dir.join("reference.txt"), report).map_err(|err| AppSimError::Screenshot {
        detail: err.to_string(),
    })?;
    let pose = solution.pose;
    let axes = pose.mesh_to_optical.conjugate();
    let camera = |h: &VerifyHarness| {
        let state = h.flight.display_vehicle_state();
        let to_ecef = |p| state.attitude * model_to_body(p);
        let origin = h.flight.model_origin_from_cg_frd_m();
        let eye = state.position_ecef + state.attitude * origin + to_ecef(pose.eye);
        Some(Camera {
            pose: CameraPose::looking(eye, to_ecef(axes * DVec3::Z), to_ecef(axes * DVec3::NEG_Y)),
            fov_y_rad: pose.fov_y_rad(496.),
            near_m: 0.05,
        })
    };
    draw_camera_lit(h, camera, audit_sun(h), &dir.join("operator_pose.png"))
}
