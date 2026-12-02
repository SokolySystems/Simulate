//! Zero-setup LAN UDP discovery beacon (`:63093`) and shared surveillance projection
//! for [`super::PanelBridgeServer`].

use crate::connext::device::DeviceAuthMode;
use crate::gdl90::Gdl90ParticipantReport;
use crate::telemetry::RouteWaypoint;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use world::surveillance::SurveillanceEngine;
use world_core::{DecimalYear, GeodeticPosition};
use world_geomag::wmm2025;

/// Network configuration for [`super::PanelBridgeServer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelBridgeConfig {
    /// Optional TCP bind address for virtual panel Connext clients (e.g. `0.0.0.0:4500`).
    pub tcp_bind: Option<SocketAddr>,
    /// Fallback to an ephemeral TCP port (`0.0.0.0:0`) when `tcp_bind` is already in use.
    pub fallback_ephemeral_tcp: bool,
    /// Target UDP endpoints for GDL-90 broadcast/unicast packets (e.g. `<ipad-ip>:4000`).
    pub gdl90_targets: Vec<SocketAddr>,
    /// Target UDP endpoints for discovery beacons (e.g. `255.255.255.255:63093`).
    pub discovery_targets: Vec<SocketAddr>,
    /// When set, every connected Connext TCP client automatically receives unicast GDL-90
    /// on `(client_ip, port)` without manual IP configuration.
    pub auto_gdl90_port: Option<u16>,
    /// Authentication policy used for Connext TCP clients.
    pub auth_mode: DeviceAuthMode,
    /// Broadcast ownship callsign (up to 8 ASCII chars).
    pub callsign: String,
    /// Ownship 24-bit Mode-S / ICAO address.
    pub mode_s_address: u32,
    /// Host label advertised in LAN discovery beacons.
    pub host_name: String,
    /// Aircraft/vehicle label advertised in LAN discovery beacons.
    pub vehicle_label: String,
}

impl Default for PanelBridgeConfig {
    fn default() -> Self {
        Self {
            tcp_bind: None,
            fallback_ephemeral_tcp: false,
            gdl90_targets: Vec::new(),
            discovery_targets: Vec::new(),
            auto_gdl90_port: None,
            auth_mode: DeviceAuthMode::OpenSimulator,
            callsign: "N642SP".to_owned(),
            mode_s_address: 0xA8_6D90,
            host_name: default_host_label(),
            vehicle_label: "Aircraft".to_owned(),
        }
    }
}

impl PanelBridgeConfig {
    /// Zero-setup LAN preset: Connext TCP on `:4500` (with `:0` conflict fallback),
    /// UDP `:4000` broadcast + per-client unicast GDL-90, and UDP `:63093` discovery beacon.
    #[must_use]
    pub fn lan_default() -> Self {
        let broadcast_ip = IpAddr::V4(Ipv4Addr::BROADCAST);
        Self {
            tcp_bind: Some(SocketAddr::new(
                IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                DEFAULT_CONNEXT_TCP_PORT,
            )),
            fallback_ephemeral_tcp: true,
            gdl90_targets: vec![SocketAddr::new(broadcast_ip, DEFAULT_GDL90_PORT)],
            discovery_targets: vec![SocketAddr::new(broadcast_ip, DISCOVERY_BEACON_PORT)],
            auto_gdl90_port: Some(DEFAULT_GDL90_PORT),
            ..Self::default()
        }
    }
}

/// Instantaneous ownship, traffic, and route state published by the simulator host.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelTelemetryFrame {
    /// Ownship latitude, degrees.
    pub latitude_deg: f64,
    /// Ownship longitude, degrees.
    pub longitude_deg: f64,
    /// Ownship geometric altitude MSL, metres.
    pub altitude_msl_m: f64,
    /// Ownship pressure altitude, feet.
    pub pressure_altitude_ft: f64,
    /// Horizontal ground speed, knots.
    pub ground_speed_kt: f64,
    /// True ground track, degrees `[0, 360)`.
    pub ground_track_true_deg: f64,
    /// Vertical speed, feet per minute.
    pub vertical_speed_fpm: f64,
    /// Indicated airspeed, knots, when sensed.
    pub indicated_airspeed_kt: Option<f64>,
    /// True airspeed, knots, when sensed.
    pub true_airspeed_kt: Option<f64>,
    /// Magnetic heading, degrees `[0, 360)`.
    pub heading_mag_deg: f64,
    /// Pitch angle, degrees (nose up positive).
    pub pitch_deg: f64,
    /// Roll angle, degrees (right wing down positive).
    pub roll_deg: f64,
    /// East-positive geomagnetic declination, degrees.
    pub mag_var_east_deg: f64,
    /// Airborne vs on-ground flag.
    pub airborne: bool,
    /// UTC seconds of day (`0..86400`).
    pub utc_seconds: u32,
    /// Current ADS-B traffic targets.
    pub traffic: Vec<Gdl90ParticipantReport>,
    /// Simulator's active flight-plan waypoints.
    pub route: Vec<RouteWaypoint>,
    /// Zero-based index of the active route leg origin.
    pub active_leg_index: usize,
}

/// East-positive WGS-84 magnetic declination in degrees via WMM2025 (`0.0` outside valid bounds).
#[must_use]
pub fn earth_mag_var_east_deg(latitude_deg: f64, longitude_deg: f64, altitude_m: f64) -> f64 {
    if !latitude_deg.is_finite()
        || !longitude_deg.is_finite()
        || !(-90.0..=90.0).contains(&latitude_deg)
        || !(-180.0..=180.0).contains(&longitude_deg)
    {
        return 0.0;
    }
    let pos = GeodeticPosition::wgs84(latitude_deg, longitude_deg, altitude_m);
    wmm2025(pos, DecimalYear(2026.5)).map_or(0.0, |field| field.declination_rad().to_degrees())
}

/// Decodes a 96-character hexadecimal string into a 48-byte Connext CXP digest seed.
#[must_use]
pub fn decode_hex_seed_48(hex: &str) -> Option<[u8; 48]> {
    let bytes = crate::connext::codec::decode_hex(hex.trim()).ok()?;
    <[u8; 48]>::try_from(bytes.as_slice()).ok()
}

/// Default Connext virtual panel TCP port advertised on the local subnet.
pub const DEFAULT_CONNEXT_TCP_PORT: u16 = 4_500;
/// Default GDL-90 UDP receiver port on connected iPad EFB clients.
pub const DEFAULT_GDL90_PORT: u16 = 4_000;
/// ForeFlight-compatible UDP discovery beacon port.
pub const DISCOVERY_BEACON_PORT: u16 = 63_093;
/// Protocol identifier advertised in discovery beacons.
pub const PANEL_DISCOVERY_PROTOCOL: &str = "simulate-panel-v1";

/// Decoded LAN discovery announcement emitted by [`super::PanelBridgeServer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredPanelBeacon {
    /// Application identifier (`"Simulate"`).
    pub app: String,
    /// Protocol identifier (`"simulate-panel-v1"`).
    pub protocol: String,
    /// Host display name advertised by the simulator machine.
    pub host: String,
    /// Currently selected simulator aircraft label.
    pub vehicle: String,
    /// Bound Connext virtual panel TCP port.
    pub connext_port: u16,
    /// Expected GDL-90 UDP target port.
    pub gdl90_port: u16,
    /// Number of currently attached EFB TCP clients.
    pub clients: usize,
}

/// Resolves a concise human-readable host name for LAN discovery beacons.
#[must_use]
pub fn default_host_label() -> String {
    for key in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(raw) = std::env::var(key) {
            let trimmed = raw.trim().trim_end_matches(".local");
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    "Simulate".to_owned()
}

/// Encodes a compact JSON UDP `:63093` discovery beacon for external EFB auto-discovery.
#[must_use]
pub fn encode_discovery_beacon(
    host: &str,
    vehicle: &str,
    connext_port: u16,
    gdl90_port: u16,
    clients: usize,
) -> Vec<u8> {
    let clean_host = sanitize_json_field(host, "Simulate");
    let clean_vehicle = sanitize_json_field(vehicle, "Aircraft");
    format!(
        "{{\"App\":\"Simulate\",\"Protocol\":\"{PANEL_DISCOVERY_PROTOCOL}\",\"Host\":\"{clean_host}\",\"Vehicle\":\"{clean_vehicle}\",\"Connext\":{{\"port\":{connext_port}}},\"GDL90\":{{\"port\":{gdl90_port}}},\"Clients\":{clients}}}"
    )
    .into_bytes()
}

/// Parses a JSON discovery beacon produced by [`encode_discovery_beacon`].
#[must_use]
pub fn parse_discovery_beacon(bytes: &[u8]) -> Option<DiscoveredPanelBeacon> {
    let text = core::str::from_utf8(bytes).ok()?.trim();
    if !text.starts_with('{') || !text.ends_with('}') {
        return None;
    }
    let app = extract_json_str(text, "\"App\":\"")?;
    if app != "Simulate" {
        return None;
    }
    let protocol = extract_json_str(text, "\"Protocol\":\"")
        .unwrap_or_else(|| PANEL_DISCOVERY_PROTOCOL.to_owned());
    let host = extract_json_str(text, "\"Host\":\"").unwrap_or_else(|| "Simulate".to_owned());
    let vehicle =
        extract_json_str(text, "\"Vehicle\":\"").unwrap_or_else(|| "Aircraft".to_owned());
    let connext_port = extract_section_port(text, "\"Connext\":")?;
    let gdl90_port = extract_section_port(text, "\"GDL90\":").unwrap_or(DEFAULT_GDL90_PORT);
    let clients = extract_uint(text, "\"Clients\":").unwrap_or(0) as usize;
    Some(DiscoveredPanelBeacon {
        app,
        protocol,
        host,
        vehicle,
        connext_port,
        gdl90_port,
        clients,
    })
}

/// Projects active tracks from the simulator's `belief_world` [`SurveillanceEngine`] into
/// GDL-90 participant reports so external EFBs mirror the simulator's own minimap traffic.
#[must_use]
pub fn participant_reports_from_surveillance(
    store: &SurveillanceEngine,
) -> Vec<Gdl90ParticipantReport> {
    let mut out = Vec::with_capacity(store.track_count());
    for handle in store.snapshots() {
        let track = handle.snapshot();
        if track.ownship_shadow {
            continue;
        }
        let Some(pos) = track.position.as_ref() else {
            continue;
        };
        let vel = track.velocity.as_ref().map(|v| v.value);
        let alt_ft = track
            .pressure_altitude_ft
            .or(track.geometric_altitude_ft)
            .map(|a| a.value);
        let airborne = track
            .air_ground
            .and_then(|ag| ag.value.is_airborne())
            .unwrap_or(true);
        out.push(Gdl90ParticipantReport {
            namespace: track.key.namespace,
            address: track.key.address,
            latitude_deg: pos.value.latitude_deg,
            longitude_deg: pos.value.longitude_deg,
            pressure_altitude_ft: alt_ft,
            track_or_heading_deg: vel.and_then(|v| v.track_angle_deg_true.or(v.heading_deg)),
            horizontal_speed_kt: vel.and_then(|v| v.ground_speed_kt),
            vertical_speed_fpm: vel.and_then(|v| v.vertical_rate_fpm.map(f64::from)),
            airborne,
            nic: 9,
            nac_p: 9,
            emitter_category: track.emitter_category.map(|c| c.value),
            callsign: track.callsign.as_ref().map(|c| c.value.text.clone()),
            traffic_alert: false,
        });
    }
    out
}

fn sanitize_json_field(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|&c| !c.is_control() && c != '"' && c != '\\')
        .take(48)
        .collect();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

fn extract_json_str(text: &str, marker: &str) -> Option<String> {
    let start = text.find(marker)?.saturating_add(marker.len());
    let rest = text.get(start..)?;
    let end = rest.find('"')?;
    Some(rest.get(..end)?.to_owned())
}

fn extract_section_port(text: &str, section: &str) -> Option<u16> {
    let start = text.find(section)?.saturating_add(section.len());
    let rest = text.get(start..)?;
    let end = rest.find('}')?;
    let sub = rest.get(..end)?;
    let raw = extract_uint(sub, "\"port\":")?;
    u16::try_from(raw).ok()
}

fn extract_uint(text: &str, marker: &str) -> Option<u64> {
    let start = text.find(marker)?.saturating_add(marker.len());
    let rest = text.get(start..)?.trim_start();
    let digits_len = rest
        .bytes()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits_len == 0 {
        return None;
    }
    rest.get(..digits_len)?.parse::<u64>().ok()
}
