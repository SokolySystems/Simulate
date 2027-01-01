//! The instrument and the recording must consume the same decision.
use flightdeck_core::{
    DeviceGnssSample, FlightDeckSession, PlanetaryReference, TelemetrySourceMode,
    build_aircraft_state, connext::telemetry_encode::*, gdl90,
};
use flightdeck_ownship::altimetry::Dial;
use indicate_instrument_state::AltitudeClass;
use serde_json::{Value, json};

type Test = Result<(), Box<dyn std::error::Error>>;
fn live() -> Result<FlightDeckSession, flightdeck_core::FlightDeckError> {
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.set_source_mode(TelemetrySourceMode::ConnextLive);
    Ok(s)
}

fn panel(s: &mut FlightDeckSession, t: u64, pa: Option<f32>, gps: f64, speed: f64) {
    let utc = 43000 + (t / 1000) as u32;
    let mut b = encode_nmea_gga_record(40.6925, -74.1687, gps * 0.3048, 12, utc);
    b.extend(encode_nmea_rmc_record(
        40.6925, -74.1687, speed, 0., -13., utc,
    ));
    if let Some(p) = pa {
        b.extend(encode_pressure_altitude_record(p));
    }
    s.ingest_connext_bytes(&b, t);
}

fn status(s: &FlightDeckSession) -> serde_json::Result<Value> {
    serde_json::from_str(&s.surveillance_and_panel_status_json())
}

#[test]
fn same_frame_pressure_setting_and_label_then_loss() -> Test {
    let mut s = live()?;
    panel(&mut s, 1000, Some(3000.), 3090., 0.);
    s.render_pad_frame(1000)?;
    assert!(s.dial_altimeter(Dial::InHg(3012)));
    for t in [1150, 1150, 2070, 3501, 5150, 6250] {
        if t >= 3501 {
            panel(&mut s, t - 150, (t == 6250).then_some(3000.), 3090., 0.);
        }
        let snap = s.render_pad_frame(t)?;
        let state = build_aircraft_state(&snap.ownship, t, &snap.planet, true);
        let json = status(&s)?;
        let out = json.get("altimetry").ok_or("state")?;
        let hpa = out
            .pointer("/setting/hpa")
            .and_then(Value::as_f64)
            .ok_or("setting")? as f32;
        assert_eq!(state.selections.baro_sel_hpa, Some(hpa));
        assert_eq!(state.air.data.and_then(|a| a.baro_setting_hpa), Some(hpa));
        if t == 5150 {
            assert_eq!(state.altitude.reference_class, AltitudeClass::GeometricMsl);
            assert_eq!(out.get("class"), Some(&json!("MSL")));
            assert_eq!(out.get("notice"), Some(&json!("Baro lost, showing GPS")));
            assert_eq!(out.get("observed_ms"), Some(&json!(5000)));
        } else {
            assert_eq!(state.altitude.reference_class, AltitudeClass::BaroIndicated);
            assert_eq!(out.get("class"), Some(&json!("BARO")));
            assert_eq!(json.get("altitude_class"), Some(&json!("baro_indicated")));
            if t == 3501 {
                assert!(state.altitude.sample_m.is_none());
            } else {
                assert!((state.altitude.sample_m.ok_or("height")? / 0.3048 - 3183.).abs() < 1.);
            }
        }
        assert_eq!(
            state.altitude.sample_m,
            out.get("feet")
                .and_then(Value::as_f64)
                .map(|f| (f * 0.3048) as f32)
        );
    }
    Ok(())
}

#[test]
fn stale_panel_height_uses_fresh_device_fix_and_its_time() -> Test {
    let mut s = live()?;
    panel(&mut s, 0, None, 3200., 0.);
    s.ingest_device_gnss(
        DeviceGnssSample {
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            gnss_altitude_m: 304.8,
            pressure_altitude_ft: None,
            ground_speed_kt: None,
            ground_track_true_deg: None,
            vertical_speed_fpm: None,
        },
        2200,
    );
    s.render_pad_frame(3000)?;
    let out = status(&s)?;
    assert_eq!(out.pointer("/altimetry/feet"), Some(&json!(1000.)));
    assert_eq!(out.pointer("/altimetry/observed_ms"), Some(&json!(2200)));
    s.render_pad_frame(4701)?;
    assert_eq!(status(&s)?.pointer("/altimetry/feet"), Some(&Value::Null));
    Ok(())
}

#[test]
fn awc_nearest_field_issue_age_and_distance() -> Test {
    let mut s = live()?;
    let utc = 1_767_268_800;
    let weather = json!([
        {"icaoId":"KEWR","obsTime":utc-5399,"lat":40.6925,"lon":-74.1687,"altim":1020.,"rawOb":"KEWR 011030Z A3012"},
        {"icaoId":"KJFK","obsTime":utc-5400,"lat":40.64,"lon":-73.78,"altim":1013.,"rawOb":"KJFK 011030Z A2992"},
        {"icaoId":"KSEA","obsTime":utc,"lat":47.45,"lon":-122.31,"altim":1013.,"rawOb":"KSEA 011200Z A2992"},
        {"icaoId":"KTEB","obsTime":utc+98,"lat":40.85,"lon":-74.06,"altim":1013.,"rawOb":"KTEB 011201Z A2992"}
    ]);
    for n in 0..=6 {
        panel(&mut s, n * 1000, Some(0.), 15., 0.);
    }
    s.ingest_awc_json("metar", weather.to_string().as_bytes(), utc, 6000)?;
    s.render_pad_frame(6150)?;
    let out = status(&s)?;
    assert_eq!(out.pointer("/altimetry/offer/id"), Some(&json!("KEWR")));
    assert_eq!(out.pointer("/altimetry/field/id"), Some(&json!("KEWR")));
    assert_eq!(out.pointer("/altimetry/setting"), Some(&Value::Null));
    let poll: Value = serde_json::from_str(&s.surveillance_and_panel_status_json_at(7000))?;
    assert_eq!(poll.pointer("/altimetry/offer"), Some(&Value::Null));
    assert_eq!(poll.pointer("/altimetry/dial/in_hg"), Some(&json!(29.92)));
    assert_eq!(poll.pointer("/altimetry/preview_ft"), Some(&Value::Null));
    s.render_pad_frame(7000)?;
    assert_eq!(s.altimetry().ok_or("frame")?.dial.in_hg, 29.92);
    assert_eq!(status(&s)?.pointer("/altimetry/offer"), Some(&Value::Null));
    Ok(())
}

#[test]
fn fisb_issue_not_rebroadcast_or_panel_time() -> Test {
    use flightdeck_link::fisb::dlac::encode_dlac_text;
    let mut apdu = vec![6, 116, 48, 0];
    apdu.extend(encode_dlac_text(
        "METAR KEWR 011151Z 10SM CLR A3012 RMK A2992\x1e",
    ));
    let mut b = vec![
        0,
        0,
        0,
        0,
        0,
        0,
        32,
        0,
        (apdu.len() >> 1) as u8,
        ((apdu.len() & 1) << 7) as u8,
    ];
    b.extend(apdu);
    b.resize(432, 0);
    let mut s = live()?;
    for (ms, utc, expected) in [(0, 1767268800, Some(30.12)), (4900000, 1767273700, None)] {
        panel(&mut s, ms, None, 100., 0.);
        s.ingest_gdl90_bytes_at(&gdl90::encode_uat_uplink_frame(&b), utc, ms);
        s.render_pad_frame(ms + 150)?;
        let out = status(&s)?;
        assert_eq!(
            out.pointer("/altimetry/offer/in_hg")
                .and_then(Value::as_f64),
            expected
        );
    }
    Ok(())
}

#[test]
fn live_cabin_is_silent_and_relearns_after_landing() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(2992));
    for n in 0..=45 {
        let ms = n * 1030;
        let height = 100. + f64::from(n.min(20) as u32) * 120.;
        let speed = if !(23..40).contains(&n) { 90. } else { 0. };
        panel(&mut s, ms, Some(height as f32), height, speed);
        let before = s.render_pad_frame(ms + 150)?.ownship;
        let tape = status(&s)?.get("altimetry").cloned();
        s.ingest_device_pressure(1013. - n as f64, ms);
        let after = s.render_pad_frame(ms + 150)?.ownship;
        let st = status(&s)?;
        same_panel_tape(
            tape.ok_or("before")?,
            st.get("altimetry").ok_or("after")?.clone(),
        );
        assert_eq!(before.vertical_speed_fpm, after.vertical_speed_fpm);
        if n == 21 {
            assert_eq!(st.pointer("/cabin/behaviour"), Some(&json!("Pressurized")));
            assert_eq!(st.pointer("/cabin/finding"), Some(&json!("Clear")));
        }
        if n == 39 {
            assert_eq!(st.pointer("/altimetry/setting"), Some(&Value::Null));
            assert_eq!(st.pointer("/cabin/behaviour"), Some(&json!("Unknown")));
        }
    }
    Ok(())
}

#[test]
fn rendered_tape_has_one_reference() -> Test {
    let mut s = live()?;
    panel(&mut s, 1000, Some(3000.), 3090., 0.);
    for (cmd, label) in [
        (None, "MSL FT"),
        (Some(Dial::InHg(3012)), "BARO FT"),
        (Some(Dial::Std), "STD FT"),
    ] {
        if let Some(d) = cmd {
            s.dial_altimeter(d);
        }
        s.render_pad_frame(1150)?;
        let labels = hud_text(&mut s)?;
        let tape_labels = labels
            .iter()
            .filter(|v| matches!(v.as_str(), "MSL FT" | "BARO FT" | "STD FT"))
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(tape_labels, vec![label]);
    }
    Ok(())
}

#[test]
fn live_bursts_find_each_fault_and_recover_after_gap() -> Test {
    use flightdeck_ownship::altimetry::pressure_hpa;
    for expected in ["Clear", "StaticBlocked", "CabinLeak", "Vent", "OldSetting"] {
        let mut s = live()?;
        let mut seen = std::collections::BTreeSet::new();
        for n in 0_u64..=224 {
            let ms = n * 1020;
            let gps = 1000. + n.min(20) as f64 * 100.;
            let elapsed = n.saturating_sub(25) as f64;
            let pa = match expected {
                "OldSetting" => gps + elapsed.min(170.),
                "StaticBlocked" => gps.min(2400.),
                _ => gps,
            };
            let cabin = match expected {
                "CabinLeak" => 1000. + (gps - 1000.) * 0.35 + elapsed * 6.,
                "Vent" if n == 38 => gps + 220.,
                _ => gps,
            };
            panel(&mut s, ms, Some(pa as f32), gps, 90.);
            if n == 24 {
                s.dial_altimeter(Dial::InHg(2992));
            }
            let before = s.render_pad_frame(ms + 150)?.ownship;
            s.ingest_device_pressure(pressure_hpa(cabin), ms);
            let after = s.render_pad_frame(ms + 150)?.ownship;
            same_panel_tape(
                serde_json::to_value(before.altimetry)?,
                serde_json::to_value(after.altimetry)?,
            );
            assert_eq!(before.vertical_speed_fpm, after.vertical_speed_fpm);
            if let Some(f) = status(&s)?
                .pointer("/cabin/finding")
                .and_then(Value::as_str)
            {
                seen.insert(f.to_owned());
            }
        }
        assert!(seen.contains(expected), "{expected} {seen:?}");
        assert!(
            seen.iter().all(|v| v == "Clear" || v == expected),
            "{expected} {seen:?}"
        );
        s.render_pad_frame(240000)?;
        assert_eq!(status(&s)?.pointer("/cabin/finding"), Some(&Value::Null));
        for ms in [241000, 242100, 243200] {
            panel(&mut s, ms, Some(3000.), 3000., 90.);
            s.ingest_device_pressure(910., ms);
            s.render_pad_frame(ms + 150)?;
        }
        assert_eq!(status(&s)?.pointer("/cabin/finding"), Some(&json!("Clear")));
    }
    Ok(())
}

#[test]
fn gps_climb_learns_without_panel_pressure() -> Test {
    let mut s = live()?;
    for n in 0..25 {
        let ms = n * 1000;
        panel(&mut s, ms, None, n as f64 * 100., 90.);
        s.ingest_device_pressure(1013. - n as f64 * 3.5, ms);
        s.render_pad_frame(ms + 150)?;
    }
    let out = status(&s)?;
    assert_eq!(out.pointer("/cabin/behaviour"), Some(&json!("Outside")));
    assert_eq!(out.pointer("/cabin/finding"), Some(&Value::Null));
    assert_eq!(out.pointer("/cabin/delta_ft"), Some(&Value::Null));
    Ok(())
}

fn hud_text(s: &mut FlightDeckSession) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    use indicate_instrument_scene::{Cmd, SceneCmds};
    let bytes = s.emit_hud_scene(1024., 768.)?;
    Ok(SceneCmds::new(&bytes)
        .map_err(|_| "invalid scene")?
        .filter_map(|cmd| match cmd.ok()? {
            Cmd::Text { text, .. } => Some(text.to_owned()),
            _ => None,
        })
        .collect())
}

#[test]
fn hud_never_relabels_a_value_during_dwell() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(3012));
    for (t, pa, label, value) in [
        (0, Some(3040.), "BARO FT", Some("3223")),
        (2700, None, "BARO FT", None),
        (4100, None, "MSL FT", Some("3090")),
        (5200, Some(3040.), "BARO FT", Some("3223")),
    ] {
        panel(&mut s, t, pa, 3090., 0.);
        s.render_pad_frame(t + 150)?;
        let labels = hud_text(&mut s)?;
        let found = |text: &str| labels.iter().any(|l| l == text);
        assert!(found(label), "{t} {labels:?}");
        for v in ["3223", "3090", "3040"] {
            assert_eq!(found(v), value == Some(v), "{t} {labels:?}");
        }
    }
    Ok(())
}

#[test]
fn late_panel_in_each_burst_can_complete_the_same_comparison() -> Test {
    let mut s = live()?;
    for n in 0..12 {
        let t = n * 1100;
        panel(&mut s, t, None, 2000., 90.);
        s.ingest_device_pressure(940., t);
        s.render_pad_frame(t + 150)?;
        s.ingest_connext_bytes(&encode_pressure_altitude_record(2000.), t + 160);
        s.render_pad_frame(t + 160)?;
    }
    assert_eq!(status(&s)?.pointer("/cabin/finding"), Some(&json!("Clear")));
    Ok(())
}

#[test]
fn no_receiver_poll_can_republish_a_stale_height() -> Test {
    let mut s = live()?;
    panel(&mut s, 1000, Some(3000.), 3090., 0.);
    s.dial_altimeter(Dial::InHg(3012));
    s.render_pad_frame(1150)?;
    let older: Value = serde_json::from_str(&s.surveillance_and_panel_status_json_at(8500))?;
    assert!(
        older
            .pointer("/altimetry/feet")
            .and_then(Value::as_f64)
            .is_none()
    );
    assert!(
        older
            .pointer("/altimetry/gps_ft")
            .and_then(Value::as_f64)
            .is_none()
    );
    assert_eq!(
        older.pointer("/altimetry/setting/in_hg"),
        Some(&json!(30.12))
    );
    Ok(())
}

#[test]
fn replay_frame_removes_the_live_dial() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::InHg(3012));
    s.render_pad_frame(1000)?;
    let revision = s.altimetry_revision();
    s.set_source_mode(TelemetrySourceMode::KmlReplay);
    s.render_pad_frame(1100)?;
    assert!(s.altimetry().is_none());
    assert_ne!(s.altimetry_revision(), revision);
    Ok(())
}

#[test]
fn out_of_order_device_fix_cannot_borrow_a_newer_timestamp() -> Test {
    let mut s = live()?;
    for (ms, height) in [(3100, 304.8), (100, 500.)] {
        s.ingest_device_gnss(
            DeviceGnssSample {
                latitude_deg: 0.,
                longitude_deg: 0.,
                gnss_altitude_m: height,
                pressure_altitude_ft: None,
                ground_speed_kt: None,
                ground_track_true_deg: None,
                vertical_speed_fpm: None,
            },
            ms,
        );
    }
    s.render_pad_frame(3200)?;
    assert_eq!(s.altimetry().ok_or("tape")?.feet, Some(1000.));
    Ok(())
}

#[test]
fn landing_before_next_frame_already_ends_recorded_dial() -> Test {
    let mut s = live()?;
    s.dial_altimeter(Dial::Hpa(1013));
    for n in 0..=24 {
        let t = n * 1030;
        panel(&mut s, t, Some(80.), 80., if n < 7 { 90. } else { 0. });
        s.tick_connext(t + 150);
        if n < 8 {
            s.render_pad_frame(t + 150)?;
        }
    }
    let state: Value = serde_json::from_str(&s.surveillance_and_panel_status_json_at(25000))?;
    assert_eq!(state.get("flight_phase"), Some(&json!("on_ground")));
    assert!(state.pointer("/altimetry/setting/hpa").is_none());
    Ok(())
}

#[test]
fn use_gps_on_a_live_panel_changes_the_tape_and_clears_both_setting_fields() -> Test {
    let mut s = live()?;
    panel(&mut s, 1000, Some(3000.), 3090., 0.);
    assert!(s.dial_altimeter(Dial::InHg(3012)));
    s.render_pad_frame(1150)?;
    assert!(s.dial_altimeter(Dial::Clear));
    let snapshot = s.render_pad_frame(1200)?;
    let state = build_aircraft_state(&snapshot.ownship, 1200, &snapshot.planet, true);
    assert_eq!(state.altitude.reference_class, AltitudeClass::GeometricMsl);
    assert_eq!(state.air.data.and_then(|a| a.baro_setting_hpa), None);
    assert_eq!(state.selections.baro_sel_hpa, None);
    let labels = hud_text(&mut s)?;
    for expected in ["MSL FT", "3090"] {
        assert!(labels.iter().any(|l| l == expected));
    }
    assert_eq!(
        status(&s)?.pointer("/altimetry/setting"),
        Some(&Value::Null)
    );
    Ok(())
}

// Only the new device details may change while the installed system is present.
fn same_panel_tape(mut before: Value, mut after: Value) {
    for value in [&mut before, &mut after] {
        if let Some(obj) = value.as_object_mut() {
            for key in [
                "device_ms",
                "device_ft",
                "device_difference_ft",
                "blocked",
                "cabin_ft",
            ] {
                obj.remove(key);
            }
        }
    }
    assert_eq!(before, after);
}
