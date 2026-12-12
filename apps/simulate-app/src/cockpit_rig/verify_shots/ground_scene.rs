//! Opt-in scene startup and batch rendering through the flight viewport.

use std::path::PathBuf;

use sim_core::ControlInputs;
use sim_geo::{Geodetic, LocalFrame, ecef_to_geodetic, geodetic_to_ecef};
use sim_render::{Camera, CameraPose};
use sim_scenario::SimTimeScale;

use super::{SHOT_SIZE, VerifyHarness, poll_gpu};
use crate::error::AppSimError;
use crate::flight::scene::SceneRequest;
use crate::sky_rig::SkyFrame;

#[test]
#[ignore = "requires SIMULATE_TEST_SCENE, SIMULATE_HANGAR_DIR, SIMULATE_TEST_RENDERS and GPU"]
fn interactive_ground_scene() -> Result<(), AppSimError> {
    let path = std::env::var("SIMULATE_TEST_SCENE").expect("scene JSON");
    let dir = PathBuf::from(std::env::var_os("SIMULATE_TEST_RENDERS").expect("image folder"));
    std::fs::create_dir_all(&dir).expect("create image folder");
    let request = SceneRequest::parse(["--scene".to_owned(), path])?.expect("scene request");
    let mut h = VerifyHarness::new()?.expect("native headless GPU");
    let (flight, view) = request.load_into(h.flight)?;
    h.flight = flight;
    h.rig.supervisor_mut().set_viewport_mode(view);
    h.rig.set_show_instruments(false);
    h.rig.set_show_conformal_hud(false);
    let initial = h.flight.vehicle_state().position_ecef;
    let local = LocalFrame::at(&ecef_to_geodetic(initial));
    let sun = (local.up() + local.east() - local.north() * 0.3).normalize();
    let sky = SkyFrame::fixed_sun(h.flight.world().body(), sun);
    // Advance the plant alongside the viewport so streamed ground data
    // reaches the player and traffic before fixing the comparison cameras.
    for _ in 0..32 {
        let camera = h.flight.display_camera(view)?;
        h.rig
            .prepare_frame(&h.gpu.queue, SHOT_SIZE, &h.flight, &camera, &sky, &[])?;
        poll_gpu(&h.gpu)?;
        h.flight
            .advance_by(1. / 120., ControlInputs::default(), SimTimeScale::RealTime)?;
    }
    let settled = h.flight.vehicle_state().position_ecef;
    if let (Some(ground), Some(plant)) =
        (h.flight.display_ground_height_m(), h.flight.fdm_ground_m())
    {
        assert!(
            (ground - plant).abs() < 0.5,
            "player and terrain disagree about ground height"
        );
    }
    let fleet = h.flight.evaluate_npcs(ecef_to_geodetic(settled));
    assert!(!fleet.is_empty());
    let first = fleet.first().expect("traffic aircraft").placement.position;
    let stand = geodetic_to_ecef(&Geodetic::from_degrees(
        first.latitude,
        first.longitude,
        ecef_to_geodetic(settled).height_m,
    ));
    let center = (settled + stand) * 0.5;
    let span = (settled - stand).length().max(110.);
    let eye = center
        + ((stand - settled).cross(local.up()).normalize() * 0.65 + local.up() * 0.66) * span;
    let wide = Camera {
        pose: CameraPose::looking(eye, center - eye, local.up()),
        fov_y_rad: 45_f64.to_radians(),
        near_m: 0.5,
    };
    let chase = h.flight.display_camera(view)?;
    capture(&mut h, &sky, &chase, dir.join("scene-start.png"))?;
    capture(&mut h, &sky, &wide, dir.join("scene-fleet.png"))?;
    for _ in 0..24 {
        h.flight.advance_by(
            1. / 120.,
            ControlInputs {
                yaw: 1.,
                ..ControlInputs::default()
            },
            SimTimeScale::RealTime,
        )?;
    }
    assert!(h.flight.articulation().rudder_rad.abs() > 0.01);
    capture(&mut h, &sky, &chase, dir.join("scene-input.png"))?;
    capture_windows(&mut h, &sky, &dir)?;
    h.flight.restart()?;
    assert!((initial - h.flight.vehicle_state().position_ecef).length() < 0.01);
    assert_eq!(fleet.len(), h.flight.npc_count());
    Ok(())
}

fn capture_windows(
    h: &mut VerifyHarness,
    sky: &SkyFrame<'_>,
    dir: &std::path::Path,
) -> Result<(), AppSimError> {
    use sim_core::AirframeVisibility;
    use sim_scenario::OperatorViewportMode;
    let supervisor = h.rig.supervisor_mut();
    supervisor.set_vehicle_cameras(h.flight.vehicle_cameras());
    supervisor.set_viewport_mode(OperatorViewportMode::SensorAperture);
    supervisor.set_virtual_camera_index(0);
    let start = supervisor.active_virtual_camera(None).id;
    let mut count = 0_u32;
    loop {
        let (body, spec) = h.rig.supervisor().active_virtual_camera_on_body(None);
        if matches!(spec.airframe, AirframeVisibility::CabinWindow) {
            let camera =
                h.flight
                    .virtual_camera(body, &spec)
                    .ok_or_else(|| AppSimError::Screenshot {
                        detail: format!("missing window view {}", spec.id),
                    })?;
            capture(
                h,
                sky,
                &camera,
                dir.join(format!("scene-window-{count}.png")),
            )?;
            count = count.wrapping_add(1);
        }
        if h.rig.supervisor_mut().cycle_virtual_camera(None).id == start {
            break;
        }
    }
    assert!(count > 0, "missing cabin window camera");
    Ok(())
}

fn capture(
    h: &mut VerifyHarness,
    sky: &SkyFrame<'_>,
    cam: &Camera,
    path: PathBuf,
) -> Result<(), AppSimError> {
    for _ in 0..8 {
        let _frame = h
            .rig
            .prepare_frame(&h.gpu.queue, SHOT_SIZE, &h.flight, cam, sky, &[])?;
        poll_gpu(&h.gpu)?;
    }
    let pos = ecef_to_geodetic(h.flight.vehicle_state().position_ecef);
    let fleet = h.flight.evaluate_npcs(pos);
    let traffic = fleet.iter().map(|n| serde_json::json!({
        "model": n.model_key, "heading_deg": n.heading_rad.to_degrees(),
        "altitude_msl_m": n.placement.altitude_meters, "ground_msl_m": n.ground_height_msl_m,
        "latitude": n.placement.position.latitude, "longitude": n.placement.position.longitude
    })).collect::<Vec<_>>();
    let state = serde_json::json!({"camera": format!("{cam:?}"), "lat_deg":pos.lat_deg(),"lon_deg":pos.lon_deg(),
        "ellipsoid_m": pos.height_m, "ground_ellipsoid_m": h.flight.display_ground_height_m(),
        "fdm_ground_m":h.flight.fdm_ground_m(), "rudder_rad":h.flight.articulation().rudder_rad,
        "speed_m_s":h.flight.vehicle_state().velocity_ecef.length(), "traffic":traffic});
    std::fs::write(path.with_extension("json"), state.to_string()).map_err(|err| {
        AppSimError::Screenshot {
            detail: format!("{} frame metadata: {err}", path.display()),
        }
    })?;
    h.draw_flight_overlay_to_png(&path)
}
