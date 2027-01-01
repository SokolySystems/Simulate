//! Conformal frame stamps of the window, sensor, and SVS cameras, and the geoid
//! undulation they are stamped with.

use glam::DVec3;
use sim_core::{SensorExposureEvent, SimInstant, SpectatorRig, VehicleState, VirtualCameraSpec};
use sim_geo::BodyEllipsoid;
use sim_maplibre::{
    ConformalFrameStamp, DEFAULT_FAR_CLIP_M, DEFAULT_NEAR_CLIP_M, conformal_stamp_from_pose,
    conformal_stamp_from_pose_on, conformal_stamp_from_vehicle_on, default_render_body,
    frustum_from_intrinsics, symmetric_frustum,
};
use sim_render::Camera;
use sim_scenery::CatalogVerticalDatum;

use crate::camera_view::{COCKPIT_FOV_Y_DEG, COCKPIT_NEAR_M, SVS_FOV_Y_DEG, svs_mount_for};
use crate::error::AppSimError;
use crate::vehicles::FreeFlightVehicle;

/// Geoid height above the WGS84 ellipsoid (`N = h − H`) the maps' altitudes are read
/// against: zero over a catalog whose terrain is ellipsoidal, the EGM96 undulation
/// otherwise, since real-world DEMs and the `AboveMsl` placements are orthometric.
#[must_use]
pub fn geoid_undulation_m(datum: Option<CatalogVerticalDatum>, lat_rad: f64, lon_rad: f64) -> f64 {
    match datum {
        Some(CatalogVerticalDatum::EllipsoidWgs84) => 0.0,
        Some(CatalogVerticalDatum::OrthometricMslEgm96) | None => {
            sim_geo::egm96_undulation_m(lat_rad, lon_rad)
        }
    }
}

/// The centerline cockpit-height SVS camera's stamp on the navigation solution `vehicle`
/// over `body`, its structural eye offset measured from the drawn airframe's origin
/// `model_origin_from_cg_frd_m` ahead of the centre of gravity.
pub fn svs_stamp(
    timestamp: SimInstant,
    body: BodyEllipsoid,
    active_vehicle: Option<FreeFlightVehicle>,
    vehicle: &VehicleState,
    model_origin_from_cg_frd_m: DVec3,
    [w, h]: [u32; 2],
    undulation_m: f64,
) -> Result<ConformalFrameStamp, AppSimError> {
    let frustum = symmetric_frustum(
        SVS_FOV_Y_DEG.to_radians(),
        w,
        h,
        DEFAULT_NEAR_CLIP_M,
        DEFAULT_FAR_CLIP_M,
    )?;
    Ok(conformal_stamp_from_vehicle_on(
        timestamp,
        body,
        default_render_body(body),
        vehicle,
        &svs_mount_for(active_vehicle),
        -model_origin_from_cg_frd_m,
        frustum,
        undulation_m,
    )?)
}

/// The sensor camera's stamp at `exposure`'s exact instant, posed on its truth state:
/// exactly for a sensor aboard, steadied by `spectator` for a view from outside.
pub fn sensor_exposure_stamp(
    spectator: &mut SpectatorRig,
    body: BodyEllipsoid,
    cam_spec: &VirtualCameraSpec,
    exposure: &SensorExposureEvent,
    undulation_m: f64,
) -> Result<ConformalFrameStamp, AppSimError> {
    let time_s = exposure
        .exposure_at
        .duration_since(SimInstant::START)
        .as_seconds();
    spectator.track(time_s, &exposure.state);
    let (pose, intrinsics) = spectator
        .pose_and_intrinsics_on(cam_spec, &body, &exposure.state, DVec3::ZERO)
        .map_err(sim_scenario::ScenarioError::from)?;
    let frustum = frustum_from_intrinsics(&intrinsics, DEFAULT_NEAR_CLIP_M, DEFAULT_FAR_CLIP_M)?;
    Ok(conformal_stamp_from_pose_on(
        exposure.exposure_at,
        body,
        default_render_body(body),
        &pose,
        frustum,
        undulation_m,
    )?)
}

/// The window camera's stamp at `size_px`.
pub fn build_camera_stamp(
    timestamp: SimInstant,
    camera: &Camera,
    size_px: [u32; 2],
    undulation_m: f64,
) -> Result<ConformalFrameStamp, AppSimError> {
    let [w_px, h_px] = size_px;
    let fov_y = if camera.fov_y_rad.is_finite() && camera.fov_y_rad > 0.01 {
        camera.fov_y_rad
    } else {
        COCKPIT_FOV_Y_DEG.to_radians()
    };
    let pose_ecef = sim_core::CameraPoseEcef {
        position_ecef: camera.pose.position_ecef,
        orientation: camera.pose.orientation,
    };
    let near_m = effective_near_m(camera.near_m);
    let frustum = symmetric_frustum(fov_y, w_px.max(1), h_px.max(1), near_m, DEFAULT_FAR_CLIP_M)?;
    Ok(conformal_stamp_from_pose(
        timestamp,
        &pose_ecef,
        frustum,
        undulation_m,
    )?)
}

// A survey photograph may be focused inside the cockpit's normal 50 mm near plane.
// Restrict the shorter clip distance to this capture, including on the parallel test runner.
#[cfg(test)]
thread_local! {
    static MACRO_LENS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
impl super::MapLibreRig {
    /// Allow 5 mm near focus for one offscreen macro inspection on this thread.
    pub(crate) fn with_macro_lens<T>(capture: impl FnOnce() -> T) -> T {
        struct Reset(bool);
        impl Drop for Reset {
            fn drop(&mut self) {
                MACRO_LENS.set(self.0);
            }
        }
        let _reset = Reset(MACRO_LENS.replace(true));
        capture()
    }
}

/// Near clip distance for window cameras: honors finite positive caller values clamped to
/// `[COCKPIT_NEAR_M, DEFAULT_FAR_CLIP_M)`, falling back to `DEFAULT_NEAR_CLIP_M`.
pub(crate) fn effective_near_m(near_m: f64) -> f64 {
    #[cfg(test)]
    if MACRO_LENS.get() && (0.005..COCKPIT_NEAR_M).contains(&near_m) {
        return near_m;
    }
    if near_m.is_finite() && near_m > 0.0 {
        near_m.clamp(COCKPIT_NEAR_M, DEFAULT_FAR_CLIP_M - 1.0)
    } else {
        DEFAULT_NEAR_CLIP_M
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera_view::pilot_eye_mount;
    use sim_geo::Geodetic;

    #[test]
    fn macro_focus_is_local_to_the_inspection() {
        let inspect = crate::map_rig::MapLibreRig::with_macro_lens;
        assert_eq!(effective_near_m(0.005), COCKPIT_NEAR_M);
        inspect(|| {
            assert_eq!(effective_near_m(0.005), 0.005);
            assert_eq!(effective_near_m(0.0), DEFAULT_NEAR_CLIP_M);
        });
        assert_eq!(effective_near_m(0.005), COCKPIT_NEAR_M);
    }

    #[test]
    fn svs_stamp_applies_model_origin_from_cg_lever_arm() -> Result<(), AppSimError> {
        let vehicle =
            VehicleState::level_flight(&Geodetic::from_degrees(39.13, -75.47, 100.0), 0.2, 55.0);
        let model_origin_from_cg = DVec3::new(0.45, 0.0, -0.35);
        let undulation_m = -34.0;
        let stamp = svs_stamp(
            SimInstant::START,
            BodyEllipsoid::WGS84,
            Some(FreeFlightVehicle::JsbsimC172),
            &vehicle,
            model_origin_from_cg,
            [480, 360],
            undulation_m,
        )?;
        let pilot = pilot_eye_mount().pose(&vehicle, -model_origin_from_cg);
        let pilot_geo = BodyEllipsoid::WGS84.fixed_to_geodetic(pilot.position_ecef);
        let pilot_msl_m = pilot_geo.height_m - undulation_m;
        assert!(
            (stamp.anchor.altitude_msl_m - pilot_msl_m).abs() < 1e-6,
            "SVS eye MSL {:.6} m must match pilot eye MSL {:.6} m",
            stamp.anchor.altitude_msl_m,
            pilot_msl_m
        );
        Ok(())
    }
}
