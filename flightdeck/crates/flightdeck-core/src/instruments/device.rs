//! Pad-only adaptations for sensor combinations the panel doesn't describe.
use super::{DesignFrame, OwnshipState, PanelData, Sig, SignalStatus};
use flightdeck_ownship::telemetry::{Freshness, Readings};
use indicate_instrument_scene::{Anchor, Cmd, LayerId, Rgba8, SceneCmds, SceneWriter};

pub(super) fn apply(data: &mut PanelData, own: &OwnshipState) -> Readings {
    let mut r = own.readings;
    // A scalar speed needs no invented course or horizontal velocity. Leave the
    // track, flight path and velocity validity exactly as the resolver found them.
    if r.device
        && r.speed != Freshness::Lost
        && let Some(gs) = own.ground_speed_kt
    {
        data.gs_kt = Sig::with_status(gs as f32, SignalStatus::Valid);
        if gs < 2. && own.ground_track_true_deg.is_none() {
            data.track_rad.status = SignalStatus::Missing;
        }
    }
    if r.device
        && own.vertical_speed_fpm.is_none()
        && own
            .clock
            .timestamp_ms(crate::TelemetryGroup::VerticalSpeed)
            .is_none()
    {
        data.vsi_fpm.status = SignalStatus::Missing;
    }
    // The generic resolver ages the entire kinematics group together. Use
    // the independent tape decision, including a stationary GPS fallback.
    if r.height != Freshness::Lost
        && let Some(feet) = own.altimetry.as_ref().and_then(|a| a.feet)
    {
        data.altitude.value_ft = Sig::with_status(feet as f32, SignalStatus::Valid);
    } else if r.expired_device_height {
        // With no live fix the resolver already marks GS, track and VS missing.
        // Only the declared but empty altitude tape would otherwise say FAILED.
        data.altitude.value_ft.status = SignalStatus::Missing;
    }
    if data.gs_kt.status != SignalStatus::Valid {
        r.speed = Freshness::Lost;
    }
    if data.track_rad.status == SignalStatus::Valid && own.ground_track_true_deg.is_some() {
        r.track = r.speed;
    }
    if data.altitude.value_ft.status != SignalStatus::Valid {
        r.height = Freshness::Lost;
    }
    r
}

pub(super) fn marks(
    w: &mut SceneWriter<'_>,
    r: Readings,
    frame: DesignFrame,
) -> Result<(), String> {
    let held = r.position == Freshness::Held || r.height == Freshness::Held;
    if !held && !r.uncertain_height {
        return Ok(());
    }
    let e = |err: indicate_instrument_scene::SceneError| format!("{err:?}");
    w.begin_layer(LayerId::Background).map_err(e)?;
    w.save().map_err(e)?;
    w.fill_color(Rgba8::rgba(255, 210, 100, 255)).map_err(e)?;
    let x = frame.width * 0.5;
    if held {
        w.text(x, frame.height * 0.03, 20., Anchor::CENTER, "GPS HELD")
            .map_err(e)?;
    }
    if r.uncertain_height {
        w.text(
            x,
            frame.height * 0.062,
            20.,
            Anchor::CENTER,
            "GPS HEIGHT APPROX",
        )
        .map_err(e)?;
    }
    w.restore().map_err(e)?;
    w.end_layer(LayerId::Background).map_err(e)
}

// The screen profile has no "not installed" IAS or hand-held attitude mode.
// Change only these exact, typed text runs, at identical byte lengths. Never
// search arbitrary bytes for alert strings or mask an actual air-data loss.
pub(super) fn handheld_labels(scene: &mut [u8], r: Readings) {
    if !r.no_ias && !r.ground_auto {
        return;
    }
    let Ok(commands) = SceneCmds::new(scene) else {
        return;
    };
    let mut tapes = false;
    let mut ias = 0;
    let mut missing = None;
    let mut unusual = None;
    for command in commands {
        match command {
            Ok(Cmd::BeginLayer { layer }) => tapes = layer == LayerId::Tapes,
            Ok(Cmd::EndLayer { .. }) => tapes = false,
            Ok(Cmd::Text { text, .. }) => {
                // Text is borrowed by the package decoder from this exact scene.
                let start = text.as_ptr().addr().checked_sub(scene.as_ptr().addr());
                if tapes && r.no_ias {
                    ias = match (ias, text) {
                        (_, "IAS KT") => 1,
                        (1, "---") => 2,
                        (2, "MISSING") => {
                            missing = start;
                            0
                        }
                        _ => 0,
                    };
                }
                if r.ground_auto && text == "UNUSUAL ATTITUDE" {
                    unusual = start;
                }
            }
            Err(_) => return,
            _ => {}
        }
    }
    for (at, replacement) in [(missing, "       "), (unusual, "   SET LEVEL    ")] {
        if let Some(start) = at
            && let Some(dst) = scene.get_mut(start..start.saturating_add(replacement.len()))
        {
            dst.copy_from_slice(replacement.as_bytes());
        }
    }
}
