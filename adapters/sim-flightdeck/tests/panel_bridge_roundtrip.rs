//! Round-trip integration tests for Connext virtual panel sessions, bidirectional `FPN/RI` /
//! `FPN/RP` route sync, full GDL-90 framing, and real TCP/UDP loopback bridging.

use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::thread;
use std::time::Duration;

use sim_flightdeck::connext::auth::ConnextAuthConfig;
use sim_flightdeck::connext::device::{ConnextDeviceSession, DeviceAuthMode, DevicePhase};
use sim_flightdeck::connext::telemetry_encode::{
    encode_nmea_gga_record, encode_nmea_rmc_record, encode_pressure_altitude_record,
    encode_traffic_record,
};
use sim_flightdeck::connext::{
    ConnextEvent, ConnextIngestor, apply_connext_event, encode_ahrs_record,
};
use sim_flightdeck::gdl90::{
    Gdl90AhrsReport, Gdl90Decoder, Gdl90Message, Gdl90ParticipantReport, encode_ahrs_frame,
    encode_foreflight_id_frame, encode_geo_altitude_frame, encode_heartbeat_frame,
    encode_participant_frame,
};
use sim_flightdeck::panel_bridge::{
    PanelBridgeConfig, PanelBridgeServer, PanelTelemetryFrame, parse_discovery_beacon,
};
use sim_flightdeck::{OwnshipState, RouteWaypoint};
use world::surveillance::{AddressNamespace, EmitterCategory};

fn sample_route() -> Vec<RouteWaypoint> {
    vec![
        RouteWaypoint {
            ident: "KDOV".to_owned(),
            latitude_deg: 39.1295,
            longitude_deg: -75.4660,
            has_coords: true,
            altitude_constraint: None,
        },
        RouteWaypoint {
            ident: "SBJ".to_owned(),
            latitude_deg: 40.5830,
            longitude_deg: -74.7420,
            has_coords: true,
            altitude_constraint: None,
        },
        RouteWaypoint {
            ident: "KEWR".to_owned(),
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            has_coords: true,
            altitude_constraint: None,
        },
    ]
}

fn drive_handshake(
    controller: &mut ConnextIngestor,
    device: &mut ConnextDeviceSession,
) -> Vec<ConnextEvent> {
    let mut events = Vec::new();
    let mut dev_out = vec![device.start()];
    let mut ctl_out: Vec<Vec<u8>> = Vec::new();
    for step in 0..8_u64 {
        for bytes in dev_out.drain(..) {
            let batch = controller.ingest(&bytes, step.saturating_mul(20));
            events.extend(batch.events);
            ctl_out.extend(batch.writes);
        }
        for bytes in ctl_out.drain(..) {
            let batch = device.ingest(&bytes);
            dev_out.extend(batch.writes);
        }
        if dev_out.is_empty() && ctl_out.is_empty() {
            break;
        }
    }
    events
}

#[test]
fn connext_device_and_controller_authenticated_fpn_roundtrip() -> Result<(), Box<dyn Error>> {
    let seed = [0x5Au8; 48];
    let challenge = [0x3Cu8; 16];

    let mut device = ConnextDeviceSession::new(DeviceAuthMode::SharedSeed {
        key_slot: 9,
        digest_seed: seed,
        challenge,
    });
    let mut controller = ConnextIngestor::new();
    controller.set_auth_config(Some(ConnextAuthConfig {
        key_slot: 9,
        digest_seed: seed,
        authorization_blob: vec![0xAA; 16],
    }));

    let _ = drive_handshake(&mut controller, &mut device);
    assert!(controller.authenticated());
    assert_eq!(device.phase(), DevicePhase::Active);

    let route = sample_route();
    let write_pkt = controller.write_flight_plan(&route)?;
    let dev_reply = device.ingest(&write_pkt);
    let adopted = dev_reply
        .adopted_route
        .ok_or("device did not adopt FPN/RI")?;
    assert_eq!(adopted.len(), 3);
    assert_eq!(adopted.first().map(|w| w.ident.as_str()), Some("KDOV"));
    assert_eq!(adopted.get(2).map(|w| w.ident.as_str()), Some("KEWR"));

    let mut decoded_route: Option<Vec<RouteWaypoint>> = None;
    let mut decoded_leg: Option<Vec<RouteWaypoint>> = None;
    for bytes in dev_reply.writes {
        for ev in controller.ingest(&bytes, 1_000).events {
            match ev {
                ConnextEvent::Route(wps) => decoded_route = Some(wps),
                ConnextEvent::ActiveLeg(wps) => decoded_leg = Some(wps),
                _ => {}
            }
        }
    }
    let rx_route = decoded_route.ok_or("controller did not receive FPN/RP route")?;
    let rx_leg = decoded_leg.ok_or("controller did not receive FPN/RP active leg")?;
    assert_eq!(rx_route.len(), 3);
    assert_eq!(rx_route.get(1).map(|w| w.ident.as_str()), Some("SBJ"));
    assert_eq!(rx_leg.len(), 2);
    assert_eq!(rx_leg.first().map(|w| w.ident.as_str()), Some("KDOV"));
    assert_eq!(rx_leg.get(1).map(|w| w.ident.as_str()), Some("SBJ"));
    Ok(())
}

#[test]
fn connext_open_simulator_telemetry_and_route_roundtrip() -> Result<(), Box<dyn Error>> {
    let mut device = ConnextDeviceSession::new(DeviceAuthMode::OpenSimulator);
    let mut controller = ConnextIngestor::new();

    let _ = drive_handshake(&mut controller, &mut device);
    assert!(controller.authenticated());
    assert!(device.is_active());

    let mut telemetry = encode_nmea_gga_record(39.1300, -75.4660, 762.0, 11, 43_215);
    telemetry.extend_from_slice(&encode_nmea_rmc_record(
        39.1300, -75.4660, 118.5, 42.0, -11.8, 43_215,
    ));
    telemetry.extend_from_slice(&encode_pressure_altitude_record(2_480.0));
    telemetry.extend_from_slice(&encode_ahrs_record(53.8, 2.5, -14.0));

    let mut ownship = OwnshipState::default();
    for ev in controller.ingest(&telemetry, 500).events {
        let _ = apply_connext_event(&mut ownship, &ev, 500);
    }
    assert!(ownship.gnss_valid);
    assert!((ownship.latitude_deg.unwrap_or(0.0) - 39.1300).abs() < 1e-3);
    assert!((ownship.longitude_deg.unwrap_or(0.0) + 75.4660).abs() < 1e-3);
    assert!((ownship.pressure_altitude_ft.unwrap_or(0.0) - 2_480.0).abs() < 0.1);
    assert!((ownship.ground_speed_kt.unwrap_or(0.0) - 118.5).abs() < 0.2);
    assert!((ownship.pitch_deg.unwrap_or(0.0) - 2.5).abs() < 0.05);
    assert!((ownship.roll_deg.unwrap_or(0.0) + 14.0).abs() < 0.05);

    let fpn_ri = controller.write_flight_plan(&sample_route())?;
    let adopted = device
        .ingest(&fpn_ri)
        .adopted_route
        .ok_or("missing adopted route in open-sim mode")?;
    assert_eq!(adopted.len(), 3);
    Ok(())
}

#[test]
fn gdl90_full_frame_encode_decode_roundtrip() -> Result<(), Box<dyn Error>> {
    let own = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA8_6D90,
        latitude_deg: 39.1350,
        longitude_deg: -75.4600,
        pressure_altitude_ft: Some(2_500),
        track_or_heading_deg: Some(45.0),
        horizontal_speed_kt: Some(115.0),
        vertical_speed_fpm: Some(320.0),
        airborne: true,
        nic: 10,
        nac_p: 10,
        emitter_category: Some(EmitterCategory::LightAircraft),
        callsign: Some("N642SP".to_owned()),
        traffic_alert: false,
    };
    let tfc = Gdl90ParticipantReport {
        address: 0xA1_2345,
        callsign: Some("UAL123".to_owned()),
        traffic_alert: true,
        ..own.clone()
    };
    let ahrs = Gdl90AhrsReport {
        roll_deg: Some(12.3),
        pitch_deg: Some(-3.4),
        heading_deg: Some(185.2),
        heading_is_magnetic: true,
        indicated_airspeed_kt: Some(112.0),
        true_airspeed_kt: Some(119.0),
    };

    let mut bytes = encode_heartbeat_frame(true, 71_000);
    bytes.extend_from_slice(&encode_participant_frame(0x0A, &own));
    bytes.extend_from_slice(&encode_geo_altitude_frame(800.0));
    bytes.extend_from_slice(&encode_ahrs_frame(&ahrs));
    bytes.extend_from_slice(&encode_participant_frame(0x14, &tfc));
    bytes.extend_from_slice(&encode_foreflight_id_frame("Simulate", "Simulate Panel"));

    let mut dec = Gdl90Decoder::new();
    let msgs = dec.ingest(&bytes);
    assert_eq!((dec.crc_failures(), msgs.len()), (0, 6));
    assert!(matches!(msgs.first(), Some(Gdl90Message::Heartbeat { gps_pos_valid: true, timestamp_s: 71_000 })));
    assert!(matches!(msgs.get(1), Some(Gdl90Message::Ownship(_))));
    assert!(matches!(msgs.get(2), Some(Gdl90Message::OwnshipGeometricAltitudeM(_))));
    assert!(matches!(msgs.get(3), Some(Gdl90Message::Ahrs(_))));
    assert!(matches!(msgs.get(4), Some(Gdl90Message::Traffic(_))));
    assert!(matches!(msgs.get(5), Some(Gdl90Message::Unknown(0x65))));
    Ok(())
}

fn step_tcp_client(
    client: &mut TcpStream,
    controller: &mut ConnextIngestor,
    now_ms: u64,
    saw_position: &mut bool,
) -> Result<(), Box<dyn Error>> {
    let mut rx_buf = [0u8; 4096];
    loop {
        match client.read(&mut rx_buf) {
            Ok(0) => break,
            Ok(n) => {
                let batch = controller.ingest(rx_buf.get(..n).unwrap_or(&[]), now_ms);
                for ev in batch.events {
                    if matches!(ev, ConnextEvent::Position(_)) {
                        *saw_position = true;
                    }
                }
                for w in batch.writes {
                    client.write_all(&w)?;
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

#[test]
fn tcp_and_udp_panel_bridge_loopback() -> Result<(), Box<dyn Error>> {
    let udp_rx = UdpSocket::bind("127.0.0.1:0")?;
    udp_rx.set_nonblocking(true)?;
    let udp_addr = udp_rx.local_addr()?;

    let cfg = PanelBridgeConfig {
        tcp_bind: Some("127.0.0.1:0".parse()?),
        gdl90_targets: vec![udp_addr],
        auth_mode: DeviceAuthMode::OpenSimulator,
        ..PanelBridgeConfig::default()
    };
    let mut server = PanelBridgeServer::bind(cfg)?;
    let tcp_addr = server.local_tcp_addr().ok_or("missing bound tcp addr")?;
    let mut client = TcpStream::connect(tcp_addr)?;
    client.set_nonblocking(true)?;
    let mut controller = ConnextIngestor::new();

    let frame = sample_telemetry_frame();

    let mut sent_plan = false;
    let mut adopted_route: Option<Vec<RouteWaypoint>> = None;
    let mut saw_position = false;

    for tick in 0..40_u64 {
        let now_ms = tick.saturating_mul(50);
        if let Some(wps) = server.step(now_ms, &frame) {
            adopted_route = Some(wps);
        }
        step_tcp_client(&mut client, &mut controller, now_ms, &mut saw_position)?;
        if controller.authenticated() && !sent_plan {
            client.write_all(&controller.write_flight_plan(&sample_route())?)?;
            sent_plan = true;
        }
        if adopted_route.is_some() && saw_position {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }

    assert!(controller.authenticated());
    assert!(saw_position);
    assert_eq!(adopted_route.ok_or("missing adopted FPN/RI")?.len(), 3);

    let mut gdl_dec = Gdl90Decoder::new();
    let mut udp_buf = [0u8; 2048];
    while let Ok((n, _)) = udp_rx.recv_from(&mut udp_buf) {
        let _ = gdl_dec.ingest(udp_buf.get(..n).unwrap_or(&[]));
    }
    assert!(gdl_dec.valid_frames() >= 3);
    assert_eq!(gdl_dec.crc_failures(), 0);
    Ok(())
}

fn pump_route_events(
    client: &mut TcpStream,
    controller: &mut ConnextIngestor,
    now_ms: u64,
    last_route: &mut Option<Vec<RouteWaypoint>>,
) -> Result<(), Box<dyn Error>> {
    let mut rx_buf = [0u8; 4096];
    loop {
        match client.read(&mut rx_buf) {
            Ok(0) => break,
            Ok(n) => {
                let batch = controller.ingest(rx_buf.get(..n).unwrap_or(&[]), now_ms);
                for ev in batch.events {
                    if let ConnextEvent::Route(wps) = ev {
                        *last_route = Some(wps);
                    }
                }
                for w in batch.writes {
                    client.write_all(&w)?;
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

fn sample_telemetry_frame() -> PanelTelemetryFrame {
    PanelTelemetryFrame {
        latitude_deg: 39.13,
        longitude_deg: -75.46,
        altitude_msl_m: 762.0,
        pressure_altitude_ft: 2_500.0,
        ground_speed_kt: 115.0,
        ground_track_true_deg: 35.0,
        vertical_speed_fpm: 100.0,
        indicated_airspeed_kt: Some(112.0),
        true_airspeed_kt: Some(118.0),
        heading_mag_deg: 46.5,
        pitch_deg: 1.5,
        roll_deg: 5.0,
        mag_var_east_deg: -11.5,
        airborne: true,
        utc_seconds: 36_000,
        traffic: Vec::new(),
        route: Vec::new(),
        active_leg_index: 0,
    }
}

#[test]
fn discovery_beacon_and_multi_ipad_route_fanout() -> Result<(), Box<dyn Error>> {
    let disc_rx = UdpSocket::bind("127.0.0.1:0")?;
    disc_rx.set_nonblocking(true)?;
    let mut cfg = PanelBridgeConfig::lan_default();
    cfg.tcp_bind = Some("127.0.0.1:0".parse()?);
    cfg.gdl90_targets = Vec::new();
    cfg.discovery_targets = vec![disc_rx.local_addr()?];
    cfg.host_name = "TestSimMac".to_owned();
    cfg.vehicle_label = "C-172P".to_owned();

    let mut server = PanelBridgeServer::bind(cfg)?;
    let tcp_addr = server.local_tcp_addr().ok_or("missing bound tcp addr")?;
    let mut ipad1 = TcpStream::connect(tcp_addr)?;
    ipad1.set_nonblocking(true)?;
    let mut ipad2 = TcpStream::connect(tcp_addr)?;
    ipad2.set_nonblocking(true)?;

    let mut ctl1 = ConnextIngestor::new();
    ctl1.set_auth_config(Some(ConnextAuthConfig {
        key_slot: 9,
        digest_seed: [0x11u8; 48],
        authorization_blob: vec![0xEE; 32],
    }));
    let mut ctl2 = ConnextIngestor::new();
    let frame = sample_telemetry_frame();

    let mut sent = false;
    let mut adopted = None;
    let mut ipad2_route: Option<Vec<RouteWaypoint>> = None;
    for tick in 0..45_u64 {
        let now_ms = tick.saturating_mul(25);
        if let Some(wps) = server.step(now_ms, &frame) {
            adopted = Some(wps);
        }
        let mut ignored = None;
        pump_route_events(&mut ipad1, &mut ctl1, now_ms, &mut ignored)?;
        pump_route_events(&mut ipad2, &mut ctl2, now_ms, &mut ipad2_route)?;
        if ctl1.authenticated() && ctl2.authenticated() && !sent {
            ipad1.write_all(&ctl1.write_flight_plan(&sample_route())?)?;
            sent = true;
        }
        if adopted.is_some() && ipad2_route.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }

    assert!(ctl1.authenticated() && ctl2.authenticated());
    assert_eq!(server.client_count(), 2);
    assert_eq!(adopted.ok_or("server did not adopt route")?.len(), 3);
    assert_eq!(ipad2_route.ok_or("ipad2 did not receive fanout")?.len(), 3);
    let mut udp_buf = [0u8; 1024];
    let (n, _) = disc_rx.recv_from(&mut udp_buf)?;
    let beacon = parse_discovery_beacon(udp_buf.get(..n).unwrap_or(&[])).ok_or("bad beacon")?;
    assert_eq!(
        (
            beacon.host.as_str(),
            beacon.vehicle.as_str(),
            beacon.connext_port
        ),
        ("TestSimMac", "C-172P", tcp_addr.port())
    );
    Ok(())
}

#[test]
fn connext_traffic_record_preserves_target_kinematics_and_high_rate_cadence() -> Result<(), Box<dyn Error>> {
    let target = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA1_2345,
        latitude_deg: 40.662,
        longitude_deg: -74.285,
        pressure_altitude_ft: Some(3_400),
        track_or_heading_deg: Some(58.0),
        horizontal_speed_kt: Some(195.0),
        vertical_speed_fpm: Some(320.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("UAL1439".to_owned()),
        traffic_alert: true,
    };
    let rec = encode_traffic_record(0xA8_6D90, Some("N642SP"), 40.6925, -74.1687, 2500, &[target]);
    let mut ctl = ConnextIngestor::new();
    let batch = ctl.ingest(&rec, 100);
    let mut decoded_target = None;
    for ev in batch.events {
        if let ConnextEvent::Traffic { targets, .. } = ev {
            decoded_target = targets.into_iter().next();
        }
    }
    let dt = decoded_target.ok_or("missing decoded traffic target")?;
    assert_eq!((dt.address, dt.callsign.as_deref(), dt.ground_speed_kt), (0xA1_2345, Some("UAL1439"), Some(195.0)));
    assert!(dt.vertical_speed_fpm.is_some() && dt.track_true_deg.is_some() && dt.traffic_alert);

    let mut frame = sample_telemetry_frame();
    frame.traffic = vec![Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA1_2345,
        latitude_deg: 40.662,
        longitude_deg: -74.285,
        pressure_altitude_ft: Some(3_400),
        track_or_heading_deg: Some(58.0),
        horizontal_speed_kt: Some(195.0),
        vertical_speed_fpm: Some(320.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("UAL1439".to_owned()),
        traffic_alert: false,
    }];
    let mut server = PanelBridgeServer::bind(PanelBridgeConfig {
        tcp_bind: Some("127.0.0.1:0".parse()?),
        auth_mode: DeviceAuthMode::OpenSimulator,
        ..PanelBridgeConfig::default()
    })?;
    let mut client = TcpStream::connect(server.local_tcp_addr().ok_or("missing tcp addr")?)?;
    client.set_nonblocking(true)?;
    let (mut ctl, mut ahrs_cnt, mut gnss_cnt) = (ConnextIngestor::new(), 0usize, 0usize);
    for step_idx in 0..25_u64 {
        let now_ms = step_idx.saturating_mul(20);
        let _ = server.step(now_ms, &frame);
        let mut rx_buf = [0u8; 8192];
        while let Ok(n) = client.read(&mut rx_buf) {
            if n == 0 { break; }
            let b = ctl.ingest(rx_buf.get(..n).unwrap_or(&[]), now_ms);
            for ev in b.events {
                if matches!(ev, ConnextEvent::Attitude(_)) { ahrs_cnt = ahrs_cnt.wrapping_add(1); }
                else if matches!(ev, ConnextEvent::Position(_)) { gnss_cnt = gnss_cnt.wrapping_add(1); }
            }
            for w in b.writes { client.write_all(&w)?; }
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(ahrs_cnt >= 10 && gnss_cnt >= 5, "ahrs={ahrs_cnt} gnss={gnss_cnt}");
    Ok(())
}
