//! Zero-setup LAN UDP discovery beacon (`:63093`) and shared surveillance projection
//! for [`super::PanelBridgeServer`].

use crate::connext::device::DeviceAuthMode;
use crate::gdl90::Gdl90ParticipantReport;
use crate::telemetry::RouteWaypoint;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use world::surveillance::{AddressNamespace, EmitterCategory, SurveillanceEngine};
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
    /// Optional non-blocking UDP bind listening for ForeFlight `:63093` EFB presence beacons.
    pub foreflight_discovery_bind: Option<SocketAddr>,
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
            foreflight_discovery_bind: None,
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
            foreflight_discovery_bind: Some(SocketAddr::new(
                IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                DISCOVERY_BEACON_PORT,
            )),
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

impl PanelTelemetryFrame {
    /// Builds a GDL-90 `0x0A` ownship participant report from this telemetry frame.
    #[must_use]
    pub fn gdl90_ownship_report(&self, address: u32, callsign: &str) -> Gdl90ParticipantReport {
        Gdl90ParticipantReport {
            namespace: AddressNamespace::Icao,
            address,
            latitude_deg: self.latitude_deg,
            longitude_deg: self.longitude_deg,
            pressure_altitude_ft: Some(self.pressure_altitude_ft.round() as i32),
            track_or_heading_deg: Some(self.ground_track_true_deg),
            horizontal_speed_kt: Some(self.ground_speed_kt),
            vertical_speed_fpm: Some(self.vertical_speed_fpm),
            airborne: self.airborne,
            nic: 10,
            nac_p: 10,
            emitter_category: Some(EmitterCategory::LightAircraft),
            callsign: Some(callsign.to_owned()),
            traffic_alert: false,
        }
    }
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

pub use crate::panel_discovery::{
    DEFAULT_CONNEXT_TCP_PORT, DEFAULT_GDL90_PORT, DISCOVERY_BEACON_PORT, DiscoveredPanelBeacon,
    PANEL_DISCOVERY_PROTOCOL, encode_discovery_beacon, parse_discovery_beacon,
};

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

pub(super) const fn is_broadcast_addr(addr: &SocketAddr) -> bool {
    match addr {
        SocketAddr::V4(v4) => v4.ip().is_broadcast() || matches!(v4.ip().octets(), [.., 255]),
        SocketAddr::V6(_) => false,
    }
}

pub(super) fn bind_panel_udp_socket(config: &PanelBridgeConfig) -> io::Result<Option<UdpSocket>> {
    let needs_udp = !config.gdl90_targets.is_empty()
        || !config.discovery_targets.is_empty()
        || config.foreflight_discovery_bind.is_some()
        || config.auto_gdl90_port.is_some();
    if !needs_udp {
        return Ok(None);
    }
    let bind_addr = config
        .gdl90_targets
        .first()
        .or_else(|| config.discovery_targets.first())
        .or(config.foreflight_discovery_bind.as_ref())
        .map_or("0.0.0.0:0", |addr| match addr {
            SocketAddr::V4(_) => "0.0.0.0:0",
            SocketAddr::V6(_) => "[::]:0",
        });
    let sock = UdpSocket::bind(bind_addr)?;
    sock.set_nonblocking(true)?;
    sock.set_broadcast(true)?;
    Ok(Some(sock))
}
