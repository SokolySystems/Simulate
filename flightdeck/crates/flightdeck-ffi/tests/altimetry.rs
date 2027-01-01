//! The dial has no implicit default and unknown commands do nothing.
use flightdeck_core::{FlightDeckSession, PlanetaryReference};
use flightdeck_ffi::{
    flightdeck_byte_buffer_free, flightdeck_session_altimetry_json,
    flightdeck_session_dial_altimeter,
};

#[test]
fn dial_rejects_unknown_units_and_publishes_on_render() -> Result<(), Box<dyn std::error::Error>> {
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.render_pad_frame(0)?;
    // SAFETY: Exclusive access to a live session. Copy before releasing the owned buffer.
    unsafe {
        assert!(flightdeck_session_dial_altimeter(&mut s, 1, 3012));
        assert!(!flightdeck_session_dial_altimeter(&mut s, 255, 3012));
        assert!(!flightdeck_session_dial_altimeter(&mut s, 2, 0));
        for time in [0, 1] {
            if time > 0 {
                s.render_pad_frame(time)?;
            }
            let buf = flightdeck_session_altimetry_json(&s);
            assert!(!buf.ptr.is_null());
            let out = serde_json::from_slice::<serde_json::Value>(std::slice::from_raw_parts(
                buf.ptr, buf.len,
            ));
            flightdeck_byte_buffer_free(buf);
            assert_eq!(
                out?.pointer("/setting/in_hg").and_then(|v| v.as_f64()),
                (time > 0).then_some(30.12)
            );
        }
    }
    Ok(())
}

#[test]
fn frame_revision_and_relative_steps() -> Result<(), Box<dyn std::error::Error>> {
    use flightdeck_ffi::flightdeck_session_altimetry_revision;
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.render_pad_frame(0)?;
    // SAFETY: All calls use the same exclusively borrowed, live session.
    unsafe {
        let rev = flightdeck_session_altimetry_revision(&s);
        assert!(flightdeck_session_dial_altimeter(&mut s, 4, 1));
        assert!(flightdeck_session_dial_altimeter(&mut s, 4, 1));
        assert_eq!(flightdeck_session_altimetry_revision(&s), rev);
        s.render_pad_frame(10)?;
        let next = flightdeck_session_altimetry_revision(&s);
        assert_ne!(next, rev);
        assert_eq!(s.altimetry().ok_or("frame")?.dial.in_hg, 29.94);
        s.render_pad_frame(10)?;
        assert_eq!(flightdeck_session_altimetry_revision(&s), next);
        assert!(flightdeck_session_dial_altimeter(&mut s, 5, -1));
        s.render_pad_frame(20)?;
        assert_eq!(s.altimetry().ok_or("frame")?.dial.hpa, 1013.);
    }
    Ok(())
}

#[test]
fn use_gps_clears_only_the_selection_and_resumes_automatic_std()
-> Result<(), Box<dyn std::error::Error>> {
    use flightdeck_core::connext::telemetry_encode::encode_pressure_altitude_record;
    use flightdeck_ownship::altimetry::Class;
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    for (t, pa, action, value, class) in [
        (0, 3000., 1, 3012, Class::Msl),
        (100, 3000., 3, 0, Class::Msl),
        (200, 18100., 2, 1020, Class::Std),
    ] {
        s.ingest_connext_bytes(&encode_pressure_altitude_record(pa), t);
        // SAFETY: the live session is exclusively borrowed for each synchronous call.
        unsafe {
            assert!(flightdeck_session_dial_altimeter(&mut s, action, value));
            s.render_pad_frame(t)?;
            assert!(s.altimetry().and_then(|out| out.setting).is_some());
            assert!(!flightdeck_session_dial_altimeter(&mut s, 6, 1));
            assert!(flightdeck_session_dial_altimeter(&mut s, 6, 0));
        }
        s.render_pad_frame(t + 1)?;
        let out = s.altimetry().ok_or("frame")?;
        assert_eq!(out.setting, None);
        assert_eq!(out.class, class);
        assert!(!out.offer_std);
    }
    Ok(())
}

#[test]
fn acknowledge_only_the_displayed_loss_until_panel_returns()
-> Result<(), Box<dyn std::error::Error>> {
    use flightdeck_core::connext::telemetry_encode::encode_pressure_altitude_record;
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    // SAFETY: All calls use the same exclusively borrowed, live session.
    unsafe {
        assert!(flightdeck_session_dial_altimeter(&mut s, 3, 0));
        for t in [0, 3000, 4000, 5000, 8000] {
            if t == 0 || t == 5000 {
                s.ingest_connext_bytes(&encode_pressure_altitude_record(3000.), t);
            }
            s.ingest_device_pressure(910., t);
            s.render_pad_frame(t)?;
            if t == 3000 {
                assert!(!flightdeck_session_dial_altimeter(&mut s, 8, 0));
                assert!(flightdeck_session_dial_altimeter(&mut s, 7, 0));
            }
            if t == 4000 {
                assert!(s.altimetry().ok_or("tape")?.notice.is_none());
            }
            if t == 8000 {
                assert!(s.altimetry().ok_or("tape")?.notice.is_some());
            }
        }
    }
    Ok(())
}

#[test]
fn acknowledged_comparison_requires_a_clear_and_new_event() -> Result<(), Box<dyn std::error::Error>>
{
    use flightdeck_core::{
        DeviceGnssSample, TelemetrySourceMode,
        connext::telemetry_encode::encode_pressure_altitude_record,
    };
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.set_source_mode(TelemetrySourceMode::ConnextLive);
    for n in 0..=92 {
        let t = n * 1000;
        s.ingest_device_gnss(
            DeviceGnssSample {
                latitude_deg: 0.,
                longitude_deg: 0.,
                gnss_altitude_m: 0.,
                ground_speed_kt: Some(0.),
                ground_track_true_deg: None,
                pressure_altitude_ft: None,
                vertical_speed_fpm: None,
            },
            t,
        );
        let panel = if (50..60).contains(&n) { 0. } else { 240. };
        s.ingest_connext_bytes(&encode_pressure_altitude_record(panel), t);
        s.ingest_device_pressure(1013.25, t);
        s.render_pad_frame(t)?;
        if n == 40 {
            // SAFETY: The session is live and exclusively borrowed.
            unsafe {
                assert!(flightdeck_session_dial_altimeter(&mut s, 8, 0));
            }
        }
        if (41..90).contains(&n) {
            assert!(s.altimetry().ok_or("tape")?.notice.is_none());
        }
        if n == 91 {
            assert!(s.altimetry().ok_or("tape")?.notice.is_some());
        }
    }
    Ok(())
}

#[test]
fn explicit_second_report_tap_is_identified_and_cannot_be_replayed_after_replacement()
-> Result<(), Box<dyn std::error::Error>> {
    use flightdeck_core::{DeviceGnssSample, TelemetrySourceMode};
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.set_source_mode(TelemetrySourceMode::ConnextLive);
    s.ingest_device_gnss(
        DeviceGnssSample {
            latitude_deg: 0.,
            longitude_deg: 0.,
            gnss_altitude_m: 0.,
            ground_speed_kt: Some(0.),
            ground_track_true_deg: None,
            pressure_altitude_ft: None,
            vertical_speed_fpm: None,
        },
        100,
    );
    let weather = serde_json::json!([
        {"icaoId":"AAA","obsTime":1767268800,"lat":0.,"lon":0.,"altim":1013.,"rawOb":"AAA 011200Z A2992"},
        {"icaoId":"BBB","obsTime":1767268800,"lat":0.,"lon":0.,"altim":1020.,"rawOb":"BBB 011200Z A3012"}
    ]);
    s.ingest_awc_json("metar", weather.to_string().as_bytes(), 1767268800, 100)?;
    s.render_pad_frame(100)?;
    let tape = serde_json::to_value(s.altimetry())?;
    let token = i32::try_from(
        tape.pointer("/reports/1/token")
            .and_then(|v| v.as_i64())
            .ok_or("no selectable report")?,
    )?;
    // SAFETY: The session is live and exclusively borrowed.
    unsafe {
        assert!(flightdeck_session_dial_altimeter(&mut s, 10, token));
    }
    s.render_pad_frame(101)?;
    let tape = serde_json::to_value(s.altimetry())?;
    assert_eq!(
        tape.pointer("/reports/1/in_use"),
        Some(&serde_json::json!(true))
    );
    assert_eq!(
        tape.pointer("/setting/hpa"),
        Some(&serde_json::json!(1020.))
    );
    assert_eq!(tape.get("offer"), Some(&serde_json::Value::Null));
    let updated = weather.to_string().replace("1767268800", "1767268801");
    s.ingest_awc_json("metar", updated.as_bytes(), 1767268801, 1100)?;
    s.render_pad_frame(1100)?;
    // SAFETY: The session is live and exclusively borrowed.
    unsafe {
        assert!(!flightdeck_session_dial_altimeter(&mut s, 9, token));
    }
    Ok(())
}

#[test]
fn only_the_visible_cabin_variant_can_be_acknowledged() -> Result<(), Box<dyn std::error::Error>> {
    use flightdeck_core::{DeviceGnssSample, TelemetrySourceMode};
    use flightdeck_ownship::altimetry::{Notice, Source};
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.set_source_mode(TelemetrySourceMode::ConnextLive);
    // SAFETY: All calls borrow the same live session exclusively.
    unsafe {
        assert!(flightdeck_session_dial_altimeter(&mut s, 1, 2992));
        let weather = serde_json::json!([
            {"icaoId":"AAA","obsTime":1767268800,"lat":0.,"lon":0.,"altim":1020.,"rawOb":"AAA 011200Z A3012"}
        ]);
        s.ingest_awc_json("metar", weather.to_string().as_bytes(), 1767268800, 0)?;
        for n in 0..=17 {
            let now = n * 1000;
            if !(11..16).contains(&n) {
                s.ingest_device_gnss(
                    DeviceGnssSample {
                        latitude_deg: 0.,
                        longitude_deg: 0.,
                        gnss_altitude_m: n as f64 * 15.24,
                        ground_speed_kt: Some(90.),
                        ground_track_true_deg: None,
                        pressure_altitude_ft: None,
                        vertical_speed_fpm: None,
                    },
                    now,
                );
            }
            s.ingest_device_pressure(1013.25, now);
            s.render_pad_frame(now)?;
            let t = s.altimetry().ok_or("frame")?;
            if n >= 10 {
                assert_eq!(t.source, Source::Gps);
                assert!(t.blocked);
                assert_eq!(t.feet.is_some(), !(13..16).contains(&n));
            }
            if n == 10 || n == 13 {
                let (note, command, other) = if n == 10 {
                    (Notice::Cabin, 11, 12)
                } else {
                    (Notice::CabinNoGps, 12, 11)
                };
                assert_eq!(t.notice, Some(note));
                assert!(t.offer_token.is_none());
                assert!(!flightdeck_session_dial_altimeter(&mut s, other, 0));
                assert!(!flightdeck_session_dial_altimeter(&mut s, command, 1));
                assert!(flightdeck_session_dial_altimeter(&mut s, command, 0));
            } else if n > 10 {
                assert_eq!(t.notice, None);
                if n == 11 || n == 17 {
                    assert!(t.offer_token.is_some());
                    assert_eq!(t.setting.map(|s| s.in_hg), Some(29.92));
                }
                assert!(!flightdeck_session_dial_altimeter(&mut s, 11, 0));
                assert!(!flightdeck_session_dial_altimeter(&mut s, 12, 0));
            }
        }
    }
    Ok(())
}
