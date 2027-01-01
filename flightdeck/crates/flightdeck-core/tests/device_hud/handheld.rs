//! Distinguish a steady hand from evidence that the device has not moved.
use super::{FLAT, Test, UP, fix, imu, labels, live, still};
use flightdeck_core::{FlightDeckSession, TelemetrySourceMode, fusion::math::Vec3};
use flightdeck_ownship::telemetry::Freshness::Lost;
use indicate_instrument_scene::{Cmd, LayerId, SceneCmds};

fn tremor(s: &mut FlightDeckSession, start: u64, duration: u64, hz: f64) {
    for ms in (0..=duration).step_by(10) {
        let angle = std::f64::consts::TAU * hz * (start + ms) as f64 / 1000.;
        // A peak at the end of the window exposes a mount based on the final sample.
        let f = Vec3::new(0., 1., 0.03 * angle.cos());
        imu(s, start + ms, f, 0.08 * angle.sin());
    }
}

#[test]
fn hand_tremor_levels_on_the_mean_but_cannot_hold_gps() -> Test {
    for hz in [3., 4., 5., 6., 7., 8.] {
        let mut s = live()?;
        fix(&mut s, 0, Some(1.));
        tremor(&mut s, 0, 490, hz);
        assert!(s.render_pad_frame(490)?.ownship.pitch_deg.is_none());
        tremor(&mut s, 500, 500, hz);
        let o = s.render_pad_frame(1000)?.ownship;
        let p = o
            .pitch_deg
            .ok_or("hand tremor prevented level within one second")?;
        assert!(
            p.abs() < 1. && o.roll_deg.ok_or("roll")?.abs() < 1.,
            "{hz} Hz, {p} degrees"
        );
        still(&mut s, 1020, 4000, UP);
        let rested = s.render_pad_frame(4000)?.ownship;
        assert!(!rested.gnss_valid);
        assert!(
            rested.pitch_deg.ok_or("rested pitch")?.abs() < 1.,
            "{hz} Hz mount bias"
        );
    }
    Ok(())
}

#[test]
fn a_slow_raise_below_the_peak_rate_limit_waits_for_rest() -> Test {
    let mut s = live()?;
    let rate = 0.08;
    for t in (0..=2000).step_by(20) {
        let tilt = rate * t as f64 / 1000.;
        imu(&mut s, t, Vec3::new(0., tilt.sin(), tilt.cos()), rate);
        assert!(
            s.render_pad_frame(t)?.ownship.pitch_deg.is_none(),
            "moving at {t}"
        );
    }
    still(
        &mut s,
        2020,
        2700,
        Vec3::new(0., 0.16_f64.sin(), 0.16_f64.cos()),
    );
    assert!(
        s.render_pad_frame(2700)?
            .ownship
            .pitch_deg
            .ok_or("stopped")?
            .abs()
            < 1.
    );
    Ok(())
}

#[test]
fn vibrating_fast_taxi_cannot_use_hand_tolerance() -> Test {
    for start in [0, 6000] {
        let mut s = live()?;
        for t in (0..=start).step_by(1000) {
            fix(&mut s, t, Some(10.));
            s.render_pad_frame(t)?;
        }
        s.device_view_changed(0);
        tremor(&mut s, start, 1000, 8.);
        assert!(
            s.render_pad_frame(start + 1000)?
                .ownship
                .pitch_deg
                .is_none()
        );
    }
    Ok(())
}

fn check_expired(s: &mut FlightDeckSession, t: u64, expected: &str) -> Test {
    let o = s.render_pad_frame(t)?.ownship;
    assert_eq!(
        (o.readings.position, o.readings.speed, o.readings.height),
        (Lost, Lost, Lost)
    );
    assert!(s.altimetry().and_then(|a| a.feet).is_none());
    for yaw in [0., 45.] {
        s.set_fpv_look_offset(Some((yaw, 0.)));
        let text = labels(s)?;
        assert!(text.contains(&format!("MSL FT --- {expected}")), "{text}");
        if expected == "MISSING" {
            assert!(!text.contains("FAILED"), "{text}");
            if yaw == 0. {
                assert!(text.contains("GS --- MISSING"), "{text}");
            }
        }
    }
    Ok(())
}

#[test]
fn expired_handheld_ground_fix_is_missing_on_both_screens() -> Test {
    let mut s = live()?;
    fix(&mut s, 0, Some(1.));
    tremor(&mut s, 0, 2500, 5.);
    check_expired(&mut s, 2501, "MISSING")
}

#[test]
fn expired_device_fix_without_a_low_speed_keeps_the_failure() -> Test {
    for speed in [None, Some(2.), Some(3.)] {
        let mut s = live()?;
        fix(&mut s, 0, speed);
        check_expired(&mut s, 2501, "FAILED")?;
    }
    Ok(())
}

#[test]
fn external_speed_without_height_does_not_change_phone_height_loss() -> Test {
    use flightdeck_core::connext::telemetry_encode::encode_nmea_rmc_record;
    let mut s = live()?;
    let bytes = encode_nmea_rmc_record(40.6925, -74.1687, 1., 0., -13., 43000);
    s.ingest_connext_bytes(&bytes, 0);
    let external = s.render_pad_frame(300)?.ownship;
    assert!(external.ground_speed_kt.is_some());
    assert!(external.gnss_altitude_m.is_none());
    s.set_source_mode(TelemetrySourceMode::Gdl90Live);
    fix(&mut s, 1000, Some(1.));
    check_expired(&mut s, 3501, "MISSING")
}

#[test]
fn expired_slow_device_fix_in_flight_keeps_the_failure() -> Test {
    let mut s = live()?;
    for t in (0..=4000).step_by(1000) {
        fix(&mut s, t, Some(110.));
        s.render_pad_frame(t)?;
    }
    fix(&mut s, 5000, Some(1.));
    check_expired(&mut s, 7501, "FAILED")
}

#[test]
fn previous_external_height_survives_a_source_change_as_failure_evidence() -> Test {
    use flightdeck_core::{connext::telemetry_encode::*, gdl90};
    for panel in [true, false] {
        let mut s = live()?;
        if panel {
            let mut b = encode_nmea_gga_record(40.6925, -74.1687, 21., 12, 43000);
            b.extend(encode_nmea_rmc_record(
                40.6925, -74.1687, 1., 0., -13., 43000,
            ));
            s.ingest_connext_bytes(&b, 0);
        } else {
            s.set_source_mode(TelemetrySourceMode::Gdl90Live);
            s.ingest_gdl90_bytes(&gdl90::encode_foreflight_id_frame("EFB", "EFB"), 0);
            s.ingest_gdl90_bytes(&gdl90::encode_geo_altitude_frame(21.), 0);
        }
        assert!(
            s.render_pad_frame(300)?.ownship.gnss_altitude_m.is_some(),
            "panel={panel}"
        );
        s.set_source_mode(if panel {
            TelemetrySourceMode::Gdl90Live
        } else {
            TelemetrySourceMode::ConnextLive
        });
        fix(&mut s, 1000, Some(1.));
        assert!(s.render_pad_frame(1000)?.ownship.gnss_valid);
        check_expired(&mut s, 3501, "FAILED")?;
    }
    Ok(())
}

#[test]
fn missing_attitude_is_annunciated_before_alignment_or_any_fix() -> Test {
    for (motion, gps) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut s = live()?;
        if gps {
            fix(&mut s, 0, Some(1.));
        }
        if motion {
            still(&mut s, 0, 200, FLAT);
        }
        for yaw in [0., 45.] {
            s.set_fpv_look_offset(Some((yaw, 0.)));
            let o = s.render_pad_frame(200)?.ownship;
            assert_eq!((o.pitch_deg, o.roll_deg), (None, None));
            s.set_hud_vertical_fov_rad(0.8);
            let scene = s.emit_hud_scene(1280., 960.)?;
            let mut layers = Vec::new();
            let mut messages = Vec::new();
            for cmd in SceneCmds::new(&scene).map_err(|e| format!("{e:?}"))? {
                match cmd.map_err(|e| format!("{e:?}"))? {
                    Cmd::BeginLayer { layer } => layers.push(layer),
                    Cmd::Text { text, .. } => messages.push((layers.last().copied(), text)),
                    _ => {}
                }
            }
            for critical in [LayerId::Tapes, LayerId::Annunciation] {
                assert!(
                    layers.contains(&critical),
                    "{motion} {gps} {yaw} {layers:?}"
                );
            }
            let annunciation = Some(LayerId::Annunciation);
            assert!(messages.contains(&(annunciation, "ATT MISSING")));
            if yaw == 0. {
                assert!(layers.contains(&LayerId::Attitude));
            } else {
                assert!(!layers.contains(&LayerId::Attitude));
                assert!(messages.contains(&(Some(LayerId::Tapes), "AIRCRAFT ATTITUDE")));
                assert!(messages.contains(&(annunciation, "GLANCE PRIMARY FLIGHT REDUCED")));
            }
        }
    }
    Ok(())
}

#[test]
fn a_small_one_way_gravity_change_is_not_tremor() -> Test {
    for rate in [0., 0.02] {
        let mut s = live()?;
        for t in (0..=1000).step_by(20) {
            let a = 0.02 * t as f64 / 1000.;
            imu(&mut s, t, Vec3::new(0., a.sin(), a.cos()), rate);
            assert!(
                s.render_pad_frame(t)?.ownship.pitch_deg.is_none(),
                "drifting at {t}"
            );
        }
        still(
            &mut s,
            1020,
            1700,
            Vec3::new(0., 0.02_f64.sin(), 0.02_f64.cos()),
        );
        assert!(s.render_pad_frame(1700)?.ownship.pitch_deg.is_some());
    }
    Ok(())
}
