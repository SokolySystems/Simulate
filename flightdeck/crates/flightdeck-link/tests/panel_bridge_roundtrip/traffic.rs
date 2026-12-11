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
