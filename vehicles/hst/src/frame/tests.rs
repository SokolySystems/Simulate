use glam::DVec3;

use super::*;

#[test]
fn mapping_is_a_proper_rotation() {
    assert!((SCENE_FROM_VEHICLE.determinant() - 1.0).abs() < 1e-12);
    let v1 = vehicle_dir_to_scene(DVec3::X);
    let v2 = vehicle_dir_to_scene(DVec3::Y);
    let v3 = vehicle_dir_to_scene(DVec3::Z);
    assert_eq!(v1, DVec3::Y);
    assert_eq!(v3, DVec3::Z);
    assert!((v1.cross(v2) - v3).length() < 1e-12, "V1 x V2 must be V3");
}

#[test]
fn point_and_direction_round_trip() {
    let p = DVec3::new(179.0, -33.5, -51.0);
    let back = scene_m_to_vehicle_in(vehicle_in_to_scene_m(p));
    assert!((back - p).length() < 1e-9);
    let d = DVec3::new(0.2, -0.5, 0.7);
    assert!((scene_dir_to_vehicle(vehicle_dir_to_scene(d)) - d).length() < 1e-12);
    assert!((station_in_to_scene_y_m(100.0) - 0.6).abs() < 1e-12);
    assert!((scene_y_m_to_station_in(station_in_to_scene_y_m(238.0)) - 238.0).abs() < 1e-9);
    assert_eq!(docked_servicer_to_scene_m(DVec3::Y), DVec3::Y);
    assert!((HST_SCM_MATING_PLANE_SCENE_M.y - 0.138).abs() < 1e-12);
}

#[test]
fn azimuth_is_measured_from_minus_v3_toward_plus_v2() {
    let p = vehicle_point_at_azimuth_in(150.0, 84.0, 30.0_f64.to_radians());
    assert!((p.y - 42.0).abs() < 1e-9 && p.z < 0.0);
    assert!((azimuth_from_minus_v3_rad(p) - 30.0_f64.to_radians()).abs() < 1e-12);
    assert!(vehicle_in_to_scene_m(p).x < 0.0);
}
