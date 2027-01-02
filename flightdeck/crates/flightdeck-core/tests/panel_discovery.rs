//! Cross-platform Rust Wi-Fi discovery (`UDP :63093`) unit and loopback socket tests.

use flightdeck_core::panel_discovery::{
    DEFAULT_GDL90_PORT, PANEL_DISCOVERY_PROTOCOL, PanelDiscoveryListener, PanelDiscoveryRegistry,
    encode_discovery_beacon, normalize_sender_address, parse_discovery_beacon,
};
use flightdeck_core::{FlightDeckSession, PlanetaryReference};
use std::error::Error;
use std::net::UdpSocket;

#[test]
fn discovery_beacon_parsing_and_address_normalization_handle_variants() {
    let bytes = encode_discovery_beacon("Mac-Studio", "C172SP", 4500, 4000, 4501, 2);
    let parsed = parse_discovery_beacon(&bytes).expect("valid simulate beacon");
    assert_eq!(parsed.app, "Simulate");
    assert_eq!(parsed.protocol, PANEL_DISCOVERY_PROTOCOL);
    assert_eq!(parsed.host, "Mac-Studio");
    assert_eq!(parsed.vehicle, "C172SP");
    assert_eq!(parsed.connext_port, 4500);
    assert_eq!(parsed.gdl90_port, DEFAULT_GDL90_PORT);
    assert_eq!(parsed.pairing_port, 4501);
    assert_eq!(parsed.clients, 2);

    let older = br#"{"App":"Simulate","Connext":{"port":4500},"GDL90":{"port":4000},"Clients":1}"#;
    let older = parse_discovery_beacon(older).expect("beacon of a simulator without pairing");
    assert_eq!(older.pairing_port, 0);

    assert!(parse_discovery_beacon(br#"{"App":"ForeFlight","Connext":{"port":4500}}"#).is_none());
    assert!(parse_discovery_beacon(b"not-json").is_none());

    assert_eq!(
        normalize_sender_address("192.168.1.24").as_deref(),
        Some("192.168.1.24")
    );
    assert_eq!(
        normalize_sender_address("::ffff:192.168.1.24%en0").as_deref(),
        Some("192.168.1.24")
    );
    assert_eq!(
        normalize_sender_address("[fe80::1%en0]").as_deref(),
        Some("fe80::1")
    );
    assert!(normalize_sender_address("0.0.0.0").is_none());
    assert!(normalize_sender_address("::").is_none());
}

#[test]
fn discovery_registry_and_session_sort_dedup_and_prune_by_ttl() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    let b1 = encode_discovery_beacon("Sim-Beta", "DA40", 4500, 4000, 0, 0);
    let b2 = encode_discovery_beacon("Sim-Alpha", "C172", 4501, 4000, 4511, 1);
    assert!(session.ingest_discovery_beacon(&b1, "::ffff:192.168.1.24%en0", 1_000));
    assert!(session.ingest_discovery_beacon(&b2, "192.168.1.30", 5_000));
    assert!(!session.ingest_discovery_beacon(br#"{"App":"Other"}"#, "192.168.1.99", 5_000));

    let active = session.discovered_panels(6_000);
    assert_eq!(active.len(), 2);
    assert_eq!(active.first().map(|e| e.host.as_str()), Some("Sim-Alpha"));
    assert_eq!(
        active.get(1).map(|e| e.address.as_str()),
        Some("192.168.1.24")
    );

    let json = session.discovered_panels_json(6_000);
    assert!(json.contains("\"address\":\"192.168.1.24\""));
    assert!(json.contains("\"connext_port\":4501"));
    assert!(json.contains("\"pairing_port\":4511"));

    let after_ttl = session.discovered_panels(15_000);
    assert_eq!(after_ttl.len(), 1);
    assert_eq!(
        after_ttl.first().map(|e| e.host.as_str()),
        Some("Sim-Alpha")
    );

    session.clear_discovered_panels();
    assert!(session.discovered_panels(15_000).is_empty());
    Ok(())
}

#[test]
fn native_discovery_listener_receives_loopback_udp_beacon() -> Result<(), Box<dyn Error>> {
    let listener = PanelDiscoveryListener::bind("127.0.0.1:0".parse()?)?;
    let listen_addr = listener.local_addr()?;
    let sender = UdpSocket::bind("127.0.0.1:0")?;
    let beacon = encode_discovery_beacon("Loopback-Mac", "SR22", 4500, 4000, 4501, 0);
    sender.send_to(&beacon, listen_addr)?;

    let mut registry = PanelDiscoveryRegistry::new();
    let mut accepted = 0usize;
    for _ in 0..20 {
        accepted = accepted.saturating_add(listener.poll_into(&mut registry, 2_000));
        if accepted > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(accepted, 1);
    let endpoints = registry.endpoints();
    assert_eq!(endpoints.len(), 1);
    assert_eq!(
        endpoints.first().map(|e| e.address.as_str()),
        Some("127.0.0.1")
    );
    assert_eq!(endpoints.first().map(|e| e.vehicle.as_str()), Some("SR22"));
    Ok(())
}
