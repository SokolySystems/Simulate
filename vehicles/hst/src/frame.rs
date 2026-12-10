//! The HST vehicle frame (`V1`, `V2`, `V3`), its station convention, and the
//! mapping between it and the `upAxis = Y` scene frame.
//!
//! Vehicle frame, quoted from the Lockheed *Space Telescope Systems Description
//! Handbook* LMSC/D974197B (NTRS 20160013581), sec. 2.1.3 p. 2-5 and Fig. 2-3:
//! "The V1 origin is 6.096 m (240-in.) behind a plane through the OTA/SSM
//! interface on the ST centerline (optical axis). The ST centerline is
//! identical to V1 axis and is positive toward the SSM aperture door. The V3
//! axis is perpendicular to the V1 axis and the SA drive axis and is positive
//! along the nominal sun direction ... The V2 axis is parallel to the SA drive
//! axis and directed to form a right-hand coordinate system." Stations are
//! `V1` in inches.
//!
//! Scene frame: `+Y` is `+V1`, the aft bulkhead (`STA 100.00`) sits at
//! `y = 0.600 m`, `+Z = +V3`, and right-handedness sets `+V2 = V3 x V1 = -X`.

use glam::{DMat3, DVec3};

#[cfg(test)]
mod tests;

/// Metres per inch (exact).
pub const INCH_M: f64 = 0.0254;

/// Station of the aft bulkhead plane (`in`).
///
/// LMSC/D974197B drawing 4171929 sheets 1-2 (App. D), callout `STA 100.00`.
pub const AFT_BULKHEAD_STATION_IN: f64 = 100.0;

/// Scene `y` of the aft bulkhead plane (`m`).
///
/// Scene convention: the Soft Capture Mechanism spans `y = 0 .. 0.600 m` aft of
/// the bulkhead.
pub const AFT_BULKHEAD_SCENE_Y_M: f64 = 0.600;

/// Station of the OTA/SSM interface plane that defines the `V1` origin (`in`).
///
/// LMSC/D974197B sec. 2.1.3: the origin is `240 in` behind this plane.
pub const OTA_SSM_INTERFACE_STATION_IN: f64 = 240.0;

/// Rotation taking vehicle-frame components `[V1, V2, V3]` to scene `[X, Y, Z]`.
///
/// Columns are the scene images of `+V1`, `+V2`, `+V3`: `+Y`, `-X`, `+Z`.
pub const SCENE_FROM_VEHICLE: DMat3 = DMat3::from_cols(
    DVec3::new(0.0, 1.0, 0.0),
    DVec3::new(-1.0, 0.0, 0.0),
    DVec3::new(0.0, 0.0, 1.0),
);

/// Origin of the docked servicer's body frame in the scene (`m`).
pub const DOCKED_SERVICER_ORIGIN_SCENE_M: DVec3 = DVec3::ZERO;

/// Scene `y` of the hard-capture mating plane when docked (`m`): the plane
/// of the SCM striker tops and of the servicer's mating flange.
pub const DOCKED_MATE_PLANE_Y_M: f64 = 0.138;

/// Centre of the hard-dock mating plane of the docked stack in the scene
/// (`m`): the servicer's mating plane ([`DOCKED_MATE_PLANE_Y_M`] in its body
/// frame) placed at [`DOCKED_SERVICER_ORIGIN_SCENE_M`].
pub const HST_SCM_MATING_PLANE_SCENE_M: DVec3 = DVec3::new(
    DOCKED_SERVICER_ORIGIN_SCENE_M.x,
    DOCKED_SERVICER_ORIGIN_SCENE_M.y + DOCKED_MATE_PLANE_Y_M,
    DOCKED_SERVICER_ORIGIN_SCENE_M.z,
);

/// Maps a point in the docked servicer's body frame to the scene (`m`).
#[must_use]
pub fn docked_servicer_to_scene_m(point_body_m: DVec3) -> DVec3 {
    DOCKED_SERVICER_ORIGIN_SCENE_M + point_body_m
}

/// Maps a direction with components `[V1, V2, V3]` to the scene frame.
#[must_use]
pub fn vehicle_dir_to_scene(dir_v: DVec3) -> DVec3 {
    SCENE_FROM_VEHICLE * dir_v
}

/// Maps a scene-frame direction to components `[V1, V2, V3]`.
#[must_use]
pub fn scene_dir_to_vehicle(dir_scene: DVec3) -> DVec3 {
    SCENE_FROM_VEHICLE.transpose() * dir_scene
}

/// Scene `y` (`m`) of a `V1` station (`in`).
#[must_use]
pub fn station_in_to_scene_y_m(station_in: f64) -> f64 {
    AFT_BULKHEAD_SCENE_Y_M + (station_in - AFT_BULKHEAD_STATION_IN) * INCH_M
}

/// `V1` station (`in`) of a scene `y` (`m`).
#[must_use]
pub fn scene_y_m_to_station_in(y_m: f64) -> f64 {
    AFT_BULKHEAD_STATION_IN + (y_m - AFT_BULKHEAD_SCENE_Y_M) / INCH_M
}

/// Maps a vehicle point `[station, V2, V3]` in inches to scene metres.
#[must_use]
pub fn vehicle_in_to_scene_m(point_v_in: DVec3) -> DVec3 {
    DVec3::new(
        -point_v_in.y * INCH_M,
        station_in_to_scene_y_m(point_v_in.x),
        point_v_in.z * INCH_M,
    )
}

/// Maps a scene point in metres to vehicle `[station, V2, V3]` in inches.
#[must_use]
pub fn scene_m_to_vehicle_in(point_scene_m: DVec3) -> DVec3 {
    DVec3::new(
        scene_y_m_to_station_in(point_scene_m.y),
        -point_scene_m.x / INCH_M,
        point_scene_m.z / INCH_M,
    )
}

/// Azimuth of a vehicle point about `V1`, measured from `-V3` toward `+V2` (`rad`).
#[must_use]
pub fn azimuth_from_minus_v3_rad(point_v: DVec3) -> f64 {
    libm::atan2(point_v.y, -point_v.z)
}

/// Vehicle point `[station, V2, V3]` (`in`) at `radius_in` and an azimuth
/// measured from `-V3` toward `+V2` (`rad`).
#[must_use]
pub fn vehicle_point_at_azimuth_in(station_in: f64, radius_in: f64, azimuth_rad: f64) -> DVec3 {
    let (s, c) = libm::sincos(azimuth_rad);
    DVec3::new(station_in, radius_in * s, -radius_in * c)
}
