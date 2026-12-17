use std::error::Error;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use flightdeck_link::connext::device::DeviceAuthMode;
use flightdeck_link::connext::telemetry_encode::encode_traffic_record;
use flightdeck_link::connext::{ConnextEvent, ConnextIngestor};
use flightdeck_link::gdl90::Gdl90ParticipantReport;
use flightdeck_link::panel_bridge::{PanelBridgeConfig, PanelBridgeServer};
use world::surveillance::{AddressNamespace, EmitterCategory};

use super::sample_telemetry_frame;

fn sample_traffic_target(traffic_alert: bool) -> Gdl90ParticipantReport {
    Gdl90ParticipantReport {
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
        traffic_alert,
    }
}

#[test]
fn connext_traffic_record_preserves_target_kinematics_and_high_rate_cadence()
-> Result<(), Box<dyn Error>> {
    let target = sample_traffic_target(true);
    let rec = encode_traffic_record(
        0xA8_6D90,
        Some("N642SP"),
        40.6925,
        -74.1687,
        2500,
        &[target],
    );
    let mut ctl = ConnextIngestor::new();
    let batch = ctl.ingest(&rec, 100);
    let mut decoded_target = None;
    for ev in batch.events {
        if let ConnextEvent::Traffic { targets, .. } = ev {
            decoded_target = targets.into_iter().next();
        }
    }
    let dt = decoded_target.ok_or("missing decoded traffic target")?;
    assert_eq!(
        (dt.address, dt.callsign.as_deref(), dt.ground_speed_kt),
        (0xA1_2345, Some("UAL1439"), Some(195.0))
    );
    assert!(dt.vertical_speed_fpm.is_some() && dt.track_true_deg.is_some() && dt.traffic_alert);

    let mut frame = sample_telemetry_frame();
    frame.traffic = vec![sample_traffic_target(false)];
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
            if n == 0 {
                break;
            }
            let b = ctl.ingest(rx_buf.get(..n).unwrap_or(&[]), now_ms);
            for ev in b.events {
                if matches!(ev, ConnextEvent::Attitude(_)) {
                    ahrs_cnt = ahrs_cnt.wrapping_add(1);
                } else if matches!(ev, ConnextEvent::Position(_)) {
                    gnss_cnt = gnss_cnt.wrapping_add(1);
                }
            }
            for w in b.writes {
                client.write_all(&w)?;
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(
        ahrs_cnt >= 10 && gnss_cnt >= 5,
        "ahrs={ahrs_cnt} gnss={gnss_cnt}"
    );
    Ok(())
}

fn drain_gdl90_counts(sock: &std::net::UdpSocket) -> (usize, usize) {
    use flightdeck_link::gdl90::{Gdl90Decoder, Gdl90Message};

    let mut dec = Gdl90Decoder::new();
    let mut buf = [0u8; 4096];
    let (mut ahrs_count, mut ownship_count) = (0usize, 0usize);
    while let Ok((n, _)) = sock.recv_from(&mut buf) {
        for msg in dec.ingest(buf.get(..n).unwrap_or(&[])) {
            match msg {
                Gdl90Message::Ahrs(_) => ahrs_count = ahrs_count.wrapping_add(1),
                Gdl90Message::Ownship(_) => ownship_count = ownship_count.wrapping_add(1),
                _ => {}
            }
        }
    }
    (ahrs_count, ownship_count)
}

fn pump_jittered_connext_window(
    server: &mut PanelBridgeServer,
    tcp: &mut TcpStream,
    ctl: &mut ConnextIngestor,
    frame: &flightdeck_link::panel_bridge::PanelTelemetryFrame,
) -> Result<(usize, usize), Box<dyn Error>> {
    let intervals_ms = [15_u64, 17, 16, 15, 18, 16];
    let mut t_ms = 500_u64;
    let (mut connext_ahrs, mut connext_pos) = (0usize, 0usize);
    let mut rx_buf = [0u8; 8192];
    for step_idx in 0..60_usize {
        let step_ms = intervals_ms
            .get(step_idx % intervals_ms.len())
            .copied()
            .unwrap_or(16);
        t_ms = t_ms.saturating_add(step_ms);
        let _ = server.step(t_ms, frame);
        loop {
            match tcp.read(&mut rx_buf) {
                Ok(0) => break,
                Ok(n) => {
                    let batch = ctl.ingest(rx_buf.get(..n).unwrap_or(&[]), t_ms);
                    for ev in batch.events {
                        match ev {
                            ConnextEvent::Attitude(_) => {
                                connext_ahrs = connext_ahrs.wrapping_add(1)
                            }
                            ConnextEvent::Position(_) => connext_pos = connext_pos.wrapping_add(1),
                            _ => {}
                        }
                    }
                    for w in batch.writes {
                        tcp.write_all(&w)?;
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(err) => return Err(err.into()),
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    Ok((connext_ahrs, connext_pos))
}

#[test]
fn panel_bridge_60hz_jitter_never_aliases_and_throttles_duplicate_connext_gdl90()
-> Result<(), Box<dyn Error>> {
    let connext_gdl_rx = std::net::UdpSocket::bind("127.0.0.1:0")?;
    connext_gdl_rx.set_nonblocking(true)?;
    let ff_gdl_rx = std::net::UdpSocket::bind("127.0.0.1:0")?;
    ff_gdl_rx.set_nonblocking(true)?;
    let connext_gdl_port = connext_gdl_rx.local_addr()?.port();
    let ff_addr = ff_gdl_rx.local_addr()?;

    let mut cfg = PanelBridgeConfig::lan_default();
    cfg.tcp_bind = Some("127.0.0.1:0".parse()?);
    cfg.auto_gdl90_port = Some(connext_gdl_port);
    cfg.gdl90_targets = Vec::new();
    cfg.discovery_targets = Vec::new();
    cfg.foreflight_discovery_bind = Some("127.0.0.1:0".parse()?);
    let mut server = PanelBridgeServer::bind(cfg)?;
    let tcp_addr = server.local_tcp_addr().ok_or("missing tcp addr")?;
    let ff_disc_addr = server
        .local_foreflight_discovery_addr()
        .ok_or("missing ff discovery addr")?;

    let mut tcp = TcpStream::connect(tcp_addr)?;
    tcp.set_nonblocking(true)?;
    let mut ctl = ConnextIngestor::new();
    let ff_beacon = format!(
        "{{\"App\":\"ForeFlight\",\"GDL90\":{{\"port\":{}}}}}",
        ff_addr.port()
    );
    ff_gdl_rx.send_to(ff_beacon.as_bytes(), ff_disc_addr)?;

    let frame = sample_telemetry_frame();
    for tick in 0..10_u64 {
        let now_ms = tick.saturating_mul(20);
        let _ = server.step(now_ms, &frame);
        let mut ignored = false;
        super::step_tcp_client(&mut tcp, &mut ctl, now_ms, &mut ignored)?;
        if ctl.authenticated() {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(ctl.authenticated());
    let _ = drain_gdl90_counts(&connext_gdl_rx);
    let _ = drain_gdl90_counts(&ff_gdl_rx);

    let (connext_ahrs, connext_pos) =
        pump_jittered_connext_window(&mut server, &mut tcp, &mut ctl, &frame)?;
    let (connext_udp_ahrs, _) = drain_gdl90_counts(&connext_gdl_rx);
    let (ff_udp_ahrs, ff_udp_ownship) = drain_gdl90_counts(&ff_gdl_rx);
    assert!(
        connext_ahrs >= 55 && connext_pos >= 55,
        "expected ~60 Hz Connext AHRS+GNSS: ahrs={connext_ahrs}, pos={connext_pos}"
    );
    assert!(
        connext_udp_ahrs <= 12,
        "expected Connext client duplicate GDL-90 AHRS throttled to <=12 Hz: {connext_udp_ahrs}"
    );
    assert!(
        (8..=12).contains(&ff_udp_ahrs) && (4..=7).contains(&ff_udp_ownship),
        "expected ForeFlight spec 10 Hz AHRS ({ff_udp_ahrs}) and 5 Hz ownship ({ff_udp_ownship})"
    );
    Ok(())
}

fn unescape_gdl90_inner(inner: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(inner.len());
    let mut esc = false;
    for &b in inner {
        if esc {
            out.push(b ^ 0x20);
            esc = false;
        } else if b == 0x7D {
            esc = true;
        } else {
            out.push(b);
        }
    }
    out
}

#[test]
fn gdl90_foreflight_stream_uses_valid_vfom_utc_ok_per_frame_datagrams_and_5hz_ownship()
-> Result<(), Box<dyn Error>> {
    use flightdeck_link::gdl90::{Gdl90Decoder, Gdl90Message, crc16_gdl90};

    let ff_rx = std::net::UdpSocket::bind("127.0.0.1:0")?;
    ff_rx.set_nonblocking(true)?;
    let cfg = PanelBridgeConfig {
        gdl90_targets: vec![ff_rx.local_addr()?],
        http_bind: Some("127.0.0.1:0".parse()?),
        ..PanelBridgeConfig::default()
    };
    let mut frame = sample_telemetry_frame();
    frame.altitude_msl_m = 2_133.6;
    frame.vertical_speed_fpm = 120_000.0;
    let mut ownship_echo = frame.gdl90_ownship_report(cfg.mode_s_address, &cfg.callsign);
    ownship_echo.address = cfg.mode_s_address;
    frame.traffic = vec![ownship_echo, sample_traffic_target(false)];

    let mut server = PanelBridgeServer::bind(cfg)?;
    let _ = server.step(1_000, &frame);
    thread::sleep(Duration::from_millis(2));

    let mut buf = [0u8; 2048];
    let (mut saw_hb_utc_ok, mut saw_geo_vfom_10m) = (false, false);
    let mut traffic_addrs = Vec::new();
    let mut dec = Gdl90Decoder::new();
    while let Ok((n, _)) = ff_rx.recv_from(&mut buf) {
        let pkt = buf.get(..n).unwrap_or(&[]);
        assert_eq!(
            (pkt.first().copied(), pkt.last().copied()),
            (Some(0x7E), Some(0x7E))
        );
        let inner = pkt.get(1..pkt.len().saturating_sub(1)).unwrap_or(&[]);
        assert!(
            !inner.contains(&0x7E),
            "datagram bundled multiple GDL-90 frames"
        );
        let unescaped = unescape_gdl90_inner(inner);
        let msgs = dec.ingest(pkt);
        assert_eq!(msgs.len(), 1);
        match msgs.first() {
            Some(Gdl90Message::Heartbeat {
                gps_pos_valid: true,
                ..
            }) => {
                assert_ne!(
                    unescaped.get(2).copied().unwrap_or(0) & 0x01,
                    0,
                    "UTC OK must be set"
                );
                saw_hb_utc_ok = true;
            }
            Some(Gdl90Message::OwnshipMslAltitudeM(_)) => {
                let payload = unescaped.get(..5).unwrap_or(&[]);
                let crc = crc16_gdl90(payload).to_le_bytes();
                assert_eq!(unescaped.get(5..7), Some(crc.as_slice()));
                assert_eq!(unescaped.get(3..5), Some([0x00_u8, 0x0A].as_slice()));
                saw_geo_vfom_10m = true;
            }
            Some(Gdl90Message::Traffic(rep)) => traffic_addrs.push(rep.address),
            _ => {}
        }
    }
    assert!(saw_hb_utc_ok && saw_geo_vfom_10m);
    assert_eq!(traffic_addrs, vec![0xA1_2345]);
    Ok(())
}

#[test]
fn http_flight_plan_bridge_roundtrip_serves_foreflight_url_fpl_and_pushes_to_panel()
-> Result<(), Box<dyn Error>> {
    let frame = sample_telemetry_frame();
    let mut server = PanelBridgeServer::bind(PanelBridgeConfig {
        tcp_bind: Some("127.0.0.1:0".parse()?),
        http_bind: Some("127.0.0.1:0".parse()?),
        auth_mode: DeviceAuthMode::OpenSimulator,
        ..PanelBridgeConfig::default()
    })?;
    let http_addr = server.local_http_addr().ok_or("missing http addr")?;
    let mut tcp = TcpStream::connect(server.local_tcp_addr().ok_or("missing tcp addr")?)?;
    tcp.set_nonblocking(true)?;
    let mut ctl = ConnextIngestor::new();
    for tick in 0..8_u64 {
        let _ = server.step(tick.saturating_mul(20), &frame);
        let mut ignored = false;
        super::step_tcp_client(&mut tcp, &mut ctl, tick.saturating_mul(20), &mut ignored)?;
        thread::sleep(Duration::from_millis(2));
    }

    let mut post_client = TcpStream::connect(http_addr)?;
    let ff_link = "foreflightmobile://maps/search?q=KDOV+TEB+KEWR+110kts+7000ft";
    let post_req = format!(
        "POST /api/flightplan HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ff_link}",
        ff_link.len()
    );
    post_client.write_all(post_req.as_bytes())?;
    post_client.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut adopted = None;
    for step in 0..10_u64 {
        if let Some(wps) = server.step(300 + step * 20, &frame) {
            adopted = Some(wps);
        }
        let mut ignored = false;
        super::step_tcp_client(&mut tcp, &mut ctl, 300 + step * 20, &mut ignored)?;
        thread::sleep(Duration::from_millis(2));
    }
    let mut resp_str = String::new();
    post_client.read_to_string(&mut resp_str)?;
    assert!(
        resp_str.contains("200 OK") && resp_str.contains("\"count\":3"),
        "{resp_str}"
    );
    let wps = adopted.ok_or("http POST did not adopt route")?;
    assert_eq!(
        wps.iter().map(|w| w.ident.as_str()).collect::<Vec<_>>(),
        vec!["KDOV", "TEB", "KEWR"]
    );

    let mut updated = frame;
    updated.route = kdov_kewr_route();
    let mut get_client = TcpStream::connect(http_addr)?;
    get_client.write_all(
        b"GET /api/flightplan HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )?;
    get_client.set_read_timeout(Some(Duration::from_secs(2)))?;
    for step in 0..8_u64 {
        let _ = server.step(600 + step * 20, &updated);
        thread::sleep(Duration::from_millis(2));
    }
    let mut json_resp = String::new();
    get_client.read_to_string(&mut json_resp)?;
    assert!(
        json_resp.contains("foreflightmobile://maps/search?q=KDOV+KEWR"),
        "{json_resp}"
    );
    Ok(())
}

fn kdov_kewr_route() -> Vec<flightdeck_link::telemetry::RouteWaypoint> {
    use flightdeck_link::telemetry::RouteWaypoint;
    vec![
        RouteWaypoint {
            ident: "KDOV".into(),
            latitude_deg: 39.1295,
            longitude_deg: -75.4660,
            has_coords: true,
            altitude_constraint: None,
        },
        RouteWaypoint {
            ident: "KEWR".into(),
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            has_coords: true,
            altitude_constraint: None,
        },
    ]
}
