//! Emit a synthetic forward scene, glance scene and verified glyphs for the paint benchmark.
use flightdeck_core::{
    InstrumentSuite, OwnshipState, PlanetaryReference, TelemetryGroup, verified_glyph_pack,
};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    let mut suite = InstrumentSuite::new();
    let mut own = OwnshipState {
        true_heading_deg: Some(10.),
        roll_deg: Some(6.),
        pitch_deg: Some(2.),
        ground_speed_kt: Some(1.),
        gnss_altitude_m: Some(21.),
        gnss_valid: true,
        ..OwnshipState::default()
    };
    for group in [
        TelemetryGroup::Attitude,
        TelemetryGroup::GroundVector,
        TelemetryGroup::GeometricAltitude,
        TelemetryGroup::Position,
    ] {
        own.clock.mark(group, 100);
    }
    suite.prepare_hud_state(
        &own,
        &PlanetaryReference::earth_wgs84_egm96(),
        None,
        None,
        0.,
        100,
    );
    for yaw in [0., 45.] {
        suite.set_fpv_look_offset(&own, None, Some((yaw, 0.)));
        let scene = suite.emit_hud_for_frame(1280., 960.)?;
        writeln!(out, "{scene:?}")?;
    }
    let pack = verified_glyph_pack();
    for glyph in pack.glyphs {
        writeln!(
            out,
            "{} {} {} {} {:?}",
            pack.cell_width, pack.cell_height, glyph.advance, glyph.scalar, glyph.rows
        )?;
    }
    Ok(())
}
