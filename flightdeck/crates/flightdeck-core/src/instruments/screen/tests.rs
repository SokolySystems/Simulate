use crate::{CameraViewPose, InstrumentSuite, OwnshipState, PlanetaryReference};
use indicate_instrument_scene::{Cmd, LayerId, SceneCmds};

#[test]
fn pad_camera_motion_replaces_the_hud_and_returns_without_a_telemetry_tick() {
    let mut suite = InstrumentSuite::new();
    let own = OwnshipState {
        true_heading_deg: Some(358.0),
        // A heading-only feed still supports left and right glances.
        ..OwnshipState::default()
    };
    suite.prepare_hud_state(
        &own,
        &PlanetaryReference::earth_wgs84_egm96(),
        None,
        None,
        0.0,
        10,
    );
    for (heading, glance) in [(358.0, false), (30.0, true), (0.0, true), (358.0, false)] {
        let camera = CameraViewPose {
            latitude_deg: 0.0,
            longitude_deg: 0.0,
            altitude_datum_m: 0.0,
            true_heading_deg: heading,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        };
        suite.update_hud_camera_view(&own, Some(camera), None);
        let bytes = suite.emit_hud_for_frame(1024.0, 768.0).expect("scene");
        let labels: Vec<_> = SceneCmds::new(&bytes)
            .expect("commands")
            .filter_map(|cmd| match cmd.expect("command") {
                Cmd::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels.iter().any(|label| label.starts_with("GLANCE ")),
            glance
        );
        assert_eq!(labels.contains(&"NAV"), !glance);
    }
}

fn hud_is_glance(bytes: &[u8]) -> bool {
    SceneCmds::new(bytes)
        .expect("commands")
        .filter_map(|cmd| match cmd.expect("command") {
            Cmd::Text { text, .. } => Some(text),
            _ => None,
        })
        .any(|label| label.starts_with("GLANCE "))
}

#[test]
fn fpv_look_offset_stays_forward_under_rapid_roll_and_transitions_monotonically() {
    let mut suite = InstrumentSuite::new();
    let planet = PlanetaryReference::earth_wgs84_egm96();
    let mut own = OwnshipState {
        true_heading_deg: Some(10.0),
        roll_deg: Some(0.0),
        pitch_deg: Some(2.0),
        ..OwnshipState::default()
    };
    let stale_camera = Some(CameraViewPose {
        latitude_deg: 0.0,
        longitude_deg: 0.0,
        altitude_datum_m: 100.0,
        true_heading_deg: 40.0,
        pitch_deg: 2.0,
        roll_deg: 0.0,
    });
    suite.set_fpv_look_offset(&own, stale_camera, Some((0.0, 0.0)));
    for step in 0u32..10 {
        own.true_heading_deg = Some(10.0 + f64::from(step) * 8.0);
        own.roll_deg = Some(f64::from(step) * 4.5);
        suite.prepare_hud_state(
            &own,
            &planet,
            stale_camera,
            None,
            0.0,
            100 + u64::from(step) * 16,
        );
        let bytes = suite.emit_hud_for_frame(1024.0, 768.0).expect("scene");
        assert!(
            !hud_is_glance(&bytes),
            "zero FPV offset flashed glance on step {step}"
        );
    }

    let mut out_transitions = 0u32;
    let mut prev_glance = false;
    for step in 0u32..=10 {
        let yaw = f64::from(step) * 2.0;
        suite.set_fpv_look_offset(&own, stale_camera, Some((yaw, 0.0)));
        let bytes = suite.emit_hud_for_frame(1024.0, 768.0).expect("scene");
        let cur_glance = hud_is_glance(&bytes);
        if cur_glance != prev_glance {
            out_transitions = out_transitions.wrapping_add(1);
            assert!(cur_glance, "unexpected exit from glance while panning out");
        }
        prev_glance = cur_glance;
    }
    assert_eq!(out_transitions, 1);

    let mut back_transitions = 0u32;
    for step in (0u32..=10).rev() {
        let yaw = f64::from(step) * 2.0;
        suite.set_fpv_look_offset(&own, stale_camera, Some((yaw, 0.0)));
        let bytes = suite.emit_hud_for_frame(1024.0, 768.0).expect("scene");
        let cur_glance = hud_is_glance(&bytes);
        if cur_glance != prev_glance {
            back_transitions = back_transitions.wrapping_add(1);
            assert!(
                !cur_glance,
                "unexpected re-entry into glance while returning"
            );
        }
        prev_glance = cur_glance;
    }
    assert_eq!(back_transitions, 1);
    assert!(!prev_glance);
}

#[test]
fn off_nose_glance_projects_horizon_compass_into_attitude_layer() {
    let mut suite = InstrumentSuite::new();
    let mut own = OwnshipState {
        true_heading_deg: Some(0.0),
        roll_deg: Some(0.0),
        pitch_deg: Some(0.0),
        ..OwnshipState::default()
    };
    own.clock
        .mark(flightdeck_link::TelemetryGroup::Attitude, 10);
    suite.prepare_hud_state(
        &own,
        &PlanetaryReference::earth_wgs84_egm96(),
        None,
        None,
        0.0,
        10,
    );
    suite.set_fpv_look_offset(&own, None, Some((45.0, 0.0)));
    let bytes = suite.emit_hud_for_frame(1024.0, 768.0).expect("scene");
    assert!(hud_is_glance(&bytes));
    let mut in_attitude = false;
    let mut attitude_lines = 0usize;
    for cmd in SceneCmds::new(&bytes).expect("commands") {
        match cmd.expect("command") {
            Cmd::BeginLayer { layer } => in_attitude = layer == LayerId::Attitude,
            Cmd::EndLayer {
                layer: LayerId::Attitude,
            } => in_attitude = false,
            Cmd::Line { .. } if in_attitude => attitude_lines = attitude_lines.wrapping_add(1),
            _ => {}
        }
    }
    assert!(
        attitude_lines > 0,
        "expected projected HWD horizon compass strokes in Attitude layer on off-nose glance"
    );
}
