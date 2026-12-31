//! End-to-end verification of `OwnshipSensorFusion`:
//! 1. Garmin GNSS-only (`GPS 175`) + Own IMU in a sustained ball-centered coordinated turn.
//! 2. Gimbal-lock-free `90°` vertical instrument-panel mount caging (`Zero Pitch & Roll`).
//! 3. Intra-fix `60 Hz` GNSS dead-reckoning between `1 Hz` NMEA fixes.

use flightdeck_core::fusion::math::Vec3;
use flightdeck_core::{
    AttitudeFusionMode, DeviceImuSample, FlightDeckSession, PlanetaryReference, TelemetrySourceMode,
};

fn build_connext_gnss_record(
    time_ms: u64,
    lat_deg: f64,
    lon_deg: f64,
    alt_m: f64,
    gs_kt: f64,
    trk_deg: f64,
) -> Vec<u8> {
    fn nmea_frame(sentence: &str) -> Vec<u8> {
        let xor = sentence.bytes().fold(0u8, |acc, b| acc ^ b);
        let full = format!("${sentence}*{xor:02X}\r\n");
        let body = full.as_bytes();
        let total = (8 + body.len()) as u16;
        let mut rec = vec![
            0x01,
            (total & 0xff) as u8,
            (total >> 8) as u8,
            0x0C,
            0x00,
            0x20,
            0x00,
            0x00,
        ];
        rec.extend_from_slice(body);
        rec
    }

    let ns = if lat_deg >= 0.0 { 'N' } else { 'S' };
    let ew = if lon_deg >= 0.0 { 'E' } else { 'W' };
    let abs_lat = lat_deg.abs();
    let lat_d = abs_lat.floor();
    let lat_m = (abs_lat - lat_d) * 60.0;
    let abs_lon = lon_deg.abs();
    let lon_d = abs_lon.floor();
    let lon_m = (abs_lon - lon_d) * 60.0;

    let utc = format!(
        "16{:02}{:02}.{:03}",
        time_ms / 60000,
        time_ms / 1000 % 60,
        time_ms % 1000
    );
    let gga = format!(
        "GPGGA,{utc},{:02.0}{:07.4},{ns},{:03.0}{:07.4},{ew},2,10,0.8,{alt_m:.1},M,-34.0,M,,",
        lat_d, lat_m, lon_d, lon_m
    );
    let rmc = format!(
        "GPRMC,{utc},A,{:02.0}{:07.4},{ns},{:03.0}{:07.4},{ew},{gs_kt:.1},{trk_deg:.2},241126,13.0,W,D",
        lat_d, lat_m, lon_d, lon_m
    );
    let mut out = nmea_frame(&gga);
    out.extend_from_slice(&nmea_frame(&rmc));
    out.extend_from_slice(&nmea_frame("GPGSA,A,3,01,02,03,04,,,,,,,,,1.0,1.0,1.0"));
    out
}

#[test]
fn vertical_panel_mount_caging_and_intra_fix_dead_reckoning() {
    let mut session =
        FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).expect("session");
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    session.set_attitude_fusion_mode(AttitudeFusionMode::AutoPanelThenImu);

    // 1. Mount iPad dead-vertical (90°) on the instrument panel (`Up` = `+Y_screen`) and cage 0°.
    session.ingest_device_imu(
        DeviceImuSample {
            gyro_screen_rps: Vec3::new(0.0, 0.0, 0.0),
            specific_force_screen_g: Vec3::new(0.0, 1.0, 0.0),
            magnetic_heading_deg: Some(13.0),
        },
        1_000,
    );
    assert!(session.cage_attitude_zero());

    // 2. Feed a single 1 Hz Garmin GNSS fix (`120 kt` due North `000°`, no Garmin AHRS!).
    let pkt = build_connext_gnss_record(1000, 40.6800, -74.1700, 914.4, 120.0, 0.0);
    session.ingest_connext_bytes(&pkt, 1_000);

    // 3. Pitch aircraft +12° nose-up over 0.48 s on vertical panel (`+X_screen` gyro rate + tilted specific force),
    //    then hold steady for 0.48 s to verify both gyro axis mapping and specific-force erection on a 90° vertical panel!
    let theta = 12.0_f64.to_radians();
    let pitch_rate_rps = theta / (30.0 * 0.016);
    for step in 1..=60_u64 {
        let t_ms = 1_000 + step * 16;
        let cur_theta = if step <= 30 {
            theta * (step as f64 / 30.0)
        } else {
            theta
        };
        let gx = if step <= 30 { pitch_rate_rps } else { 0.0 };
        session.ingest_device_imu(
            DeviceImuSample {
                gyro_screen_rps: Vec3::new(gx, 0.0, 0.0),
                specific_force_screen_g: Vec3::new(0.0, cur_theta.cos(), -cur_theta.sin()),
                magnetic_heading_deg: None,
            },
            t_ms,
        );
    }

    // Verify monotonic 60 Hz intra-fix GNSS dead-reckoning across intermediate frames before next 1 Hz NMEA packet!
    let f1 = session.render_frame(1_250).expect("f1");
    let f2 = session.render_frame(1_650).expect("f2");
    let f3 = session.render_frame(1_960).expect("f3");
    assert!(f2.ownship.latitude_deg.expect("lat2") > f1.ownship.latitude_deg.expect("lat1"));
    assert!(f3.ownship.latitude_deg.expect("lat3") > f2.ownship.latitude_deg.expect("lat2"));

    let pitch = f3.ownship.pitch_deg.expect("pitch");
    let roll = f3.ownship.roll_deg.expect("roll");
    assert!(
        (pitch - 12.0).abs() < 2.0,
        "expected ~+12 deg pitch, got {pitch}"
    );
    assert!(roll.abs() < 1.5, "expected ~0 deg roll, got {roll}");

    let status = session.surveillance_and_panel_status_json();
    assert!(status.contains("\"nav_source\":\"PANEL GNSS\""));
    assert!(status.contains("\"attitude_source\":\"PANEL GNSS+IMU\""));
}

#[test]
fn gnss_centripetal_compensation_holds_bank_in_sustained_coordinated_turn() {
    let mut session =
        FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).expect("session");
    session.set_source_mode(TelemetrySourceMode::ConnextLive);

    // Flat mount (`Up = +Z_screen`), cage at 0°.
    session.ingest_device_imu(
        DeviceImuSample {
            gyro_screen_rps: Vec3::new(0.0, 0.0, 0.0),
            specific_force_screen_g: Vec3::new(0.0, 0.0, 1.0),
            magnetic_heading_deg: Some(0.0),
        },
        0,
    );
    assert!(session.cage_attitude_zero());

    // Enter a sustained 22° right-bank coordinated turn at 120 kt (`61.733 m/s`):
    // `omega_trk = g * tan(22°) / V = 0.06418 rad/s` (`3.677 deg/s`).
    let bank_rad = 22.0_f64.to_radians();
    let v_mps = 120.0 * (1_852.0 / 3_600.0);
    let omega_trk_rps = 9.806_65 * bank_rad.tan() / v_mps;
    let load_factor_g = 1.0 / bank_rad.cos();
    drive_coordinated_turn(&mut session, bank_rad, v_mps, omega_trk_rps, load_factor_g);

    let snap = session.render_frame(9_100).expect("snap");
    let final_roll = snap.ownship.roll_deg.expect("roll");
    // Without GNSS centripetal compensation, 8 seconds of `fx = 0` collapses `roll` toward ~0°!
    // With GNSS centripetal compensation, `roll` stays locked near `+22°`!
    assert!(
        (final_roll - 22.0).abs() < 4.0,
        "expected coordinated-turn bank ~22 deg despite ball-centered accel, got {final_roll}"
    );
}

fn drive_coordinated_turn(
    session: &mut FlightDeckSession,
    bank_rad: f64,
    v_mps: f64,
    omega_trk_rps: f64,
    load_factor_g: f64,
) {
    // Seed initial roll into the turn via 1 second of roll-in, then hold 8 seconds of ball-centered turn (`fx = 0`!).
    let mut lat = 40.68_f64;
    let mut lon = -74.17_f64;
    for k in 0..=450_u64 {
        let t_ms = 100 + k * 20;
        let t_s = (t_ms as f64) * 0.001;
        let trk_rad = omega_trk_rps * t_s;
        if k % 25 == 0 {
            lat += (v_mps * trk_rad.cos() * 0.5) / 6_371_000.0 * (180.0 / core::f64::consts::PI);
            lon += (v_mps * trk_rad.sin() * 0.5) / (6_371_000.0 * lat.to_radians().cos())
                * (180.0 / core::f64::consts::PI);
            let pkt = build_connext_gnss_record(
                t_ms,
                lat,
                lon,
                914.4,
                120.0,
                trk_rad.to_degrees().rem_euclid(360.0),
            );
            session.ingest_connext_bytes(&pkt, t_ms);
        }
        // Exact steady coordinated-turn body angular velocity for level turn (`d_pitch = 0, d_roll = 0, d_hdg = +omega_trk`):
        // Earth yaw vector `(0, 0, -omega_trk)` projected onto pitched=0 rolled=`cur_bank` body:
        // `X_b = (cos phi, 0, -sin phi)` -> `dot = +omega_trk * sin(phi)`, `Z_b = (sin phi, 0, cos phi)` -> `-omega_trk * cos(phi)`.
        let roll_in_rps = if k < 50 { bank_rad / 1.0 } else { 0.0 };
        let cur_bank = if k < 50 {
            bank_rad * ((k as f64) / 50.0)
        } else {
            bank_rad
        };
        let gx = if k >= 50 {
            omega_trk_rps * cur_bank.sin()
        } else {
            0.0
        };
        session.ingest_device_imu(
            DeviceImuSample {
                gyro_screen_rps: Vec3::new(gx, roll_in_rps, -omega_trk_rps * cur_bank.cos()),
                // Ball-centered! Accelerometer sees ZERO lateral force (`fx = 0`), purely `+load_factor_g` along cabin floor!
                specific_force_screen_g: Vec3::new(0.0, 0.0, load_factor_g),
                magnetic_heading_deg: None,
            },
            t_ms,
        );
    }
}

#[test]
fn ipad_own_gnss_backup_drives_ownship_when_external_garmin_and_gdl90_disconnect() {
    let mut session =
        FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).expect("session");
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    session.set_allow_device_gnss_fallback(true);

    // 1. Feed standalone iPad GPS + Barometer + Compass (e.g. Garmin & GDL-90 disconnected).
    session.ingest_device_imu(
        DeviceImuSample {
            gyro_screen_rps: Vec3::new(0.0, 0.0, 0.0),
            specific_force_screen_g: Vec3::new(0.0, 0.0, 1.0),
            magnetic_heading_deg: Some(231.0),
        },
        1_000,
    );
    assert!(session.cage_attitude_zero());
    session.ingest_device_gnss(
        flightdeck_core::DeviceGnssSample {
            latitude_deg: 40.5829,
            longitude_deg: -74.7364,
            gnss_altitude_m: 45.0,
            pressure_altitude_ft: Some(155.0),
            ground_speed_kt: Some(0.0),
            ground_track_true_deg: None,
            vertical_speed_fpm: Some(0.0),
        },
        1_050,
    );

    // Core Location may coalesce stationary fixes only while the IMU confirms rest.
    for t in (1020..=12500).step_by(20) {
        session.ingest_device_imu(
            DeviceImuSample {
                gyro_screen_rps: Vec3::default(),
                specific_force_screen_g: Vec3::new(0., 0., 1.),
                magnetic_heading_deg: Some(231.),
            },
            t,
        );
    }
    let snap = session.render_frame(12_500).expect("snap");
    assert!(snap.ownship.gnss_valid);
    assert_eq!(snap.ownship.cabin_pressure_altitude_ft, Some(155.));
    assert_eq!(snap.ownship.pressure_altitude_ft, None);
    assert!((snap.ownship.latitude_deg.expect("lat") - 40.5829).abs() < 1e-4);
    assert!(snap.ownship.true_heading_deg.is_some());
    let status = session.surveillance_and_panel_status_json();
    assert!(status.contains("\"nav_source\":\"OWN GPS\""));
}

#[test]
fn smoother_interpolates_attitude_and_pressure_altitude_for_render_pad_frame() {
    use flightdeck_core::connext::encode_ahrs_record;
    use flightdeck_core::connext::telemetry_encode::{
        encode_nmea_gga_record, encode_nmea_rmc_record, encode_pressure_altitude_record,
    };

    let mut session =
        FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).expect("session");
    session.set_source_mode(TelemetrySourceMode::ConnextLive);

    let feed_sample = |sess: &mut FlightDeckSession,
                       now_ms: u64,
                       roll: f64,
                       pitch: f64,
                       hdg: f64,
                       lat: f64,
                       pa_ft: f32| {
        let mut pkt = encode_ahrs_record(hdg, pitch, roll);
        pkt.extend_from_slice(&encode_nmea_gga_record(lat, -74.1700, 914.4, 12, 57_600));
        pkt.extend_from_slice(&encode_nmea_rmc_record(
            lat, -74.1700, 120.0, 0.0, -13.0, 57_600,
        ));
        pkt.extend_from_slice(&encode_pressure_altitude_record(pa_ft));
        let _ = sess.ingest_connext_bytes(&pkt, now_ms);
    };

    feed_sample(&mut session, 1_000, 0.0, 2.0, 350.0, 40.6800, 3_000.0);
    feed_sample(&mut session, 1_020, 6.0, 3.0, 352.0, 40.6801, 3_010.0);
    // Feed GDL-90 ownship VSI (+600 fpm) to verify cross-feed + pressure-altitude dead reckoning.
    let gdl = flightdeck_core::gdl90::encode_participant_frame(
        0x0A,
        &flightdeck_core::gdl90::Gdl90ParticipantReport {
            namespace: world::surveillance::AddressNamespace::Icao,
            address: 0xA8_6D90,
            latitude_deg: 40.6801,
            longitude_deg: -74.1700,
            pressure_altitude_ft: Some(3_010),
            track_or_heading_deg: Some(0.0),
            horizontal_speed_kt: Some(120.0),
            vertical_speed_fpm: Some(600.0),
            airborne: true,
            nic: 10,
            nac_p: 10,
            emitter_category: None,
            callsign: Some("N642SP".to_owned()),
            traffic_alert: false,
        },
    );
    session.ingest_gdl90_bytes(&gdl, 1_020);

    let pad_a = session.render_pad_frame(1_028).expect("pad_a");
    let pad_b = session.render_pad_frame(1_045).expect("pad_b");
    assert!(pad_a.terrain.positions_enu_m.is_empty());
    assert!(pad_a.airspaces.is_empty());
    assert!(pad_a.instruments.pfd_scene.is_empty());
    assert!(pad_b.ownship.roll_deg.expect("roll_b") > pad_a.ownship.roll_deg.expect("roll_a"));
    assert!(
        pad_b.ownship.pressure_altitude_ft.expect("pa_b")
            > pad_a.ownship.pressure_altitude_ft.expect("pa_a")
    );
    assert!(
        pad_b.ownship.latitude_deg.expect("lat_b") > pad_a.ownship.latitude_deg.expect("lat_a")
    );
}

#[test]
fn wifi_burst_delivery_never_overshoots_attitude_or_bounces_position() {
    use flightdeck_core::connext::encode_ahrs_record;

    let mut session =
        FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).expect("session");
    session.set_source_mode(TelemetrySourceMode::ConnextLive);

    // 30 deg/s steady roll rate & 110 kt northward ground track with Wi-Fi burst clumping:
    // packets arrive smoothly at 16ms, then a 28ms gap followed by a 4ms back-to-back burst.
    let arrival_and_true_ms: &[(u64, f64)] = &[
        (1_000, 1_000.0),
        (1_016, 1_016.0),
        (1_032, 1_032.0),
        (1_060, 1_048.0),
        (1_064, 1_064.0),
        (1_080, 1_080.0),
    ];
    let mut prev_lat = 0.0_f64;
    for (idx, &(rx_ms, sim_ms)) in arrival_and_true_ms.iter().enumerate() {
        let dt_sim_s = (sim_ms - 1_000.0) * 0.001;
        let roll = 30.0 * dt_sim_s;
        let lat = 40.6800 + (110.0 * 0.514444 * dt_sim_s) / 111_320.0;
        let mut pkt = encode_ahrs_record(350.0, 2.0, roll);
        pkt.extend(build_connext_gnss_record(
            sim_ms as u64,
            lat,
            -74.1700,
            914.4,
            110.,
            0.,
        ));
        let _ = session.ingest_connext_bytes(&pkt, rx_ms);

        let snap = session.render_pad_frame(rx_ms + 8).expect("pad frame");
        let obs_roll = snap.ownship.roll_deg.expect("roll");
        let true_roll_at_render = 30.0 * (sim_ms + 8.0 - 1_000.0) * 0.001;
        assert!(
            (obs_roll - true_roll_at_render).abs() <= 1.5,
            "Wi-Fi burst caused attitude overshoot at step {idx}: obs={obs_roll:.2}, expected~{true_roll_at_render:.2}"
        );
        let obs_lat = snap.ownship.latitude_deg.expect("lat");
        if idx > 0 {
            assert!(
                obs_lat >= prev_lat - 1e-8,
                "Wi-Fi burst caused retrograde position bounce at step {idx}: prev={prev_lat:.8}, obs={obs_lat:.8}"
            );
        }
        prev_lat = obs_lat;
    }
}
