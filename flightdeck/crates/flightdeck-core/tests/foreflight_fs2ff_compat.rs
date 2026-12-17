//! Integration tests for zero-setup ForeFlight `:63093` auto-discovery and `fs2ff` UDP
//! (`:49002` `XGPS`/`XATT`/`XTRAFFIC`) wire compatibility.

use std::error::Error;
use std::io::ErrorKind;
use std::net::UdpSocket;
use std::time::Duration;

use flightdeck_core::gdl90::{Gdl90Decoder, Gdl90Message, Gdl90ParticipantReport};
use flightdeck_core::panel_bridge::{
    FOREFLIGHT_PEER_TTL_MS, PanelBridgeConfig, PanelBridgeServer, PanelTelemetryFrame,
};
use flightdeck_core::{FlightDeckSession, PlanetaryReference, TelemetrySourceMode};
use world::surveillance::{AddressNamespace, EmitterCategory};

fn sample_frame() -> PanelTelemetryFrame {
    PanelTelemetryFrame {
        latitude_deg: 40.6925,
        longitude_deg: -74.1687,
        altitude_msl_m: 850.0,
        pressure_altitude_ft: 2_800.0,
        ground_speed_kt: 120.0,
        ground_track_true_deg: 45.0,
        vertical_speed_fpm: 250.0,
        indicated_airspeed_kt: Some(115.0),
        true_airspeed_kt: Some(122.0),
        heading_mag_deg: 57.5,
        pitch_deg: 2.5,
        roll_deg: -4.0,
        mag_var_east_deg: -12.8,
        airborne: true,
        utc_seconds: 43_200,
        traffic: vec![Gdl90ParticipantReport {
            namespace: AddressNamespace::Icao,
            address: 0xA1_2345,
            latitude_deg: 40.7100,
            longitude_deg: -74.1500,
            pressure_altitude_ft: Some(3_200),
            track_or_heading_deg: Some(210.0),
            horizontal_speed_kt: Some(145.0),
            vertical_speed_fpm: Some(450.0),
            airborne: true,
            nic: 9,
            nac_p: 9,
            emitter_category: Some(EmitterCategory::LightAircraft),
            callsign: Some("UAL123".to_owned()),
            traffic_alert: false,
        }],
        route: Vec::new(),
        active_leg_index: 0,
    }
}

#[test]
fn foreflight_beacon_auto_discovers_and_streams_unicast_gdl90() -> Result<(), Box<dyn Error>> {
    let rx_sock = UdpSocket::bind("127.0.0.1:0")?;
    rx_sock.set_nonblocking(true)?;
    let rx_port = rx_sock.local_addr()?.port();

    let cfg = PanelBridgeConfig {
        foreflight_discovery_bind: Some("127.0.0.1:0".parse()?),
        ..PanelBridgeConfig::default()
    };
    let mut server = PanelBridgeServer::bind(cfg)?;
    let disc_addr = server
        .local_foreflight_discovery_addr()
        .ok_or("missing foreflight discovery addr")?;

    let tx_sock = UdpSocket::bind("127.0.0.1:0")?;
    tx_sock.send_to(br#"{"App":"Simulate","GDL90":{"port":4000}}"#, disc_addr)?;
    let frame = sample_frame();
    let _ = server.step(1_000, &frame);
    assert_eq!(server.foreflight_peer_count(), 0);
    assert!(!server.has_clients());

    let ff_beacon = format!(r#"{{"App":"ForeFlight","GDL90":{{"port":{rx_port}}}}}"#);
    tx_sock.send_to(ff_beacon.as_bytes(), disc_addr)?;
    std::thread::sleep(Duration::from_millis(10));
    let _ = server.step(2_000, &frame);
    assert_eq!(server.foreflight_peer_count(), 1);
    assert!(server.has_clients());

    std::thread::sleep(Duration::from_millis(10));
    let mut dec = Gdl90Decoder::new();
    let mut saw_hb = false;
    let mut saw_ff_id = false;
    let mut saw_ahrs = false;
    let mut saw_ownship = false;
    let mut saw_geo = false;
    let mut saw_traffic = false;
    let mut buf = [0u8; 2048];
    loop {
        match rx_sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                for msg in dec.ingest(buf.get(..n).unwrap_or(&[])) {
                    match msg {
                        Gdl90Message::Heartbeat { .. } => saw_hb = true,
                        Gdl90Message::Identification {
                            geometric_altitude_msl: true,
                        } => saw_ff_id = true,
                        Gdl90Message::Ahrs(_) => saw_ahrs = true,
                        Gdl90Message::Ownship(_) => saw_ownship = true,
                        Gdl90Message::OwnshipMslAltitudeM(_) => saw_geo = true,
                        Gdl90Message::Traffic(_) => saw_traffic = true,
                        _ => {}
                    }
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => return Err(err.into()),
        }
    }
    assert!(saw_hb);
    assert!(saw_ff_id);
    assert!(saw_ahrs);
    assert!(saw_ownship);
    assert!(saw_geo);
    assert!(saw_traffic);

    let _ = server.step(2_000 + FOREFLIGHT_PEER_TTL_MS + 1_000, &frame);
    assert_eq!(server.foreflight_peer_count(), 0);
    assert!(!server.has_clients());
    Ok(())
}

#[test]
fn fs2ff_wire_format_xgps_xatt_xtraffic_and_geomag_heading() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::Gdl90Live);

    assert_eq!(
        session.ingest_xplane_udp_bytes(b"XGPSMSFS,-74.1687,40.6925,850.5,45.2,61.7", 1_000),
        1
    );
    assert_eq!(
        session.ingest_xplane_udp_bytes(b"XATTMSFS,44.5,2.3,-12.5,,,,,,,,,", 1_020),
        1
    );
    assert_eq!(
        session.ingest_xplane_udp_bytes(
            b"XTRAFFICMSFS,1234,40.7100,-74.1500,3200,450,1,210,145,UAL123",
            1_040
        ),
        1
    );

    assert_eq!(session.external_sim_name(), Some("MSFS"));
    assert_eq!(session.external_sim_packets(), 3);

    let frame = session.render_pad_frame(1_050)?;
    let pitch = frame.ownship.pitch_deg.ok_or("missing XATT pitch")?;
    let roll = frame.ownship.roll_deg.ok_or("missing XATT roll")?;
    let true_hdg = frame
        .ownship
        .true_heading_deg
        .ok_or("missing XATT true heading")?;
    let mag_hdg = frame
        .ownship
        .magnetic_heading_deg
        .ok_or("missing WMM magnetic heading")?;
    assert!((pitch - 2.3).abs() < 0.25);
    assert!((roll + 12.5).abs() < 0.25);
    assert!((true_hdg - 44.5).abs() < 0.5);
    // New York has ~12.8 deg West declination, so magnetic heading > true heading (~57 deg).
    assert!(mag_hdg > true_hdg + 8.0 && mag_hdg < true_hdg + 16.0);
    assert!(frame.traffic.iter().any(|t| t.callsign == "UAL123"));
    Ok(())
}
