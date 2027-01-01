//! Gate spacing measured on the shared 172S switch panel.

use glam::{DMat4, DVec3};
use sim_core::{AirframeArticulation, CockpitControls};

use super::{BuiltinAirframe, TestError, UsdAircraftAsset, pose};

// The bolt through the command cam and floating switch arm is fixed.
// Compare the tip on the face of the dial, including the circular sweep.
fn verify_sweep(matrix: DMat4, travel: f64) {
    let shaft = DVec3::new(0.167_757_636, 0.764_570_993, 0.077_665_615);
    let down = (-7.5 * super::FORWARD - 51. * super::UP).normalize();
    let face = (-51. * super::FORWARD + 7.5 * super::UP).normalize();
    let tip = shaft + face * 0.092 - down * 0.0145;
    let moved = matrix.transform_point3(tip);
    assert!(matrix.transform_point3(shaft).abs_diff_eq(shaft, 1e-8));
    assert!(
        matrix
            .transform_vector3(DVec3::X)
            .abs_diff_eq(DVec3::X, 1e-9)
    );
    assert!((moved.distance(shaft) - tip.distance(shaft)).abs() < 1e-8);
    assert!(((moved - tip).dot(down) - travel).abs() < 0.000_04);
}

#[test]
fn flap_paddle_has_travel_beyond_the_last_mark_to_hold_the_down_switch() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;

    for (flap_handle_norm, travel) in [
        (0., 0.0),
        (1. / 3., 0.0156),
        (2. / 3., 0.0223),
        (1., 0.03267),
    ] {
        let art = AirframeArticulation {
            cockpit: CockpitControls {
                flap_handle_norm,
                ..CockpitControls::default()
            },
            ..AirframeArticulation::default()
        };
        verify_sweep(pose(&asset, &art, "/Flap/Selector")?, travel);
    }
    Ok(())
}

#[test]
fn follow_up_pointer_reads_the_wing_while_the_command_stays_down() -> Result<(), TestError> {
    for frame in [BuiltinAirframe::N642sp, BuiltinAirframe::N172sp] {
        let asset = UsdAircraftAsset::builtin(frame)?;
        for (flap_deg, mm) in [
            (-0.2, 0.),
            (0., 0.),
            (5., 7.8),
            (10., 15.6),
            (15., 18.95),
            (20., 22.3),
            (30., 29.),
            (40., 29.),
            (f64::NAN, 0.),
        ] {
            let art = AirframeArticulation {
                cockpit: CockpitControls {
                    flap_handle_norm: 1.,
                    ..CockpitControls::default()
                },
                flap_deg,
                ..AirframeArticulation::default()
            };
            for (part, travel) in [
                ("/Flap/Selector", 32.67),
                ("/Flap/Chrome", 32.67),
                ("/FlapIndicator/Pointer", mm),
                ("/FlapIndicator/Stem", mm),
            ] {
                verify_sweep(pose(&asset, &art, part)?, travel * 0.001);
            }
        }
    }
    Ok(())
}

#[test]
fn split_drive_keeps_the_handle_and_follow_up_separate_from_both_wings() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let split = AirframeArticulation {
        cockpit: CockpitControls {
            flap_handle_norm: 1.,
            ..CockpitControls::default()
        },
        flap_deg: 12.,
        flap_panel_deg: Some([4., 20.]),
        flap_indicator_deg: Some(20.),
        ..AirframeArticulation::default()
    };
    let ordinary = |flap_deg| AirframeArticulation {
        flap_deg,
        ..AirframeArticulation::default()
    };
    for (piece, angle) in [
        ("/FlapLeft/Surface", 4.),
        ("/FlapRight/Surface", 20.),
        ("/FlapIndicator/Pointer", 20.),
    ] {
        let got = pose(&asset, &split, piece)?;
        assert!(got.abs_diff_eq(pose(&asset, &ordinary(angle), piece)?, 1e-8));
        assert!(!got.abs_diff_eq(pose(&asset, &ordinary(split.flap_deg), piece)?, 1e-6));
    }
    let lost = AirframeArticulation {
        flap_indicator_deg: Some(7.),
        ..split
    };
    let marker = "/FlapIndicator/Pointer";
    assert!(pose(&asset, &lost, marker)?.abs_diff_eq(pose(&asset, &ordinary(7.), marker)?, 1e-8));
    for piece in ["/FlapLeft/Surface", "/FlapRight/Surface", "/Flap/Selector"] {
        assert_eq!(pose(&asset, &lost, piece)?, pose(&asset, &split, piece)?);
    }
    Ok(())
}
