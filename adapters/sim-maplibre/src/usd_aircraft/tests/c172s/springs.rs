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
        let sill = DVec3::new(side * 0.486, -0.418, -0.654);
        let neutral = pose(&asset, &AirframeArticulation::default(), &name)?;
        let loaded = spring.transform_point3(neutral.inverse().transform_point3(sill));
        assert!((loaded.z - sill.z).abs() < 0.005);
        assert!(loaded.x.abs() < sill.x.abs());
    }
    Ok(())
}
