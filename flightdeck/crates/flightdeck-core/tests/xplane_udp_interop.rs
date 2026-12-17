//! Integration tests for X-Plane / MSFS bridge UDP (`:49002`) ownship & traffic ingress
//! and generalized `:63093` external simulator discovery.

use flightdeck_core::panel_discovery::{EXTERNAL_SIM_DISCOVERY_PROTOCOL, parse_discovery_beacon};
use flightdeck_core::xplane_udp::{XPlaneUdpMessage, parse_xplane_udp_datagram};
use flightdeck_core::{
    FlightDeckSession, PlanetaryReference, TelemetrySourceMode, XPLANE_FOREFLIGHT_UDP_PORT,
};
use std::error::Error;

#[test]
fn parses_single_and_batched_xplane_and_msfs_udp_datagrams() {
    assert_eq!(XPLANE_FOREFLIGHT_UDP_PORT, 49_002);
    let batched = concat!(
        "XGPSX-Plane 12,-74.16870,40.69250,1524.0,45.5,61.733\r\n",
        "XATTMSFS,47.0,4.2,-12.5,0.0,0.0,0.0\n",
        "XTRAFlightEvents,0xA8FCAA,40.71000,-74.15000,5200,450,1,225,135,JBU1990\0"
    );
    let msgs = parse_xplane_udp_datagram(batched.as_bytes());
    assert_eq!(msgs.len(), 3);

    match msgs.first() {
        Some(XPlaneUdpMessage::Gps(gps)) => {
            assert_eq!(gps.sim_name, "X-Plane 12");
            assert!((gps.latitude_deg - 40.6925).abs() < 1e-5);
            assert!((gps.longitude_deg - (-74.1687)).abs() < 1e-5);
            assert!((gps.ground_speed_kt - 120.0).abs() < 0.1);
        }
        other => panic!("expected XGPS, got {other:?}"),
    }
    match msgs.get(1) {
        Some(XPlaneUdpMessage::Attitude(att)) => {
            assert_eq!(att.sim_name, "MSFS");
            assert!((att.true_heading_deg - 47.0).abs() < 1e-6);
            assert!((att.pitch_deg - 4.2).abs() < 1e-6);
            assert!((att.roll_deg - (-12.5)).abs() < 1e-6);
        }
        other => panic!("expected XATT, got {other:?}"),
    }
    match msgs.get(2) {
        Some(XPlaneUdpMessage::Traffic(tr)) => {
            assert_eq!(tr.sim_name, "FlightEvents");
            assert_eq!(tr.participant.address, 0x00A8_FCAA);
            assert_eq!(tr.participant.callsign.as_deref(), Some("JBU1990"));
            assert!(tr.participant.airborne);
        }
        other => panic!("expected XTRA, got {other:?}"),
    }

    assert!(parse_xplane_udp_datagram(b"XGPSX-Plane,nan,40.0,100,0,10").is_empty());
    assert!(parse_xplane_udp_datagram(b"XGPSX-Plane,-74.0,95.0,100,0,10").is_empty());
}

#[test]
fn session_xplane_udp_drives_ownship_geomag_and_traffic() -> Result<(), Box<dyn Error>> {
    let mut sess = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    sess.set_source_mode(TelemetrySourceMode::Gdl90Live);

    let datagram = concat!(
        "XGPSX-Plane 12,-74.16870,40.69250,1524.0,36.0,61.733\n",
        "XATTX-Plane 12,38.0,3.5,-10.0\n",
        "XTRAX-Plane 12,11074730,40.70000,-74.16000,5100,-200,1,218,140,JBU1990\n"
    );
    let accepted = sess.ingest_xplane_udp_bytes(datagram.as_bytes(), 10_000);
    assert_eq!(accepted, 3);
    assert_eq!(sess.external_sim_name(), Some("X-Plane 12"));
    assert_eq!(sess.external_sim_packets(), 3);

    let snap = sess.render_frame(10_020)?;
    assert_eq!(snap.ownship.navigation_height_m(), Some(1524.0));
    assert_eq!(snap.ownship.camera_height_m(), Some(1524.0));
    assert_eq!(snap.ownship.pressure_altitude_ft, None);
    assert!(
        snap.ownship
            .latitude_deg
            .is_some_and(|v| (v - 40.6925).abs() < 1e-4)
    );
    assert!(
        snap.ownship
            .pitch_deg
            .is_some_and(|v| (v - 3.5).abs() < 0.05)
    );
    assert!(
        snap.ownship
            .roll_deg
            .is_some_and(|v| (v - (-10.0)).abs() < 0.05)
    );
    assert!(
        snap.ownship
            .magnetic_variation_deg_east
            .is_some_and(|v| v.abs() > 5.0)
    );
    assert_eq!(snap.traffic.len(), 1);
    assert_eq!(
        snap.traffic.first().map(|t| t.callsign.as_str()),
        Some("JBU1990")
    );

    let status = sess.surveillance_and_panel_status_json();
    assert!(status.contains("\"external_sim_name\":\"X-Plane 12\""));
    assert!(status.contains("\"external_sim_packets\":3"));
    assert!(status.contains("\"simulated_tracks\":1"));
    Ok(())
}

#[test]
fn discovery_accepts_xplane_and_msfs_udp_beacons_without_connext_port() {
    let xp =
        br#"{"App":"X-Plane 12","Host":"Desktop-Win","Vehicle":"C172SP","GDL90":{"port":4000}}"#;
    let parsed_xp = parse_discovery_beacon(xp).expect("X-Plane discovery accepted");
    assert_eq!(parsed_xp.app, "X-Plane 12");
    assert_eq!(parsed_xp.protocol, EXTERNAL_SIM_DISCOVERY_PROTOCOL);
    assert_eq!(parsed_xp.connext_port, 0);
    assert_eq!(parsed_xp.gdl90_port, 4000);

    let msfs = br#"{"App":"FlightEvents","Host":"Gaming-PC","GDL90":{"port":4000}}"#;
    let parsed_msfs = parse_discovery_beacon(msfs).expect("MSFS/FlightEvents accepted");
    assert_eq!(parsed_msfs.app, "FlightEvents");
    assert_eq!(parsed_msfs.connext_port, 0);

    assert!(parse_discovery_beacon(br#"{"App":"ForeFlight","Connext":{"port":4500}}"#).is_none());
    assert!(parse_discovery_beacon(br#"{"App":"Other","GDL90":{"port":4000}}"#).is_none());
}
