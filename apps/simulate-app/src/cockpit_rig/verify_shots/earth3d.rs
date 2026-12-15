//! Compare the offline compositor at a fixed Midtown eye with and without
//! a local region. Use separate launches so no test mutates process settings.

use super::*;
use glam::{DQuat, DVec3, EulerRot};
use sim_core::CameraMount;
use sim_geo::{BodyEllipsoid, Geodetic, LocalFrame};

pub(super) fn credits(rig: &CockpitRig) -> Option<&str> {
    rig.maps().and_then(|m| m.earth3d_attribution.as_deref())
}

#[test]
#[ignore = "requires native offline scenery, a GPU and SIMULATE_VISUAL_OUT_DIR"]
fn offline_midtown_cockpit() -> Result<(), AppSimError> {
    assert_eq!(ScenerySource::from_environment(), ScenerySource::Catalog);
    let out = PathBuf::from(std::env::var_os("SIMULATE_VISUAL_OUT_DIR").unwrap());
    let mut h = VerifyHarness::new()?.unwrap();
    let credits = credits(&h.rig);
    let signed = std::env::var("SIMULATE_EARTH3D_REGION").as_deref() == Ok("nyc-midtown");
    assert_eq!(credits.is_some_and(|c| !c.is_empty()), signed);
    let label = if signed { "midtown" } else { "catalog" };
    let mode = OperatorViewportMode::Cockpit;
    h.rig.supervisor_mut().set_viewport_mode(mode);
    let mut cam = h.flight.display_camera(mode)?;
    let eye = Geodetic {
        lat_rad: 40.746_f64.to_radians(),
        lon_rad: (-73.994_f64).to_radians(),
        height_m: 365.,
    };
    let attitude = DQuat::from_euler(
        EulerRot::ZYX,
        29.8_f64.to_radians(),
        (-34_f64).to_radians(),
        0.,
    );
    cam.pose.position_ecef = BodyEllipsoid::WGS84.geodetic_to_fixed(&eye);
    cam.pose.orientation = DQuat::from_mat3(&LocalFrame::at(&eye).ned_to_ecef())
        * attitude
        * CameraMount::forward_nose(DVec3::ZERO)
            .body_to_camera
            .inverse();
    let sun = DVec3::new(0.2, -0.8, 0.65).normalize();
    for (period, dir) in [("day", sun), ("night", -sun)] {
        let sky = SkyFrame::fixed_sun(h.flight.world().body(), dir);
        for _ in 0..48 {
            h.rig.invalidate_chart();
            let _globe =
                h.rig
                    .prepare_frame(&h.gpu.queue, SHOT_SIZE, &h.flight, &cam, &sky, &[])?;
            poll_gpu(&h.gpu)?;
        }
        h.draw_flight_overlay_to_png(&out.join(format!("cockpit-{label}-{period}.png")))?;
    }
    Ok(())
}
