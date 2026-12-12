use crate::{CameraViewPose, InstrumentSuite, OwnshipState, PlanetaryReference};
use indicate_instrument_scene::{Cmd, SceneCmds};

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
