//! Virtual motion and independent device clocks at the pad frame boundary.
use flightdeck_core::{
    DeviceGnssSample, DeviceImuSample, FlightDeckSession, PlanetaryReference, TelemetryGroup,
    TelemetrySourceMode, fusion::math::Vec3,
};
use flightdeck_ownship::altimetry::Dial;
use indicate_instrument_scene::{Cmd, SceneCmds};

type Test = Result<(), Box<dyn std::error::Error>>;
const FLAT: Vec3 = Vec3::new(0., 0., 1.);
const UP: Vec3 = Vec3::new(0., 1., 0.);
fn live() -> Result<FlightDeckSession, flightdeck_core::FlightDeckError> {
    let mut s = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    s.set_source_mode(TelemetrySourceMode::ConnextLive);
    Ok(s)
}

fn fix(s: &mut FlightDeckSession, t: u64, speed: Option<f64>) {
    s.ingest_device_gnss(
        DeviceGnssSample {
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            gnss_altitude_m: 21.,
            pressure_altitude_ft: None,
            ground_speed_kt: speed,
            ground_track_true_deg: None,
            vertical_speed_fpm: None,
        },
        t,
    );
}
fn imu(s: &mut FlightDeckSession, t: u64, f: Vec3, rate: f64) {
    s.ingest_device_imu(
        DeviceImuSample {
            specific_force_screen_g: f,
            gyro_screen_rps: Vec3::new(rate, 0., 0.),
            magnetic_heading_deg: None,
        },
        t,
    );
}
fn still(s: &mut FlightDeckSession, start: u64, end: u64, f: Vec3) {
    for t in (start..=end).step_by(20) {
        imu(s, t, f, 0.);
    }
}
fn labels(s: &mut FlightDeckSession) -> Result<String, Box<dyn std::error::Error>> {
    let b = s.emit_hud_scene(1280., 960.)?;
    Ok(SceneCmds::new(&b)
        .map_err(|e| format!("{e:?}"))?
        .flatten()
        .filter_map(|c| match c {
            Cmd::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" "))
}

#[test]
fn flat_to_vertical_waits_for_quiet_then_keeps_real_tilt() -> Test {
    let mut s = live()?;
    imu(&mut s, 0, FLAT, 0.);
    imu(&mut s, 20, UP, 1.);
    still(&mut s, 40, 520, UP);
    assert_eq!(s.render_pad_frame(520)?.ownship.pitch_deg, None);
    still(&mut s, 540, 600, UP);
    assert!(
        s.render_pad_frame(600)?
            .ownship
            .pitch_deg
            .ok_or("level")?
            .abs()
            < 0.1
    );
    for n in 1..=10 {
        let r = 0.02 * n as f64;
        imu(&mut s, 600 + 20 * n, Vec3::new(0., r.cos(), -r.sin()), 1.);
    }
    still(
        &mut s,
        820,
        1600,
        Vec3::new(0., 0.2_f64.cos(), -0.2_f64.sin()),
    );
    assert!(s.render_pad_frame(1600)?.ownship.pitch_deg.ok_or("pitch")? > 10.);
    Ok(())
}

#[test]
fn pad_lead_is_bounded_and_does_not_feed_back() -> Test {
    let mut s = live()?;
    imu(&mut s, 0, FLAT, 0.);
    assert!(s.cage_attitude_zero());
    imu(&mut s, 20, FLAT, 1.);
    let pose = |s: &mut FlightDeckSession, t| -> Result<f64, Box<dyn std::error::Error>> {
        Ok(s.render_pad_frame(t)?.ownship.pitch_deg.ok_or("pitch")?)
    };
    let start = pose(&mut s, 20)?;
    let lead = pose(&mut s, 40)? - start;
    assert!((lead - 0.02_f64.to_degrees()).abs() < 0.01, "lead {lead}");
    assert!((pose(&mut s, 120)? - start - 2. * lead).abs() < 0.01);
    assert_eq!(pose(&mut s, 120)?, pose(&mut s, 120)?);
    Ok(())
}

#[test]
fn still_twenty_seconds_preserves_clock_weather_and_fallback() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, UP);
    fix(&mut s, 600, Some(1.));
    s.ingest_awc_json("metar",br#"[{"icaoId":"KEWR","obsTime":1767268800,"lat":40.6925,"lon":-74.1687,"altim":1020.0,"rawOb":"KEWR 011030Z A3012"}]"#,1767268800,600)?;
    assert!(s.dial_altimeter(Dial::InHg(2992)));
    still(&mut s, 620, 20600, UP);
    let snap = s.render_pad_frame(20600)?;
    assert_eq!(
        snap.ownship.clock.timestamp_ms(TelemetryGroup::Position),
        Some(600)
    );
    let a = s.altimetry().ok_or("tape")?;
    assert_eq!(a.observed_ms, Some(600));
    assert!(a.station.is_some());
    let poll = s.surveillance_and_panel_status_json_at(20600);
    assert!(poll.contains("KEWR") && poll.contains("\"gps_ms\":600"));
    let hud = labels(&mut s)?;
    assert!(hud.contains("69") && hud.contains("GS 1"), "{hud}");
    still(&mut s, 20620, 30600, UP);
    assert!(s.render_pad_frame(30600)?.ownship.gnss_valid);
    assert!(!s.render_pad_frame(30601)?.ownship.gnss_valid);
    Ok(())
}

fn expires(speed: Option<f64>, motion: bool, shake: bool) -> Test {
    let mut s = live()?;
    fix(&mut s, 0, speed);
    if motion {
        still(&mut s, 0, 980, FLAT);
        imu(
            &mut s,
            1000,
            if shake { FLAT.scale(1.08) } else { FLAT },
            0.,
        );
        still(&mut s, 1020, 2500, FLAT);
    }
    assert!(s.render_pad_frame(2500)?.ownship.gnss_valid);
    let o = s.render_pad_frame(2501)?.ownship;
    assert_eq!(
        (o.gnss_valid, o.navigation_height_m(), o.ground_speed_kt),
        (false, None, None)
    );
    Ok(())
}
#[test]
fn vibration_cancels_hold_even_after_quiet() -> Test {
    expires(Some(0.), true, true)
}
#[test]
fn without_motion_data() -> Test {
    expires(Some(0.), false, false)
}
#[test]
fn taxi_is_never_held() -> Test {
    expires(Some(3.), true, false)?;
    expires(Some(2.), true, false)
}
#[test]
fn missing_speed_is_not_stationary() -> Test {
    expires(None, true, false)
}
#[test]
fn quiet_cruise_cannot_hold_a_slow_glitch_or_auto_level() -> Test {
    let mut s = live()?;
    for n in 0..=4 {
        fix(&mut s, n * 1000, Some(110.));
        s.render_pad_frame(n * 1000)?;
    }
    fix(&mut s, 5000, Some(1.));
    still(&mut s, 5000, 8000, UP);
    let o = s.render_pad_frame(8000)?.ownship;
    assert!(!o.gnss_valid);
    assert_eq!(o.pitch_deg, None);
    Ok(())
}
#[test]
fn no_course_does_not_fail_speed_or_invent_track() -> Test {
    let mut s = live()?;
    fix(&mut s, 0, Some(1.));
    let own = s.render_pad_frame(0)?.ownship;
    assert_eq!(own.ground_track_true_deg, None);
    assert_eq!(
        own.readings.track,
        flightdeck_ownship::telemetry::Freshness::Lost
    );
    let hud = labels(&mut s)?;
    assert!(hud.contains("GS 1"), "{hud}");
    Ok(())
}
#[test]
fn unknown_fast_taxi_never_auto_levels() -> Test {
    let mut s = live()?;
    fix(&mut s, 0, Some(10.));
    still(&mut s, 0, 800, UP);
    assert_eq!(s.render_pad_frame(800)?.ownship.pitch_deg, None);
    Ok(())
}

#[test]
fn reopen_rotate_fold_and_pilot_mount() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, FLAT);
    s.device_view_changed(0);
    still(&mut s, 620, 1200, UP);
    assert!(
        s.render_pad_frame(1200)?
            .ownship
            .pitch_deg
            .ok_or("open")?
            .abs()
            < 0.1
    );
    s.device_view_changed(1);
    let side = Vec3::new(-1., 0., 0.);
    still(&mut s, 1220, 1800, side);
    assert!(
        s.render_pad_frame(1800)?
            .ownship
            .roll_deg
            .ok_or("rotate")?
            .abs()
            < 0.1
    );
    assert!(s.cage_attitude_zero());
    s.device_view_changed(-1);
    still(&mut s, 1820, 2600, UP);
    assert!(s.fusion_summary(2600).mount_caged);
    assert!(
        s.render_pad_frame(2600)?
            .ownship
            .roll_deg
            .ok_or("carried")?
            .abs()
            < 0.1
    );
    s.device_view_changed(2);
    assert!(!s.fusion_summary(2600).mount_caged);
    assert!(s.render_pad_frame(2600)?.ownship.pitch_deg.is_none());
    still(&mut s, 2620, 3200, FLAT);
    assert!(
        s.render_pad_frame(3200)?
            .ownship
            .pitch_deg
            .ok_or("fold")?
            .abs()
            < 0.1
    );
    Ok(())
}
#[test]
fn mark_imprecise_height_without_removing_it() -> Test {
    let mut s = live()?;
    for (t, m, marked) in [(0, 30., false), (1000, 31., true)] {
        fix(&mut s, t, Some(1.));
        s.device_vertical_accuracy(t, m);
        let o = s.render_pad_frame(t)?.ownship;
        assert_eq!(o.navigation_height_m(), Some(21.));
        assert_eq!(o.readings.uncertain_height, marked);
        assert_eq!(labels(&mut s)?.contains("GPS HEIGHT APPROX"), marked);
    }
    Ok(())
}
#[test]
fn phone_alone_never_calls_absent_ias_an_equipment_fault() -> Test {
    let mut s = live()?;
    fix(&mut s, 0, Some(1.));
    s.render_pad_frame(0)?;
    assert!(!labels(&mut s)?.contains("IAS KT --- MISSING"));
    Ok(())
}

#[test]
fn moving_a_handheld_on_the_ground_is_not_an_aircraft_warning() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, FLAT);
    for n in 1..=50 {
        let r = 0.02 * n as f64;
        imu(&mut s, 600 + 20 * n, Vec3::new(0., r.sin(), r.cos()), 1.);
    }
    assert!(s.render_pad_frame(1600)?.ownship.pitch_deg.ok_or("tilt")? > 45.);
    assert!(!labels(&mut s)?.contains("UNUSUAL ATTITUDE"));
    Ok(())
}

#[test]
fn presentation_time_and_wire_carry_the_same_decisions() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, FLAT);
    fix(&mut s, 600, Some(1.));
    imu(&mut s, 620, FLAT, 1.);
    let snap = s.render_pad_frame_at(620, 640)?;
    assert!(snap.ownship.pitch_deg.ok_or("pitch")? > 2.);
    assert_eq!(
        snap.ownship.clock.timestamp_ms(TelemetryGroup::Attitude),
        Some(620)
    );
    let b = flightdeck_core::encode_frame_snapshot(&snap);
    assert_eq!(b.get(4), Some(&5));
    assert_eq!(
        b.get(b.len() - 14..b.len() - 8),
        Some([1, 1, 1, 0, 1, 0].as_slice())
    );
    Ok(())
}

#[test]
fn no_hold_across_a_motion_gap_or_replayed_fix() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, FLAT);
    fix(&mut s, 600, Some(1.));
    still(&mut s, 900, 3700, FLAT);
    fix(&mut s, 600, Some(1.));
    assert!(!s.render_pad_frame(3700)?.ownship.gnss_valid);
    Ok(())
}

#[test]
fn lost_position_does_not_create_an_airspeed_fault() -> Test {
    let mut s = live()?;
    fix(&mut s, 0, Some(1.));
    let o = s.render_pad_frame(2501)?.ownship;
    assert!(!o.gnss_valid);
    let hud = labels(&mut s)?;
    assert!(!hud.contains("IAS KT --- MISSING"), "{hud}");
    Ok(())
}

#[test]
fn automatic_mount_is_kept_in_flight_with_real_warnings() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, FLAT);
    for t in (600..=4600).step_by(1000) {
        fix(&mut s, t, Some(110.));
        s.render_pad_frame(t)?;
    }
    s.device_view_changed(0);
    for n in 1..=50 {
        let r = 0.02 * n as f64;
        imu(&mut s, 4600 + 20 * n, Vec3::new(0., r.sin(), r.cos()), 1.);
    }
    let o = s.render_pad_frame(5600)?.ownship;
    assert!(o.readings.offer_level);
    assert!(o.pitch_deg.ok_or("tilt")? > 45.);
    assert!(labels(&mut s)?.contains("UNUSUAL ATTITUDE"));
    s.set_fpv_look_offset(Some((45., 0.)));
    let glance = labels(&mut s)?;
    assert!(glance.contains("GLANCE PRIMARY RECOVERY"), "{glance}");
    assert!(glance.contains("UNUSUAL ATTITUDE"));
    assert!(s.cage_attitude_zero());
    s.device_view_changed(2);
    assert!(s.fusion_summary(5600).mount_caged);
    imu(&mut s, 5620, UP, 0.);
    assert!(s.render_pad_frame(5620)?.ownship.readings.offer_level);
    Ok(())
}

#[test]
fn held_then_lost_is_one_decision_for_the_dock_and_hud() -> Test {
    use flightdeck_ownship::telemetry::Freshness::{Fresh, Held, Lost};
    let mut s = live()?;
    still(&mut s, 0, 600, UP);
    fix(&mut s, 600, Some(1.));
    still(&mut s, 620, 3100, UP);
    for (t, expected) in [(3100, Fresh), (3101, Held), (3120, Lost)] {
        if t == 3120 {
            imu(&mut s, t, UP, 0.1);
        }
        let r = s.render_pad_frame(t)?.ownship.readings;
        assert_eq!(
            (r.position, r.speed, r.height),
            (expected, expected, expected)
        );
        let hud = labels(&mut s)?;
        assert_eq!(hud.contains("GPS HELD"), expected == Held);
        assert_eq!(hud.contains("GS 1"), expected != Lost);
        assert_eq!(
            s.altimetry().and_then(|a| a.feet).is_some(),
            expected != Lost
        );
    }
    Ok(())
}

#[test]
fn confirmed_ground_taxi_may_level_but_may_not_hold() -> Test {
    let mut s = live()?;
    for t in (0..=6000).step_by(1000) {
        fix(&mut s, t, Some(10.));
        s.render_pad_frame(t)?;
    }
    s.device_view_changed(0);
    still(&mut s, 6000, 8600, UP);
    let o = s.render_pad_frame(8600)?.ownship;
    assert!(!o.gnss_valid);
    assert!(o.pitch_deg.is_some());
    Ok(())
}

#[test]
fn unavailable_phone_motion_values_are_not_reported_as_broken() -> Test {
    let mut s = live()?;
    still(&mut s, 0, 600, FLAT);
    fix(&mut s, 600, Some(1.));
    s.render_pad_frame(600)?;
    let forward = labels(&mut s)?;
    assert!(!forward.contains("VS FAILED"), "{forward}");
    s.set_fpv_look_offset(Some((45., 0.)));
    let glance = labels(&mut s)?;
    assert!(!glance.contains("TRK T --- FAILED"), "{glance}");
    assert!(!glance.contains("VS FPM --- FAILED"), "{glance}");
    Ok(())
}

#[path = "device_hud/handheld.rs"]
mod handheld;
