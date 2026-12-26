//! Retention of the S-model leg hardware under asymmetric wheel loads.

use super::{AirframeArticulation, BuiltinAirframe, DVec3, TestError, UsdAircraftAsset, pose};

#[test]
fn the_spring_ends_follow_the_axles_and_stay_in_the_sill() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let art = AirframeArticulation {
        gear_compression_m: [0.06, 0.052, 0.028],
        wheel_phase_rad: [0.7, 0.8, 0.9],
        ..AirframeArticulation::default()
    };
    for (hand, side) in [("Left", -1.), ("Right", 1.)] {
        let name = format!("/MainGearLeg{hand}");
        let spring = pose(&asset, &art, &name)?;
        for detail in ["AxleCuff", "CuffBolts", "CuffLap"] {
            let fitting = pose(&asset, &art, &format!("/{detail}{hand}"))?;
            assert!(spring.abs_diff_eq(fitting, 1e-8), "{detail}{hand}");
        }
        let wheel = pose(&asset, &art, &format!("/Wheel{hand}/Tire"))?;
        let boss = wheel.transform_point3(-DVec3::X * side * 0.132);
        assert!(spring.transform_point3(DVec3::ZERO).abs_diff_eq(boss, 1e-6));
        let sill = DVec3::new(side * 0.486, -0.418, -0.510);
        let neutral = pose(&asset, &AirframeArticulation::default(), &name)?;
        let loaded = spring.transform_point3(neutral.inverse().transform_point3(sill));
        assert!(loaded.distance(sill) < 1e-6);
        for suffix in ["Chrome", "HardRubber"] {
            let path = format!("/MainGearLeg{hand}Hardware/{suffix}");
            assert!(spring.abs_diff_eq(pose(&asset, &art, &path)?, 1e-8));
        }
        if side < 0. {
            for path in ["/InflationLeft", "/BoardingTread"] {
                assert!(spring.abs_diff_eq(pose(&asset, &art, path)?, 1e-8));
            }
        }
    }
    Ok(())
}

#[test]
fn static_gear_recovers_surveyed_hubs_and_tread_heights() -> Result<(), TestError> {
    let art = AirframeArticulation {
        gear_compression_m: [0.075, 0.055, 0.055],
        wheel_phase_rad: [0.7, 0.8, 0.9],
        ..AirframeArticulation::default()
    };
    for asset in [
        UsdAircraftAsset::embedded_n642sp()?,
        UsdAircraftAsset::embedded_c172s_n172sp()?,
    ] {
        for (wheel, target, radius) in [
            ("NoseWheel", DVec3::new(0., 1.280, -0.983), 0.1775),
            ("WheelLeft", DVec3::new(-1.27635, -0.371, -0.8527), 0.2223),
            ("WheelRight", DVec3::new(1.27635, -0.371, -0.8527), 0.2223),
        ] {
            let suffix = format!("/{wheel}/Tire");
            let t = pose(&asset, &art, &suffix)?;
            assert!(t.transform_point3(DVec3::ZERO).distance(target) < 0.0005);
            let part = asset
                .parts()
                .iter()
                .find(|p| p.prim_path.ends_with(&suffix))
                .ok_or("missing tyre")?;
            let attitude = glam::DMat4::from_rotation_x(0.051740575);
            let up = attitude.inverse().transform_vector3(DVec3::Z);
            let local = part.tread_plane(&art, up, t).ok_or("no ground plane")?;
            let normal = (attitude * t).transform_vector3(local.truncate());
            assert!(normal.abs_diff_eq(DVec3::Z, 1e-6));
            assert!((local.w + (radius - 0.022) * 0.051740575_f64.cos()).abs() < 1e-6);
        }
    }
    Ok(())
}
