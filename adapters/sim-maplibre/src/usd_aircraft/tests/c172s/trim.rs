//! Test the installed hinges, including the tab in the moving elevator frame.
use glam::DVec3;
use sim_core::AirframeArticulation;

use super::{BuiltinAirframe, FORWARD, TestError, UP, UsdAircraftAsset, pose};

#[test]
fn spindle_tab_and_pointer_can_disagree() -> Result<(), TestError> {
    for frame in [BuiltinAirframe::N642sp, BuiltinAirframe::N172sp] {
        let asset = UsdAircraftAsset::builtin(frame)?;
        let mut art = AirframeArticulation {
            elevator_rad: -0.14,
            pitch_trim_wheel_rad: Some(7.25),
            pitch_trim_indicator_norm: Some(0.),
            trim_tab_rad: [0., -0.19, 0.],
            ..Default::default()
        };
        art.cockpit.trim_norm = [0., 1., 0.];
        let wheel = pose(&asset, &art, "/Trim/Yoke")?;
        let tab = pose(&asset, &art, "/Elevator/TrimTab/Surface")?;
        let pointer = "/TrimPointer/Selector";
        assert!(
            pose(&asset, &art, pointer)?
                .transform_point3(DVec3::ZERO)
                .length()
                < 1e-7
        );
        let crown = wheel.transform_vector3(UP);
        assert!((crown.dot(FORWARD) + 7.25_f64.sin()).abs() < 1e-6);

        let mut neutral = art;
        neutral.trim_tab_rad = [0.; 3];
        let base = pose(&asset, &neutral, "/Elevator/TrimTab/Surface")?;
        let relative = base.inverse() * tab;
        let delta = relative.to_scale_rotation_translation().1.to_scaled_axis();
        let joint = asset
            .parts()
            .iter()
            .find(|p| p.prim_path.ends_with("/Elevator/TrimTab/Surface"))
            .and_then(|p| p.control_joints.first())
            .ok_or("missing hinge")?;
        assert!(
            relative
                .transform_point3(joint.origin)
                .abs_diff_eq(joint.origin, 1e-6)
        );
        assert!(
            delta.abs_diff_eq(0.19 * joint.axis.normalize(), 1e-6) && delta.x > 0.,
            "{frame:?} actual {delta:?} expected {:?}, rest {base:?}",
            joint.axis
        );
        assert!(relative.transform_vector3(-DVec3::Y).z < -0.18);
        art.pitch_trim_indicator_norm = Some(-1.);
        let shift = pose(&asset, &art, pointer)?.transform_point3(DVec3::ZERO);
        assert!(shift.z < 0. && (shift.length() - 0.0275).abs() < 1e-6);
        assert_eq!(wheel, pose(&asset, &art, "/Trim/Yoke")?);
        assert_eq!(tab, pose(&asset, &art, "/Elevator/TrimTab/Surface")?);
    }
    Ok(())
}

#[test]
fn push_pull_channel_follows_both_pins() -> Result<(), TestError> {
    for frame in [BuiltinAirframe::N642sp, BuiltinAirframe::N172sp] {
        let asset = UsdAircraftAsset::builtin(frame)?;
        let link = asset
            .parts()
            .iter()
            .find(|p| p.prim_path.ends_with("/Elevator/TrimPushrod"))
            .and_then(|p| p.control_joints.last())
            .ok_or("trim channel")?;
        let start = link.origin;
        let end = start + link.per_unit * link.axis.normalize();
        assert!((link.per_unit - 0.386).abs() < 0.001);
        let neutral = pose(
            &asset,
            &AirframeArticulation::default(),
            "/Elevator/Surface",
        )?
        .inverse();
        let mut ends = Vec::new();
        for elev in [-28_f64, -15., 0., 11., 23.] {
            for tab in [-22_f64, -9., 0., 6., 19.] {
                let art = AirframeArticulation {
                    elevator_rad: elev.to_radians(),
                    trim_tab_rad: [0., -tab.to_radians(), 0.],
                    ..Default::default()
                };
                let horn = pose(&asset, &art, "/Elevator/TrimTab/Horn")?;
                let rod = pose(&asset, &art, "/Elevator/TrimPushrod")?;
                let rear = rod.transform_point3(start);
                assert!(
                    rear.abs_diff_eq(horn.transform_point3(start), 1e-7),
                    "clevis {elev} {tab}"
                );
                let eye = (neutral * rod).transform_point3(end);
                assert!(
                    (eye.x - end.x).abs() < 1e-7 && (eye.z - end.z).abs() < 1e-7,
                    "screw {eye}"
                );
                assert!(
                    (eye.distance((neutral * rod).transform_point3(start)) - link.per_unit).abs()
                        < 1e-7
                );
                if tab == 0. {
                    assert!((eye.y - end.y).abs() < 1e-7);
                }
                for name in ["TrimShaft", "TrimEye", "TrimRace"] {
                    let pose = neutral * pose(&asset, &art, &format!("/Elevator/{name}"))?;
                    assert!(pose.transform_point3(end).abs_diff_eq(eye, 1e-7), "{name}");
                    assert!(pose.transform_vector3(DVec3::Y).abs_diff_eq(DVec3::Y, 1e-7));
                }
                ends.push(eye.y);
                for fastener in ["ClevisPin", "ClevisNut", "TrimBall"] {
                    let part = pose(&asset, &art, &format!("/Elevator/{fastener}"))?;
                    assert!(part.abs_diff_eq(rod, 1e-8), "{fastener}");
                }
            }
        }
        assert!(ends.iter().any(|&v| v < -0.017) && ends.iter().any(|&v| v > 0.020));
    }
    Ok(())
}
