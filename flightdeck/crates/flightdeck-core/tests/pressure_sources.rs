//! Virtual flights exercising the same observations and decision as the Pad.
use flightdeck_core::{
    DeviceGnssSample, FlightDeckSession, PlanetaryReference, TelemetrySourceMode,
    build_aircraft_state, connext::telemetry_encode::encode_pressure_altitude_record,
};
use flightdeck_ownship::altimetry::{Dial, pressure_hpa};
use serde_json::{Value, json};
type Test = Result<(), Box<dyn std::error::Error>>;

fn live() -> Result<FlightDeckSession, flightdeck_core::FlightDeckError> {
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.set_source_mode(TelemetrySourceMode::ConnextLive);
    Ok(s)
}

fn fly(
    s: &mut FlightDeckSession,
    sec: u64,
    gps: Option<f64>,
    speed: f64,
    panel: Option<f64>,
    device: Option<f64>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let t = sec * 1000;
    if let Some(g) = gps {
        s.ingest_device_gnss(
            DeviceGnssSample {
                latitude_deg: 0.,
                longitude_deg: 0.,
                gnss_altitude_m: g * 0.3048,
                ground_speed_kt: Some(speed),
                ground_track_true_deg: Some(90.),
                pressure_altitude_ft: None,
                vertical_speed_fpm: None,
            },
            t,
        );
    }
    if let Some(p) = panel {
        s.ingest_connext_bytes(&encode_pressure_altitude_record(p as f32), t);
    }
    if let Some(d) = device {
        s.ingest_device_pressure(pressure_hpa(d), t);
    }
    let snap = s.render_pad_frame(t)?;
    let out = serde_json::to_value(s.altimetry())?;
    let state = build_aircraft_state(&snap.ownship, t, &snap.planet, true);
    assert_eq!(
        state.altitude.sample_m,
        out.get("feet")
            .and_then(Value::as_f64)
            .map(|v| (v * 0.3048) as f32)
    );
    Ok(out)
}

#[test]
fn no_pressure_ever_is_not_a_loss() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(3012));
    let out = fly(&mut s, 0, Some(500.), 0., None, None)?;
    assert_eq!(out.get("notice"), Some(&Value::Null));
    assert_eq!(out.get("source"), Some(&json!("gps")));
    Ok(())
}

#[test]
fn device_baro_and_std_are_explicit_fresh_and_display_only() -> Test {
    let mut s = live()?;
    let first = fly(&mut s, 0, Some(3090.), 0., None, Some(3000.))?;
    assert_eq!(first.get("class"), Some(&json!("MSL")));
    s.dial_altimeter(Dial::InHg(3012));
    let baro = fly(&mut s, 1, Some(3090.), 0., None, Some(3000.))?;
    assert_eq!(baro.get("class"), Some(&json!("BARO")));
    assert_eq!(baro.get("source"), Some(&json!("device")));
    assert_eq!(baro.get("notice"), Some(&Value::Null));
    assert!((baro.get("feet").and_then(Value::as_f64).ok_or("altitude")? - 3183.).abs() < 1.);
    s.dial_altimeter(Dial::Std);
    let std = fly(&mut s, 2, Some(3090.), 0., None, Some(3000.))?;
    assert_eq!(std.get("class"), Some(&json!("STD")));
    assert_eq!(std.get("source"), Some(&json!("device")));
    let snap = s.render_pad_frame(4500)?;
    assert_eq!(snap.ownship.pressure_altitude_ft, None);
    assert_eq!(snap.ownship.tape_pressure_ft(), None);
    assert!(snap.ownship.vertical_speed_fpm.is_none_or(|v| v.abs() < 1.));
    let poll: Value = serde_json::from_str(&s.surveillance_and_panel_status_json_at(4501))?;
    for key in ["feet", "device_ft", "preview_ft"] {
        assert_eq!(
            poll.pointer(&format!("/altimetry/{key}")),
            Some(&Value::Null)
        );
    }
    let out = fly(&mut s, 6, Some(3090.), 0., None, None)?;
    assert_eq!(out.get("source"), Some(&json!("gps")));
    assert_eq!(out.get("notice"), Some(&json!("Baro lost, showing GPS")));
    Ok(())
}

#[test]
fn panel_priority_then_immediate_named_device() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::Std);
    for n in 0..=7 {
        let installed = n == 0 || n == 7;
        let out = fly(
            &mut s,
            n,
            Some(3000.),
            0.,
            installed.then_some(3000.),
            Some(2960.),
        )?;
        let using_panel = n <= 2 || installed;
        assert_eq!(
            out.get("source"),
            Some(&json!(if using_panel { "panel" } else { "device" }))
        );
        assert_eq!(
            out.get("notice"),
            Some(&if using_panel {
                Value::Null
            } else {
                json!("panelLost")
            })
        );
        let feet = out.get("feet").and_then(Value::as_f64).ok_or("feet")?;
        assert!((feet - if using_panel { 3000. } else { 2960. }).abs() < 0.01);
        if n == 3 {
            let delta = out
                .get("device_difference_ft")
                .and_then(Value::as_f64)
                .ok_or("device difference")?;
            assert!(delta.abs() < 0.01);
        }
    }
    Ok(())
}

#[test]
fn parked_wrong_setting_is_not_pressurization() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(3092));
    for n in 0..=10 {
        let out = fly(&mut s, n, Some(100.), 0., None, Some(100.))?;
        if n == 10 {
            assert_eq!(out.get("notice"), Some(&json!("Check altimeter setting")));
            assert_eq!(out.get("source"), Some(&json!("device")));
        }
    }
    Ok(())
}

#[test]
fn early_and_delayed_sealing_stay_under_three_hundred_feet() -> Test {
    for rate in [500., 1500., 3000.] {
        for delay in [0, 240] {
            let mut s = live()?;
            s.dial_altimeter(Dial::Std);
            let mut worst: f64 = 0.;
            for n in 0_u64..=delay + 250 {
                let outside = 100. + rate * n as f64 / 60.;
                let gps = outside;
                let cabin = 100. + rate * n.min(delay) as f64 / 60.;
                let out = fly(&mut s, n, Some(gps), 90., None, Some(cabin))?;
                if n == delay {
                    assert_eq!(out.get("class"), Some(&json!("STD")));
                }
                let shown = out
                    .get("feet")
                    .and_then(Value::as_f64)
                    .ok_or("blank in climb")?;
                if out.get("source") == Some(&json!("device")) {
                    worst = worst.max((outside - shown).abs());
                } else {
                    assert_eq!(out.get("source"), Some(&json!("gps")));
                    assert!((gps - shown).abs() < 0.01);
                }
                assert!(worst < 300., "{rate} fpm delay {delay} s worst {worst}");
                if outside - cabin >= 300. {
                    assert_eq!(out.get("source"), Some(&json!("gps")));
                    assert_eq!(
                        out.get("notice"),
                        Some(&json!("Cabin pressure differs from outside, showing GPS"))
                    );
                }
            }
            assert!(
                worst <= 150.001,
                "{rate} fpm delay {delay} s worst {worst:.1} ft"
            );
        }
    }
    Ok(())
}

#[test]
fn sealed_cabin_requires_full_following_climb_and_keeps_panel() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(2992));
    for n in 0..=90 {
        let gps = 100. + n as f64 * 50.;
        let cabin = if n < 55 { 100. } else { gps };
        let panel = (40..=46).contains(&n);
        let out = fly(&mut s, n, Some(gps), 90., panel.then_some(gps), Some(cabin))?;
        if n == 45 {
            assert_eq!(out.get("source"), Some(&json!("panel")));
            assert_eq!(
                out.get("cabin_ft").and_then(Value::as_f64).map(f64::round),
                Some(100.)
            );
            assert_eq!(out.get("notice"), Some(&Value::Null));
        }
        if n == 50 {
            s.dial_altimeter(Dial::Std);
        }
        if (50..85).contains(&n) {
            assert_eq!(out.get("source"), Some(&json!("gps")), "{n}");
        }
        if n == 90 {
            assert_eq!(out.get("source"), Some(&json!("device")));
        }
    }
    Ok(())
}

#[test]
fn parked_difference_needs_steady_pairs_and_continuity() -> Test {
    let mut s = live()?;
    for n in 0..=80 {
        let device = if n < 38 { 300. } else { 340. };
        let out = fly(
            &mut s,
            n,
            Some(100.),
            0.,
            Some(100.),
            (!(45..50).contains(&n)).then_some(device),
        )?;
        if n < 80 {
            assert_ne!(out.get("notice"), Some(&json!("pressureDifference")), "{n}");
        } else {
            assert_eq!(out.get("notice"), Some(&json!("pressureDifference")));
            assert_eq!(
                out.get("difference_ft")
                    .and_then(Value::as_f64)
                    .map(f64::round),
                Some(240.)
            );
        }
    }
    Ok(())
}

#[test]
fn flight_difference_needs_baseline_gps_margin_and_dwell() -> Test {
    for (parked, panel_change, device_change, gps_change, alert) in [
        (true, 350., 0., Some(0.), true),
        (true, 300., 0., Some(0.), false),
        (true, 350., 0., Some(350.), false),
        (true, 350., 0., Some(160.), false),
        (true, 350., 0., None, false),
        (false, 350., 0., Some(0.), false),
        (true, 0., 350., Some(0.), false),
    ] {
        let mut s = live()?;
        s.dial_altimeter(Dial::Std);
        for n in 0..=80 {
            let moving = n >= 40 || !parked;
            let (p, d, g) = if n < 50 {
                (100., 170., Some(100.))
            } else {
                (
                    100. + panel_change,
                    170. + device_change,
                    gps_change.map(|v| 100. + v),
                )
            };
            let out = fly(
                &mut s,
                n,
                g,
                if moving { 90. } else { 0. },
                Some(p),
                Some(d),
            )?;
            assert_eq!(
                out.get("notice") == Some(&json!("pressureDifference")),
                alert && n >= 80,
                "{n} {out}"
            );
            if n == 80 && alert {
                assert_eq!(out.get("feet"), Some(&json!(p)));
                assert_eq!(out.get("difference_ft"), Some(&json!(350.)));
                assert_eq!(out.get("offset_change"), Some(&json!(true)));
            }
        }
    }
    Ok(())
}

#[test]
fn only_named_device_pressure_can_replace_panel_baro() -> Test {
    let mut s = live()?;
    s.set_source_mode(TelemetrySourceMode::Gdl90Live);
    s.dial_altimeter(Dial::InHg(3012));
    let bytes = flightdeck_core::gdl90::encode_participant_frame(
        10,
        &flightdeck_core::gdl90::Gdl90ParticipantReport {
            namespace: world::surveillance::AddressNamespace::Icao,
            address: 0xAB_CDEF,
            latitude_deg: 0.,
            longitude_deg: 0.,
            pressure_altitude_ft: Some(3000),
            track_or_heading_deg: None,
            horizontal_speed_kt: None,
            vertical_speed_fpm: None,
            airborne: true,
            nic: 10,
            nac_p: 10,
            emitter_category: None,
            callsign: None,
            traffic_alert: false,
        },
    );
    s.ingest_gdl90_bytes(&bytes, 1000);
    s.ingest_device_pressure(900., 1000);
    let snap = s.render_frame(1000)?;
    let state = build_aircraft_state(&snap.ownship, 1000, &snap.planet, true);
    let expected = flightdeck_ownship::altimetry::pressure_altitude_ft(900.) + 183.;
    assert!((state.altitude.sample_m.ok_or("device")? / 0.3048 - expected as f32).abs() < 1.);
    let out = serde_json::from_str::<Value>(&s.surveillance_and_panel_status_json())?;
    assert_eq!(out.pointer("/altimetry/source"), Some(&json!("device")));
    assert_eq!(
        out.pointer("/altimetry/preview_ft"),
        out.pointer("/altimetry/feet")
    );
    assert_eq!(out.pointer("/altimetry/panel_ft"), Some(&Value::Null));
    s.ingest_connext_bytes(&encode_pressure_altitude_record(3000.), 1100);
    s.render_pad_frame(1100)?;
    assert_eq!(
        serde_json::from_str::<Value>(&s.surveillance_and_panel_status_json())?
            .pointer("/altimetry/class"),
        Some(&json!("BARO"))
    );
    s.ingest_gdl90_bytes(&bytes, 5500);
    s.render_pad_frame(5500)?;
    assert_eq!(
        serde_json::from_str::<Value>(&s.surveillance_and_panel_status_json())?
            .pointer("/altimetry/feet"),
        Some(&Value::Null)
    );
    Ok(())
}

#[test]
fn device_only_hud_scene_has_the_dialed_height_and_no_aircraft_pressure() -> Test {
    use indicate_instrument_scene::{Cmd, SceneCmds};
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(3012));
    for n in 0..=5 {
        let _ = fly(
            &mut s,
            n,
            Some(3090.),
            0.,
            None,
            Some(2900. + n as f64 * 20.),
        )?;
    }
    let snap = s.render_pad_frame(5010)?;
    assert_eq!(snap.ownship.pressure_altitude_ft, None);
    assert!(snap.ownship.vertical_speed_fpm.is_none_or(|v| v.abs() < 1.));
    let bytes = s.emit_hud_scene(1024., 768.)?;
    let labels = SceneCmds::new(&bytes)
        .map_err(|_| "scene")?
        .filter_map(|cmd| match cmd.ok()? {
            Cmd::Text { text, .. } => Some(text.to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for text in ["BARO FT", "3183"] {
        assert!(labels.iter().any(|t| t == text), "{labels:?}");
    }
    Ok(())
}
